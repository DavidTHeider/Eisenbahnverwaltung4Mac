# Installation

**Voraussetzung:** ein Mac mit Apple-Chip (M1 oder neuer) und macOS 15 oder neuer.
Welchen Chip Ihr Mac hat, steht unter *Apfel-Menü → Über diesen Mac*. Auf Macs mit
Intel-Prozessor läuft die Anwendung nicht.

## Einrichten

1. `Eisenbahnverwaltung-….dmg` aus den
   [Veröffentlichungen](https://github.com/DavidTHeider/Eisenbahnverwaltung4Mac/releases/latest)
   laden und doppelklicken.
2. **Eisenbahnverwaltung** auf den Ordner **Programme** daneben ziehen.
3. Das Abbild auswerfen und die Anwendung in „Programme“ doppelklicken.

macOS fragt beim ersten Mal, ob Sie ein aus dem Internet geladenes Programm öffnen
möchten. Die Anwendung ist signiert und von Apple beglaubigt; „Öffnen“ genügt.

## Aktualisieren

Dieselben drei Schritte; auf die Rückfrage „Ersetzen“ antworten. Ihre Sammlung liegt
an einem [anderen Ort](Wo-Ihre-Daten-liegen.md) und bleibt, wie sie ist.

Muss eine neue Fassung die Sammlung umstellen, legt sie vorher von selbst eine
Sicherung an. Geht dabei etwas schief, bricht sie ab und sagt, was zu tun ist.

**Von 1.5.2 oder älter:** Das alte Programm beenden und durch das neue ersetzen. Die
Sammlung, Bilder, Züge, Gleispläne, Sicherungen und auch eine mit Kennwort
verschlossene Sammlung werden übernommen. Sprache, Schriftgröße und Erscheinungsbild
wählen Sie einmal neu.

**Zurück auf eine ältere Fassung** geht nur über die Sicherung von vor der
Umstellung; eine ältere Fassung öffnet eine neuere Sammlung nicht, damit nichts
verloren geht. Der Weg steht unter
[Wenn etwas klemmt](Wenn-etwas-klemmt.md#ebv-db-0007).

## Auf einen anderen Mac umziehen

*Daten → Sicherungen …* → Sicherung anlegen und nach außen kopieren. Auf dem neuen
Mac dieselbe Ansicht öffnen, mit *Andere Sicherung holen …* die Datei wählen und sie
zurückspielen. Sie enthält die Sammlung
samt Bildern, Dokumenten und Gleisplänen.

Wer mehrere Profile hat, kopiert stattdessen bei beendeter Anwendung den ganzen
[Datenordner](Wo-Ihre-Daten-liegen.md) an dieselbe Stelle.

## Wenn macOS die Anwendung nicht öffnet

| Meldung | Was los ist |
|---|---|
| „… wird auf diesem Mac nicht unterstützt“ | Der Mac hat einen Intel-Prozessor. |
| „… erfordert macOS 15.0 oder neuer“ | Zuerst macOS aktualisieren. |
| „… ist beschädigt“ oder „… konnte nicht überprüft werden“ | Der Download ist unvollständig oder verändert. Löschen und neu laden. Bleibt es dabei, melden Sie es bitte. |

Ob eine Datei unverändert angekommen ist, zeigt die Prüfsumme in `SHA256SUMS.txt`
neben dem Download:

```bash
shasum -a 256 ~/Downloads/Eisenbahnverwaltung-*.dmg
```

## Entfernen

Anwendung in den Papierkorb legen. Ihre Sammlung bleibt dabei liegen. Soll auch sie
weg: [Ihre Daten vollständig löschen](Sicherheit.md#ihre-daten-vollständig-löschen).
