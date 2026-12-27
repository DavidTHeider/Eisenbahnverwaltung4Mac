# Eisenbahnverwaltung — Aufgabenläufer
#
# Einrichten:  brew install just  &&  cargo install --locked cargo-deny cargo-cyclonedx
# Übersicht:   just --list

set shell := ["bash", "-euo", "pipefail", "-c"]

_default:
    @just --list --unsorted

# Das Tor vor jedem Pull Request: Format, Lints, Abhängigkeiten, alle Tests.
check: fmt-check lint deny test
    @echo "✓ check vollständig grün"

fmt-check:
    cargo fmt --all -- --check

# Rust formatieren. Swift wird von Hand gesetzt: vier Leerzeichen, 120 Spalten.
fmt:
    cargo fmt --all

lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Schwachstellen, Lizenzen, Dubletten, Herkunft. Braucht als einziges das Netz.
deny:
    cargo deny check -D warnings

test: test-rust test-swift

test-rust:
    cargo test --workspace

# Die Oberfläche gegen den echten Kern und eine echte Datenbank. Warnungen
# gelten als Fehler. Die Prüfung der Bedienhilfen läuft eigens: sie braucht
# echte Fenster und verträgt keine Nachbarn.
test-swift: _kern
    swift test --package-path macos -Xswiftc -warnings-as-errors
    EBV_ACCESS_TESTS=1 swift test --package-path macos -Xswiftc -warnings-as-errors --filter Access

_kern:
    cargo build --release -p eisenbahn-bridge

# Bauen und mit einer Beispielsammlung starten — nie mit der eigenen.
dev: build beispiel
    open --env EISENBAHN_DATA_DIR="$PWD/target/probe" target/bundle/Eisenbahnverwaltung.app

# Eine Beispielsammlung anlegen, sofern noch keine da ist. Mit Zahl: so viele Datensätze mehr.
beispiel ordner="target/probe" anzahl="0":
    #!/usr/bin/env bash
    set -euo pipefail
    [[ -d "{{ordner}}/data" ]] && exit 0
    swift tools/beispielbilder.swift target/beispielbilder
    cargo run --release -q -p eisenbahn-api --example beispielsammlung -- "{{ordner}}" target/beispielbilder {{anzahl}}

# Die Anwendung bauen: target/bundle/Eisenbahnverwaltung.app, geprüft.
build:
    tools/bundle.sh

# Dazu das Abbild zum Herunterladen, samt Prüfsumme. Signiert und beglaubigt nur mit Angaben, siehe tools/dmg.sh.
dmg: build
    tools/dmg.sh

# Tempo: Datenzugriffe über 10 000 Datensätze, dann Start der gebauten Anwendung.
bench:
    cargo bench -p eisenbahn-core --bench performance
    tools/messen.sh start

# Größe der gebauten Anwendung und des Abbilds.
size:
    tools/messen.sh groesse

# Bilder für die Dokumentation neu aufnehmen.
screenshots: _kern
    tools/bilder.sh

# docs/Fehlercodes.md aus dem Fehlerkatalog neu erzeugen.
errors:
    UPDATE_ERROR_CATALOG=1 cargo test -p eisenbahn-core --test error_catalog documentation_matches_the_catalog

# App-Icon aus tools/icon-source.png neu erzeugen.
icon:
    #!/usr/bin/env bash
    set -euo pipefail
    satz=$(mktemp -d)/AppIcon.iconset
    mkdir -p "$satz"
    for groesse in 16 32 128 256 512; do
        sips -z $groesse $groesse tools/icon-source.png --out "$satz/icon_${groesse}x${groesse}.png" >/dev/null
        sips -z $((groesse * 2)) $((groesse * 2)) tools/icon-source.png --out "$satz/icon_${groesse}x${groesse}@2x.png" >/dev/null
    done
    iconutil -c icns "$satz" -o macos/Resources/AppIcon.icns

clean:
    cargo clean
    rm -rf macos/.build
