# Načítá se ze skriptů v tomto adresáři.
koren=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$koren"
if ! command -v cargo >/dev/null 2>&1; then
    PATH="/opt/homebrew/opt/rustup/bin:$PATH"
    export PATH
fi

verze_balicku() {
    awk '
        /^[[:space:]]*\[/ { sekce = ($0 ~ /^[[:space:]]*\[workspace\.package\][[:space:]]*(#.*)?$/) }
        sekce && /^[[:space:]]*version[[:space:]]*=/ { split($0, pole, "\""); print pole[2]; exit }
    ' Cargo.toml
}

over_verzi() {
    case "$1" in
        ''|*[!0-9A-Za-z.+-]*) echo "Neplatná verze projektu." >&2; exit 1 ;;
    esac
}
