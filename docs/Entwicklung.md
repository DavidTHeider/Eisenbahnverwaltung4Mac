# Entwicklung

## Einrichten

Ein Mac mit Apple-Chip, Xcode 26 oder neuer und [Rust](https://rustup.rs) in der
neuesten stabilen Fassung; `rustup update stable` bringt eine ältere auf den Stand.

```bash
brew install just
```

```bash
cargo install --locked cargo-deny cargo-cyclonedx
```

## Arbeiten

| | |
|---|---|
| `just dev` | bauen und mit einer Beispielsammlung starten |
| `just check` | das Tor vor jeder Änderung: Format, Lints, Abhängigkeiten, alle Tests |
| `just build`, `just dmg` | Anwendung, Abbild |
| `just bench`, `just size` | Grenzen für [Tempo und Größe](Performance.md) |
| `just screenshots` | Bilder und Filme dieser Dokumentation neu aufnehmen; braucht `ffmpeg` und die Erlaubnis zur Bildschirmaufnahme |
| `just errors` | `Fehlercodes.md` aus dem Katalog erzeugen |

**Nie mit der eigenen Sammlung ausprobieren.** `EISENBAHN_DATA_DIR` richtet die
Anwendung auf einen anderen Ordner; `just dev` tut das von selbst. Auch die
Einstellungen des Fensters sind dann getrennt.

Nummern wie `#496` in Kommentaren stammen aus der Zeit vor der Veröffentlichung und
führen zu keinem Vorgang in diesem Repository.

## Wo was hingehört

Schichten, Fachlichkeit und Grundsätze stehen in der [Architektur](Architektur.md), das
Verhalten von Fenstern und Dialogen in den [Bedienkonventionen](ui-konventionen.md).

**Ein neuer Befehl** braucht:

1. einen Dienst im Kern, mit Test,
2. einen Arm und einen Eintrag in `BEFEHLE` in `eisenbahn-api/src/lib.rs`,
3. eine Einordnung in `eisenbahn-api/src/server.rs`: liest er (`LESEND`), oder darf er
   nie über die Schnittstelle (`NIE`)?
4. eine Funktion in `KernelCommands.swift`,
5. eine Zeile in [Funktionen](Funktionen.md).

Wer etwas davon vergisst, bekommt einen roten Test.

**Eine Schemaänderung** ist eine neue Migration in `migrations.rs`, nie eine Änderung
an einer alten. Dazu gehören ein Testfall in `migration_nutzlast.rs` und eine Zeile in
der [Tabelle der Datenstände](Architektur.md#4-daten-und-dateien).

## Regeln

- Erst der Test, der rot ist, dann der Code.
- Eine Aufgabe, ein Branch, ein Pull Request. Titel und Beschreibung deutsch, Code und
  Kommentare englisch; ältere deutsche Module bleiben, wie sie sind.
- Eine neue Abhängigkeit braucht eine Begründung. Die Oberfläche hat keine.
- Was sich gegen den Code prüfen lässt, wird geprüft
  (`crates/eisenbahn-bridge/tests/dokumentation.rs`).

## Was die Bauinfrastruktur tut

Von selbst nichts: Das Tor ist `just check` auf dem eigenen Mac. Von Hand lassen sich
auf GitHub zwei Abläufe starten. `ci.yml` führt auf einem Mac mit Apple-Chip
`just check`, den Bau, die Größenprüfung und die Datenzugriffsmessung aus,
`sicherheit.yml` prüft die fremden Bausteine. Dort liegen keine Schlüssel: Signiert
wird nur auf einem Mac.

## Ausliefern

Voraussetzung sind ein Zertifikat „Developer ID Application“ im Schlüsselbund und ein
abgelegter Zugang für die Beglaubigung:

```bash
xcrun notarytool store-credentials eisenbahnverwaltung
```

1. Fassung in `Cargo.toml` anheben, Abschnitt im [Änderungsverzeichnis](../CHANGELOG.md)
   schreiben, bei geändertem Schema die Tabelle der Datenstände ergänzen.
2. `just check`, `just bench`, `just screenshots`.
3. Den Fingerabdruck des Zertifikats nachsehen:

   ```bash
   security find-identity -v -p codesigning
   ```

4. Bauen, signieren und beglaubigen:

   ```bash
   SIGNIERUNG=<Fingerabdruck> NOTAR=eisenbahnverwaltung just dmg
   ```

   Am Ende stehen das Abbild und `SHA256SUMS.txt` in `target/bundle/`. Das Skript
   bricht ab, wenn Gatekeeper sie nicht annimmt.
5. Das Abbild auf einem Mac öffnen, auf dem die Anwendung noch nie lief.
6. Marke `v<Fassung>` setzen und beide Dateien an die Veröffentlichung hängen.
