#!/bin/sh
set -eu
# Cestu k binárce pro zkoušku lze zadat i relativně k adresáři volajícího.
case "${TIMELAPSE_BIN:-}" in
    ''|/*) ;;
    *) TIMELAPSE_BIN="$PWD/$TIMELAPSE_BIN" ;;
esac
. "$(dirname -- "$0")/spolecne.sh"
verze=$(verze_balicku)
over_verzi "$verze"

if [ -z "${TIMELAPSE_BIN:-}" ]; then
    # Binárka nesmí obsahovat cesty z počítače, na kterém vznikla.
    export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/.cargo=cargo --remap-path-prefix=$koren=timelapse --remap-path-prefix=$HOME=domov"
    MACOSX_DEPLOYMENT_TARGET=26.0 cargo build --offline --locked --release -p timelapse --bin TimeLapse --target-dir "$koren/target"
    binarka="$koren/target/release/TimeLapse"
else
    binarka=$TIMELAPSE_BIN
fi

mkdir -p dist
docasna=$(mktemp -d "$koren/dist/.sestav.XXXXXXXX")
trap 'rm -rf "$docasna"' EXIT
trap 'exit 1' HUP INT TERM
aplikace="$docasna/TimeLapse.app"
obsah="$aplikace/Contents"
mkdir -p "$obsah/MacOS" "$obsah/Resources"

sed "s/__VERZE__/$verze/g" balicek/Info.plist > "$obsah/Info.plist"
plutil -lint "$obsah/Info.plist"
cp balicek/TimeLapse.icns LICENCE-TRETICH-STRAN.md "$obsah/Resources/"
cp -R balicek/cs.lproj balicek/en.lproj "$obsah/Resources/"
install -m 755 "$binarka" "$obsah/MacOS/TimeLapse"
strip -x "$obsah/MacOS/TimeLapse"
if strings -a "$obsah/MacOS/TimeLapse" | grep -F "$HOME" >&2; then
    echo 'Binárka obsahuje cestu do domovské složky.' >&2
    exit 1
fi
otool -L "$obsah/MacOS/TimeLapse" > "$docasna/knihovny"
awk '
    /^[^[:space:]]/ { next }
    /^[[:space:]]*\/(usr\/lib\/|System\/Library\/)/ { next }
    { print "Nesystémová knihovna: " $0; chyba = 1 }
    END { exit chyba }
' "$docasna/knihovny"

if [ -n "${TIMELAPSE_SIGN_ID:-}" ]; then
    codesign --force --options runtime --sign "$TIMELAPSE_SIGN_ID" "$aplikace"
else
    codesign --force --sign - "$aplikace"
fi
codesign --verify --deep --strict "$aplikace"
zip="TimeLapse-$verze-macOS.zip"
ditto -c -k --keepParent --norsrc --noextattr "$aplikace" "$docasna/$zip"

# Výměna dvou adresářů proběhne jedinou operací na stejném svazku.
python3 - "$aplikace" "$koren/dist/TimeLapse.app" <<'PY'
import ctypes
import os
import sys

zdroj, cil = map(os.fsencode, sys.argv[1:])
if os.path.lexists(cil):
    vymen = ctypes.CDLL(None, use_errno=True).renamex_np
    vymen.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
    vymen.restype = ctypes.c_int
    if vymen(zdroj, cil, 2):  # RENAME_SWAP
        chyba = ctypes.get_errno()
        raise OSError(chyba, os.strerror(chyba), cil)
else:
    os.rename(zdroj, cil)
PY
mv -f "$docasna/$zip" "dist/$zip"
(cd dist && shasum -a 256 "$zip")
