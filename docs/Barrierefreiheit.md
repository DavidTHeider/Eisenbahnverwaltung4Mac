# Barrierefreiheit

Die Anwendung soll sich ohne Maus, mit VoiceOver und mit großer Schrift vollständig
bedienen lassen. Maßstab ist WCAG 2.2 AA, soweit er für ein Mac-Programm gilt.

## Was Sie einstellen können

- **Schriftgröße** in vier Stufen bis zur doppelten Größe: <kbd>⌘+</kbd>, <kbd>⌘-</kbd>,
  <kbd>⌘0</kbd> oder *Einstellungen → Darstellung*. Felder, Listen und Dialoge wachsen
  mit.
- **Hell oder dunkel**, auch unabhängig vom System.
- **Erläuterungen** unter den Feldern, ein- und ausblendbar.

Von macOS übernommen werden erhöhter Kontrast, reduzierte Bewegung, die Akzentfarbe und
die Tastatursteuerung. Eigene Animationen hat die Anwendung nicht.

## Mit der Tastatur

<kbd>⌘K</kbd> öffnet die Liste aller Befehle; tippen, <kbd>↩</kbd>, fertig. Die
wichtigsten:

| | |
|---|---|
| Neuer Datensatz, speichern, verdoppeln | <kbd>⌘N</kbd> <kbd>⌘S</kbd> <kbd>⌘D</kbd> |
| Voriger, nächster Datensatz | <kbd>⌥↑</kbd> <kbd>⌥↓</kbd> |
| Suche, Filter | <kbd>⌘F</kbd> <kbd>⌥⌘F</kbd> |
| Die acht Ansichten | <kbd>⌘1</kbd> bis <kbd>⌘8</kbd> |
| Zurücknehmen | <kbd>⌘Z</kbd> |
| Hilfe zu dieser Ansicht | <kbd>⌘?</kbd> |

Alle Kürzel stehen auch in den Menüs. Damit <kbd>⇥</kbd> auch Schaltflächen erreicht,
schalten Sie in macOS unter *Systemeinstellungen → Tastatur* die **Tastaturnavigation**
ein. Die Zeichenfläche des Gleisplans hat eigene Tasten, siehe
[Gleisplan](Gleisplan.md#ändern).

## Mit VoiceOver

- Jedes Feld nennt seinen Namen, seinen Wert, seine Erläuterung und, wenn etwas nicht
  stimmt, den Grund.
- Überschriften sind als solche ausgezeichnet.
- Fehler und Rückmeldungen werden angesagt.
- Im Gleisplan ist jedes Gleis ein Element mit Bezeichnung und Lage. Was sonst Ziehen
  verlangt, geht über Aktionen und Schaltflächen.

## Was geprüft ist

**Bei jedem Testlauf:** Namen, Fokus und der vollständige Weg durch Kennwort, Profile
und zweiten Faktor ohne Maus (`AccessTests.swift`, `AccessFlowTests.swift`), dazu die
Vollständigkeit der Texte in beiden Sprachen.

**Von Hand:** jede Ansicht in Hell und Dunkel, in der größten Schrift und in schmalen
Fenstern; die Namen und Werte, die macOS an VoiceOver weitergibt.

**Noch nicht:** eine längere Sitzung mit eingeschaltetem VoiceOver durch jemanden, der
täglich damit arbeitet. Rückmeldungen sind willkommen.

## Bekannte Grenzen

In sehr schmalen Fenstern mit der größten Schrift werden lange Bezeichnungen mitten im
Wort umbrochen.
