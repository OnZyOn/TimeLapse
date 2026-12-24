#!/bin/sh
set -eu
. "$(dirname -- "$0")/spolecne.sh"
docasna=$(mktemp -d)
trap 'rm -rf "$docasna"' EXIT
trap 'exit 1' HUP INT TERM
uloha=${TIMELAPSE_ULOHY:-2}
case "$uloha" in
    ''|0*|*[!0-9]*) echo "TIMELAPSE_ULOHY musí být kladné celé číslo." >&2; exit 1 ;;
esac
export CARGO_BUILD_JOBS="$uloha"
export RUST_TEST_THREADS=1
chyba=0

krok() {
    nazev=$1
    shift
    if "$@"; then
        printf '%s: OK\n' "$nazev"
    else
        printf '%s: CHYBA\n' "$nazev" >&2
        chyba=1
    fi
}

krok Formát cargo fmt --all -- --check
krok Clippy cargo clippy --workspace --all-targets --offline --locked -- -D warnings

testy() {
    cargo metadata --offline --locked --no-deps --format-version 1 > "$docasna/metadata.json" || return
    cargo test --workspace --offline --locked --no-run --message-format=json-render-diagnostics > "$docasna/testy.jsonl" || return
    python3 - "$docasna" "$uloha" <<'PY'
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import os

slozka = Path(sys.argv[1])
metadata = json.loads((slozka / "metadata.json").read_text())
balicky = {b["id"]: b for b in metadata["packages"]}
testy = {}
with (slozka / "testy.jsonl").open() as radky:
    for radek in radky:
        zprava = json.loads(radek)
        identifikator = zprava.get("package_id")
        if (zprava["reason"] == "compiler-artifact" and identifikator in balicky
                and zprava["profile"]["test"] and zprava["executable"]):
            testy.setdefault(identifikator, []).append(zprava["executable"])

def spust(polozka):
    identifikator, binarky = polozka
    balik = balicky[identifikator]
    chyba = False
    vystup = []
    for binarka in binarky:
        prostredi = os.environ.copy()
        knihovny = str(Path(binarka).parent)
        if prostredi.get("DYLD_FALLBACK_LIBRARY_PATH"):
            knihovny += ":" + prostredi["DYLD_FALLBACK_LIBRARY_PATH"]
        prostredi["DYLD_FALLBACK_LIBRARY_PATH"] = knihovny
        vysledek = subprocess.run([binarka], cwd=Path(balik["manifest_path"]).parent,
                                  env=prostredi, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, text=True)
        vystup.append(vysledek.stdout)
        chyba |= vysledek.returncode != 0
    return balik["name"], chyba, vystup

chyba = False
with ThreadPoolExecutor(max_workers=int(sys.argv[2])) as fond:
    for jmeno, selhal, vystup in fond.map(spust, testy.items()):
        print("".join(vystup), end="")
        print(f"{jmeno}: {'CHYBA' if selhal else 'OK'}")
        chyba |= selhal
sys.exit(chyba)
PY
}

krok 'Testy balíčků' testy
krok 'Testy dokumentace' cargo test --workspace --offline --locked --doc
exit "$chyba"
