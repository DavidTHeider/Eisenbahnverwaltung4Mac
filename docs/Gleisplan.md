# Einen Gleisplan zeichnen

Zu jeder Anlage gehört ein Gleisplan. Sie stecken ihn aus echten Gleisen zusammen; die
Anwendung rechnet nach, ob alles aufgeht, und sagt, was Sie noch brauchen.

![Gleisplan](bilder/gleisplan.png)

*Darstellung → Anlagen* (<kbd>⌘7</kbd>) → eine Anlage wählen oder anlegen →
**Gleisplan**.

## Anfangen

1. Links das **Gleissystem** wählen: Märklin C-Gleis, Märklin K-Gleis, Trix C-Gleis,
   Piko A-Gleis oder Minitrix — oder **Aus meiner Sammlung**. Dort erscheinen Gleise,
   bei deren Datensatz unter „Technik“ Bauform und Maße eingetragen sind.
2. Auf ein Gleis **klicken**: Es wird am markierten offenen Ende angesetzt. Das nächste
   schließt daran an.
3. Oder das Gleis **auf die Fläche ziehen**. In der Nähe eines offenen Endes rastet es
   ein; mit gehaltener <kbd>⌘</kbd>-Taste nicht.

Schneller geht es mit einer **Vorlage**: Kreis, Oval, Ausweichgleis, Abstellgleis oder
zweigleisige Strecke.

Für alles, was in keinem System steht, gibt es **Eigene Maße …**.

## Ändern

| | Taste |
|---|---|
| Drehen; ein angeschlossenes Gleis wenden | <kbd>R</kbd> |
| Spiegeln, etwa aus einer linken Weiche eine rechte | <kbd>S</kbd> |
| Zum nächsten offenen Ende | <kbd>E</kbd> |
| Verdoppeln | <kbd>⌘D</kbd> |
| Entfernen | <kbd>⌫</kbd> |
| Den ganzen Plan zeigen | <kbd>0</kbd> |
| Größer, kleiner | <kbd>+</kbd> <kbd>-</kbd> |
| Zurück, wieder vor | <kbd>⌘Z</kbd> <kbd>⇧⌘Z</kbd> |

Dieselben Befehle stehen im Menü **Gleisplan**. Mehrere Gleise markieren Sie mit
gehaltener Umschalttaste oder indem Sie einen Rahmen aufziehen.

**Austauschen gegen …** legt ein anderes Gleis an dieselbe Stelle; was daran hängt,
rückt nach.

Zurücknehmen lassen sich die letzten 50 Schritte je Anlage, auch noch nach einem
Neustart.

## Eine Lücke schließen

Fehlt am Ende ein Stück, sucht **Lücke schließen** bis zu vier Gleise des Systems, die
zwischen zwei offene Enden passen, oder ein Flexgleis. Sie sehen jeden Vorschlag im
Plan, bevor Sie ihn einsetzen.

## Höhen

Markieren Sie ein Gleis oder eine durchgehende Strecke und tragen Sie rechts die Höhe
am Anfang und am Ende ein. Die Steigung verteilt sich gleichmäßig. Bis 3 % fahren die
meisten Züge ohne Mühe.

## Was neben den Gleisen steht

Grundplatte, Bahnsteig, Gebäude, Tunnel, Straße, Fläche und Text. Mit einer
Grundplatte prüft die Anwendung auch, ob alle Gleise darauf liegen.

## Prüfen

Die Leiste rechts hat drei Teile: **Auswahl**, **Prüfung** und **Teile**. Die Prüfung
nennt

- offene Enden,
- kleine Lücken: zwei Enden, die sich fast treffen,
- Stufen zwischen zwei Gleisen,
- Strecken, die steiler sind als 3,5 %,
- Gleise, die sich überschneiden, ohne dass eine Kreuzung oder Brücke da ist,
- was über die Grundplatte ragt.

Ein Klick auf eine Meldung zeigt die Stelle.

## Was fehlt noch?

Unter **Teile** steht, wie viele Gleise jeder Art der Plan braucht, wie viele Sie haben
und was der Rest etwa kostet.

- **Fehlendes auf die Suchliste** legt für jedes fehlende Gleis einen Eintrag an.
- **In den Bestand übernehmen …** trägt die Gleise bei der Anlage ein, als gebaut oder
  als noch zu besorgen. Vorher sehen Sie, was sich ändert.

## Import und Export

| | |
|---|---|
| **Plan als Datei sichern …** | eine Datei `.ebvgleis`, die sich in eine andere Anlage oder auf einem anderen Mac einlesen lässt. Ihr Aufbau steht unter [Dateiformat](Gleisplan-Dateiformat.md). |
| **Als Zeichnung (SVG) sichern …** | zum Weiterbearbeiten in einem Zeichenprogramm |
| **Teileliste (CSV) sichern …** | für Numbers oder Excel |
| **Drucken** (<kbd>⌘P</kbd>) | auf ein Blatt oder in Originalgröße |

Einlesen **ersetzt** den vorhandenen Plan der Anlage, nach einer Rückfrage.

**Dateien anderer Gleisplanprogramme** liest die Anwendung nicht: SCARM, AnyRail und
WinTrack speichern in eigenen, nicht offengelegten Formaten.
