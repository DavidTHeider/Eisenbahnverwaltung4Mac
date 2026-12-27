#!/usr/bin/env bash
#
# Baut target/bundle/Eisenbahnverwaltung.app: erst der Rust-Kern, dann die
# Swift-Oberfläche, dann das Bündel drumherum — signiert.
#
# Ohne Angabe wird „ad hoc“ signiert: läuft auf diesem Mac, aber nicht als
# Herunterladenes auf einem fremden. Für eine Auslieferung:
#
#   SIGNIERUNG=<SHA-1 des Zertifikats> tools/bundle.sh
#
# Ein Fingerabdruck und kein Name: zwei Zertifikate derselben Person heißen gleich.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$wurzel"

signierung="${SIGNIERUNG:--}"
version=$(awk -F'"' '/^version/ { print $2; exit }' Cargo.toml)
ziel="target/bundle"
app="$ziel/Eisenbahnverwaltung.app"

# Quellpfade stecken sonst als Text im Programm — und mit ihnen der Name des
# Menschen, der gebaut hat.
quellen="${CARGO_HOME:-$HOME/.cargo}/registry/src"
export CARGO_ENCODED_RUSTFLAGS
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f%s\x1f%s' \
    "--remap-path-prefix=$quellen=/cargo" \
    "--remap-path-prefix=$wurzel=/src" \
    "--remap-path-prefix=$HOME=/home")

echo "→ Kern"
cargo build --release --locked -p eisenbahn-bridge --target-dir target/auslieferung

echo "→ Oberfläche"
EBV_RUST_LIB_DIR="$wurzel/target/auslieferung/release" swift build \
    --package-path macos --scratch-path target/auslieferung/swift -c release --arch arm64 \
    -Xswiftc -file-prefix-map -Xswiftc "$wurzel=/src" \
    -Xswiftc -file-prefix-map -Xswiftc "$HOME=/home" \
    -debug-info-format none -Xlinker -dead_strip
programm="$(EBV_RUST_LIB_DIR="$wurzel/target/auslieferung/release" swift build \
    --package-path macos --scratch-path target/auslieferung/swift -c release --arch arm64 \
    --show-bin-path)/Eisenbahnverwaltung"

echo "→ Bündel"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/de.lproj" "$app/Contents/Resources/en.lproj"
cp "$programm" "$app/Contents/MacOS/"
strip -Sx "$app/Contents/MacOS/Eisenbahnverwaltung"
cp macos/Resources/AppIcon.icns LICENSE "$app/Contents/Resources/"
# Die Stückliste: was in diesem Programm steckt, erzeugt aus genau diesem Stand.
# Die Kennungen der eigenen Kisten sind sonst Pfade dieses Rechners.
if cargo cyclonedx --version >/dev/null 2>&1; then
    cargo cyclonedx --quiet --manifest-path crates/eisenbahn-bridge/Cargo.toml --format json \
        --target aarch64-apple-darwin --override-filename stueckliste
    sed "s|file://$wurzel/|file:///|g" crates/eisenbahn-bridge/stueckliste.json \
        >"$app/Contents/Resources/eisenbahnverwaltung.cdx.json"
    find crates -name stueckliste.json -delete
elif [[ "$signierung" != "-" ]]; then
    echo "FEHLER: Für eine Auslieferung fehlt „cargo install cargo-cyclonedx“." >&2
    exit 1
fi
# Zwei Ordner, damit macOS seine eigenen Menüs und Dialoge in beiden Sprachen zeigt.
echo '"CFBundleDisplayName" = "Eisenbahnverwaltung";' >"$app/Contents/Resources/de.lproj/InfoPlist.strings"
cp "$app/Contents/Resources/de.lproj/InfoPlist.strings" "$app/Contents/Resources/en.lproj/"
cp macos/Resources/Info.plist "$app/Contents/"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Contents/Info.plist"

angaben=(--force --options runtime --sign "$signierung")
[[ "$signierung" != "-" ]] && angaben+=(--timestamp)
codesign "${angaben[@]}" "$app"

tools/verify-bundle.sh "$app"
echo "✓ $app ($version)"
