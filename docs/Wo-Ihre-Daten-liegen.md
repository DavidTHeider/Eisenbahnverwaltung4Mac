# Wo Ihre Daten liegen

Alles liegt in **einem** Ordner. Wer ihn sichert, hat alles gesichert, auch mehrere
Profile. Er gehört Ihrem Benutzerkonto; andere Konten auf demselben Mac kommen nicht
heran.

```
~/Library/Application Support/Eisenbahnverwaltung
```

So öffnen Sie ihn: im Finder *Gehe zu → Gehe zum Ordner …* und die Zeile einfügen.

## Was darin liegt

| | |
|---|---|
| `eisenbahnverwaltung.db` | Ihre Sammlung: Datensätze, Züge, Anlagen, Gleispläne, Einstellungen |
| `eisenbahnverwaltung.db-wal`, `…-shm` | gehören zur Sammlung; nie einzeln löschen |
| `eisenbahnverwaltung.schluessel` | nur bei einer verschlossenen Sammlung: ohne diese Datei öffnet auch das richtige Kennwort nichts |
| `media/`, `documents/` | Kopien Ihrer Bilder und Dokumente |
| `backups/` | die Sicherungen |
| `schnittstelle.json` | nur, wenn Sie die [Schnittstelle](Schnittstelle.md) eingeschaltet haben |

Dort bitte nichts umbenennen oder verschieben. Bilder und Dokumente sind Kopien; Ihre
Originale brauchen Sie dafür nicht aufzuheben.

## Sicherungen

*Daten → Sicherungen …* zeigt alle, die neueste zuerst.

| Name beginnt mit | Was es ist |
|---|---|
| `sicherung-` | von Ihnen angelegt oder geholt; bleibt, bis Sie sie löschen |
| `auto-` | legt die Anwendung beim Start an, wenn sich etwas geändert hat, und vor jedem Zurückspielen. Zehn bleiben: die neuesten, dazu je eine der vorigen Tage und Monate |
| `vor-migration-` | entsteht, bevor eine neue Fassung die Sammlung umstellt. Nur die Sammlung, ohne Bilder und Dokumente. Drei bleiben |

**Diese Sicherungen liegen auf derselben Festplatte wie die Sammlung.** Gegen einen
defekten Mac hilft nur eine Kopie woanders: *Kopie ablegen …* schreibt sie auf einen
Stick, *Andere Sicherung holen …* bringt sie zurück.

## Profile

Ohne Profil liegt Ihre Sammlung direkt im Datenordner. Mit Profilen (*Daten →
Profile …*) kommen dazu:

| | |
|---|---|
| `profile.json` | die Liste der Profile |
| `Profile/<kennung>/` | ein vollständiger Datenordner je Profil |
| `Profile/<kennung>/mfa.json` | nur mit zweitem Faktor |

Die `<kennung>` entsteht aus dem Namen: „Müllers Anlage“ wird `muellers-anlage`. Ein
Profil, das Sie aus der Liste nehmen, behält seinen Ordner; die Anwendung sagt, wo er
liegt.

Sprache, Schriftgröße und Erscheinungsbild gelten für alle Profile zusammen.

## Ein Ordner, der `beschaedigt-` heißt

Ließ sich Ihre Sammlung nicht öffnen, als Sie eine Sicherung zurückgespielt haben, liegt
der alte Stand darin. Sobald die zurückgespielte Sammlung vollständig ist, dürfen Sie
ihn löschen. Von selbst räumt die Anwendung ihn nicht weg.

## Protokolle

```
~/Library/Logs/Eisenbahnverwaltung
```

Darin stehen Kennungen, Zahlen und Zeiten, nichts, was Sie eingetippt haben. Dieselben
Zeilen gehen in das Systemprotokoll:

```bash
log stream --predicate 'subsystem == "io.github.eisenbahnverwaltung4mac"'
```

## Den ganzen Ordner kopieren

Beenden Sie vorher die Anwendung, sonst passen Sammlung und Begleitdateien womöglich
nicht zusammen. Für den Umzug auf einen anderen Mac reicht meist eine Sicherung, siehe
[Installation](Installation.md#auf-einen-anderen-mac-umziehen).
