# Wenn etwas klemmt

Jede Fehlermeldung trägt eine Kennung wie `EBV-DB-0002` und sagt, was zu tun ist. Hier
stehen die Fälle, die mehr Erklärung brauchen; alle anderen stehen unter
[Fehlercodes](Fehlercodes.md).

**Immer richtig:** Beenden Sie die Anwendung und kopieren Sie den
[Datenordner](Wo-Ihre-Daten-liegen.md), bevor Sie etwas versuchen.

## EBV-DB-0001

**„Auf Ihre Sammlung kann gerade nicht zugegriffen werden“**

Meist hält ein anderes Programm die Datei fest, etwa ein Sicherungsprogramm. Die
Anwendung beenden, kurz warten, neu starten; hilft das nicht, den Mac neu starten.

Bleibt es dabei, prüfen Sie, ob der Datenordner auf einem Netzlaufwerk oder in einem
Cloud-Ordner liegt. Beides verträgt sich nicht mit einer Datenbank.

## EBV-DB-0002

**„Ihre Sammlung konnte nicht auf die neue Version gebracht werden“**

Die Umstellung ist gescheitert. Vorher hat die Anwendung eine Sicherung angelegt, und
der gescheiterte Schritt wurde zurückgenommen.

1. Die Anwendung noch einmal starten. Fehlte nur Platz, gelingt es beim zweiten Mal.
2. Bleibt es dabei: bitte [melden](#einen-fehler-melden).
3. Bis dahin können Sie die vorige Fassung benutzen. Verweigert sie die Sammlung, gehen
   Sie vor wie unter [EBV-DB-0007](#ebv-db-0007).

## EBV-DB-0003

**„Die Datei Ihrer Sammlung ist beschädigt“**

Das kommt von Stromausfällen, vollen oder defekten Datenträgern.

1. Den Datenordner beiseitekopieren.
2. *Daten → Sicherungen …* öffnen und die jüngste Sicherung aus der Zeit wählen, in der
   noch alles ging. Bevor etwas geschieht, zeigt die Anwendung, was darin ist.
3. Ist die Festplatte selbst defekt: auf dem neuen Mac die Kopie vom Stick mit *Andere
   Sicherung holen …* zurückspielen.

Eine beschädigte Sammlung wird nie gesichert; ältere Sicherungen bleiben also heil.

## EBV-DB-0004

**„Im Datenordner liegt bereits eine andere Datei mit diesem Namen“**

Dort steht eine `eisenbahnverwaltung.db`, die nicht von dieser Anwendung stammt. Sie
wurde nicht verändert.

1. Die Anwendung beenden und die Datei umbenennen, zum Beispiel in
   `eisenbahnverwaltung-alt.db`. Dateien mit demselben Namen und `-wal` oder `-shm`
   wandern mit.
2. Neu starten. Es entsteht eine leere Sammlung.
3. War es doch Ihre Sammlung aus der alten Python-Anwendung: *Ablage → Alte Sammlung
   übernehmen …* und auf die umbenannte Datei zeigen. Sie bleibt dabei unverändert.

## EBV-DB-0007

**„Diese Sammlung stammt aus einer neueren Fassung“**

Ihre Sammlung ist heil und wurde nicht angetastet. Eine neuere Fassung hat sie bereits
umgestellt.

- **Der richtige Weg:** die neuere Fassung installieren. Alles ist wieder da.
- **Wollen Sie bei der älteren bleiben:** Anwendung beenden, im Datenordner die Datei
  `eisenbahnverwaltung.db` samt `-wal` und `-shm` beiseitelegen und die Datei
  `vor-migration-….db` aus `backups/` unter dem Namen `eisenbahnverwaltung.db` an ihre
  Stelle kopieren. Bei einer verschlossenen Sammlung liegt daneben eine Datei
  `vor-migration-….schluessel`; sie wird zu `eisenbahnverwaltung.schluessel`. Was Sie
  nach der Umstellung eingetragen haben, fehlt dann.

## EBV-DB-0008

**„Auf dem Datenträger ist kein Platz mehr für Ihre Sammlung“**

Der letzte Schritt wurde nicht gespeichert, alles davor ist da. Platz schaffen und den
Schritt wiederholen. Ein Import bricht in diesem Fall ab, statt Zeile für Zeile zu
scheitern.

## Kennwort vergessen

- **Verschlossene Sammlung:** Einer der zehn Wiederherstellungscodes öffnet sie. Ohne
  Kennwort und ohne Code kommt niemand mehr hinein, auch wir nicht.
- **Geschützte Sicherung:** Es gibt keinen zweiten Weg. Nehmen Sie eine andere.

## Die Anwendung startet nicht

Siehe [Installation](Installation.md#wenn-macos-die-anwendung-nicht-öffnet).

## Einen Fehler melden

*Hilfe → Diagnose exportieren* legt eine Datei an, in der nichts steht, was Sie
eingetippt haben. [Melden Sie den
Fehler](https://github.com/DavidTHeider/Eisenbahnverwaltung4Mac/issues/new) mit

- der Kennung (`EBV-…`),
- der Fassung (*Eisenbahnverwaltung → Über Eisenbahnverwaltung*),
- dem, was Sie vorher getan haben,
- der Diagnosedatei.

Meldungen dort sind öffentlich. Bitte keine Bilder oder Angaben anhängen, die
niemanden etwas angehen.
