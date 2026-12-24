#!/bin/sh
set -eu
. "$(dirname -- "$0")/spolecne.sh"
docasna=$(mktemp -d)
trap 'rm -rf "$docasna"' EXIT
trap 'exit 1' HUP INT TERM
cargo metadata --offline --locked --format-version 1 --filter-platform aarch64-apple-darwin > "$docasna/metadata.json"
python3 - "$docasna/metadata.json" > "$docasna/prehled.md" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as soubor:
    metadata = json.load(soubor)
balicky = {p["id"]: p for p in metadata["packages"]}
uzly = {u["id"]: u for u in metadata["resolve"]["nodes"]}
hlavni, = (i for i in metadata["workspace_members"] if balicky[i]["name"] == "timelapse")

navstivene = set()
fronta = [hlavni]
while fronta:
    identifikator = fronta.pop()
    if identifikator in navstivene:
        continue
    navstivene.add(identifikator)
    for zavislost in uzly[identifikator]["deps"]:
        if any(druh["kind"] is None for druh in zavislost["dep_kinds"]):
            fronta.append(zavislost["pkg"])

print("# Licence třetích stran\n")
print("Běžné závislosti aplikace TimeLapse pro macOS na Apple Silicon podle Cargo.lock.\n")
print("| Balíček | Verze | Licence | Repozitář |")
print("| --- | --- | --- | --- |")
externi = (balicky[i] for i in navstivene.difference(metadata["workspace_members"]))
for balik in sorted(externi, key=lambda p: (p["name"].lower(), p["version"])):
    hodnoty = [balik[k] or "Neuvedeno" for k in ("name", "version", "license", "repository")]
    print("| " + " | ".join(h.replace("|", r"\|") for h in hodnoty) + " |")
PY
if [ "$#" -eq 0 ]; then
    cp "$docasna/prehled.md" "$koren/LICENCE-TRETICH-STRAN.md"
else
    cp "$docasna/prehled.md" "$1"
fi
