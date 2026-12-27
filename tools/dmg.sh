#!/usr/bin/env bash
#
# Packt target/bundle/Eisenbahnverwaltung.app in ein Abbild zum Herunterladen.
#
# Ohne Angaben „ad hoc“ signiert — zum Ausprobieren auf diesem Mac. Für eine
# Auslieferung signiert und beglaubigt durch Apple:
#
#   SIGNIERUNG=<SHA-1 des Zertifikats> NOTAR=<Profil im Schlüsselbund> just dmg
#
# Das Profil legt man einmal an (fragt nach dem anwendungsspezifischen Kennwort):
#
#   xcrun notarytool store-credentials <Profil>
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

signierung="${SIGNIERUNG:--}"
notar="${NOTAR:-}"
app="target/bundle/Eisenbahnverwaltung.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
abbild="target/bundle/Eisenbahnverwaltung-$version.dmg"

arbeit=$(mktemp -d)
trap 'rm -rf "$arbeit"' EXIT

beglaubige() {
    echo "→ Beglaubigung durch Apple: $(basename "$1")"
    xcrun notarytool submit "$1" --keychain-profile "$notar" --wait | tee "$arbeit/notar.txt"
    grep -q "status: Accepted" "$arbeit/notar.txt" || { echo "FEHLER: nicht angenommen." >&2; exit 1; }
}

if [[ -n "$notar" ]]; then
    [[ "$signierung" != "-" ]] || { echo "FEHLER: NOTAR verlangt SIGNIERUNG." >&2; exit 1; }
    # Erst die Anwendung: so trägt sie ihr Zeugnis auch ohne das Abbild und
    # öffnet beim ersten Start ohne Netz.
    ditto -c -k --keepParent "$app" "$arbeit/app.zip"
    beglaubige "$arbeit/app.zip"
    xcrun stapler staple "$app"
fi

echo "→ Abbild"
mkdir "$arbeit/inhalt"
ditto "$app" "$arbeit/inhalt/Eisenbahnverwaltung.app"
ln -s /Applications "$arbeit/inhalt/Programme"
rm -f "$abbild"
hdiutil create -quiet -volname "Eisenbahnverwaltung" -srcfolder "$arbeit/inhalt" \
    -fs APFS -format ULMO "$abbild"

angaben=(--force --sign "$signierung")
[[ "$signierung" != "-" ]] && angaben+=(--timestamp)
codesign "${angaben[@]}" "$abbild"

if [[ -n "$notar" ]]; then
    beglaubige "$abbild"
    xcrun stapler staple "$abbild"
    spctl --assess --type open --context context:primary-signature -v "$abbild"
fi

(cd target/bundle && shasum -a 256 "$(basename "$abbild")" >SHA256SUMS.txt)
echo "✓ $abbild"
[[ -n "$notar" ]] || echo "  Nicht beglaubigt: nur für diesen Mac."
