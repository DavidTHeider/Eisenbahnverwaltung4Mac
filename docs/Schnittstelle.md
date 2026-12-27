# Die lokale Schnittstelle

Die Eisenbahnverwaltung kann anderen Programmen auf **Ihrem** Mac Zugriff auf Ihre Sammlung geben. Gedacht ist das für zwei Fälle:

- eine Auswertung, die Sie selbst schreiben — in Python, in Excel, in was auch
  immer;
- ein Sprachmodell, das auf Ihrem Mac läuft und Fragen zu Ihrer Sammlung
  beantworten soll.

Dieses Dokument richtet sich an die Person, die ein solches Programm schreibt.
Wer die Eisenbahnverwaltung nur benutzt, braucht es nicht: die Schnittstelle ist
ab Werk aus, und wer sie nicht einschaltet, merkt nichts von ihr.

---

## Einschalten

**Einstellungen → Netz → „Schnittstelle für andere Programme öffnen“.**

Beim Einschalten vergibt die Anwendung ein Kennwort aus 32 Zeichen. Es wird
**genau einmal** angezeigt. Schreiben Sie es auf. Es gibt keinen Weg, es später
noch einmal zu erfahren — wer es verliert, vergibt in denselben Einstellungen ein
neues, und das alte gilt dann nicht mehr.

Voreingestellt darf ein fremdes Programm **nur lesen**. Was gerade gilt, steht
als Text darunter; „Ändern erlauben …“ stellt es um und fragt vorher nach.
Zurücknehmen fragt nicht — weniger dürfen ist nie die gefährliche Richtung.

---

## Anklopfen

Ein einziger Weg, ein einziges Verfahren:

```
POST http://127.0.0.1:4711/aufruf
Authorization: Bearer <Ihr Kennwort>
Content-Type: application/json

{"befehl": "item_search", "argumente": {"query": "BR 03"}}
```

Die Antwort im Erfolgsfall:

```json
{ "ok": true, "wert": [ … ] }
```

Und im Fehlerfall — dieselben vier Teile, die auch im Fenster stehen:

```json
{
  "ok": false,
  "fehler": {
    "code": "EBV-ITEM-0003",
    "message": "…",
    "reason": "…",
    "remedy": "…"
  }
}
```

Die Kennung schlagen Sie in [Fehlercodes.md](Fehlercodes.md) nach. Sie ist
stabil: eine einmal vergebene Kennung wechselt nie ihre Bedeutung.

Ein kurzes Beispiel:

```bash
curl -s http://127.0.0.1:4711/aufruf \
  -H "Authorization: Bearer $EBV_KENNWORT" \
  -H 'Content-Type: application/json' \
  -d '{"befehl":"collection_list","argumente":{}}'
```

---

## Welche Aufrufe es gibt

Dieselben, die das Fenster benutzt; beide gehen durch dieselbe Verteilung. Was sie tun,
steht in [Funktionen](Funktionen.md). Die Liste, die gerade gilt, zeigt die Anwendung
unter **Einstellungen → Netz → „Verfügbare Aufrufe“**, getrennt nach lesend und
ändernd.

Die Namen der Angaben werden in `camelCase` und in `snake_case` angenommen.

**Beim Ändern gilt: Was fehlt, bleibt.** `item_update` rührt nur die Felder an, die im
Aufruf stehen. Ein Feld leeren heißt, es mit `null` zu schicken:

```json
{"befehl": "item_update", "argumente": {"id": 17, "fields": {"epoch": "III", "notes": null}}}
```

---

## Was nie geht

Diese Aufrufe gehen **nie** über die Schnittstelle — auch nicht mit
Schreibrecht, auch nicht mit dem richtigen Kennwort.

**Was sich nicht rückgängig machen lässt.** Eine Sicherung zurückspielen ersetzt
die ganze Sammlung; den Papierkorb endgültig zu leeren löscht endgültig. Das ist
eine Entscheidung, und eine Entscheidung trifft ein Mensch, der die Folgen sieht.

Deshalb geht auch **nichts weg**, was nicht über dieselbe Leitung zurückkommt:
eine Sammlung, eine Anlage, ein Zug samt seiner Zusammenstellung, ein Bild oder
Dokument — bei einem Bild ist die Datei auf der Platte gemeint, nicht nur die
Zeile in der Sammlung. Was einen Papierkorb hat oder sich schlicht wieder
anlegen lässt, bleibt erlaubt: einen Datensatz löschen (`item_delete`, zurück
mit `item_restore`), eine Zuordnung lösen (`layout_remove`, `train_detach`),
eine Wartung oder ein Ersatzteil entfernen.

**Und nichts, was zusammenführt.** `catalog_delete` mit einem Ersatzwert
schreibt alle betroffenen Datensätze auf diesen Wert um und löscht dann den
Eintrag; `catalog_map_value` tut denselben Umbau ohne das Löschen. Danach ist
nicht mehr feststellbar, welche Datensätze den neuen Wert schon vorher trugen —
auch nicht mit der Sammlung in der Hand. Umbenennen bleibt erlaubt
(`catalog_rename`): Es führt nicht zusammen, und der Weg zurück ist dasselbe
Umbenennen in die Gegenrichtung. Wer von außen aufräumen will, sieht mit
`catalog_usage` nach, welche Datensätze es beträfe, und ändert sie einzeln mit
`item_update` — dann steht in jedem Schritt, was er anfasst.

Dazu gehört auch, was sich **zusammensetzen** lässt. `plan_remove` und `plan_delete`
entfernen nur einzelne Gleisstücke und sind trotzdem gesperrt: n Aufrufe leisten, was
`plan_clear` in einem tut. Aus demselben Grund gehen „Rückgängig" und
„Wiederholen" am Gleisplan nicht über die Leitung — wer bis zum leeren Plan
zurückgeht, eine erlaubte Änderung ausführt und die zurücknimmt, hat den leeren
Plan ohne Weg zurück. Das Gedächtnis des Gleisplans ist das Sicherheitsnetz des
Menschen, der davorsitzt; ansehen lässt es sich mit `plan_history`.

**Alles rund um Profile.** Ein Profil aufschließen, umbenennen, seinen zweiten
Faktor abschalten: das führt nicht zu den Daten, sondern zum Schloss davor. Eine
Schnittstelle, die das könnte, machte den zweiten Faktor wertlos.

**Alles, was einen Dateipfad vom Aufrufer nimmt.** `catalog_export` schriebe eine
Datei dorthin, wohin der Aufrufer zeigt; `import_preview` gäbe den Inhalt jeder
Tabelle zurück, auf die er zeigt. Im Fenster ist das harmlos, weil ein
Dateidialog davorsteht und ein Mensch die Datei aussucht — über die Schnittstelle
stünde nichts davor.

Verloren geht dabei nichts: wer ausgeben will, liest die Daten über die
Schnittstelle und schreibt seine Datei selbst; wer einlesen will, schickt die
Sätze durch die gewöhnlichen Befehle.

**Die Verwaltung der Schnittstelle selbst.** Sie einschalten, abschalten, ihr
Kennwort neu vergeben, ihr Schreibrecht setzen — das geht nur im Fenster. Der
Schlüssel darf nicht durch die Tür passen, die er aufsperrt.

---

## Wovor die Schnittstelle schützt und wovor nicht

Sie ist an `127.0.0.1` gebunden, und diese Adresse steht als Konstante im Code,
nicht in einer Einstellung. Aus dem Netz ist sie nicht erreichbar; ein Testlauf
prüft beides.

Anfragen aus einem **Browser** werden abgewiesen. Eine beliebige Seite kann auf
`127.0.0.1` schicken — sie kann aber keinen `Authorization`-Kopf setzen, ohne
vorher um Erlaubnis zu fragen, und die Schnittstelle erteilt keine. Zusätzlich
weist sie jede Anfrage ab, die sich durch `Origin` oder `Sec-Fetch-*` als aus
einem Browser kommend zu erkennen gibt.

Ein **verschlossenes Profil** ist auch über die Schnittstelle verschlossen. Sie
fragt bei jeder einzelnen Anfrage nach der Sammlung und bekommt dieselbe Antwort
wie das Fenster: solange kein Code eingegeben wurde, keine.

Wovor sie **nicht** schützt: vor einem bösartigen Programm, das ohnehin schon auf
Ihrem Mac läuft und unter Ihrem Konto arbeitet. Ein solches Programm kann die
Datenbank auch direkt lesen. Die Schnittstelle macht das nicht schlimmer — sie
macht es nur bequemer, und deshalb ist sie aus, bis Sie sie einschalten.

Geben Sie das Kennwort nur Programmen, denen Sie vertrauen. Es steht in
`schnittstelle.json` in Ihrem Datenordner, für andere Benutzer des Macs nicht
lesbar.

---

## Für ein Sprachmodell auf Ihrem Mac

Wer ein Sprachmodell lokal betreibt, kann es die Sammlung befragen lassen — „welche
Loks der Epoche III habe ich“, „wo liegt die BR 01“ —, ohne dass etwas den Mac
verlässt.

Dafür gibt es auf demselben Anschluss einen zweiten Weg, der das Protokoll spricht,
das Modellwirte erwarten (MCP, Streamable HTTP):

```
http://127.0.0.1:4711/mcp
```

Dieselbe Tür, dasselbe Kennwort. In den meisten Wirten trägt man beides so ein:

```json
{
  "mcpServers": {
    "eisenbahnverwaltung": {
      "url": "http://127.0.0.1:4711/mcp",
      "headers": { "Authorization": "Bearer IHR-KENNWORT" }
    }
  }
}
```

Die Eisenbahnverwaltung muss dabei laufen — sie hält die Sammlung offen, nicht der
Modellwirt.

### Werkzeuge statt Befehle

Über `/aufruf` gehen über hundert Befehle. Ein Modell bekommt stattdessen ein Dutzend
**Werkzeuge**, und das ist Absicht.

Ein Mensch, der eine missverständliche Beschriftung liest, klickt daneben und merkt
es. Ein Modell, das eine missverständliche Werkzeugbeschreibung liest, ruft das
falsche Werkzeug auf und schreibt anschließend selbstbewusst auf, was es angeblich
getan hat. Der Fehler kommt nicht als Fehler zurück, sondern als Behauptung.

Deshalb: wenige Werkzeuge, jedes mit einem Namen, den man nicht mit einem anderen
verwechselt, und einer Beschreibung in ganzen Sätzen. Und ein Testlauf, der die
Beschreibungen selbst prüft — dass sie ganze Sätze sind, dass sie kein Wort aus dem
Quelltext enthalten, dass jedes Eingabefeld erklärt ist und dass keine zwei Namen
einander zu ähnlich sind.

Zum Lesen: Sammlungen auflisten, Bestand überblicken, Modelle suchen, Modell ansehen,
Bestand auswerten, Züge auflisten, Wagen eines Zuges auflisten, Wartungen ansehen,
Ersatzteile ansehen, Werteliste ansehen.

Zum Ändern — nur mit ausdrücklichem Schreibrecht: ein neues Modell anlegen, die
Angaben eines Modells ändern.

**Mehr nicht.** Kein Werkzeug löscht, keines spielt eine Sicherung zurück, keines
fasst Profile an — auch mit Schreibrecht nicht. Und solange nur gelesen werden darf,
stehen die ändernden Werkzeuge gar nicht erst in der Liste: ein Modell, das ein
Werkzeug sieht, versucht es, scheitert, versucht es anders — und erzählt Ihnen am
Ende, Ihre Sammlung ließe sich nicht ändern.

---

## Wenn der Anschluss belegt ist

4711 ist die Voreinstellung. Sitzt dort schon ein anderes Programm, meldet die
Anwendung `EBV-API-0005`, und Sie können in denselben Einstellungen einen anderen
Anschluss zwischen 1024 und 65535 wählen.
