/// The fields of a record, in the order the form shows them.
///
/// Captions do not stand here: they come from the core, because the user can
/// change them. What stands here is how a field is entered and what it means.
struct FieldSpec: Identifiable, Equatable, Sendable {
    enum Kind: Sendable { case text, longText, number, money, year, date }

    let name: String
    let kind: Kind
    let help: String

    var id: String { name }
    var isNumeric: Bool { kind == .number || kind == .money || kind == .year }
}

struct FieldGroup: Identifiable, Equatable, Sendable {
    let title: String
    let fields: [FieldSpec]

    var id: String { title }
}

enum Fields {
    static let groups: [FieldGroup] = [
        FieldGroup(title: "Stammdaten", fields: [
            FieldSpec(name: "name", kind: .text, help: "Wie das Modell in Listen erscheint, zum Beispiel „BR 01 1102“."),
            FieldSpec(name: "inventory_number", kind: .text, help: "Ihre eigene Nummer für dieses Stück."),
            FieldSpec(name: "manufacturer", kind: .text, help: "Wer das Modell gebaut hat, zum Beispiel „Märklin“ oder „Roco“."),
            FieldSpec(name: "category", kind: .text, help: "Dampfloks, Dieselloks, Eloks, Triebwagen, Personenwagen, Güterwagen, Zubehör oder Zugsets."),
            FieldSpec(name: "article_number", kind: .text, help: "Bestellnummer des Herstellers."),
            FieldSpec(name: "catalog_name", kind: .text, help: "Name, unter dem der Hersteller das Modell im Katalog führt."),
            FieldSpec(name: "catalog_number", kind: .text, help: "Nummer im Katalog des Herstellers — oft eine andere als die Artikelnummer."),
            FieldSpec(name: "scale", kind: .text, help: "Baugröße des Modells, zum Beispiel H0, N oder Spur 1."),
            FieldSpec(name: "epoch", kind: .text, help: "Zeitabschnitt des Vorbilds, I bis VI."),
            FieldSpec(name: "condition", kind: .text, help: "Zustand des Stücks, von neuwertig bis bespielt."),
            FieldSpec(name: "last_seen_at", kind: .date, help: "Wann Sie dieses Stück zuletzt in der Hand hatten. Über „Als gesehen bestätigen“ trägt die Anwendung das heutige Datum ein."),
            FieldSpec(name: "presence", kind: .text, help: "Ob das Stück da ist: vorhanden, nicht auffindbar, verliehen. Bei der Inventur der wichtigste Vermerk."),
            FieldSpec(name: "storage_location", kind: .text, help: "Wo das Modell steht, zum Beispiel „Vitrine 2, Fach 3“."),
        ]),
        FieldGroup(title: "Vorbild", fields: [
            FieldSpec(name: "railway_administration", kind: .text, help: "Bahngesellschaft, zum Beispiel DB, DR oder SBB."),
            FieldSpec(name: "series", kind: .text, help: "Baureihe des Vorbilds, zum Beispiel „01“ oder „V 200“."),
            FieldSpec(name: "operating_number", kind: .text, help: "Betriebsnummer des Vorbilds, wie sie am Fahrzeug steht."),
            FieldSpec(name: "gattung", kind: .text, help: "Gattungszeichen des Vorbilds, zum Beispiel „Gbs“ oder „Bi“."),
            FieldSpec(name: "axle_arrangement", kind: .text, help: "Zum Beispiel „2’C1’“ oder „Bo’Bo’“."),
            FieldSpec(name: "year_built", kind: .year, help: "Baujahr des Vorbilds, nicht des Modells."),
            FieldSpec(name: "train_class", kind: .text, help: "Wagenklasse, zum Beispiel „2.“ oder „1./2.“."),
            FieldSpec(name: "color", kind: .text, help: "Farbgebung des Modells, zum Beispiel „grün“ oder „rot/beige“."),
        ]),
        FieldGroup(title: "Technik", fields: [
            FieldSpec(name: "drive_type", kind: .text, help: "Antrieb des Modells, zum Beispiel „Glockenankermotor“ oder „ohne Antrieb“."),
            FieldSpec(name: "power_system", kind: .text, help: "Gleichstrom, Wechselstrom oder Digital."),
            FieldSpec(name: "digital_system", kind: .text, help: "Digitalformat, zum Beispiel „mfx“, „DCC“ oder „analog“."),
            FieldSpec(name: "digital_address", kind: .text, help: "Eingestellte Adresse im Digitalbetrieb."),
            FieldSpec(name: "interface", kind: .text, help: "Schnittstelle für den Decoder, zum Beispiel NEM 652."),
            FieldSpec(name: "decoder_manufacturer", kind: .text, help: "Hersteller des verbauten Decoders, zum Beispiel ESU oder Zimo."),
            FieldSpec(name: "decoder_type", kind: .text, help: "Typenbezeichnung des Decoders, zum Beispiel LokPilot 5."),
            FieldSpec(name: "decoder_cvs", kind: .longText, help: "Welche CV-Werte von der Vorgabe abweichen — damit Sie nach einem Reset wieder dorthin zurückkommen. Zum Beispiel „CV3=8, CV4=12, CV29=34“."),
            FieldSpec(name: "coupling", kind: .text, help: "Art der Kupplung, zum Beispiel Kurzkupplung mit Kinematik."),
            FieldSpec(name: "geared", kind: .text, help: "Angetrieben oder nur mitlaufend."),
            FieldSpec(name: "operating_hours", kind: .number, help: "Wie lange das Modell insgesamt gelaufen ist. Die Werkstatt rechnet daraus aus, wie viele Stunden seit der letzten Wartung vergangen sind — ein Getriebe verschleißt nach Stunden, nicht nach Kalenderwochen."),
            FieldSpec(name: "traction_tires", kind: .text, help: "Ob Haftreifen vorhanden sind — sie entscheiden über die Zuglast."),
            FieldSpec(name: "sound", kind: .text, help: "Ob das Modell eine Geräuschelektronik hat."),
            FieldSpec(name: "smoke_generator", kind: .text, help: "Ob ein Rauchsatz eingebaut oder nachrüstbar ist."),
            FieldSpec(name: "interior_lighting", kind: .text, help: "Ob eine Innenbeleuchtung vorhanden oder nachrüstbar ist."),
            FieldSpec(name: "top_signal", kind: .text, help: "Ob das Modell ein Zugschlusssignal trägt."),
            FieldSpec(name: "spring_buffer", kind: .text, help: "Ob gefederte Puffer verbaut sind."),
            FieldSpec(name: "length_mm", kind: .number, help: "Länge über Puffer in Millimetern."),
            FieldSpec(name: "track_kind", kind: .text, help: "Bauform eines Gleises: Gerade, Bogen, Weiche links, Weiche rechts, Bogenweiche links, Bogenweiche rechts, Dreiwegweiche, Kreuzung, Doppelkreuzungsweiche, Prellbock oder Flexgleis. Mit Länge, Radius und Winkel steht es im Gleisplan bereit."),
            FieldSpec(name: "track_length_mm", kind: .number, help: "Länge des Gleisstücks in Millimetern — bei einer Weiche die des Stammgleises. Nicht zu verwechseln mit der Länge über Puffer darüber."),
            FieldSpec(name: "track_radius_mm", kind: .number, help: "Radius eines Bogens in Millimetern, zum Beispiel 437,5 für einen R2. Bei einer Weiche der Radius des Abzweigs."),
            FieldSpec(name: "track_angle_deg", kind: .number, help: "Bogenwinkel in Grad. Zwölf Stück zu 30° ergeben einen vollen Kreis."),
            FieldSpec(name: "weight_g", kind: .number, help: "Gewicht des Modells in Gramm."),
        ]),
        FieldGroup(title: "Ausführung", fields: [
            FieldSpec(name: "edition", kind: .text, help: "Auflage oder Serie, zum Beispiel „Insider-Modell 2019“."),
            FieldSpec(name: "limited_edition", kind: .text, help: "Ob es sich um eine limitierte Auflage handelt."),
            FieldSpec(name: "original_packaging", kind: .text, help: "Ob die Originalverpackung vorhanden ist — das beeinflusst den Sammlerwert deutlich."),
            FieldSpec(name: "played", kind: .text, help: "Ob das Modell gefahren wurde oder ungefahren ist."),
        ]),
        FieldGroup(title: "Beschreibung", fields: [
            FieldSpec(name: "model_description", kind: .longText, help: "Was das Modell ausmacht: Ausführung, Besonderheiten, Zurüstteile."),
            FieldSpec(name: "prototype_description", kind: .longText, help: "Was das Vorbild ausmacht: Einsatzgebiet, Geschichte, Verbleib."),
            FieldSpec(name: "notes", kind: .longText, help: "Platz für alles, was sonst nirgends passt."),
        ]),
        FieldGroup(title: "Preise", fields: [
            FieldSpec(name: "purchase_price", kind: .money, help: "Was Sie bezahlt haben."),
            FieldSpec(name: "sale_price", kind: .money, help: "Was Sie beim Verkauf erlöst haben oder erwarten."),
            FieldSpec(name: "collector_value", kind: .money, help: "Geschätzter heutiger Wert."),
            FieldSpec(name: "purchase_date", kind: .date, help: "Wann Sie das Modell gekauft haben."),
            FieldSpec(name: "seller", kind: .text, help: "Bei wem Sie es gekauft haben: Händler, Börse, Vorbesitzer."),
            FieldSpec(name: "sale_date", kind: .date, help: "Wann Sie es verkauft haben."),
            FieldSpec(name: "buyer", kind: .text, help: "An wen Sie es verkauft haben."),
            FieldSpec(name: "sale_status", kind: .text, help: "Wie weit der Verkauf gediehen ist: angeboten, reserviert, verkauft, bezahlt, versandt."),
            FieldSpec(name: "value_date", kind: .date, help: "Wann der Sammlerwert galt. Ohne Datum ist eine Zahl für die Versicherung wertlos — ein Ausdruck von heute und einer von 2019 sähen sonst gleich aus."),
            FieldSpec(name: "value_source", kind: .text, help: "Woher der Wert stammt: Katalog, Auktionsergebnis, Schätzung."),
            FieldSpec(name: "insurance_value", kind: .money, help: "Was der Ersatz kostet. Nicht dasselbe wie der Sammlerwert: der ist, was ein Sammler zahlen würde."),
        ]),
    ]

    static let all: [FieldSpec] = groups.flatMap(\.fields)

    static let filterable: [String] = [
        "category", "manufacturer", "gattung", "railway_administration", "epoch", "scale", "condition", "storage_location", "digital_system", "drive_type", "power_system", "series", "edition", "color", "original_packaging", "limited_edition", "played", "sound",
    ]

    static let sortable: [String] = [
        "name", "inventory_number", "manufacturer", "category", "gattung", "railway_administration", "epoch", "scale", "year_built", "condition", "storage_location", "purchase_price", "sale_price", "collector_value", "created_at", "updated_at",
    ]
}
