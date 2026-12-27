#!/usr/bin/env bash
#
# Nimmt die Bilder und Filme der Dokumentation neu auf: docs/bilder, docs/filme.
#
# Fotografiert wird das echte Hauptfenster mit einer erfundenen Sammlung. Dafür
# braucht das Terminal einmal die Erlaubnis zur Bildschirmaufnahme
# (Systemeinstellungen → Datenschutz & Sicherheit), und für die Filme ffmpeg.
set -euo pipefail
cd "$(dirname "$0")/.."

command -v ffmpeg >/dev/null || { echo "FEHLER: ffmpeg fehlt (brew install ffmpeg)." >&2; exit 1; }

arbeit=$(mktemp -d)
trap 'rm -rf "$arbeit"' EXIT

swift tools/beispielbilder.swift "$arbeit/vorlagen"
cargo run --release -q -p eisenbahn-api --example beispielsammlung -- "$arbeit/sammlung" "$arbeit/vorlagen"

mkdir "$arbeit/aufnahmen"
EBV_PICTURES="$arbeit/aufnahmen" EBV_SAMPLE="$arbeit/sammlung" EBV_IMAGES="$arbeit/vorlagen" \
    swift test --package-path macos --filter Documentation

mkdir -p docs/bilder docs/filme
for bild in "$arbeit"/aufnahmen/*.png; do
    sips --resampleWidth 1600 "$bild" --out "docs/bilder/$(basename "$bild")" >/dev/null
done
for film in "$arbeit"/aufnahmen/*/; do
    # Gerade Kantenlängen und yuv420p: sonst spielt Safari sie nicht ab.
    ffmpeg -loglevel error -y -f concat -i "$film/film.txt" \
        -vf "scale=1280:-2,format=yuv420p,fps=25" -c:v libx264 -crf 24 -preset slow -movflags +faststart \
        -map_metadata -1 "docs/filme/$(basename "$film").mp4"
done
ls -lh docs/bilder docs/filme
