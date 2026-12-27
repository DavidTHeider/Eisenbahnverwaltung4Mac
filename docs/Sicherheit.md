# Sicherheit und Datenschutz

**Ihre Sammlung bleibt auf Ihrem Mac.** Es gibt kein Konto, keinen Server, keine Cloud
und keine Statistik.

Wo ein Test die Aussage prüft, steht er dahinter (Pfade ab `crates/`).

## Was ins Netz geht

**Von sich aus: nichts.** Zwei Dinge lassen sich einschalten, beide unter
*Einstellungen → Netz* und beide ab Werk aus:

| | Was geschieht |
|---|---|
| **Nach neuen Fassungen suchen** | Beim Start eine Frage an `api.github.com`: Was ist die neueste Fassung? Mitgeschickt wird nichts über Sie, Ihren Mac, Ihre Fassung oder Ihre Sammlung. GitHub sieht wie jeder Webserver Ihre IP-Adresse. Die Anwendung zeigt nur die Nummer; geladen oder installiert wird nichts. |
| **Schnittstelle für andere Programme** | Programme auf **diesem** Mac können mit einem Kennwort fragen, ab Werk nur lesend. Aus dem Netz ist sie nicht erreichbar. Siehe [Schnittstelle](Schnittstelle.md). |

Der Rust-Kern enthält keinen Baustein, der eine Verbindung aufbauen könnte
(`eisenbahn-bridge/tests/network.rs`). Auf der Swift-Seite spricht genau eine Datei mit
dem Netz, `App/Updates.swift` (`eisenbahn-bridge/tests/dokumentation.rs`).

## Was auf dem Mac liegt

Der Datenordner und die Protokolle gehören nur Ihrem Benutzerkonto
([Wo Ihre Daten liegen](Wo-Ihre-Daten-liegen.md)). Ab Werk ist die Sammlung **nicht**
verschlüsselt: Wer an Ihrem angemeldeten Mac sitzt, kann sie lesen. Dagegen gibt es
drei Mittel:

| | Schützt vor | Schützt nicht vor |
|---|---|---|
| **FileVault** (macOS) | jemandem, der den ausgeschalteten Mac oder die Festplatte hat | jemandem am angemeldeten Mac |
| **Sammlung verschließen** (*Einstellungen → Kennwort*) | jemandem, der die Datei kopiert oder die Anwendung öffnet | jemandem am Mac, während sie aufgeschlossen ist |
| **Zweiter Faktor** für ein Profil (*Daten → Profile …*) | neugierigen Blicken: die Anwendung öffnet das Profil nur mit Code | jemandem, der die Dateien selbst kopiert |

**Verschlossen wird mit AES-256** (SQLCipher), der Schlüssel aus dem Kennwort mit
Argon2id abgeleitet. Das gilt für die Datensätze; **Bilder, Dokumente und schon
vorhandene Sicherungen bleiben gewöhnliche Dateien.** Dazu gibt es zehn
Wiederherstellungscodes für ein vergessenes Kennwort. Sind auch die weg, ist die
Sammlung verloren. Einen Hintereingang gibt es nicht.

**Eine Sicherung** lässt sich beim Anlegen eigens mit einem Kennwort schützen
(AES-256-GCM, Argon2id). Dann ist die ganze Datei verschlüsselt, samt Bildern und
Dateinamen, und jede Veränderung fällt beim Öffnen auf. Ohne das Häkchen ist sie eine
gewöhnliche ZIP-Datei. Denken Sie daran, bevor Sie sie auf einen Stick oder in eine
Cloud legen.

## Fremde Dateien

| Gefahr | Was dagegen steht | Test in `eisenbahn-core/tests/` |
|---|---|---|
| Eine präparierte Sicherung schreibt außerhalb des Datenordners | jeder Eintrag wird vor dem Entpacken geprüft | `services_backup.rs` |
| Eine kleine Sicherung füllt die Festplatte | Grenze für das entpackte Volumen | `services_backup.rs` |
| Eine Tabelle enthält Unsinn | erst Vorschau, dann Import; fehlerhafte Zeilen stehen im Bericht | `services_import_export.rs` |
| Eine Eingabe wird als Datenbankbefehl gelesen | Abfragen nur mit getrennten Parametern | `database.rs` |
| Ein Anhang ist riesig oder ein Programm | nur Bilder und Dokumente bekannter Art, höchstens 50 MB | `services_media.rs` |
| Ein gespeicherter Pfad zeigt nach außen | wird vor jedem Zugriff aufgelöst und geprüft | `services_media.rs` |

## Protokolle und Diagnose

Protokolliert werden Kennungen, Zahlen und Dauern — nie Bezeichnungen, Notizen, Preise
oder Dateinamen. *Hilfe → Diagnose exportieren* packt diese Protokolle und einen
Bericht mit Fassung, Betriebssystem und Prozessorart in eine ZIP-Datei. Sie wird
nirgendwohin geschickt; das tun Sie, wenn Sie wollen.

Ein Test legt eine Sammlung mit markierten Einträgen an, exportiert die Diagnose und
sucht die Markierungen in jedem Byte (`eisenbahn-core/tests/diagnostics_privacy.rs`).

## Das Programm selbst

- **Signiert und von Apple beglaubigt.** macOS prüft beim Öffnen, dass es unverändert
  ist. Es läuft mit der gehärteten Laufzeit und ohne Sonderrechte.
- **Fremde Bausteine** werden bei jeder Änderung und vor jeder Fassung auf bekannte
  Schwachstellen, Lizenzen und Herkunft geprüft (`deny.toml`). Welche darin stecken,
  zeigt *Über die Eisenbahnverwaltung*. Die Oberfläche benutzt nur, was macOS
  mitbringt.

## Ihre Daten vollständig löschen

1. Die Anwendung beenden.
2. Im Finder über *Gehe zu → Gehe zum Ordner …* in den Papierkorb legen:
   - `~/Library/Application Support/Eisenbahnverwaltung`
   - `~/Library/Logs/Eisenbahnverwaltung`
   - `~/Library/Preferences/io.github.eisenbahnverwaltung4mac.plist`
3. Die Anwendung aus „Programme“ ebenfalls, dann den Papierkorb leeren.

Kopien, die Sie selbst woanders abgelegt haben, kennt die Anwendung nicht.

## Eine Schwachstelle melden

Bitte nicht als öffentliche Meldung, sondern vertraulich über
[Security → Report a vulnerability](https://github.com/DavidTHeider/Eisenbahnverwaltung4Mac/security/advisories/new).
