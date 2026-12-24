use crate::{Parametry, Vystup};
use jadro::{Obraz, Vysledek};
use std::sync::Arc;
use wgpu::{util::DeviceExt, *};

#[derive(Clone)]
pub struct Motor(Arc<Jadro>);
struct Jadro {
    softwarovy: bool,
    d: Device,
    q: Queue,
    programy: [ComputePipeline; 8],
    vzorek: Sampler,
}
#[derive(Clone)]
pub struct Zdroj(Option<(Device, Texture)>);

const KOD: &str = include_str!("shadery/editor.wgsl");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

impl Motor {
    pub fn softwarovy(&self) -> bool {
        self.0.softwarovy
    }

    #[cfg(windows)]
    pub fn adapter() -> Result<(Instance, Adapter), RequestAdapterError> {
        let mut popis = InstanceDescriptor::new_without_display_handle();
        popis.backends = Backends::DX12 | Backends::VULKAN;
        let instance = Instance::new(popis);
        let zkus = |force_fallback_adapter| {
            pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
                force_fallback_adapter,
                power_preference: PowerPreference::HighPerformance,
                ..Default::default()
            }))
        };
        let adapter = zkus(false).or_else(|_| zkus(true))?;
        Ok((instance, adapter))
    }
    pub fn samostatny() -> Vysledek<Self> {
        #[cfg(windows)]
        let a = Self::adapter().map(|(_, a)| a);
        #[cfg(unix)]
        let a = pollster::block_on(Instance::default().request_adapter(&Default::default()));
        let a = a.map_err(|e| {
            jadro::tf!(
                "Grafický adaptér není dostupný: {e}",
                "No graphics adapter is available: {e}"
            )
        })?;
        let (d, q) = pollster::block_on(a.request_device(&DeviceDescriptor {
            required_limits: a.limits(),
            ..Default::default()
        }))
        .map_err(|e| {
            jadro::tf!(
                "Grafické zařízení nelze otevřít: {e}",
                "Couldn’t open the graphics device: {e}"
            )
        })?;
        Ok(Self::ze_zarizeni(d, q))
    }
    pub fn ze_zarizeni(device: Device, queue: Queue) -> Self {
        let modul = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Editor"),
            source: ShaderSource::Wgsl(KOD.into()),
        });
        let programy = [
            "odsum",
            "geometrie",
            "uprava",
            "nahled",
            "export16",
            "mereni",
            "retus",
            "lokalni",
        ]
        .map(|jmeno| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(jmeno),
                layout: None,
                module: &modul,
                entry_point: Some(jmeno),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let vzorek = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self(Arc::new(Jadro {
            softwarovy: cfg!(windows) && device.adapter_info().device_type == DeviceType::Cpu,
            d: device,
            q: queue,
            programy,
            vzorek,
        }))
    }
    fn textura(&self, [w, h]: [u32; 2], format: TextureFormat, dalsi: TextureUsages) -> Texture {
        self.0.d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::TEXTURE_BINDING | dalsi,
            view_formats: &[],
        })
    }
    pub fn nahraj(&self, o: &Obraz) -> Zdroj {
        let (w, h) = (o.sirka, o.vyska);
        let l = self.0.d.limits();
        if w.min(h) == 0
            || w.max(h) > l.max_texture_dimension_2d
            || o.data.len() != w as usize * h as usize
            || u64::from((w * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)) * u64::from(h)
                > l.max_buffer_size
        {
            return Zdroj(None);
        }
        let t = self.textura([w, h], FORMAT, TextureUsages::COPY_DST);
        // Metal může optimalizovat výpočty za předpokladu konečných vstupů.
        // Vyčistíme vadné kanály ještě před případnou lineární filtrací.
        let mut data = std::borrow::Cow::Borrowed(o.data.as_slice());
        if data.iter().flatten().any(|v| !v.is_finite()) {
            for v in data.to_mut().iter_mut().flatten() {
                if !v.is_finite() {
                    *v = half::f16::ZERO
                }
            }
        }
        self.0.q.write_texture(
            t.as_image_copy(),
            bytemuck::cast_slice(&data),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 8),
                ..Default::default()
            },
            t.size(),
        );
        Zdroj(Some((self.0.d.clone(), t)))
    }
    fn kresli(&self, z: &Zdroj, p: &Parametry, cil: usize) -> Vysledek<Texture> {
        let j = &self.0;
        let (d, t) = z.0.as_ref().ok_or(jadro::t!(
            "Neplatná fotografie nebo rozměry přesahují možnosti grafické karty.",
            "The photo is invalid or its dimensions exceed GPU limits."
        ))?;
        if d != &j.d {
            return Err(jadro::t!(
                "Zdroj patří jinému grafickému zařízení.",
                "The source belongs to a different graphics device."
            )
            .into());
        }
        let vstup = [t.width(), t.height()];
        let (velikost, blok) = p.blok(vstup[0], vstup[1])?;
        let l = d.limits();
        if l.max_uniform_buffer_binding_size < std::mem::size_of_val(&blok) as _
            || vstup
                .into_iter()
                .any(|x| x.div_ceil(8) > l.max_compute_workgroups_per_dimension)
        {
            return Err(jadro::t!(
                "Výpočet přesahuje limity grafické karty.",
                "The computation exceeds GPU limits."
            )
            .into());
        }
        let hodnoty = d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::cast_slice(&blok),
        });
        let mut prikazy = d.create_command_encoder(&Default::default());
        let mut krok = |i: usize, od: &Texture, do_: &Texture| {
            let program = &j.programy[i];
            let a = od.create_view(&Default::default());
            let b = do_.create_view(&Default::default());
            let mut polozky = vec![
                BindGroupEntry {
                    binding: 0,
                    resource: hodnoty.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&a),
                },
                BindGroupEntry {
                    binding: match i {
                        3 => 4,
                        4 => 5,
                        _ => 2,
                    },
                    resource: BindingResource::TextureView(&b),
                },
            ];
            if i != 1 {
                polozky.push(BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(&j.vzorek),
                })
            }
            let vazby = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &program.get_bind_group_layout(0),
                entries: &polozky,
            });
            let mut pruchod = prikazy.begin_compute_pass(&Default::default());
            pruchod.set_pipeline(program);
            pruchod.set_bind_group(0, &vazby, &[]);
            pruchod.dispatch_workgroups(do_.width().div_ceil(8), do_.height().div_ceil(8), 1);
        };
        let masky = blok[18][3] > 0.;
        let zapis = TextureUsages::STORAGE_BINDING
            | if masky && cil == 5 {
                TextureUsages::COPY_SRC
            } else {
                TextureUsages::empty()
            };
        let retus = (blok[18][2] > 0.).then(|| {
            let a = self.textura(vstup, FORMAT, zapis);
            krok(6, t, &a);
            a
        });
        let t = retus.as_ref().unwrap_or(t);
        let ciste = (blok[2][3] > 0. || blok[18][1] > 0.).then(|| {
            let a = self.textura(vstup, FORMAT, zapis);
            krok(0, t, &a);
            a
        });
        let a = self.textura(velikost, FORMAT, zapis | TextureUsages::COPY_SRC);
        krok(1, ciste.as_ref().unwrap_or(t), &a);
        let b = ciste
            .or(retus)
            .filter(|_| vstup == velikost)
            .unwrap_or_else(|| self.textura(velikost, FORMAT, zapis));
        // Po místních úpravách počítáme okolí pro globální tón a texturu znovu.
        let (a, b) = if masky {
            krok(7, &a, &b);
            (b, a)
        } else {
            (a, b)
        };
        krok(2, &a, &b);
        let vystup = if cil == 5 {
            a
        } else {
            self.textura(
                velikost,
                if cil == 3 {
                    TextureFormat::Rgba8Unorm
                } else {
                    TextureFormat::Rgba16Uint
                },
                zapis | TextureUsages::COPY_SRC,
            )
        };
        krok(cil, &b, &vystup);
        j.q.submit([prikazy.finish()]);
        Ok(vystup)
    }
    pub fn vykresli_texturu(&self, z: &Zdroj, p: &Parametry) -> Vysledek<Texture> {
        self.kresli(z, p, 3)
    }
    pub fn vykresli(&self, z: &Zdroj, p: &Parametry) -> Vysledek<Vystup> {
        let t = self.kresli(z, p, 4)?;
        Ok(Vystup {
            sirka: t.width(),
            vyska: t.height(),
            data: self.cti(&t)?,
        })
    }
    pub fn vykresli_linearne(&self, z: &Zdroj, p: &Parametry) -> Vysledek<Obraz> {
        let t = self.kresli(z, p, 5)?;
        Ok(Obraz::novy(t.width(), t.height(), self.cti(&t)?))
    }
    fn cti<T: bytemuck::Pod>(&self, t: &Texture) -> Vysledek<Vec<[T; 4]>> {
        let j = &self.0;
        let krok = (t.width() * 8).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let size = u64::from(krok) * u64::from(t.height());
        if size > j.d.limits().max_buffer_size {
            return Err(jadro::t!(
                "Výstup je příliš velký pro paměť grafické karty.",
                "The output is too large for GPU memory."
            )
            .into());
        }
        let b = j.d.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut e = j.d.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(
            t.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &b,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(krok),
                    ..Default::default()
                },
            },
            t.size(),
        );
        j.q.submit([e.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        b.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        j.d.poll(PollType::wait_indefinitely()).map_err(|e| {
            jadro::tf!(
                "Čekání na grafickou kartu selhalo: {e}",
                "Failed while waiting for the GPU: {e}"
            )
        })?;
        rx.recv()
            .map_err(|_| jadro::t!("Čtení přerušeno.", "Reading was interrupted."))?
            .map_err(|e| jadro::tf!("Čtení obrazu selhalo: {e}", "Couldn’t read the image: {e}"))?;
        let mut data = Vec::with_capacity(t.width() as usize * t.height() as usize);
        for radek in b
            .slice(..)
            .get_mapped_range()
            .map_err(|_| jadro::t!("Nelze číst paměť obrazu.", "Couldn’t read image memory."))?
            .chunks_exact(krok as usize)
        {
            data.extend_from_slice(bytemuck::cast_slice(&radek[..t.width() as usize * 8]));
        }
        Ok(data)
    }
}

#[test]
fn over_shader() {
    use wgpu::naga::*;
    let m = front::wgsl::parse_str(KOD).unwrap_or_else(|e| panic!("{}", e.emit_to_string(KOD)));
    let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
        .validate(&m)
        .unwrap();

    // Automatické rozložení vazeb se odvozuje pro každý vstup samostatně.
    assert_eq!(m.entry_points.len(), 8);
    for (i, bod) in m.entry_points.iter().enumerate() {
        let mut vazby = Vec::new();
        for (k, v) in m.global_variables.iter() {
            if !info.get_entry_point(i)[k].is_empty() {
                vazby.push(v.binding.as_ref().unwrap().binding);
            }
        }
        vazby.sort_unstable();
        let ocekavane: &[u32] = match bod.name.as_str() {
            "geometrie" => &[0, 1, 2],
            "nahled" => &[0, 1, 3, 4],
            "export16" => &[0, 1, 3, 5],
            _ => &[0, 1, 2, 3],
        };
        assert_eq!(vazby, ocekavane, "{}", bod.name);
    }
    #[cfg(target_os = "macos")]
    {
        use back::msl;
        let (_, preklad) = msl::write_string(
            &m,
            &info,
            &msl::Options {
                lang_version: (2, 3),
                ..Default::default()
            },
            &Default::default(),
        )
        .unwrap();
        for jmeno in preklad.entry_point_names {
            jmeno.unwrap();
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = info;
}
