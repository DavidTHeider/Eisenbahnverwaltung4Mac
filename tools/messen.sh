#!/usr/bin/env bash
#
# Misst die gebaute Anwendung: `tools/messen.sh groesse` oder `… start`.
# Die Grenzen stehen hier; was gemessen wurde, steht in docs/Performance.md.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

app="target/bundle/Eisenbahnverwaltung.app"
[[ -d "$app" ]] || { echo "FEHLER: $app gibt es nicht. Erst „just build“." >&2; exit 1; }
fehler=0

# urteil <was> <gemessen> <grenze> <einheit>
urteil() {
    local zeichen="✓"
    if (($2 > $3)); then
        zeichen="✗"
        fehler=1
    fi
    printf '%s %-28s %6d %s (höchstens %d)\n' "$zeichen" "$1" "$2" "$4" "$3"
}

groesse() {
    urteil "Anwendung" "$(du -sk "$app" | cut -f1)" $((30 * 1024)) KB
    local abbild
    abbild=$(find target/bundle -name '*.dmg' | head -1)
    if [[ -n "$abbild" ]]; then
        urteil "Abbild" "$(($(stat -f %z "$abbild") / 1024))" $((15 * 1024)) KB
    else
        echo "  Abbild nicht gemessen: erst „just dmg“."
    fi
}

# Startet mit 10 000 erfundenen Datensätzen, nie mit der eigenen Sammlung. Die
# Zeit nennt die Anwendung selbst: vom Beginn des Prozesses bis zum bedienbaren
# Fenster.
start() {
    local probe="target/probe-gross" zeiten=() programm="$app/Contents/MacOS/Eisenbahnverwaltung"
    just beispiel "$probe" 10000
    rm -rf "$probe/logs"
    for lauf in 1 2 3 4 5 6; do
        EISENBAHN_DATA_DIR="$PWD/$probe" "$programm" >/dev/null 2>&1 &
        local prozess=$!
        for _ in $(seq 100); do
            sleep 0.1
            [[ $(cat "$probe"/logs/*.log 2>/dev/null | grep -c "Fenster bedienbar") -ge $lauf ]] && break
        done
        kill "$prozess"
        wait "$prozess" 2>/dev/null || true
    done
    while read -r zeit; do zeiten+=("$zeit"); done \
        < <(cat "$probe"/logs/*.log | sed -n 's/.*Fenster bedienbar duration_ms=\([0-9]*\).*/\1/p')
    ((${#zeiten[@]} == 6)) || { echo "FEHLER: ${#zeiten[@]} von 6 Starts gemessen." >&2; exit 1; }
    urteil "Erster Start" "${zeiten[0]}" 1500 ms
    # Der mittlere der übrigen fünf: ein einzelner Ausreißer sagt etwas über den
    # Rechner und nichts über das Programm.
    urteil "Jeder weitere Start" "$(printf '%s\n' "${zeiten[@]:1}" | sort -n | sed -n 3p)" 700 ms
}

case "${1:-}" in
    groesse) groesse ;;
    start) start ;;
    *) echo "Aufruf: tools/messen.sh groesse|start" >&2; exit 2 ;;
esac
exit "$fehler"
