//! Der MCP-Weg: ein Sprachmodell auf dem eigenen Rechner (#376).
//!
//! Wer ein Modell lokal betreibt, soll es die Sammlung fragen können — „welche
//! Loks der Epoche III habe ich", „wo liegt die BR 01" —, ohne dass etwas den
//! Rechner verlässt.
//!
//! # Auf demselben Server, hinter demselben Schloss
//!
//! Kein zweiter Dienst und kein zweites Kennwort. `POST /mcp` liegt neben
//! `POST /aufruf` auf demselben Socket, und [`Zugang::darf`] entscheidet für
//! beide. Eine zweite Tür mit eigenem Schloss wäre die Sorte Bequemlichkeit,
//! nach der man in zwei Jahren feststellt, dass eines der beiden Schlösser nie
//! nachgezogen wurde.
//!
//! # Werkzeuge statt Befehle
//!
//! Die Schnittstelle reicht rund hundert Befehle durch. Hier stehen ein Dutzend
//! Werkzeuge, und das ist Absicht.
//!
//! Ein Mensch, der eine missverständliche Beschriftung liest, klickt daneben
//! und merkt es. Ein Modell, das eine missverständliche Werkzeugbeschreibung
//! liest, ruft das falsche Werkzeug auf und **schreibt anschließend
//! selbstbewusst auf, was es angeblich getan hat**. Der Fehler kommt nicht als
//! Fehler zurück, sondern als Behauptung.
//!
//! Also: wenige Werkzeuge, jedes mit einem Namen, den man nicht mit einem
//! anderen verwechselt, und einer Beschreibung in ganzen Sätzen ohne ein
//! einziges Wort aus dem Quelltext. Was ein Modell nicht sicher versteht,
//! bekommt es nicht.
//!
//! # Was es hier nicht gibt
//!
//! Nichts, was löscht, und nichts, was eine Sicherung zurückspielt — auch mit
//! Schreibrecht nicht. Ein Modell, das sich verrechnet, soll nichts angerichtet
//! haben, was nicht wieder herzuholen ist.
//!
//! Und mit „nur lesen" stehen die ändernden Werkzeuge **gar nicht erst in der
//! Liste**. Sie bloß abzuweisen wäre die schlechtere Wahl: ein Modell, das ein
//! Werkzeug sieht, versucht es, scheitert, versucht es anders — und erzählt dem
//! Nutzer am Ende, die Sammlung ließe sich nicht ändern.

use serde_json::{json, Value};

use eisenbahn_core::error::AppError;

use crate::server::{Umfang, Zugang};

/// Die Fassung des Protokolls, gegen die dieser Server gebaut ist.
pub const PROTOKOLL: &str = "2025-06-18";

/// Woher die Antwort kommt: ein Aufruf der Verteilung.
///
/// Als Funktion übergeben und nicht hier aufgerufen, damit die Strecken den
/// Weg prüfen können, ohne eine Sammlung dafür zu öffnen — und damit dieser
/// Baustein nichts über Datenbanken wissen muss.
pub type Ausfuehren<'a> = dyn Fn(&str, &Value) -> Result<Value, AppError> + 'a;

/// Ein Werkzeug, wie ein Modell es zu sehen bekommt.
struct Werkzeug {
    /// Der Name, den das Modell aufruft.
    name: &'static str,
    /// Der Befehl der Verteilung dahinter.
    befehl: &'static str,
    /// Ob es Daten verändert.
    aendert: bool,
    /// Ganze Sätze, ohne ein Wort aus dem Quelltext.
    beschreibung: &'static str,
    /// Das Eingabeschema als JSON.
    schema: fn() -> Value,
}

/// Die Felder eines Modells, so wie der Kern sie liest.
///
/// **Englische Bezeichner, deutsche Erklärungen.** Die Oberfläche zeigt deutsche
/// Beschriftungen, und die lassen sich sogar umbenennen; darunter heißen die
/// Felder `name`, `manufacturer`, `epoch`. Hier stand zuerst nur „als Paare aus
/// Feldname und Wert, etwa Bezeichnung, Hersteller" — ein Modell hätte
/// pflichtschuldig `{"bezeichnung": …}` geschickt, und der Kern hätte es
/// abgewiesen. Eine Beschreibung, die auf eine andere Benennung zeigt als die
/// geltende, ist schlimmer als keine.
///
/// Aufgeführt sind die Felder, nach denen üblicherweise gefragt wird — nicht
/// alle sechzig. Ein Modell, dem sechzig Felder vorgelegt werden, füllt welche
/// aus, nach denen niemand gefragt hat.
fn felder_beschreibung(anlegen: bool) -> Value {
    let einleitung = if anlegen {
        "Die Angaben zum neuen Modell. Nur „name“ ist Pflicht; alles andere ist freiwillig und sollte nur dastehen, wenn der Nutzer es genannt hat."
    } else {
        "Die zu ändernden Angaben. Felder, die Sie weglassen, bleiben unverändert — schicken Sie nur, was sich wirklich ändern soll."
    };

    json!({
        "type": "object",
        "description": einleitung,
        "properties": {
            "name": { "type": "string", "description": "Die Bezeichnung des Modells, etwa „Dampflok BR 01 118“." },
            "manufacturer": { "type": "string", "description": "Der Hersteller, etwa „Märklin“ oder „Roco“." },
            "article_number": { "type": "string", "description": "Die Artikelnummer des Herstellers." },
            "category": { "type": "string", "description": "Die Gattung im weiteren Sinn, etwa „Dampfloks“ oder „Personenwagen“." },
            "epoch": { "type": "string", "description": "Die Epoche des Vorbilds, üblicherweise als römische Zahl von I bis VI." },
            "scale": { "type": "string", "description": "Die Baugröße, etwa „H0“ oder „N“." },
            "railway_administration": { "type": "string", "description": "Die Bahnverwaltung des Vorbilds, etwa „DB“ oder „DR“." },
            "operating_number": { "type": "string", "description": "Die Betriebsnummer des Vorbilds." },
            "storage_location": { "type": "string", "description": "Wo das Stück aufbewahrt wird, etwa „Schrank 2, Schachtel 14“." },
            "condition": { "type": "string", "description": "Der Zustand, etwa „neuwertig“ oder „bespielt“." },
            "notes": { "type": "string", "description": "Freie Anmerkungen, die in kein anderes Feld passen." }
        },
        "required": if anlegen { json!(["name"]) } else { json!([]) },
    })
}

/// Die Sammlung, in der gearbeitet wird — ein Feld, das fast jedes Werkzeug hat.
fn sammlung_feld() -> Value {
    json!({
        "type": "integer",
        "description": "Die Nummer der Sammlung, in der gesucht werden soll. Wenn Sie sie nicht kennen, rufen Sie zuerst das Werkzeug für die Übersicht der Sammlungen auf."
    })
}

/// Alle Werkzeuge, in der Reihenfolge, in der sie einem Modell nützen.
///
/// Die Reihenfolge ist nicht gleichgültig: ein Modell liest die Liste von oben
/// und greift eher zum ersten Passenden. Deshalb steht die Übersicht vorn — sie
/// ist der Aufruf, mit dem fast jede Frage anfängt.
///
/// Die **Namen** sind mit derselben Sorgfalt gewählt. `modell_ansehen` und
/// `modell_anlegen` standen hier zuerst nebeneinander: zwei Buchstaben
/// auseinander, das eine liest, das andere legt an. Ein Modell, das danebengreift,
/// erzeugt einen Datensatz, wo es einen ansehen sollte — und berichtet dem
/// Nutzer, es habe nachgesehen. Der Test `kein_werkzeugname_ist_dem_anderen_zum_
/// verwechseln_aehnlich` hält den Abstand fest.
#[allow(clippy::too_many_lines)]
fn alle() -> Vec<Werkzeug> {
    vec![
        Werkzeug {
            name: "sammlungen_auflisten",
            befehl: "collection_list",
            aendert: false,
            beschreibung: "Nennt alle Sammlungen mit Namen und Nummer. Eine Sammlung ist ein abgetrennter Bestand — die meisten Menschen haben genau eine. Rufen Sie dieses Werkzeug zuerst auf, wenn Sie die Nummer einer Sammlung für einen anderen Aufruf brauchen.",
            schema: || json!({ "type": "object", "properties": {} }),
        },
        Werkzeug {
            name: "bestand_ueberblicken",
            befehl: "collection_summary",
            aendert: false,
            beschreibung: "Nennt die groben Zahlen des Bestands: wie viele Sammlungen es gibt, wie viele Modelle darin stehen und wie viele Züge zusammengestellt sind. Gut für die erste Frage „was habe ich überhaupt“, aber ohne Einzelheiten zu den Modellen.",
            schema: || json!({ "type": "object", "properties": {} }),
        },
        Werkzeug {
            name: "modelle_suchen",
            befehl: "item_search",
            aendert: false,
            beschreibung: "Sucht Modelle in einer Sammlung. Der Suchtext wird über Bezeichnung, Baureihe, Hersteller und Artikelnummer geprüft. Ohne Suchtext kommen alle Modelle zurück, der Reihe nach. Gibt Nummer, Bezeichnung und die wichtigsten Angaben je Modell zurück — für alles Weitere fragen Sie danach das einzelne Modell ab.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "collectionId": sammlung_feld(),
                        "text": {
                            "type": "string",
                            "description": "Wonach gesucht wird, etwa „BR 01“ oder „Märklin“. Lassen Sie das Feld weg, um alle Modelle der Sammlung zu bekommen."
                        },
                        "area": {
                            "type": "string",
                            "enum": ["Sammlung", "Suchliste", "Verkäufe"],
                            "description": "Auf welchen Bereich die Suche sich beschränken soll. Ohne Angabe wird überall gesucht — im vorhandenen Bestand ebenso wie in der Suchliste und den Verkäufen."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Wie viele Modelle höchstens zurückkommen sollen. Ohne Angabe kommen höchstens 50; verlangen Sie nicht mehr, als Sie wirklich lesen wollen."
                        }
                    },
                    "required": ["collectionId"]
                })
            },
        },
        Werkzeug {
            name: "modell_ansehen",
            befehl: "item_detail",
            aendert: false,
            beschreibung: "Gibt alles zurück, was zu einem einzelnen Modell bekannt ist: alle Felder, die hinterlegten Bilder und Unterlagen, die Wartungen und die Züge, in denen es fährt. Die Nummer des Modells bekommen Sie aus der Suche.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "integer",
                            "description": "Die Nummer des Modells, wie sie die Suche zurückgegeben hat."
                        }
                    },
                    "required": ["id"]
                })
            },
        },
        Werkzeug {
            name: "bestand_auswerten",
            befehl: "search_statistics",
            aendert: false,
            beschreibung: "Zählt den Bestand einer Sammlung nach Merkmalen aus: wie viele Modelle je Hersteller, je Epoche, je Spurweite und so fort, dazu die Summe der Anschaffungswerte. Für Fragen nach Verteilungen und Summen, nicht für einzelne Modelle.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "collectionId": sammlung_feld() },
                    "required": ["collectionId"]
                })
            },
        },
        Werkzeug {
            name: "zuege_auflisten",
            befehl: "train_list",
            aendert: false,
            beschreibung: "Nennt die Züge einer Sammlung. Ein Zug ist eine benannte Zusammenstellung mehrerer Modelle — etwa eine Lok mit ihren Wagen. Welche Modelle darin fahren, erfahren Sie über das Werkzeug für die Wagen eines Zuges.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "collectionId": sammlung_feld() },
                    "required": ["collectionId"]
                })
            },
        },
        Werkzeug {
            name: "zug_wagen_auflisten",
            befehl: "train_items",
            aendert: false,
            beschreibung: "Nennt die Modelle, die in einem bestimmten Zug fahren, in ihrer Reihenfolge. Die Nummer des Zuges bekommen Sie aus der Liste der Züge.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "integer",
                            "description": "Die Nummer des Zuges, wie sie die Liste der Züge zurückgegeben hat."
                        }
                    },
                    "required": ["id"]
                })
            },
        },
        Werkzeug {
            name: "wartungen_ansehen",
            befehl: "maintenance_intervals",
            aendert: false,
            beschreibung: "Nennt zu einem Modell, welche Arbeiten daran anstehen und wann sie zuletzt gemacht wurden — Reinigen, Ölen, Nachrüsten und was der Besitzer sonst eingerichtet hat.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "itemId": {
                            "type": "integer",
                            "description": "Die Nummer des Modells, dessen Wartungen Sie sehen wollen."
                        }
                    },
                    "required": ["itemId"]
                })
            },
        },
        Werkzeug {
            name: "ersatzteile_ansehen",
            befehl: "spare_part_stock",
            aendert: false,
            beschreibung: "Nennt die Ersatzteile, die für eine Sammlung vorgehalten werden, und wie viele davon noch da sind. Nützlich für die Frage, ob ein bestimmtes Teil noch im Haus ist.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": { "collectionId": sammlung_feld() },
                    "required": ["collectionId"]
                })
            },
        },
        Werkzeug {
            name: "werteliste_ansehen",
            befehl: "catalog_existing_values",
            aendert: false,
            beschreibung: "Nennt, welche Werte in einem bestimmten Feld tatsächlich vorkommen — etwa alle Hersteller oder alle Spurweiten, die im Bestand auftauchen. Fragen Sie das ab, bevor Sie nach einem Wert suchen, den es vielleicht so gar nicht gibt.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "collectionId": sammlung_feld(),
                        "field": {
                            "type": "string",
                            // Aus dem Kern und nicht abgeschrieben: welche Felder
                            // eine Werteliste haben, ändert sich mit der
                            // Anwendung, und eine Aufzählung von Hand hier wäre
                            // nach der nächsten Fassung falsch.
                            "enum": eisenbahn_core::services::catalog::CATALOGABLE_FIELDS,
                            "description": "Der Name des Feldes, dessen Werte Sie sehen wollen. Es sind die Bezeichner aus der Aufzählung — „manufacturer“ für den Hersteller, „epoch“ für die Epoche."
                        }
                    },
                    "required": ["collectionId", "field"]
                })
            },
        },
        // ------------------------------------------------------------------
        // Ab hier: nur mit ausdrücklichem Schreibrecht.
        // ------------------------------------------------------------------
        Werkzeug {
            name: "neues_modell_anlegen",
            befehl: "item_create",
            aendert: true,
            beschreibung: "Legt ein neues Modell in einer Sammlung an. Ändert die Sammlung des Besitzers — legen Sie nur an, worum Sie ausdrücklich gebeten wurden, und nennen Sie danach, was Sie angelegt haben.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "collectionId": sammlung_feld(),
                        "area": {
                            "type": "string",
                            "enum": ["Sammlung", "Suchliste", "Verkäufe"],
                            "description": "In welchen Bereich das Modell gehört. „Sammlung“ ist der vorhandene Bestand, „Suchliste“ sind Stücke, die der Nutzer noch sucht, „Verkäufe“ sind abgegebene oder zum Verkauf stehende. Im Zweifel „Sammlung“."
                        },
                        "fields": felder_beschreibung(true)
                    },
                    "required": ["collectionId", "area", "fields"]
                })
            },
        },
        Werkzeug {
            name: "modell_angaben_aendern",
            befehl: "item_update",
            aendert: true,
            beschreibung: "Ändert die Angaben eines vorhandenen Modells. Überschreibt, was dort steht — sehen Sie sich das Modell vorher an, damit Sie nichts überschreiben, was der Besitzer behalten wollte.",
            schema: || {
                json!({
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "integer",
                            "description": "Die Nummer des Modells, das geändert werden soll."
                        },
                        "fields": felder_beschreibung(false)
                    },
                    "required": ["id", "fields"]
                })
            },
        },
    ]
}

/// Ob ein Werkzeug Daten verändert.
#[must_use]
pub fn aendert(name: &str) -> bool {
    alle()
        .iter()
        .find(|werkzeug| werkzeug.name == name)
        .is_some_and(|werkzeug| werkzeug.aendert)
}

/// Der Befehl der Verteilung hinter einem Werkzeug.
#[must_use]
pub fn befehl_von(name: &str) -> Option<&'static str> {
    alle()
        .iter()
        .find(|werkzeug| werkzeug.name == name)
        .map(|werkzeug| werkzeug.befehl)
}

/// Beantwortet eine JSON-RPC-Anfrage nach MCP.
///
/// Der Zugang wird **hier** geprüft und nicht davor: dieser Baustein ist auch
/// dann noch dicht, wenn ihn jemand später von einer zweiten Stelle aufruft.
pub fn beantworten(
    zugang: &Zugang,
    kennwort: Option<&str>,
    anfrage: &Value,
    ausfuehren: &Ausfuehren<'_>,
) -> Value {
    let kennung = anfrage.get("id").cloned().unwrap_or(Value::Null);
    let verfahren = anfrage
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();

    // Erst der Zugang, dann alles Weitere — wie bei der Schnittstelle. Der
    // Aufruf mit einem Befehl, den es sicher gibt, prüft Kennwort und
    // Eingeschaltetsein, ohne dass hier schon ein Werkzeug bekannt sein muss.
    if let Err(fehler) = zugang.darf(kennwort, "app_info") {
        return fehlschlag(&kennung, -32001, &fehler);
    }

    match verfahren {
        "initialize" => antwort(
            &kennung,
            json!({
                "protocolVersion": PROTOKOLL,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": {
                    "name": "eisenbahnverwaltung",
                    "title": "Eisenbahnverwaltung",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                // Was ein Wirt dem Modell als Vorspann geben kann. Der letzte
                // Satz ist der wichtigste: ein Modell, das rät, ist hier
                // schädlicher als eines, das nachfragt.
                "instructions": "Diese Werkzeuge greifen auf die Modelleisenbahn-Sammlung des Nutzers auf seinem eigenen Rechner zu. Fangen Sie mit der Übersicht der Sammlungen an, wenn Sie eine Sammlungsnummer brauchen. Erfinden Sie keine Nummern und keine Feldnamen — fragen Sie stattdessen ab, was es gibt.",
            }),
        ),

        // Eine Mitteilung ohne Kennung erwartet keine Antwort. Ein Wirt, der
        // hier eine bekäme, meldete einen Protokollfehler.
        "notifications/initialized" => Value::Null,

        "tools/list" => {
            let sichtbar: Vec<Value> = alle()
                .iter()
                .filter(|werkzeug| !werkzeug.aendert || zugang.umfang == Umfang::LesenUndSchreiben)
                .map(|werkzeug| {
                    json!({
                        "name": werkzeug.name,
                        "description": werkzeug.beschreibung,
                        "inputSchema": (werkzeug.schema)(),
                    })
                })
                .collect();
            antwort(&kennung, json!({ "tools": sichtbar }))
        }

        "tools/call" => rufen(zugang, kennwort, &kennung, anfrage, ausfuehren),

        _ => antwort_fehler(
            &kennung,
            -32601,
            "Dieses Verfahren kennt die Eisenbahnverwaltung nicht.",
            None,
        ),
    }
}

/// Führt ein Werkzeug aus.
fn rufen(
    zugang: &Zugang,
    kennwort: Option<&str>,
    kennung: &Value,
    anfrage: &Value,
    ausfuehren: &Ausfuehren<'_>,
) -> Value {
    let name = anfrage
        .pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let Some(werkzeug) = alle().into_iter().find(|w| w.name == name) else {
        return antwort_fehler(
            kennung,
            -32602,
            "Dieses Werkzeug gibt es nicht. Rufen Sie die Liste der Werkzeuge ab.",
            None,
        );
    };

    // Noch einmal durch dieselbe Regel wie jeder andere Aufruf. Dass die Liste
    // ändernde Werkzeuge bei „nur lesen" ausblendet, ist eine Freundlichkeit
    // gegenüber dem Modell — die Sperre ist das hier.
    if let Err(fehler) = zugang.darf(kennwort, werkzeug.befehl) {
        return fehlschlag(kennung, -32002, &fehler);
    }

    let argumente = anfrage
        .pointer("/params/arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match ausfuehren(werkzeug.befehl, &uebersetzt(werkzeug.befehl, &argumente)) {
        Ok(wert) => {
            let text = serde_json::to_string_pretty(&wert)
                .unwrap_or_else(|_| "Die Antwort ließ sich nicht darstellen.".to_owned());
            antwort(
                kennung,
                json!({ "content": [{ "type": "text", "text": text }] }),
            )
        }
        Err(fehler) => fehlschlag(kennung, -32003, &fehler),
    }
}

/// Formt die Werkzeugargumente in das um, was die Verteilung erwartet.
///
/// Die meisten gehen unverändert durch. Zwei nicht: die Suche und die Auswertung
/// wollen ein zusammengesetztes Abfrageobjekt, und **das** einem Modell
/// hinzuschreiben wäre eine Einladung, sich Felder auszudenken. Ihm werden drei
/// schlichte Angaben angeboten, und hier wird daraus die Abfrage.
///
/// Der Preis ist diese Funktion; der Gewinn ist ein Werkzeug, das ein Modell
/// beim ersten Versuch richtig bedient. `werkzeuge_laufen_wirklich` prüft, dass
/// die Umformung passt — mit einer echten Sammlung, denn eine falsche Gestalt
/// fällt sonst erst beim Nutzer auf.
fn uebersetzt(befehl: &str, argumente: &Value) -> Value {
    match befehl {
        "item_search" | "search_statistics" => {
            let mut gebaut = json!({ "query": abfrage(argumente) });
            // **Immer eine Grenze** (#508). Ohne sie fiel `dispatch` auf `0`
            // zurück, und `SearchService::summaries` hängt bei `limit == 0 &&
            // offset == 0` gar kein LIMIT an — ein Modell, das ohne Angabe
            // fragte, bekam den ganzen Bestand. Bei zehntausend Datensätzen
            // sprengt das sein Kontextfenster, und der Nutzer sieht nur, dass
            // es nicht geht.
            //
            // Für die Oberfläche ist „ohne Grenze" richtig — sie holt alles und
            // virtualisiert. Für ein Modell ist es das Gegenteil, und die
            // Werkzeugbeschreibung sagte ohnehin schon, was hier jetzt steht.
            let grenze = argumente
                .get("limit")
                .and_then(Value::as_i64)
                .filter(|wert| *wert > 0)
                .unwrap_or(i64::from(VORGABE_GRENZE));
            if let Some(objekt) = gebaut.as_object_mut() {
                objekt.insert("limit".to_owned(), json!(grenze));
            }
            gebaut
        }
        _ => argumente.clone(),
    }
}

/// Wie viele Modelle `modelle_suchen` ohne Angabe höchstens liefert (#508).
///
/// Die Zahl steht **einmal** hier und wird von der Werkzeugbeschreibung
/// wörtlich genannt; ein Test hält beides zusammen. Eine Beschreibung, die eine
/// andere Menge verspricht als die, die kommt, ist bei einem Sprachmodell
/// derselbe Fehler wie eine falsche Werkzeugliste — es richtet sich danach.
///
/// Fünfzig, weil ein Modell diese Menge noch lesen kann und ein Mensch, der
/// über das Modell fragt, selten mehr auf einmal will. Wer mehr braucht, sagt
/// es: `limit` steht im Schema.
pub const VORGABE_GRENZE: u32 = 50;

/// Nur für Tests: dieselbe Umformung, von außen aufrufbar.
///
/// Die Umformung ist der Teil, an dem ein Modell scheitert oder nicht — sie
/// gehört geprüft, und dafür muss sie erreichbar sein.
#[doc(hidden)]
#[must_use]
pub fn uebersetzt_fuer_test(befehl: &str, argumente: &Value) -> Value {
    uebersetzt(befehl, argumente)
}

/// Die Abfrage, wie der Kern sie liest.
///
/// `filters` und `sort` stehen leer da und werden dem Modell nicht angeboten.
/// Beides ließe sich anbieten — und beides wäre eine Gestalt, die ein Modell
/// falsch rät, ohne dass es der Nutzer merkt: eine erfundene Filterbedingung
/// gibt kein leeres Ergebnis, sondern ein falsches.
fn abfrage(argumente: &Value) -> Value {
    json!({
        "collection_id": argumente.get("collectionId").and_then(Value::as_i64).unwrap_or(1),
        "area": argumente.get("area").and_then(Value::as_str),
        "text": argumente.get("text").and_then(Value::as_str),
        "filters": [],
        "sort": [],
    })
}

fn antwort(kennung: &Value, ergebnis: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": kennung, "result": ergebnis })
}

/// Ein Fehler mit **derselben Kennung, die auch im Fenster stünde**.
///
/// Das ist die Abnahme aus dem Auftrag, und sie hat einen praktischen Grund:
/// wenn der Nutzer sein Modell fragt, warum etwas nicht ging, soll die Antwort
/// dieselbe Kennung nennen wie die Fehlerkarte in der Anwendung. Sonst sucht er
/// nach zwei verschiedenen Dingen, die dasselbe sind.
fn fehlschlag(kennung: &Value, kode: i64, fehler: &AppError) -> Value {
    let sichtbar = fehler.to_user_error();
    antwort_fehler(
        kennung,
        kode,
        &format!("{} ({})", sichtbar.message, sichtbar.code),
        Some(serde_json::to_value(&sichtbar).unwrap_or(Value::Null)),
    )
}

fn antwort_fehler(kennung: &Value, kode: i64, meldung: &str, daten: Option<Value>) -> Value {
    let mut fehler = json!({ "code": kode, "message": meldung });
    if let Some(daten) = daten {
        if let Some(objekt) = fehler.as_object_mut() {
            objekt.insert("data".to_owned(), daten);
        }
    }
    json!({ "jsonrpc": "2.0", "id": kennung, "error": fehler })
}
