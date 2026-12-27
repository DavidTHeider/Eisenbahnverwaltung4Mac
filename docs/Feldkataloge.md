# Feldkataloge

Ein **Katalog** ist die Liste dessen, was in einem Feld immer wieder vorkommt.
Bei „Hersteller" sind das vielleicht zwölf Namen; bei „Bemerkung" gibt es
nichts, was sich wiederholt. Deshalb wird ein Katalog **je Feld einzeln**
eingeschaltet — und wieder ausgeschaltet, wenn er sich als falsch erweist.

Zu erreichen über **Daten → Kataloge …** oder über die Befehlspalette
(<kbd>⌘K</kbd>, dann „Kataloge“).

---

## Was ein Katalog ändert — und was nicht

| | Katalog aus | Katalog an |
|---|---|---|
| **Eingabe** | Freies Textfeld. Was Sie schon einmal geschrieben haben, wird vorgeschlagen. | Auswahl mit Suchfeld. Freier Text ist nicht mehr möglich. |
| **Vorhandene Datensätze** | unverändert | **unverändert** |
| **Der Katalog selbst** | bleibt gespeichert | wird angeboten |

Die mittlere Zeile ist die wichtige: **Einschalten ändert keinen einzigen
Datensatz.** Es ändert nur, was Sie beim nächsten Tippen angeboten bekommen.

Der Weg hin und zurück und wieder hin lässt Ihre Sammlung zeichengleich.

---

## Für welche Felder

37 der 62 Felder können einen Katalog haben — alle, bei denen sich Werte
sinnvoll wiederholen: Hersteller, Kategorie, Nenngröße, Epoche, Zustand,
Stromsystem, Antriebsart, Kupplung, Bahnverwaltung, Lagerort und andere.

**Ohne Katalog bleiben:**

- **Freitextfelder** — Bemerkung, Beschreibung des Vorbilds, Zustandsnotiz.
  Dort wiederholt sich nichts.
- **Kennungen** — Artikelnummer, Inventarnummer, Seriennummer, Digitaladresse.
  Sie sind je Modell verschieden; eine Auswahlliste hätte so viele Einträge wie
  Datensätze.
- **Zahlen und Daten** — Preise, Längen, Kaufdatum. Sie haben ihre eigene
  Prüfung.

---

## Was ab Werk drinsteht

Elf Felder bringen eine Liste mit. Sie ist ein **Vorschlag** und kein Zwang:
kein Feld wird dadurch zur geschlossenen Auswahl, und Sie ergänzen, ordnen und
deaktivieren die Werte wie alle anderen.

| Feld | Was mitkommt |
|---|---|
| **Kategorie** | Dampfloks, Dieselloks, Eloks, Triebwagen, Personenwagen, Güterwagen, Zubehör, Zugsets |
| **Zustand** | neu, neuwertig, gut, gebraucht, restaurierungsbedürftig |
| **Epoche** | I, II, III, IV, V, VI |
| **Nenngröße** | Z, N, TT, H0, 0, 1 |
| **Bauform** | Gerade, Bogen, Weiche links, Weiche rechts, Bogenweiche links, Bogenweiche rechts, Dreiwegweiche, Kreuzung, Doppelkreuzungsweiche, Prellbock, Flexgleis |
| **Stromsystem** | Gleichstrom, Wechselstrom, Digital |
| **Digitalsystem** | analog, DCC, mfx, Motorola, Selectrix |
| **Schnittstelle** | NEM 651, NEM 652, PluX, Next18, 21MTC, ohne Schnittstelle |
| **Kupplung** | Bügelkupplung, Klauenkupplung, Kurzkupplung mit Kinematik, Kupplungsschacht NEM 362, ohne Kupplung |
| **Bahnverwaltung** | DRG, DB, DR, DB AG, ÖBB, SBB, Privatbahn |
| **Hersteller** | Arnold, Brawa, Busch, ESU, Faller, Fleischmann, LGB, Liliput, Märklin, Noch, Piko, Roco, Tillig, Trix, Viessmann |

**Die Bauform ist der Sonderfall.** Dort sind die Werte nicht bequem, sondern
richtig oder falsch: Nur aus diesen Bauformen kann der [Gleisplan](Gleisplan.md) ein
Gleis zeichnen.

**Die Herstellerliste ist kurz und ausdrücklich unvollständig.** Eine Liste,
die alles nennt, hilft nicht beim Tippen — sie ist etwas zum Durchblättern. Wer
fehlt, ist mit einem Handgriff ergänzt, und dieser Eintrag gehört dann Ihnen:
löschbar und umbenennbar, anders als ein mitgelieferter.

**Für den Lagerort gibt es bewusst nichts.** „Vitrine 2, Fach 3" ist Ihre
Sammlung und niemandes sonst.

### Was mit Ihren eigenen Einträgen geschieht

Die mitgelieferten Listen werden bei **jedem** Start nachgezogen — damit ein
Wert, der in einer neuen Fassung dazukommt, auch bei Ihnen ankommt. Drei
Zusagen gelten dabei:

- **Ihre Einträge stehen vorn.** Was mitkommt, stellt sich hinter das, was Sie
  schon haben. Ihre Reihenfolge bleibt Ihre Reihenfolge.
- **Ihr Eintrag bleibt Ihrer.** Haben Sie „Märklin" selbst angelegt und liefert
  eine spätere Fassung denselben Namen mit, bleibt Ihr Eintrag stehen — mit
  Ihrer Schreibweise, an Ihrem Platz, weiterhin löschbar und umbenennbar. Auch
  `MÄRKLIN` neben `Märklin` ergibt keinen zweiten Eintrag.
- **Ein Werkswert lässt sich zurücknehmen.** Nimmt eine spätere Fassung einen
  mitgelieferten Wert wieder heraus, verschwindet er beim nächsten Start — aber
  nur, wenn kein Datensatz ihn trägt und Sie ihn nicht angefasst haben. Was Sie
  deaktiviert oder ausgeblendet haben, bleibt stehen.

---

## Ein Katalog anlegen

1. **Kataloge …** öffnen und oben das Feld wählen.
2. Unten steht das Eingabefeld **Neuer Eintrag**. Daneben **Gilt**: `in allen
   Sammlungen` oder `nur in dieser Sammlung`.
3. **Ergänzen**.

Sie müssen nicht bei null anfangen. Steht in Ihren Datensätzen schon etwas,
zeigt der Dialog es unter **Werte, die der Katalog nicht kennt** — mit der
Anzahl daneben, damit Sie sehen, was oft vorkommt und was einmal. Ein Klick auf
**In den Katalog übernehmen** holt den Wert herüber.

### Global oder je Sammlung

Ein Eintrag gilt entweder überall oder nur in der geöffneten Sammlung. Beides
zusammen ergibt eine Liste; neben jedem Eintrag steht, woher er kommt —
`überall` oder `nur diese Sammlung`. Das steht als **Wort** da, nicht als
Farbe.

Wozu die Unterscheidung? Eine geerbte Sammlung hat womöglich eigene Lagerorte,
die in Ihrer eigenen nichts zu suchen haben. Hersteller dagegen sind überall
dieselben.

---

## Einschalten

Im Katalogdialog steht oben **Beim Erfassen** mit zwei Möglichkeiten: „Einträge
vorschlagen, anderes bleibt erlaubt“ oder „**Nur Einträge dieser Liste zulassen**“.

Wenn beim Einschalten Werte in Ihren Datensätzen stehen, die der Katalog nicht
kennt, fragt die Anwendung nach — und bietet an, sie zu übernehmen. Sie können
auch ablehnen; dann bleiben sie stehen und werden im Formular gekennzeichnet.

### Werte, die der Katalog nicht kennt

Sie verschwinden **nie**. Im Formular stehen sie da, mit einem Hinweis daneben,
dass sie nicht im Katalog sind. Zwei Handgriffe stehen offen:

- **In den Katalog übernehmen** — der Wert wird ein Katalogeintrag.
- **Ersetzen durch** — alle Datensätze mit diesem Wert
  bekommen einen anderen, den Sie wählen.

Solange Sie nichts tun, geschieht nichts.

---

## Pflegen

| Handgriff | Was er tut |
|---|---|
| **Umbenennen** | Ändert den Eintrag **und alle Datensätze**, die ihn tragen. |
| **Nach oben / Nach unten** | Ändert die Reihenfolge in der Auswahl. |
| **Nicht mehr anbieten** | Der Eintrag wird nicht mehr angeboten, bleibt aber in den Datensätzen stehen, die ihn schon haben. Der Weg für einen Wert, den Sie künftig nicht mehr benutzen wollen. |
| **Löschen** | Nur, wenn der Eintrag nirgends steht — sonst fragt die Anwendung nach einem **Ersatzwert** und setzt ihn überall ein. |

**Mitgelieferte Einträge** (`mitgeliefert`) lassen sich weder umbenennen noch
löschen. Wer sie nicht braucht, bietet sie nicht mehr an oder blendet sie in dieser
Sammlung aus.

### Viele Einträge

Über der Liste steht ein Suchfeld. Es verzeiht fehlende Umlaute — `nenngrosse`
findet `Nenngröße`, `h0` findet `H0`. Dasselbe gilt für die Auswahl im
Formular.

---

## Sichern und weitergeben

**Sichern …** schreibt alle Kataloge in eine CSV- oder Excel-Datei — mit Feld,
Geltungsbereich, Wert, Reihenfolge und Zustand. Auch deaktivierte Einträge
stehen darin; eine Sicherung, die stillschweigend weglässt, was jemand
abgeschaltet hat, wäre keine.

**Einlesen …** liest sie wieder. **Vorher** steht auf dem Schirm, was hinzukäme
und was übersprungen würde, samt Grund je Zeile. Eine Zeile, die nicht geht —
ein Feld, das diese Fassung nicht kennt —, kostet nicht die ganze Datei.

Wird eine Datei eingelesen, die gar kein Katalog ist, wird sie als Ganzes
abgelehnt (`EBV-IMP-0003`). Dort ist die Ablehnung richtig: ohne die Spalten
„Feld" und „Wert" gibt es nichts zu retten.

---

## Ausschalten

Wieder auf „Einträge vorschlagen“ stellen. Aus der Auswahl wird wieder ein Textfeld, und was im
Katalog steht, wird weiterhin vorgeschlagen — nur eben nicht mehr erzwungen.

**Der Katalog bleibt vollständig erhalten.** Wer ihn nach zwei Wochen wieder
einschaltet, findet ihn samt Reihenfolge, Geltungsbereich und deaktivierten
Einträgen so vor, wie er war.

---

## Wenn etwas klemmt

| Was Sie sehen | Was los ist |
|---|---|
| Ein Wert im Formular ist als katalogfremd gekennzeichnet | Er steht in Ihrem Datensatz, aber nicht im Katalog. Übernehmen oder ersetzen — oder stehen lassen. |
| „Löschen" ist gesperrt | Der Eintrag steht in Datensätzen. Wählen Sie darüber einen Ersatzwert. |
| „Umbenennen" und „Löschen" sind gesperrt | Ein mitgelieferter Eintrag. „Nicht mehr anbieten“ geht. |
| Die Auswahl ist leer | Für dieses Feld gibt es noch keinen Eintrag. Unten anlegen oder aus den vorhandenen Werten übernehmen. |
