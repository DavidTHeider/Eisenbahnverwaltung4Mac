# Architektur

Für alle, die am Quelltext arbeiten. Kommentare im Code verweisen auf die Nummern der
Abschnitte (`§ 3`) und der Grundsätze (`Z-9`). `#123` ist die Nummer einer Aufgabe aus
der nicht öffentlichen Entwicklung vor 1.6.0; was sie besagt, steht jeweils daneben.

## 1. Grundsätze

Eine private Modellbahn-Sammlung auf einem einzelnen Mac, für Menschen ohne
technische Vorkenntnisse. Bei jeder Abwägung gilt: **Verlässlichkeit und
Verständlichkeit vor Funktionsdichte.**

| | Grundsatz |
|---|---|
| Z-1 | **Klein.** Die Grenzen stehen in [Tempo und Größe](Performance.md). Eine neue Abhängigkeit braucht eine Begründung. |
| Z-2 | **Schnell**, auch mit 10 000 Datensätzen. Kein Ziel gilt als erreicht, solange es nicht gemessen ist. |
| Z-3 | **Ein Mac-Programm** wie andere auch: Schrift, Menüs, Tastenkürzel, Hell und Dunkel vom System. |
| Z-4 | **Nichts geht verloren.** Jeder Schritt lässt sich zurücknehmen oder fragt vorher. Vorhandenes wird nie stillschweigend überschrieben. |
| Z-5 | **Fehler sind Sätze**: was geschah, warum, was zu tun ist, dazu eine stabile Kennung. |
| Z-6 | **Protokolle ohne Inhalte.** Nur Kennungen, Zahlen und Dauern — nie Feldinhalte oder Dateinamen. |
| Z-7 | **Pflegt sich selbst**: Sicherung vor jeder Umstellung, Aufräumen, nur ein laufendes Programm je Sammlung. |
| Z-8 | **Für alle bedienbar**, siehe [Barrierefreiheit](Barrierefreiheit.md). |
| Z-9 | **Nichts greift von sich aus ins Netz.** Erreichbar ist nur, was jemand eingeschaltet hat. Siehe [Sicherheit](Sicherheit.md). |
| Z-10 | **Hilfe steht dort**, wo man sie braucht: am Feld und zur Ansicht. |
| Z-11 | **Der Umfang** steht in [Funktionen](Funktionen.md) und wird gegen den Code geprüft. |
| Z-12 | **Erst der Test**, dann der Code. |
| Z-13 | **Nur Macs mit Apple-Chip.** |
| Z-14 | **Alte Sammlungen bleiben lesbar**, auch die der Python-Anwendung, aus der diese hervorging. |

## 2. Schichten

```
macos/                    Swift, SwiftUI   Darstellung, Eingabe, Tastatur, Hilfe
  Kernel.swift              ruft Befehle, bekommt JSON
crates/eisenbahn-bridge   Rust, C-Schnittstelle   hält die offene Sammlung, sperrt, protokolliert
crates/eisenbahn-api      Rust   Verteilung der Befehle, lokale Schnittstelle, MCP
crates/eisenbahn-core     Rust   Fachlichkeit, Prüfung, SQLite, Dateien
```

- **Der Kern kennt keine Oberfläche.** Er lässt sich vollständig mit `cargo test`
  prüfen; `tests/architecture.rs` hält die Grenze.
- **Befehle sind dünn.** Sie nehmen entgegen, rufen einen Dienst und geben das Ergebnis
  oder den Fehler weiter.
- **Die Oberfläche fasst weder Datenbank noch Datenordner an**, sondern nur Befehle.
- **Die Datenbank ist die Wahrheit.** Kein zweiter Zustand, der davon abweichen kann.

**Die Brücke** besteht aus drei C-Funktionen: `ebv_start`, `ebv_call`, `ebv_free`. Ein
Aufruf trägt den Namen des Befehls und seine Angaben als JSON und bekommt entweder
einen Wert oder einen Fehler zurück. Ein Absturz im Kern wird an der Grenze
aufgefangen und als Fehler gemeldet. Befehle, die die ganze Sammlung austauschen
(Zurückspielen, Verschließen, Profilwechsel), warten auf laufende und sperren neue.

**Dieselbe Verteilung** bedient das Fenster und die
[lokale Schnittstelle](Schnittstelle.md). Welche Befehle nie über die Leitung gehen,
steht in `eisenbahn-api/src/server.rs`.

## 3. Fachliche Struktur

**Bereiche.** Ein Datensatz liegt in der Sammlung, auf der Suchliste oder bei den
Verkäufen. Zwischen ihnen zu verschieben und zu kopieren ist Alltag, kein Randfall.

**Ansichten.** Alle zeigen dieselbe Treffermenge in derselben Sortierung; Suche,
Filter und Sortierung gehören der Sammlung und nicht der Ansicht. Eine Abweichung ist
ein Fehler.

**Kategorien** wie Dampflok oder Güterwagen sind Werte im Datensatz, keine eigenen
Module. Ein gemeinsames Schema hält Suche, Import, Export und Druck einfach.
**Eigene Feldbeschriftungen** ändern nur die Anzeige; die Schlüssel in der Datenbank
bleiben.

**Der Gleisplan** wird gerechnet, nicht gemalt: Gespeichert sind Bauform, Maße, Lage
und Höhe je Stück; ob zwei Enden verbunden sind, folgt daraus. Die Maße der
Gleissysteme stehen in `gleissysteme.rs` und werden gegen sich selbst geprüft.

Im Kern hat jede Aufgabe ihren Dienst unter `src/services/`:

| Dienst | Aufgabe |
|---|---|
| `item`, `search` | Datensätze; suchen, filtern, sortieren |
| `collection`, `profile`, `mfa` | Sammlungen; mehrere Menschen; zweiter Faktor |
| `catalog`, `settings` | Kataloge; Beschriftungen und Voreinstellungen |
| `media`, `maintenance`, `train`, `layout` | Bilder und Dokumente; Werkstatt; Züge; Anlagen |
| `plan`, `plan_*`, `gleis`, `gleissysteme` | Gleisplan: Ablage, Bau, Prüfung, Teile, Gedächtnis, Geometrie |
| `import_export`, `legacy` | CSV und Excel; Datenbank der Python-Anwendung |
| `backup`, `restore`, `tresor`, `schluesselbund` | Sicherungen; Zurückspielen; Verschlüsselung; Kennwort und Codes |

## 4. Daten und Dateien

- **Eine SQLite-Datei** enthält alle Sammlungen. Wo sie liegt, steht in
  [Wo Ihre Daten liegen](Wo-Ihre-Daten-liegen.md).
- **Bilder und Dokumente werden kopiert**, nicht verknüpft. In der Datenbank stehen nur
  relative Pfade, damit eine Sicherung überall wieder passt.
- **SQL nur mit Parametern.** Nie aus Text zusammengesetzt.
- **Das Schema ändert sich nur über Migrationen** (`src/db/migrations.rs`), jede in
  einer eigenen Transaktion, mit einer Sicherung davor.

Welche Fassung welchen Datenstand hinterlässt (SQLites `user_version`):

| Fassung | Datenstand | Was dazukam |
|---|---|---|
| 1.0.0 – 1.3.4 | 1 | das Ausgangsschema |
| 1.4.0 – 1.4.2 | 3 | Feldkataloge |
| 1.4.3 | 8 | Decoder, Betriebsstunden, Inventur, Bewertung, Handel |
| 1.4.4 – 1.4.6 | 9 | Anlagen |
| 1.5.0 | 11 | Gleismaße, Gleisplan |
| 1.5.1 – 1.5.2 | 12 | Gedächtnis des Gleisplans |
| 1.6.0 | 13 | Gleissysteme, Höhen, Objekte im Plan |

Dass jeder dieser Stände samt Inhalt wandert, prüft `tests/migration_nutzlast.rs`.

## 5. Fehler und Protokoll

Jeder Fehler steht im Katalog (`src/error.rs`) mit einer Kennung
`EBV-<BEREICH>-<NNNN>`, die nie ihre Bedeutung wechselt, und mit Text auf Deutsch und
Englisch. Daraus entsteht [Fehlercodes.md](Fehlercodes.md) mit `just errors`. Der
Grund, den der Mensch zu sehen bekommt, kann Namen enthalten; ins Protokoll geht nur
das technische Kennzeichen.

Im Produktivcode gibt es kein `unwrap`, `expect` oder `panic!`; Clippy lehnt sie ab.

Protokolliert wird in höchstens fünf Dateien zu je 2 MB und in das Systemprotokoll von macOS
(Subsystem `io.github.eisenbahnverwaltung4mac`).

## 6. Oberfläche

Wie sich Fenster, Dialoge und Meldungen verhalten, steht in den
[Bedienkonventionen](ui-konventionen.md). Texte stehen auf Deutsch im Code
(`t("Speichern")`), die Übersetzungen in `Language/English*.swift`; ein Test meldet
jeden fehlenden und jeden überzähligen Eintrag.
