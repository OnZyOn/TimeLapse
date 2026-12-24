//! Fast-start relocation for self-contained, non-fragmented MP4 files.
use std::io::{self, Read, Seek, SeekFrom, Write};

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported MP4 layout",
    )
}

fn read<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Atom {
    start: u64,
    payload: u64,
    end: u64,
    kind: [u8; 4],
}

fn atom(input: &mut (impl Read + Seek), start: u64, limit: u64) -> io::Result<Atom> {
    if limit.checked_sub(start).ok_or_else(invalid)? < 8 {
        return Err(invalid());
    }
    input.seek(SeekFrom::Start(start))?;
    let size = u32::from_be_bytes(read(input)?);
    let kind = read(input)?;
    let (size, header) = match size {
        0 => (limit - start, 8),
        1 if limit - start >= 16 => (u64::from_be_bytes(read(input)?), 16),
        1 => return Err(invalid()),
        n => (u64::from(n), 8),
    };
    let header = header + if &kind == b"uuid" { 16 } else { 0 };
    if size < header || size > limit - start {
        return Err(invalid());
    }
    Ok(Atom {
        start,
        payload: start + header,
        end: start + size,
        kind,
    })
}

fn add(a: u64, b: u64) -> io::Result<u64> {
    a.checked_add(b).ok_or_else(invalid)
}

fn boxed_size(payload: u64, extended: bool) -> io::Result<u64> {
    let short = add(payload, 8)?;
    if extended || short > u64::from(u32::MAX) {
        add(short, 8)
    } else {
        Ok(short)
    }
}

fn header(out: &mut impl Write, kind: [u8; 4], size: u64, extended: bool) -> io::Result<()> {
    out.write_all(&(if extended { 1 } else { size as u32 }).to_be_bytes())?;
    out.write_all(&kind)?;
    if extended {
        out.write_all(&size.to_be_bytes())?;
    }
    Ok(())
}

struct Rewrite<'a, R, C> {
    input: &'a mut R,
    cancel: C,
    buffer: [u8; 64 * 1024],
    len: u64,
    ftyp: Atom,
    ftyp_size: u64,
    moov: Atom,
    mdat: Atom,
    moov_size: u64,
    already: bool,
}

impl<R: Read + Seek, C: FnMut() -> io::Result<()>> Rewrite<'_, R, C> {
    fn offset(&mut self, old: u64) -> io::Result<u64> {
        if old < self.mdat.payload || old >= self.mdat.end {
            let mut pos = 0;
            loop {
                (self.cancel)()?;
                if pos > old || pos >= self.len {
                    return Err(invalid());
                }
                let a = atom(self.input, pos, self.len)?;
                if old < a.end {
                    if &a.kind != b"mdat" || old < a.payload {
                        return Err(invalid());
                    }
                    self.mdat = a;
                    break;
                }
                pos = a.end;
            }
        }
        if self.already {
            return Ok(old);
        }
        let mut rest = old;
        let ftyp_size = self.ftyp.end - self.ftyp.start;
        if old >= self.ftyp.end {
            rest -= ftyp_size;
        }
        if old >= self.moov.end {
            rest -= self.moov.end - self.moov.start;
        }
        add(add(rest, self.ftyp_size)?, self.moov_size)
    }

    fn copy(&mut self, out: &mut impl Write, start: u64, end: u64) -> io::Result<()> {
        self.input.seek(SeekFrom::Start(start))?;
        let mut left = end - start;
        while left > 0 {
            (self.cancel)()?;
            let n = left.min(self.buffer.len() as u64) as usize;
            self.input.read_exact(&mut self.buffer[..n])?;
            out.write_all(&self.buffer[..n])?;
            left -= n as u64;
        }
        Ok(())
    }

    // Only the standard path to chunk tables is traversed. Other boxes are opaque.
    fn process<W: Write>(
        &mut self,
        a: Atom,
        depth: usize,
        mut out: Option<&mut W>,
    ) -> io::Result<u64> {
        (self.cancel)()?;
        let extended = a.payload - a.start == 16;
        let payload = if depth == 5 && matches!(&a.kind, b"stco" | b"co64") {
            return self.table(a, out);
        } else if [*b"moov", *b"trak", *b"mdia", *b"minf", *b"stbl"].get(depth) == Some(&a.kind) {
            let mut payload = 0;
            let mut pos = a.payload;
            if let Some(writer) = out.as_deref_mut() {
                let size = self.process::<W>(a, depth, None)?;
                header(writer, a.kind, size, extended || size > u64::from(u32::MAX))?;
            }
            while pos < a.end {
                let child = atom(self.input, pos, a.end)?;
                payload = add(payload, self.process(child, depth + 1, out.as_deref_mut())?)?;
                pos = child.end;
            }
            payload
        } else {
            if let Some(writer) = out {
                self.copy(writer, a.start, a.end)?;
            }
            return Ok(a.end - a.start);
        };
        boxed_size(payload, extended)
    }

    fn table<W: Write>(&mut self, a: Atom, out: Option<&mut W>) -> io::Result<u64> {
        if a.end - a.payload < 8 {
            return Err(invalid());
        }
        self.input.seek(SeekFrom::Start(a.payload))?;
        let flags: [u8; 4] = read(self.input)?;
        let count = u32::from_be_bytes(read(self.input)?);
        let width = if &a.kind == b"stco" { 4 } else { 8 };
        if flags != [0; 4] || a.end - a.payload - 8 != u64::from(count) * width {
            return Err(invalid());
        }
        let mut wide = width == 8;
        let extended = a.payload - a.start == 16;
        if let Some(writer) = out {
            let size = self.table::<W>(a, None)?;
            // With a nonempty table, the 64-bit representation is strictly larger.
            wide |= size > boxed_size(8 + u64::from(count) * width, extended)?;
            header(
                writer,
                if wide { *b"co64" } else { *b"stco" },
                size,
                extended || size > u64::from(u32::MAX),
            )?;
            writer.write_all(&flags)?;
            writer.write_all(&count.to_be_bytes())?;
            self.entries(a, count, width, |offset| {
                if wide {
                    writer.write_all(&offset.to_be_bytes())
                } else {
                    writer.write_all(&u32::try_from(offset).map_err(|_| invalid())?.to_be_bytes())
                }
            })?;
            return Ok(size);
        }
        self.entries(a, count, width, |offset| {
            wide |= offset > u64::from(u32::MAX);
            Ok(())
        })?;
        boxed_size(8 + u64::from(count) * if wide { 8 } else { 4 }, extended)
    }

    fn entries(
        &mut self,
        a: Atom,
        count: u32,
        width: u64,
        mut visit: impl FnMut(u64) -> io::Result<()>,
    ) -> io::Result<()> {
        self.input.seek(SeekFrom::Start(a.payload + 8))?;
        for i in 0..u64::from(count) {
            if i % 1024 == 0 {
                (self.cancel)()?;
            }
            let old = if width == 4 {
                u64::from(u32::from_be_bytes(read(self.input)?))
            } else {
                u64::from_be_bytes(read(self.input)?)
            };
            let cached = self.mdat;
            visit(self.offset(old)?)?;
            if self.mdat != cached {
                self.input
                    .seek(SeekFrom::Start(a.payload + 8 + (i + 1) * width))?;
            }
        }
        Ok(())
    }
}

/// Opens the output lazily. Returns false if the input already has its moov before every mdat.
pub(crate) fn fast_start<R: Read + Seek, W: Write>(
    input: &mut R,
    output: impl FnOnce() -> io::Result<W>,
    mut cancel: impl FnMut() -> io::Result<()>,
) -> io::Result<bool> {
    let len = input.seek(SeekFrom::End(0))?;
    let (mut ftyp, mut moov, mut mdat) = (None, None, None);
    let mut pos = 0;
    while pos < len {
        cancel()?;
        let a = atom(input, pos, len)?;
        match &a.kind {
            b"ftyp" if ftyp.is_none() => ftyp = Some(a),
            b"moov" if moov.is_none() => moov = Some(a),
            b"mdat" => {
                mdat.get_or_insert(a);
            }
            b"ftyp" | b"moov" | b"moof" | b"sidx" | b"mfra" => return Err(invalid()),
            _ => {}
        }
        pos = a.end;
    }
    let (ftyp, moov, mdat) = ftyp
        .zip(moov)
        .zip(mdat)
        .map(|((f, m), d)| (f, m, d))
        .ok_or_else(invalid)?;
    let already = moov.start < mdat.start;
    input.seek(SeekFrom::Start(ftyp.start))?;
    let ftyp_to_end = u32::from_be_bytes(read(input)?) == 0;
    let original_ftyp_size = ftyp.end - ftyp.start;
    let ftyp_size = if ftyp_to_end {
        boxed_size(ftyp.end - ftyp.payload, false)?
    } else {
        original_ftyp_size
    };
    let mut rewrite = Rewrite {
        input,
        cancel,
        buffer: [0; 64 * 1024],
        len,
        ftyp,
        ftyp_size,
        moov,
        mdat,
        moov_size: 0,
        already,
    };
    if already {
        // Validate tables with the original layout.
        rewrite.process::<W>(moov, 0, None)?;
        return Ok(false);
    }
    // Each promotion can only increase the next candidate size. Starting at zero
    // also handles layouts where some original chunk offsets move backwards.
    loop {
        let size = rewrite.process::<W>(moov, 0, None)?;
        if size == rewrite.moov_size {
            break;
        }
        rewrite.moov_size = size;
    }
    add(
        add(len - (moov.end - moov.start), rewrite.moov_size)?,
        ftyp_size - original_ftyp_size,
    )?;
    let mut out = output()?;
    // A size-zero ftyp needs an explicit size when moved away from EOF.
    if ftyp_to_end {
        header(
            &mut out,
            ftyp.kind,
            ftyp_size,
            ftyp_size > u64::from(u32::MAX),
        )?;
        rewrite.copy(&mut out, ftyp.payload, ftyp.end)?;
    } else {
        rewrite.copy(&mut out, ftyp.start, ftyp.end)?;
    }
    rewrite.process(moov, 0, Some(&mut out))?;
    pos = 0;
    while pos < len {
        (rewrite.cancel)()?;
        let a = atom(rewrite.input, pos, len)?;
        if a != ftyp && a != moov {
            rewrite.copy(&mut out, a.start, a.end)?;
        }
        pos = a.end;
    }
    out.flush()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::{BufReader, BufWriter, Cursor},
    };

    fn make(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        header(&mut out, *kind, bytes.len() as u64 + 8, false).unwrap();
        out.extend_from_slice(bytes);
        out
    }

    fn track(offset: u64, wide: bool) -> Vec<u8> {
        let mut table = vec![0; 4];
        table.extend_from_slice(&1u32.to_be_bytes());
        if wide {
            table.extend_from_slice(&offset.to_be_bytes());
        } else {
            table.extend_from_slice(&(offset as u32).to_be_bytes());
        }
        let mut node = make(if wide { b"co64" } else { b"stco" }, &table);
        for kind in [b"stbl", b"minf", b"mdia", b"trak"] {
            node = make(kind, &node);
        }
        node
    }

    fn offsets(bytes: &[u8]) -> Vec<([u8; 4], u64)> {
        let mut r = Cursor::new(bytes);
        let mut pos = 0;
        let moov = loop {
            let a = atom(&mut r, pos, bytes.len() as u64).unwrap();
            if &a.kind == b"moov" {
                break a;
            }
            pos = a.end;
        };
        let mut pos = moov.payload;
        let mut offsets = Vec::new();
        while pos < moov.end {
            let mut a = atom(&mut r, pos, moov.end).unwrap();
            pos = a.end;
            for expected in [b"mdia", b"minf", b"stbl"] {
                a = atom(&mut r, a.payload, a.end).unwrap();
                assert_eq!(&a.kind, expected);
            }
            a = atom(&mut r, a.payload, a.end).unwrap();
            r.set_position(a.payload + 8);
            let offset = if &a.kind == b"stco" {
                u64::from(u32::from_be_bytes(read(&mut r).unwrap()))
            } else {
                assert_eq!(&a.kind, b"co64");
                u64::from_be_bytes(read(&mut r).unwrap())
            };
            offsets.push((a.kind, offset));
        }
        offsets
    }

    fn verify_tracks(wide: bool) {
        let ftyp = make(b"ftyp", b"isom");
        let mut mdat = Vec::new();
        header(&mut mdat, *b"mdat", 26, true).unwrap();
        mdat.extend_from_slice(b"firstother");
        let second_mdat = make(b"mdat", b"second");
        let first = ftyp.len() as u64 + 16;
        let second =
            (ftyp.len() + mdat.len() + track(0, false).len() + track(0, wide).len() + 16) as u64;
        let moov = make(
            b"moov",
            &[track(first, false), track(second, wide)].concat(),
        );
        let original = [ftyp.clone(), mdat.clone(), moov, second_mdat.clone()].concat();
        let mut out = Vec::new();
        assert!(fast_start(&mut Cursor::new(&original), || Ok(&mut out), || Ok(())).unwrap());
        assert_eq!(&out[..ftyp.len()], ftyp);
        assert_eq!(&out[ftyp.len() + 4..ftyp.len() + 8], b"moov");
        assert!(out.ends_with(&[mdat, second_mdat].concat()));
        let before = offsets(&original);
        let after = offsets(&out);
        assert_eq!(after.len(), 2);
        for ((old_kind, old), (new_kind, new)) in before.into_iter().zip(after) {
            assert_eq!(old_kind, new_kind);
            assert_eq!(&original[old as usize..][..5], &out[new as usize..][..5]);
        }
        assert!(
            !fast_start::<_, Vec<u8>>(&mut Cursor::new(out), || panic!("output opened"), || Ok(()))
                .unwrap()
        );
    }

    #[test]
    fn two_stco_tracks() {
        verify_tracks(false);
    }

    #[test]
    fn mixed_offset_tables() {
        verify_tracks(true);
    }

    #[test]
    fn promotion_changes_shift_until_stable() {
        // Model a large mdat without streaming gigabytes in this unit test.
        let ftyp = Atom {
            start: 0,
            payload: 8,
            end: 12,
            kind: *b"ftyp",
        };
        let mdat = Atom {
            start: 12,
            payload: 28,
            end: u64::from(u32::MAX) + 32,
            kind: *b"mdat",
        };
        let initial_size = (8 + 2 * track(0, false).len()) as u64;
        let first = u64::from(u32::MAX) - initial_size + 1;
        let second = first - 2;
        let bytes = make(
            b"moov",
            &[track(first, false), track(second, false)].concat(),
        );
        // The metadata cursor uses local positions while the layout uses file positions.
        let moov = Atom {
            start: mdat.end,
            payload: mdat.end + 8,
            end: mdat.end + initial_size,
            kind: *b"moov",
        };
        let mut input = Cursor::new(bytes);
        let local = atom(&mut input, 0, initial_size).unwrap();
        let mut rewrite = Rewrite {
            input: &mut input,
            cancel: || Ok(()),
            buffer: [0; 64 * 1024],
            len: moov.end,
            ftyp,
            ftyp_size: ftyp.end - ftyp.start,
            moov,
            mdat,
            moov_size: 0,
            already: false,
        };
        for size in [
            initial_size,
            initial_size + 4,
            initial_size + 8,
            initial_size + 8,
        ] {
            let next = rewrite.process::<Vec<u8>>(local, 0, None).unwrap();
            assert_eq!(next, size);
            rewrite.moov_size = next;
        }
        let mut out = Vec::new();
        rewrite.process(local, 0, Some(&mut out)).unwrap();
        assert_eq!(out.len() as u64, initial_size + 8);
        for ((kind, offset), old) in offsets(&out).into_iter().zip([first, second]) {
            assert_eq!(&kind, b"co64");
            assert_eq!(
                offset - (mdat.payload + rewrite.moov_size),
                old - mdat.payload
            );
        }
    }

    #[test]
    fn zero_sized_moov_and_cancellation_during_copy() {
        let mut moov = make(b"moov", &track(20, false));
        moov[..4].fill(0);
        let bytes = [make(b"ftyp", b"isom"), make(b"mdat", b"chunk"), moov].concat();
        let mut out = Vec::new();
        assert!(fast_start(&mut Cursor::new(&bytes), || Ok(&mut out), || Ok(())).unwrap());
        let offset = offsets(&out)[0].1 as usize;
        assert_eq!(&out[offset..], b"chunk");

        let writing = std::cell::Cell::new(false);
        let err = fast_start(
            &mut Cursor::new(bytes),
            || {
                writing.set(true);
                Ok(io::sink())
            },
            || {
                if writing.get() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn malformed() {
        let prefix = [make(b"ftyp", b"isom"), make(b"mdat", b"chunk")].concat();
        let mut huge_box = vec![0, 0, 0, 1, b'm', b'o', b'o', b'v'];
        huge_box.extend_from_slice(&u64::MAX.to_be_bytes());
        let mut huge_count = make(b"moov", &track(20, false));
        let end = huge_count.len();
        huge_count[end - 8..end - 4].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut truncated = make(b"moov", &track(20, false));
        truncated.pop();
        for tail in [
            huge_box,
            huge_count,
            truncated,
            make(b"moov", &track(12, false)),
            b"1234567".to_vec(),
        ] {
            let bytes = [prefix.clone(), tail].concat();
            assert!(
                fast_start::<_, Vec<u8>>(
                    &mut Cursor::new(bytes),
                    || panic!("output opened"),
                    || Ok(())
                )
                .is_err()
            );
        }
    }

    #[test]
    #[ignore = "set MP4_SOUBOR to a local non-fragmented MP4"]
    fn real_file() -> io::Result<()> {
        let path = std::env::var_os("MP4_SOUBOR").expect("MP4_SOUBOR");
        let mut input = BufReader::new(File::open(path)?);
        let mut tmp = tempfile::tempfile()?;
        if fast_start(&mut input, || Ok(BufWriter::new(&mut tmp)), || Ok(()))? {
            // MP4_VEN uloží výsledek k přehrání.
            if let Some(ven) = std::env::var_os("MP4_VEN") {
                tmp.rewind()?;
                io::copy(&mut tmp, &mut File::create_new(ven)?)?;
            }
            assert!(!fast_start::<_, Vec<u8>>(
                &mut BufReader::new(tmp),
                || panic!("output opened"),
                || Ok(())
            )?);
        }
        Ok(())
    }
}
