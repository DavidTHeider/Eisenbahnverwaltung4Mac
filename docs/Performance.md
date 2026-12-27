# Tempo und Größe

Die Grenzen sind verbindlich (Grundsätze Z-1 und Z-2 in der [Architektur](Architektur.md)).
Gemessen wird mit `just bench` und `just size`; beide schlagen fehl, wenn eine Grenze
gerissen wird.

Stand 1.6.0, Mac mit Apple-Chip, 10 000 Datensätze:

| | Grenze | Gemessen |
|---|---:|---:|
| Schnellsuche über alle Textfelder | 80 ms | 27 ms |
| Ansicht oder Sortierung wechseln (ganze Liste holen) | 120 ms | 52 ms |
| Einen Datensatz öffnen | 120 ms | unter 0,1 ms |
| Einen Datensatz speichern | 50 ms | 0,3 ms |
| Erster Start nach dem Einrichten | 1 500 ms | 433 ms |
| Jeder weitere Start | 700 ms | 458 ms |
| Anwendung auf der Platte | 30 MB | 16,8 MB |
| Abbild zum Herunterladen | 15 MB | 5,3 MB |

Bei den Datenzugriffen steht der Wert, unter dem 95 von 100 Messungen lagen; beim
Start der mittlere aus mehreren.

## Wie gemessen wird

**Datenzugriffe** misst `crates/eisenbahn-core/benches/performance.rs` am echten Kern
mit einer echten Datenbankdatei. Der Lauf misst auch, wie unruhig der Rechner gerade
ist, und sagt es dazu. Auf geteilten Rechnern (Umgebungsvariable `CI`) gelten vierfache
Grenzen.

**Der Start** zählt vom Öffnen der gebauten Anwendung bis zur ersten benutzbaren
Oberfläche mit geladener Sammlung (`tools/messen.sh start`).

**Im Testlauf** hat die Suche eine großzügige Schranke. Sie fängt grobe Fehler ab und
ersetzt die Messung nicht.
