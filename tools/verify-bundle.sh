#!/usr/bin/env bash
#
# Prüft ein gebautes Bündel: gültig signiert, unter der eigenen Kennung, nur für
# Apple Silicon — und ohne einen Pfad, der verrät, wer es gebaut hat.
set -euo pipefail

app="${1:-target/bundle/Eisenbahnverwaltung.app}"
kennung="io.github.eisenbahnverwaltung4mac"
programm="$app/Contents/MacOS/Eisenbahnverwaltung"
fehler=0

beanstande() {
    echo "FEHLER: $1" >&2
    fehler=1
}

[[ -d "$app" ]] || { echo "FEHLER: $app gibt es nicht. Erst „just build“." >&2; exit 1; }

# Ungültig signiert heißt für macOS „beschädigt“ — ohne Knopf, der weiterhilft.
codesign --verify --deep --strict "$app" || beanstande "Die Signatur ist ungültig."

gefunden=$(codesign -dv "$app" 2>&1 | sed -n 's/^Identifier=//p')
[[ "$gefunden" == "$kennung" ]] || beanstande "Signiert unter „$gefunden“ statt „$kennung“."

bauart=$(lipo -archs "$programm")
[[ "$bauart" == "arm64" ]] || beanstande "Bauart „$bauart“ statt „arm64“."

# In eine Datei, nicht in eine Röhre: `grep -q` schlösse sie, bevor `strings`
# fertig ist, und `pipefail` machte aus einem Fund einen Fehlschlag.
texte=$(mktemp)
trap 'rm -f "$texte"' EXIT
find "$app/Contents" -type f -exec strings -a {} + >"$texte"
if treffer=$(grep -oE '/Users/[A-Za-z0-9._-]+[^ ]{0,60}' "$texte" | sort -u | head -5) && [[ -n "$treffer" ]]; then
    beanstande "Persönliche Pfade im Bündel:"
    echo "$treffer" >&2
fi

[[ $fehler -eq 0 ]] || exit 1
echo "✓ Bündel geprüft: Signatur, Kennung, Bauart, keine persönlichen Pfade"
