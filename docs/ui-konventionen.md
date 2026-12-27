# Bedienkonventionen

Verbindlich für alles, was im Fenster erscheint. Die Bausteine dazu liegen in
`macos/Sources/Eisenbahnverwaltung/Components/`.

## 1. Womit man baut

| Baustein | Wofür |
|---|---|
| `SheetFrame` | jeder Dialog: Titel, ein Satz dazu, Inhalt, Schaltflächen unten |
| `FormField`, `LabeledField` | jedes Eingabefeld: Beschriftung darüber, Erläuterung und Fehler darunter |
| `EmptyState` | jede leere Fläche: was hier stehen wird und die eine Handlung, die weiterhilft |
| `ErrorCard` | jeder Fehler: was, warum, was tun, Kennung zum Kopieren |
| `SheetMessage` | Rückmeldung im Dialog |
| `Badge`, `Fact`, `Card` | Kennzeichen, Name mit Wert, Zusammengehöriges |

Erst danach kommt etwas Eigenes in Frage. Wo macOS ein Bedienelement hat, wird es
benutzt.

## 2. Dialoge

- **Titel:** ein Substantiv oder eine Tätigkeit. Darunter ein Satz, was hier geschieht.
- Kopf und Schaltflächen bleiben stehen, nur der Inhalt blättert.
- **Schaltflächen** nennen die Handlung: „Zurückspielen“, nie „OK“. Schließen links,
  die eine Haupthandlung rechts.
- <kbd>esc</kbd> schließt. Das erste Feld hat die Tastatur.
- Ist etwas eingegeben und nicht gespeichert, fragt die Anwendung.

## 3. Rückmeldungen

- **Keine flüchtigen Einblendungen.** Was geschehen ist, steht in der Statuszeile oder
  im Dialog, bis etwas anderes geschieht.
- **Zurücknehmen statt fragen**, wo es geht. Gefragt wird nur vor dem, was sich nicht
  zurücknehmen lässt, und die Frage nennt die Folge.
- **Gesperrt heißt begründet:** Daneben oder im Hilfetext steht, warum.
- Dauert etwas länger, steht da, was gerade geschieht.

## 4. Jede Fläche hat vier Zustände

Gefüllt, leer, beschäftigt, Fehler. Sie ist erst fertig, wenn alle vier angesehen sind —
hell und dunkel, in der größten Schrift, in einem schmalen Fenster und auf Englisch.
`Snapshots*.swift` nimmt sie auf:

```bash
EBV_SNAPSHOTS=/tmp/bilder EBV_TEXT=sehr-gross EBV_LANGUAGE=en swift test --package-path macos --filter Snapshots
```

## 5. Schrift, Farbe, Abstand

- Schriften nur über `.text(…)`, damit sie mit der eingestellten Größe wachsen.
  Abstände nur aus `Space`.
- Farben vom System. **Farbe sagt nie allein etwas aus**; daneben steht immer ein Wort
  oder ein Zeichen.

## 6. Bedienhilfen

Jedes Bedienelement hat einen Namen, der ohne das Drumherum verständlich ist: nicht
„Löschen“, sondern „„BR 01“ löschen“. Alles geht mit der Tastatur. Siehe
[Barrierefreiheit](Barrierefreiheit.md).

## 7. Befehle

Ein neuer Befehl kommt in `Commands.swift`. Damit steht er im Menü und in der
Befehlspalette (<kbd>⌘K</kbd>). Ein Kürzel bekommt er nur, wenn man ihn oft braucht und
macOS es nicht schon vergeben hat.

## 8. Texte

- Deutsch, mit „Sie“, in ganzen Sätzen, ohne Fachwörter. „Sicherung zurückspielen“,
  nicht „Restore“.
- Der deutsche Text steht im Code: `t("Speichern")`. Die Übersetzung kommt in das
  passende Wörterbuch `Language/English*.swift`. Einzahl und Mehrzahl über
  `Format.plural`.
- Eine dritte Sprache braucht ein drittes Wörterbuch und im Kern die Texte des
  Fehlerkatalogs, der Feldnamen und der Vorgaben.
