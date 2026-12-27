# Das Dateiformat `.ebvgleis`

Fassung 2 · gültig ab 1.6.0 · Dateien der Fassung 1 werden weiter gelesen

Ein Gleisplan, wie ihn die Eisenbahnverwaltung schreibt und wieder einliest.
Es ist gewöhnliches JSON in UTF-8.

Was dieses Format **nicht** ist: ein Austauschformat mit fremden Programmen.
Warum nicht, steht in [Gleisplan.md](Gleisplan.md#import-und-export).

---

## Der Kopf

```json
{
  "fassung": 2,
  "anlage": {
    "name": "Kellerbahn",
    "spurweite": "H0",
    "gleissystem": "Märklin C-Gleis"
  },
  "segmente": [ … ],
  "objekte": [ … ]
}
```

`fassung` ist eine Zahl und steht zuerst. Ohne sie wäre eine Datei, die in zwei
Jahren anders aussieht, nicht von einer verdorbenen zu unterscheiden — und der
Nutzer bekäme „unlesbar", wo „aus einer neueren Fassung" richtig wäre.

Eine Datei mit einer **höheren** Fassung wird abgewiesen (`EBV-PLAN-0004`) und
nicht halb gelesen. Sie halb zu lesen wäre der schlechtere Tausch: der Plan sähe
danach anders aus, als er gemeint war.

---

## Ein Gleisstück

```json
{
  "bauform": "bogen",
  "laenge_mm": null,
  "radius_mm": 437.5,
  "winkel_grad": 30.0,
  "x_mm": 0.0,
  "y_mm": 0.0,
  "richtung_grad": 0.0,
  "artikelnummer": "24230",
  "hersteller": "Märklin",
  "bezeichnung": "Bogen R2",
  "label": "Bahnhof Nord",
  "hoehe_anfang_mm": 0.0,
  "hoehe_ende_mm": 12.5,
  "artikel": "maerklin-c/24230"
}
```

| Feld                          | Bedeutung                                                      |
| ----------------------------- | -------------------------------------------------------------- |
| `bauform`                     | siehe unten                                                    |
| `laenge_mm`                   | Gerade, Kreuzung, Flexgleis; bei einer Weiche das Stammgleis   |
| `radius_mm`                   | Bogen, Weichenabzweig, Flexgleis                               |
| `winkel_grad`                 | Bogenwinkel. **Positiv biegt nach links**, negativ nach rechts |
| `x_mm`, `y_mm`                | wo das Stück **anfängt**. `y` wächst nach oben                 |
| `richtung_grad`               | wohin es zeigt. 0 ist nach rechts                              |
| `artikelnummer`, `hersteller` | woran der Datensatz sich wiederfindet                          |
| `bezeichnung`                 | nur zur Anschauung — beim Einlesen nicht benutzt               |
| `label`                       | die Beschriftung des Stücks; darf fehlen                       |
| `hoehe_anfang_mm`, `hoehe_ende_mm` | Höhe über der Grundplatte an beiden Enden; fehlt sie, ist sie 0 |
| `artikel`                     | das Stück eines Gleissystems, `<system>/<nummer>`; darf fehlen |

Alle Maße in **Millimetern**, alle Winkel in **Grad**.

### Die Bauformen

| `bauform`         | `laenge_mm`                       | `radius_mm`      | `winkel_grad`                 |
| ----------------- | --------------------------------- | ---------------- | ----------------------------- |
| `gerade`          | Länge                             | —                | —                             |
| `bogen`           | —                                 | Radius           | Bogenwinkel                   |
| `weiche`          | Stammgleis                        | Abzweig          | Abzweig                       |
| `bogenweiche`     | Versatz des zweiten Bogens        | beider Bögen     | beider Bögen                  |
| `dreiwegweiche`   | Stammgleis                        | beider Abzweige  | Betrag, nach links und rechts |
| `kreuzung`        | jedes der beiden Gleise           | —                | Kreuzungswinkel               |
| `kreuzungsweiche` | jedes der beiden Gleise           | —                | Kreuzungswinkel               |
| `flex`            | Länge                             | 0 oder Biegung   | —                             |
| `prellbock`       | —                                 | —                | —                             |

### Was neben den Gleisen steht

```json
{
  "art": "bahnsteig",
  "x_mm": 400.0,
  "y_mm": 90.0,
  "breite_mm": 800.0,
  "tiefe_mm": 60.0,
  "drehung_grad": 0.0,
  "text": "Bahnsteig 1"
}
```

`art` ist `platte`, `bahnsteig`, `gebaeude`, `tunnel`, `strasse`, `flaeche` oder
`text`. `x_mm` und `y_mm` nennen die **Mitte**. Eine Datei der Fassung 1 kennt
keine Objekte; beim Einlesen bleiben die der Anlage dann stehen.

### Warum die Fassung 2 nötig war

Eine Bogenweiche hätte 1.5.2 als Gerade gelesen, und eine Rampe als ebene
Strecke. Der Plan sähe danach anders aus, als er gemeint war — genau dafür gibt
es die Fassung.

### Warum `label` die Fassung nicht erhöht hat

`label` kam mit 1.5.1 dazu, und die Fassung ist damals trotzdem **1** geblieben. Ein
neues Feld verlangt keine neue Fassung, solange es in beide Richtungen folgenlos
fehlt: Eine Datei aus 1.5.0 kennt es nicht und liest sich unverändert; eine
Datei aus 1.5.1 liest sich in 1.5.0, weil unbekannte Felder überlesen werden —
die Beschriftung geht dort verloren, sonst nichts.

Die Fassung zu erhöhen hätte die ältere Anwendung dazu gebracht, die Datei mit
`EBV-PLAN-0004` abzuweisen. Für ein Schild ist das der schlechtere Tausch.

Eine Beschriftung ist höchstens **60 Zeichen** lang, steht in einer Zeile und
enthält keine Steuerzeichen (`EBV-PLAN-0014`, `EBV-PLAN-0015`).

### Warum die Artikelnummer und nicht die Kennung des Datensatzes

Eine Kennung gilt nur in _dieser_ Sammlung. Eine Datei, die sie trüge,
verknüpfte beim Einlesen woanders irgendetwas — vermutlich eine Lok.

Zugeordnet wird über Artikelnummer **und** Hersteller: „100" gibt es bei jedem
Hersteller. Fehlt der Hersteller, entscheidet die Nummer allein; das ist die
schwächere Zuordnung, aber immer noch besser als keine.

Was sich nicht findet, **behält seine Maße** und steht ohne Datensatz da —
sichtbar als solches. Ein Import, der stillschweigend die falsche Lok
verknüpft, ist schlimmer als einer, der eine Lücke lässt.

---

## Was beim Einlesen geschieht

1. Die Größe wird geprüft, **bevor** gelesen wird: höchstens 4 MB
   (`EBV-PLAN-0005`). Ein Gleisplan aus mehreren hundert Stücken ist wenige
   hundert Kilobyte groß.
2. Die Fassung wird geprüft (`EBV-PLAN-0004`).
3. Die Vorschau sagt, was geschähe — erst dann geschieht es.
4. Der **bisherige Plan der Anlage wird ersetzt**, nicht ergänzt. Sonst läge
   nach zweimal Einlesen alles doppelt übereinander, und das sähe genauso aus
   wie einmal.
5. Der **Bestand** der Anlage (`layout_items`) bleibt unberührt. Wer ihn aus
   dem eingelesenen Plan fortschreiben will, tut das danach ausdrücklich.

Eine Datei, die kein lesbarer Gleisplan ist, meldet `EBV-PLAN-0003` — und nicht
den Fehlertext des JSON-Lesers, der Zeile, Spalte und erwartete Zeichen nennt.
Für den Nutzer, den diese Anwendung meint, ist das kein Satz.
