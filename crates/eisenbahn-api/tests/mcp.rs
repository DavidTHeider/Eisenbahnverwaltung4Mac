//! Der MCP-Server für ein Sprachmodell auf dem eigenen Rechner (#376).
//!
//! Zwei Sorten Zusagen werden hier geprüft, und die zweite ist die
//! ungewöhnliche.
//!
//! **Die Absicherung** ist dieselbe wie bei der Schnittstelle, und das ist der
//! Punkt: der MCP-Weg darf keine zweite Tür mit eigenem Schloss sein. Aus, bis
//! jemand einschaltet; Kennwort; nur lesen, bis jemand mehr erlaubt; und
//! nichts, was sich nicht rückgängig machen lässt.
//!
//! **Die Werkzeugbeschreibungen** sind das Neue. Ein Mensch, der eine
//! missverständliche Beschriftung liest, klickt daneben und merkt es. Ein
//! Modell, das eine missverständliche Werkzeugbeschreibung liest, ruft das
//! falsche Werkzeug auf und schreibt anschließend selbstbewusst auf, was es
//! angeblich getan hat. Deshalb steht hier ein Test, der die Beschreibungen
//! selbst prüft — nicht ihre Existenz, sondern ihre Verständlichkeit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Indizierung in JSON-Werten: in einem Test ist ein Absturz der Befund.
#![allow(clippy::indexing_slicing)]

use eisenbahn_api::mcp;
use eisenbahn_api::server::{Umfang, Zugang};
use serde_json::{json, Value};

/// Ruft den MCP-Weg auf, ohne Socket — wie `schnittstelle.rs` bei der Zugangsregel.
fn frage(zugang: &Zugang, verfahren: &str, parameter: Value) -> Value {
    mcp::beantworten(
        zugang,
        Some(&zugang.token),
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": verfahren,
            "params": parameter,
        }),
        &|_befehl, _argumente| Ok(json!({ "geprüft": true })),
    )
}

fn eingeschaltet(umfang: Umfang) -> Zugang {
    let mut zugang = Zugang::einschalten().unwrap();
    zugang.umfang = umfang;
    zugang
}

fn werkzeuge(antwort: &Value) -> Vec<Value> {
    antwort
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Die Absicherung ist dieselbe
// ---------------------------------------------------------------------------

#[test]
fn ab_werk_antwortet_der_mcp_weg_nicht() {
    let aus = Zugang::default();
    let antwort = mcp::beantworten(
        &aus,
        None,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        &|_, _| Ok(Value::Null),
    );
    assert!(antwort.get("error").is_some(), "{antwort}");
}

#[test]
fn ohne_kennwort_gibt_es_keine_werkzeugliste() {
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = mcp::beantworten(
        &zugang,
        None,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        &|_, _| Ok(Value::Null),
    );
    assert!(
        antwort.pointer("/result/tools").is_none(),
        "die Werkzeuge standen ohne Kennwort da: {antwort}"
    );
}

#[test]
fn nur_lesen_zeigt_keine_aendernden_werkzeuge() {
    // Nicht bloß abweisen — **gar nicht erst zeigen**. Ein Modell, das ein
    // Werkzeug in der Liste sieht, versucht es, scheitert, versucht es anders,
    // und erzählt dem Nutzer am Ende, die Sammlung ließe sich nicht ändern.
    // Eine Liste, die zur Berechtigung passt, erspart die ganze Schleife.
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = frage(&zugang, "tools/list", json!({}));

    let liste = werkzeuge(&antwort);
    assert!(!liste.is_empty(), "keine Werkzeuge: {antwort}");

    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        assert!(
            !mcp::aendert(name),
            "„{name}“ ändert Daten, steht aber in der Liste für „nur lesen“"
        );
    }
}

#[test]
fn mit_schreibrecht_kommen_aendernde_werkzeuge_dazu() {
    let lesend = werkzeuge(&frage(
        &eingeschaltet(Umfang::NurLesen),
        "tools/list",
        json!({}),
    ))
    .len();
    let beides = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ))
    .len();

    assert!(
        beides > lesend,
        "mit Schreibrecht kamen keine Werkzeuge dazu ({lesend} gegen {beides})"
    );
}

#[test]
fn ein_aenderndes_werkzeug_scheitert_mit_nur_lesen() {
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = frage(
        &zugang,
        "tools/call",
        json!({ "name": "neues_modell_anlegen", "arguments": {} }),
    );

    let text = antwort.to_string();
    assert!(antwort.get("error").is_some(), "{antwort}");
    // Mit einer Meldung, die ein Modell dem Nutzer weitergeben kann — und mit
    // der Kennung, die auch im Fenster stünde.
    assert!(text.contains("EBV-API-0003"), "{antwort}");
    assert!(text.contains("nur lesen"), "{antwort}");
}

#[test]
fn es_gibt_kein_werkzeug_das_endgueltig_loescht() {
    // Auch mit Schreibrecht. Was nicht rückgängig zu machen ist, macht der
    // Mensch — ein Modell, das sich verrechnet, soll nichts angerichtet haben,
    // was nicht aus dem Papierkorb zurückkommt.
    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));

    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        let befehl = mcp::befehl_von(name).unwrap_or_default();

        assert!(
            !eisenbahn_api::server::NIE.contains(&befehl),
            "„{name}“ führt auf „{befehl}“, und der geht nie über die Schnittstelle"
        );
        for verboten in ["purge", "delete", "restore", "remove", "trash"] {
            assert!(
                !befehl.contains(verboten),
                "„{name}“ führt auf „{befehl}“ — das löscht oder spielt zurück"
            );
        }
    }
}

#[test]
fn jedes_werkzeug_fuehrt_auf_einen_befehl_den_es_gibt() {
    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));

    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        let befehl = mcp::befehl_von(name).unwrap_or_default();
        assert!(
            eisenbahn_api::BEFEHLE.contains(&befehl),
            "„{name}“ führt auf „{befehl}“, den die Verteilung nicht kennt"
        );
    }
}

// ---------------------------------------------------------------------------
// Die Beschreibungen
// ---------------------------------------------------------------------------

#[test]
fn jedes_werkzeug_erklaert_sich_ohne_kenntnis_des_codes() {
    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));

    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        let beschreibung = werkzeug["description"].as_str().unwrap_or_default();

        assert!(
            beschreibung.len() >= 40,
            "„{name}“ hat nur {} Zeichen Beschreibung — zu wenig, um sie richtig zu verstehen",
            beschreibung.len()
        );
        assert!(
            beschreibung.ends_with('.'),
            "„{name}“: die Beschreibung ist kein ganzer Satz"
        );

        // Keine Namen aus dem Code. Ein Modell, dem „ruft `item_search` auf"
        // gesagt wird, weiß nichts, was ihm bei der Entscheidung hilft — und
        // es fängt an, sich Befehlsnamen auszudenken, die es nie gab.
        for verraten in [
            "item_",
            "collection_",
            "catalog_",
            "()",
            "dispatch",
            "SearchQuery",
        ] {
            assert!(
                !beschreibung.contains(verraten),
                "„{name}“ nennt „{verraten}“ in der Beschreibung — das ist Code, kein Satz"
            );
        }

        // Und ein Bezeichner, den ein Modell nicht mit einem anderen verwechselt.
        assert!(
            name.chars().all(|z| z.is_ascii_lowercase() || z == '_'),
            "„{name}“ ist kein schlichter Bezeichner"
        );
    }
}

#[test]
fn jedes_werkzeug_sagt_welche_angaben_es_braucht() {
    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));

    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        let schema = &werkzeug["inputSchema"];

        assert_eq!(schema["type"], "object", "„{name}“ hat kein Eingabeschema");

        // Jedes Feld erklärt sich. Ein `id` ohne Satz daneben ist die Einladung,
        // irgendeine Zahl einzusetzen.
        if let Some(felder) = schema["properties"].as_object() {
            for (feld, gestalt) in felder {
                let text = gestalt["description"].as_str().unwrap_or_default();
                assert!(
                    text.len() >= 15,
                    "„{name}“: das Feld „{feld}“ ist nicht erklärt"
                );
            }
        }
    }
}

#[test]
fn kein_werkzeugname_ist_dem_anderen_zum_verwechseln_aehnlich() {
    // Zwei Werkzeuge, die sich in einem Buchstaben unterscheiden, sind für ein
    // Modell dasselbe Werkzeug.
    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));
    let namen: Vec<&str> = liste.iter().filter_map(|w| w["name"].as_str()).collect();

    for (nummer, eins) in namen.iter().enumerate() {
        for zwei in namen.iter().skip(nummer + 1) {
            assert_ne!(eins, zwei, "„{eins}“ steht zweimal in der Liste");
            assert!(
                abstand(eins, zwei) > 2,
                "„{eins}“ und „{zwei}“ sind zu ähnlich, um sie auseinanderzuhalten"
            );
        }
    }
}

/// Wie viele Änderungen zwei Wörter auseinanderliegen (Levenshtein).
fn abstand(links: &str, rechts: &str) -> usize {
    let a: Vec<char> = links.chars().collect();
    let b: Vec<char> = rechts.chars().collect();
    let mut vorige: Vec<usize> = (0..=b.len()).collect();

    for (i, zeichen_a) in a.iter().enumerate() {
        let mut jetzige = vec![i + 1];
        for (j, zeichen_b) in b.iter().enumerate() {
            let kosten = usize::from(zeichen_a != zeichen_b);
            let wert = (jetzige[j] + 1)
                .min(vorige[j + 1] + 1)
                .min(vorige[j] + kosten);
            jetzige.push(wert);
        }
        vorige = jetzige;
    }
    vorige[b.len()]
}

// ---------------------------------------------------------------------------
// Das Protokoll
// ---------------------------------------------------------------------------

#[test]
fn er_stellt_sich_vor() {
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = frage(
        &zugang,
        "initialize",
        json!({"protocolVersion": "2025-06-18"}),
    );

    assert_eq!(antwort["jsonrpc"], "2.0");
    assert!(
        antwort.pointer("/result/serverInfo/name").is_some(),
        "{antwort}"
    );
    assert!(
        antwort.pointer("/result/capabilities/tools").is_some(),
        "{antwort}"
    );
}

#[test]
fn ein_unbekanntes_verfahren_kommt_als_fehler_zurueck_und_nicht_als_stille() {
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = frage(&zugang, "gibt/es/nicht", json!({}));

    assert_eq!(antwort["error"]["code"], -32601, "{antwort}");
    assert_eq!(antwort["id"], 1);
}

#[test]
fn ein_fehler_traegt_dieselbe_kennung_wie_im_fenster() {
    // Die Abnahme aus dem Auftrag: „Gegeben einen Fehler, dann trägt er
    // dieselbe Fehlerkennung wie die Oberfläche."
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = mcp::beantworten(
        &zugang,
        Some(&zugang.token),
        &json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": "modell_ansehen", "arguments": { "id": 999 } },
        }),
        &|_befehl, _argumente| {
            Err(eisenbahn_core::error::AppError::new(
                &eisenbahn_core::error::catalog::ITEM_NOT_FOUND,
            ))
        },
    );

    let text = antwort.to_string();
    assert!(text.contains("EBV-ITEM-"), "{antwort}");
    assert_eq!(antwort["id"], 7);
}

#[test]
fn ein_werkzeug_gibt_seine_antwort_als_inhalt_zurueck() {
    let zugang = eingeschaltet(Umfang::NurLesen);
    let antwort = frage(
        &zugang,
        "tools/call",
        json!({ "name": "sammlungen_auflisten", "arguments": {} }),
    );

    // MCP verlangt `content` mit Einträgen; ein blankes JSON im `result`
    // versteht kein Wirt.
    let inhalt = antwort
        .pointer("/result/content")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("kein content: {antwort}"));
    assert_eq!(inhalt[0]["type"], "text");
    assert!(inhalt[0]["text"]
        .as_str()
        .unwrap_or_default()
        .contains("geprüft"));
}

// ---------------------------------------------------------------------------
// Und jetzt wirklich
// ---------------------------------------------------------------------------

/// Jedes lesende Werkzeug einmal gegen eine echte Sammlung.
///
/// Die Tests darüber ersetzen die Ausführung durch eine Attrappe — sie prüfen
/// die Regeln, nicht die Gestalt der Argumente. Genau da liegt aber der Fehler,
/// den niemand sieht: ein Werkzeug, das `collectionId` weiterreicht, wo der Kern
/// ein zusammengesetztes Abfrageobjekt erwartet, listet sich tadellos auf und
/// scheitert erst beim Nutzer.
#[test]
fn werkzeuge_laufen_wirklich() {
    let ordner = std::env::temp_dir().join(format!("ebv-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&ordner).unwrap();
    let db = std::sync::Arc::new(
        eisenbahn_core::db::Database::open(&ordner.join("mcp.db")).expect("Sammlung"),
    );

    // Eine Sammlung, damit die Aufrufe etwas zu tun haben.
    let host = eisenbahn_api::Kontext {
        db,
        data_dir: ordner.clone(),
    };
    eisenbahn_api::dispatch(&host, "workspace", &json!({})).expect("Arbeitsbereich");

    // Ein Modell und ein Zug, damit die Aufrufe auf etwas treffen. Ohne sie
    // käme „nicht gefunden" zurück — ein Sachfehler, der nichts über die
    // Gestalt der Argumente aussagt, und der Test prüfte nichts.
    let angelegt = eisenbahn_api::dispatch(
        &host,
        "item_create",
        &json!({
            "collectionId": 1,
            "area": "Sammlung",
            "fields": { "name": "BR 01 für die Strecke" },
        }),
    )
    .expect("Modell anlegen");
    let modell = angelegt["id"].as_i64().unwrap_or(1);

    let zug = eisenbahn_api::dispatch(
        &host,
        "train_create",
        &json!({ "collectionId": 1, "name": "Prüfzug" }),
    )
    .ok()
    .and_then(|wert| wert["id"].as_i64())
    .unwrap_or(1);

    let zugang = eingeschaltet(Umfang::LesenUndSchreiben);
    let ausfuehren =
        |befehl: &str, argumente: &Value| eisenbahn_api::dispatch(&host, befehl, argumente);

    let liste = werkzeuge(&mcp::beantworten(
        &zugang,
        Some(&zugang.token),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        &ausfuehren,
    ));
    assert!(!liste.is_empty());

    // Für jedes lesende Werkzeug: die Pflichtfelder mit brauchbaren Werten
    // besetzen und einmal aufrufen. Erwartet wird kein bestimmtes Ergebnis —
    // erwartet wird, dass die Gestalt stimmt.
    for werkzeug in &liste {
        let name = werkzeug["name"].as_str().unwrap_or_default();
        if mcp::aendert(name) {
            continue;
        }

        let mut argumente = serde_json::Map::new();
        if let Some(pflicht) = werkzeug["inputSchema"]["required"].as_array() {
            for feld in pflicht {
                let feld = feld.as_str().unwrap_or_default();
                let gestalt = &werkzeug["inputSchema"]["properties"][feld]["type"];
                // Die Nummern kommen aus dem, was gerade angelegt wurde, und
                // sind nicht geraten: eine geratene Nummer gäbe „nicht
                // gefunden", und das sähe aus wie ein Befund.
                let wert = match (feld, gestalt.as_str().unwrap_or_default()) {
                    ("id", _) if name.contains("zug") => json!(zug),
                    ("id" | "itemId", _) => json!(modell),
                    ("collectionId", _) => json!(1),
                    ("field", _) => json!("manufacturer"),
                    ("area", _) => json!("Sammlung"),
                    (_, "integer") => json!(1),
                    _ => json!(""),
                };
                argumente.insert(feld.to_owned(), wert);
            }
        }

        let antwort = mcp::beantworten(
            &zugang,
            Some(&zugang.token),
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": name, "arguments": Value::Object(argumente) },
            }),
            &ausfuehren,
        );

        assert!(
            antwort.get("error").is_none(),
            "„{name}“ scheiterte gegen eine echte Sammlung: {antwort}"
        );
    }

    let _ = std::fs::remove_dir_all(&ordner);
}

/// Ohne `limit` kommt eine überschaubare Menge — so, wie es dasteht (#508).
///
/// Die Werkzeugbeschreibung sagt: „Ohne Angabe kommt eine überschaubare Menge."
/// Sie sagte damit das Gegenteil dessen, was geschah: `uebersetzt` setzte
/// `limit` nur, wenn das Modell es mitschickte, `dispatch` fiel auf `0` zurück,
/// und `SearchService::summaries` hängt bei `limit == 0 && offset == 0` **gar
/// kein LIMIT** an. Ein Modell, das ohne Grenze fragt, bekam den ganzen Bestand.
///
/// Bei zehntausend Datensätzen ist das ein Antwortpaket, das das Kontextfenster
/// des fragenden Modells sprengt — und der Nutzer sieht nur, dass „es nicht
/// geht". Ein Modell hat dabei keinen Anlass, selbst eine Grenze zu setzen: es
/// liest die Beschreibung und glaubt ihr.
#[test]
fn modelle_suchen_bringt_ohne_grenze_eine_ueberschaubare_menge() {
    let uebersetzt = eisenbahn_api::mcp::uebersetzt_fuer_test(
        "item_search",
        &serde_json::json!({ "collectionId": 1 }),
    );

    let grenze = uebersetzt
        .get("limit")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);

    assert_eq!(
        grenze,
        i64::from(eisenbahn_api::mcp::VORGABE_GRENZE),
        "Ohne `limit` muss die Vorgabe greifen — sonst kommt der ganze Bestand"
    );
}

/// Und die Zahl in der Beschreibung ist die Zahl im Code.
///
/// Eine Werkzeugbeschreibung, die eine andere Menge nennt als die, die kommt,
/// ist bei einem Sprachmodell derselbe Fehler wie eine falsche Werkzeugliste:
/// es richtet sich danach.
#[test]
fn die_beschreibung_nennt_dieselbe_zahl_wie_der_code() {
    let quelle = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mcp.rs"),
    )
    .expect("mcp.rs ist lesbar");

    let zahl = eisenbahn_api::mcp::VORGABE_GRENZE.to_string();
    assert!(
        quelle.contains(&format!("Ohne Angabe kommen höchstens {zahl}")),
        "Die Beschreibung von `modelle_suchen` muss die Vorgabe {zahl} nennen"
    );
}

/// `docs/Schnittstelle.md:194-200` spiegelt die Werkzeugliste von Hand, in
/// eigenen Worten für ein menschliches Publikum (#506).
///
/// Ein voller Textvergleich wäre hier das falsche Werkzeug — das Dokument
/// erzählt bewusst in ganzen Sätzen, nicht in Bezeichnern. Was sich halten
/// lässt, ist die Zuordnung selbst: zu jedem echten Werkzeugnamen gehört eine
/// Formulierung im Dokument, von Hand gepflegt. Verschwindet ein Werkzeug, wird
/// umbenannt oder kommt ein neues dazu, ohne dass hier jemand nachzieht,
/// schlägt entweder die Suche im Dokument fehl oder die Zählung am Ende.
#[test]
fn die_werkzeugliste_im_dokument_stimmt_mit_dem_code() {
    let beschriftung: std::collections::HashMap<&str, &str> = [
        ("sammlungen_auflisten", "Sammlungen auflisten"),
        ("bestand_ueberblicken", "Bestand überblicken"),
        ("modelle_suchen", "Modelle suchen"),
        ("modell_ansehen", "Modell ansehen"),
        ("bestand_auswerten", "Bestand auswerten"),
        ("zuege_auflisten", "Züge auflisten"),
        ("zug_wagen_auflisten", "Wagen eines Zuges auflisten"),
        ("wartungen_ansehen", "Wartungen ansehen"),
        ("ersatzteile_ansehen", "Ersatzteile ansehen"),
        ("werteliste_ansehen", "Werteliste ansehen"),
        ("neues_modell_anlegen", "ein neues Modell anlegen"),
        ("modell_angaben_aendern", "die Angaben eines Modells ändern"),
    ]
    .into_iter()
    .collect();

    let liste = werkzeuge(&frage(
        &eingeschaltet(Umfang::LesenUndSchreiben),
        "tools/list",
        json!({}),
    ));
    let namen: Vec<&str> = liste.iter().filter_map(|w| w["name"].as_str()).collect();
    assert!(!namen.is_empty(), "keine Werkzeuge geliefert: {liste:?}");

    let doku_roh = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/Schnittstelle.md"),
    )
    .expect("docs/Schnittstelle.md muss lesbar sein");
    // Markdown bricht lange Aufzählungen um („die\nAngaben eines Modells
    // ändern."); ohne diese Glättung fände eine Formulierung, die genau auf
    // so einen Umbruch trifft, sich selbst nicht.
    let doku = doku_roh.split_whitespace().collect::<Vec<_>>().join(" ");

    let mut abweichungen: Vec<String> = Vec::new();
    for name in &namen {
        match beschriftung.get(name) {
            Some(phrase) if doku.contains(phrase) => {}
            Some(phrase) => abweichungen.push(format!(
                "„{name}“ (erwartet die Formulierung „{phrase}“) steht nicht in \
                 docs/Schnittstelle.md"
            )),
            None => abweichungen.push(format!(
                "„{name}“ ist neu und hat noch keine Zuordnung in diesem Test"
            )),
        }
    }
    assert!(
        abweichungen.is_empty(),
        "docs/Schnittstelle.md und crates/eisenbahn-api/src/mcp.rs laufen \
         auseinander:\n  {}",
        abweichungen.join("\n  ")
    );

    assert_eq!(
        namen.len(),
        beschriftung.len(),
        "die Zuordnung in diesem Test kennt eine andere Anzahl Werkzeuge \
         ({}) als der Code liefert ({}) — vermutlich wurde eines entfernt, \
         ohne die Zuordnung zu kürzen",
        beschriftung.len(),
        namen.len()
    );
}

/// Die Werkzeugbeschreibung verspricht: „Felder, die Sie weglassen, bleiben
/// unverändert." Bis 1.5.2 leerte jeder Aufruf alles, was nicht dabeistand —
/// Kaufpreis, Bemerkungen, Lagerort, sechzig Felder (#593).
#[test]
fn eine_aenderung_laesst_stehen_was_nicht_genannt_wurde() {
    let ordner = std::env::temp_dir().join(format!("ebv-mcp-teil-{}", std::process::id()));
    std::fs::create_dir_all(&ordner).unwrap();
    let db = std::sync::Arc::new(
        eisenbahn_core::db::Database::open(&ordner.join("mcp.db")).expect("Sammlung"),
    );
    let host = eisenbahn_api::Kontext {
        db,
        data_dir: ordner.clone(),
    };
    let ruf = |befehl: &str, argumente: Value| eisenbahn_api::dispatch(&host, befehl, &argumente);
    ruf("workspace", json!({})).unwrap();
    let id = ruf(
        "item_create",
        json!({"collectionId": 1, "area": "Sammlung", "fields": {
            "name": "BR 01", "notes": "von Opa", "purchase_price": 249.9, "color": "schwarz"
        }}),
    )
    .unwrap()["id"]
        .clone();

    let zugang = eingeschaltet(Umfang::LesenUndSchreiben);
    let antwort = mcp::beantworten(
        &zugang,
        Some(&zugang.token),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": "modell_angaben_aendern",
            "arguments": {"id": id, "fields": {"storage_location": "Schrank 2", "color": null}}
        }}),
        &|befehl, argumente| eisenbahn_api::dispatch(&host, befehl, argumente),
    );
    assert!(antwort.get("error").is_none(), "{antwort}");

    let item = ruf("item_detail", json!({"id": id})).unwrap()["item"].clone();
    assert_eq!(item["name"], "BR 01");
    assert_eq!(item["storage_location"], "Schrank 2");
    assert_eq!(item["notes"], "von Opa");
    assert_eq!(item["purchase_price"], 249.9);
    // Ausdrücklich geleert ist etwas anderes als weggelassen.
    assert_eq!(item["color"], Value::Null);
    let _ = std::fs::remove_dir_all(&ordner);
}
