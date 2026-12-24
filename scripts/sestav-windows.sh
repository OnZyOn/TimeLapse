#!/bin/sh
set -eu
. "$(dirname -- "$0")/spolecne.sh"
verze=$(verze_balicku)
over_verzi "$verze"

PATH="/opt/homebrew/bin:$PATH"
export PATH
cil=x86_64-pc-windows-gnu
mingw=x86_64-w64-mingw32
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$mingw-gcc"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$koren/target}"
mkdir -p dist
docasna=$(mktemp -d "$koren/dist/.windows.XXXXXXXX")
trap 'rm -rf "$docasna"' EXIT
trap 'exit 1' HUP INT TERM
balicek="$docasna/TimeLapse"
mkdir "$balicek"

sips -s format png balicek/TimeLapse.icns --out "$docasna/ikona.png" >/dev/null
for rozmer in 16 24 32 48 64 128 256; do
    sips -z "$rozmer" "$rozmer" "$docasna/ikona.png" --out "$docasna/$rozmer.png" >/dev/null
done
export TIMELAPSE_WINDOWS_ICON="$docasna/TimeLapse.ico"
python3 - "$docasna" <<'PY'
from pathlib import Path
from struct import pack
import sys

folder = Path(sys.argv[1])
sizes = (16, 24, 32, 48, 64, 128, 256)
header = pack("<HHH", 0, 1, len(sizes))
offset = len(header) + 16 * len(sizes)
images = []
for size in sizes:
    png = (folder / f"{size}.png").read_bytes()
    header += pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset)
    images.append(png)
    offset += len(png)
(folder / "TimeLapse.ico").write_bytes(header + b"".join(images))
PY

cargo build --offline --release --locked --target "$cil" -p timelapse
exe="$balicek/TimeLapse.exe"
cp "$CARGO_TARGET_DIR/$cil/release/TimeLapse.exe" "$exe"
"$mingw-strip" "$exe"
"$mingw-objdump" -p "$exe" > "$docasna/pe.txt"
awk '
    /^Subsystem[[:space:]]/ && $2 == "00000002" { gui = 1 }
    /DLL Name:/ {
        print $0
        dll = tolower($NF)
        if (dll !~ /^(api-ms-win-[a-z0-9-]+|advapi32|avrt|bcrypt|bcryptprimitives|cfgmgr32|combase|comctl32|comdlg32|crypt32|d2d1|d3d11|d3d12|d3dcompiler_47|dbghelp|dcomp|dwmapi|dwrite|dxgi|gdi32|hid|imm32|iphlpapi|kernel32|mf|mfplat|mfreadwrite|msvcrt|ncrypt|ntdll|ole32|oleaut32|opengl32|powrprof|propsys|psapi|rpcrt4|secur32|setupapi|shcore|shell32|shlwapi|ucrtbase|user32|userenv|usp10|uiautomationcore|uxtheme|version|windowscodecs|winhttp|winmm|ws2_32)\.dll$|^winspool\.drv$/) {
            print "Neočekávaná knihovna: " $NF > "/dev/stderr"
            chyba = 1
        }
        importy++
    }
    END {
        if (!gui) print "Chybí subsystém Windows GUI." > "/dev/stderr"
        exit (chyba || !gui || !importy)
    }
' "$docasna/pe.txt"

cp LICENCE-TRETICH-STRAN.md scripts/windows/LICENCE-RAWLER-LGPL-2.1.txt scripts/windows/CTIMNE-README.txt "$balicek/"
zip="TimeLapse-$verze-Windows.zip"
instalace="TimeLapse-$verze-Windows-instalace.exe"
(cd "$docasna" && /usr/bin/zip -qr "$zip" TimeLapse)
# Bez UTF-8 makensis na Macu spadne.
LC_ALL=en_US.UTF-8 /opt/homebrew/bin/makensis "-DVERSION=$verze" "-DPAYLOAD=$balicek" \
    "-DAPP_ICON=$TIMELAPSE_WINDOWS_ICON" "-DOUTPUT=$docasna/$instalace" scripts/windows/instalace.nsi
mv -f "$docasna/$zip" "$docasna/$instalace" dist/
(cd dist && shasum -a 256 "$zip" "$instalace")
