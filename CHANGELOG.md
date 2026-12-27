# Änderungen

Die Fassungen folgen [Semantic Versioning](https://semver.org/lang/de/).

## [1.6.0] — 27. Dezember 2026

**Die Eisenbahnverwaltung ist jetzt ein richtiges Mac-Programm.** Die Oberfläche ist in
Swift neu geschrieben; Aufteilung und Funktionen sind geblieben. Dies ist die erste
Fassung in diesem Repository.

**Voraussetzung ist ein Mac mit Apple-Chip und macOS 15 oder neuer.** Für Macs mit
Intel-Prozessor, Windows und Linux gibt es keine neuen Fassungen mehr.

### Umstieg

Alte Anwendung beenden, durch die neue ersetzen, starten. Sammlung, Bilder, Dokumente,
Profile, Sicherungen und Gleispläne werden übernommen, auch wenn die Sammlung mit einem
Kennwort verschlossen ist. Vor der Umstellung entsteht eine Sicherung. Sprache,
Schriftgröße und Erscheinungsbild wählen Sie einmal neu.

### Der Gleisplaner

- Fünf Gleissysteme mit den Maßen der Hersteller: Märklin C und K, Trix C, Piko A,
  Minitrix. Dazu Gleise der eigenen Sammlung und eigene Maße.
- Gleise frei ablegen, einrasten lassen, drehen, spiegeln, verdoppeln, austauschen; auch
  mehrere auf einmal.
- Vorlagen für Kreis, Oval, Ausweichgleis, Abstellgleis und zweigleisige Strecken.
- Höhen und Steigungen.
- Grundplatte, Bahnsteige, Gebäude, Tunnel, Straßen und Text.
- Eine Prüfung findet offene Enden, Lücken, Stufen, zu steile Strecken und
  Überschneidungen.
- „Lücke schließen“ schlägt passende Gleise vor.
- Eine Teileliste zeigt, was da ist, was fehlt und was es etwa kostet. Fehlendes kommt
  mit einem Klick auf die Suchliste.
- Drucken in Originalgröße.

### Neu

- Eine Sicherung lässt sich von einem Stick oder einem anderen Mac hereinholen.
- Beim Aufräumen bleiben neben den neuesten Sicherungen auch ältere aus den vorigen
  Tagen und Monaten.
- Die Suche findet mehrere Wörter auch in verschiedenen Feldern.
- Nach „ohne Angabe“ filtern.
- Rechtsklick auf Datensätze zeigt, was sich mit ihnen tun lässt.
- Beim Start öffnet sich die Sammlung, die zuletzt offen war.
- Excel-Dateien lassen sich ohne Umweg einlesen. Was sich nicht übernehmen ließ, steht
  im Bericht.
- Signiert und von Apple beglaubigt: kein Umweg mehr über die Systemeinstellungen.

### Schneller und kleiner

- Mit 10 000 Datensätzen ist das Fenster nach einer halben Sekunde bedienbar.
- Lange Listen und große Drucke halten das Fenster nicht mehr auf.

### Behoben

- Das Zurückspielen konnte die gewählte Sicherung vorher selbst wegräumen.
- Preise und Datumsangaben in ungewohnter Schreibweise wurden falsch gelesen.
- Ein Aufruf der Schnittstelle, der nur ein Feld nannte, leerte die übrigen.

### Für eigene Programme

- Neue Aufrufe für den Gleisplaner, siehe [Funktionen](docs/Funktionen.md#der-gleisplan).
- `item_update` ändert nur die genannten Felder; `null` leert eines.
- Gleispläne werden in [Fassung 2](docs/Gleisplan-Dateiformat.md) geschrieben.
  Fassung 1 wird weiter gelesen.

[1.6.0]: https://github.com/DavidTHeider/Eisenbahnverwaltung4Mac/releases/tag/v1.6.0
