/// What „Hilfe“ says about each view, and the introduction of the first start.
struct ViewHelp {
    let summary: String
    let points: [String]
}

enum Help {
    static func about(_ view: ViewName) -> ViewHelp {
        switch view {
        case .record:
            ViewHelp(
                summary: "Der Arbeitsplatz: links die Treffer, in der Mitte der Datensatz, rechts seine Bilder und Dokumente.",
                points: [
                    "Die ersten sechs Registerkarten teilen die Felder auf. Mit der Tabulatortaste geht es von Feld zu Feld.",
                    "In der „Werkstatt“ stehen die Ersatzteile und alles, was Sie an dem Modell gemacht haben, mit Datum und Kosten. Unter „Züge“ sehen Sie, in welchen Zügen es fährt, und ordnen es dort zu.",
                    "Unter den Feldern steht, was hineingehört. Wer das nicht mehr braucht, blendet die Erläuterungen im Menü „Darstellung“ aus. Wo ein Katalog geführt wird, schlägt das Feld beim Tippen Einträge vor.",
                    "⌥↑ und ⌥↓ wechseln den Datensatz, ohne die Hand von der Tastatur zu nehmen.",
                    "Ungespeicherte Änderungen gehen nicht verloren: Wer den Datensatz verlässt oder die Anwendung beendet, wird gefragt. ⌘Z nimmt Schritt für Schritt zurück, auch über das Speichern hinweg.",
                ])
        case .list:
            ViewHelp(
                summary: "Dieselbe Treffermenge als Liste, für den Überblick über viele Datensätze.",
                points: [
                    "Ein Klick auf eine Spalte sortiert, ein Rechtsklick blendet Spalten ein und aus. Verschieben und verbreitern lassen sie sich mit der Maus. Ein Doppelklick öffnet den Datensatz.",
                    "Sortierung und Bereich gelten für alle Ansichten gleichzeitig — was Sie hier sehen, sehen Sie überall.",
                ])
        case .prices:
            ViewHelp(
                summary: "Kaufpreis, Verkaufspreis und Sammlerwert der Treffermenge, mit Summen.",
                points: [
                    "Summiert wird, was gefunden wurde — nicht die ganze Sammlung. Grenzen Sie erst ein, dann lesen Sie ab.",
                    "Datensätze ohne Preis werden als „ohne Angabe“ ausgewiesen und nicht als Null gerechnet.",
                ])
        case .catalogue:
            ViewHelp(
                summary: "Die Treffermenge als Bildübersicht.",
                points: [
                    "Modelle ohne Bild bekommen einen Platzhalter, damit die Übersicht nicht auseinanderfällt.",
                    "Ein Klick auf ein Bild wählt den Datensatz aus; alle anderen Ansichten springen mit.",
                ])
        case .dataSheet:
            ViewHelp(
                summary: "Ein Datensatz auf einer Seite, zum Lesen und zum Ausdrucken.",
                points: [
                    "Zeigt alle ausgefüllten Felder, das Hauptbild, die Ersatzteile und die Wartungen.",
                    "Leere Felder werden weggelassen, statt eine Seite mit Strichen zu füllen.",
                ])
        case .trains:
            ViewHelp(
                summary: "Züge und die Fahrzeuge, die zu ihnen gehören.",
                points: [
                    "Ein Fahrzeug kann in mehreren Zügen stehen — es wird zugeordnet, nicht kopiert.",
                    "Die Reihenfolge im Zug ist die Reihenfolge, in der die Fahrzeuge stehen.",
                ])
        case .layouts:
            ViewHelp(
                summary: "Was Sie verbaut haben, was bereitliegt und was noch fehlt.",
                points: [
                    "Eine Anlage sammelt Stücke mit einer Rolle: „verbaut“ liegt und ist angeschlossen, „vorgesehen“ ist da und gehört hierher, „fehlt noch“ ist die Einkaufsliste.",
                    "Dasselbe Stück kann in mehreren Anlagen stehen und in derselben Anlage zugleich verbaut und vorgesehen sein — zwölf Bögen im Kreis und vier in Reserve ist der Normalfall.",
                    "Eine Anlage zu entfernen kostet keine Modelle. Sie ordnet Ihre Stücke, sie besitzt sie nicht.",
                    "Unter „Gleisplan“ zeichnen Sie die Anlage. Ein Klick auf ein Gleis in der linken Spalte setzt es an das markierte offene Ende, den orangen Punkt mit dem Plus. Gezogen lässt es sich an jede Stelle legen; nahe an einem offenen Ende rastet es ein.",
                    "Die Maße der gängigen Gleissysteme sind hinterlegt. Gleise Ihrer Sammlung stehen unter „Aus meiner Sammlung“, sobald am Datensatz Bauform und Maße eingetragen sind; für alles andere gibt es „Eigene Maße …“.",
                    "Ziehen verschiebt, was zusammenhängt. Wer ein Gleis erst anklickt und dann zieht, löst es heraus. R dreht, S spiegelt, E springt zum nächsten offenen Ende, die Taste ⌫ entfernt.",
                    "„Lücke schließen“ sucht Gleise, die zwei offene Enden verbinden, und sagt dazu, wie genau sie passen. Reichen gerade und gebogene Gleise nicht, schlägt sie ein Flexgleis vor.",
                    "Unter „Prüfung“ steht, wo ein Gleis endet, wo zwei übereinanderliegen, wo eine Steigung zu steil ist und was über die Grundplatte ragt. Ein Klick zeigt die Stelle.",
                    "Unter „Teile“ steht, wie viele Gleise der Plan braucht, wie viele Sie haben und was fehlt. Das Fehlende geht mit einem Klick auf die Suchliste.",
                    "Jeder Schritt lässt sich mit ⌘Z zurücknehmen — auch „Plan leeren“ und das Einlesen eines Plans.",
                    "Gedruckt wird auf ein Blatt oder in einem Maßstab bis hin zur Originalgröße, auf mehrere Blätter zum Zusammenkleben. Maßgeblich ist der Balken unten links: Er ist genau so lang, wie an ihm steht.",
                ])
        case .statistics:
            ViewHelp(
                summary: "Wie sich Ihre Sammlung verteilt — und welcher Wert daran hängt.",
                points: [
                    "Gerechnet wird über die Treffermenge, nicht über die ganze Sammlung: wer filtert, wertet das Gefilterte aus.",
                    "Datensätze ohne Angabe stehen als eigene Gruppe da, damit die Anzahlen zur Trefferzahl aufgehen.",
                ])
        }
    }

    struct Part: Identifiable {
        let title: String
        let text: String
        var id: String { title }
    }

    static let introduction: [Part] = [
        Part(
            title: "Drei Bereiche für drei Absichten",
            text: "Was Ihnen gehört, steht in der Sammlung. Was Sie noch suchen, in der Suchliste. Was weggeht, in den Verkäufen. Ein Datensatz lässt sich zwischen den Bereichen verschieben oder kopieren."),
        Part(
            title: "Eine Treffermenge, acht Ansichten",
            text: "Suche, Bereich und Sortierung gelten für alle Ansichten gleichzeitig. Was Sie im Katalog sehen, sehen Sie auch in der Liste und in der Preistabelle."),
        Part(
            title: "Alles ohne Maus",
            text: "Mit ⌘K öffnet sich die Befehlspalette mit jedem Befehl der Anwendung. ⌘? zeigt die Hilfe zu der Ansicht, in der Sie gerade sind."),
        Part(
            title: "Nichts geht verloren",
            text: "Gelöschtes bleibt 30 Tage im Papierkorb. Vor jeder Umstellung legt die Anwendung eine Sicherung an, und Sie können jederzeit selbst eine anlegen oder zurückspielen. Bewahren Sie ab und zu eine Kopie außerhalb des Macs auf, etwa auf einem Stick. Klemmt doch einmal etwas, hilft „Wenn etwas klemmt“ in der Dokumentation weiter — jede Meldung dort mit dem, was zu tun ist."),
    ]
}
