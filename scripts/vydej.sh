#!/bin/sh
set -eu
pouziti() {
    echo 'Použití: scripts/vydej.sh VERZE SOUBOR_S_POZNÁMKAMI [--zverejnit]' >&2
    exit 2
}
[ "$#" -ge 2 ] && [ "$#" -le 3 ] || pouziti
[ "$#" -eq 2 ] || [ "$3" = --zverejnit ] || pouziti
case "$2" in
    /*) poznamky=$2 ;;
    *) poznamky="$PWD/$2" ;;
esac
. "$(dirname -- "$0")/spolecne.sh"
verze=$(verze_balicku)
over_verzi "$verze"
[ "$1" = "$verze" ] || { echo "Očekávaná verze: $verze" >&2; exit 1; }
[ -f "$poznamky" ] && [ -r "$poznamky" ] || { echo "Chybí čitelný soubor s poznámkami." >&2; exit 1; }

over_strom() {
    zmeny=$(git status --porcelain --untracked-files=all)
    [ -z "$zmeny" ] || { echo "Pracovní strom obsahuje změny." >&2; exit 1; }
}

over_strom
revize=$(git rev-parse HEAD)
znacka="v$verze"
zip="$koren/dist/TimeLapse-$verze-macOS.zip"
unset TIMELAPSE_BIN
"$koren/scripts/zkontroluj.sh"
"$koren/scripts/sestav.sh"
over_strom
[ "$(git rev-parse HEAD)" = "$revize" ] || { echo "Revize se během sestavení změnila." >&2; exit 1; }

plan=$#
# Aktualizátory čtou assets[].digest z GitHub API. ZIP pro macOS
# přikládáme jako první i při vydání s balíčky pro Windows.
set -- "$zip"
for soubor in "$koren/dist/TimeLapse-$verze-Windows.zip" \
              "$koren/dist/TimeLapse-$verze-Windows-instalace.exe"; do
    if [ -f "$soubor" ]; then
        set -- "$@" "$soubor"
    fi
done
shasum -a 256 "$@"

if [ "$plan" -eq 2 ]; then
    printf 'Plán vydání %s z revize %s\nPoznámky: %s\n' "$znacka" "$revize" "$poznamky"
    exit 0
fi

repo=OnZyOn/TimeLapse
command -v gh >/dev/null
git tag -a "$znacka" "$revize" -m "TimeLapse $verze"
git push "https://github.com/$repo.git" "refs/tags/$znacka"
gh release create "$znacka" "$@" --repo "$repo" --verify-tag --title "TimeLapse $verze" --notes-file "$poznamky"
