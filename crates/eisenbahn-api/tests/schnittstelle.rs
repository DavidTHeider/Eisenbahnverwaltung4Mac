//! Die lokale Schnittstelle — und die Zusagen, die sie halten muss (#375).
//!
//! Diese Datei prüft nicht, ob die Schnittstelle *funktioniert*. Das tut die
//! Verteilung, und die ist dieselbe wie für die Oberfläche. Geprüft wird, was
//! sie **nicht** tut: nicht lauschen, solange niemand sie eingeschaltet hat,
//! nicht über Loopback hinaus, nicht ohne Kennwort, und nicht schreiben, wenn
//! nur Lesen erlaubt ist.
//!
//! Z-9 sagt: „Die Anwendung baut ohne ausdrückliche Nutzeraktion keine
//! Netzwerkverbindung auf." Ein Server, der lauscht, ist etwas anderes als ein
//! Client, der hinausgeht — aber er ist Netzwerk, und deshalb steht jede dieser
//! Zusagen hier als Prüfung und nicht als Absicht.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_api::server::{schreibt, Umfang, Zugang, NIE};

// --- Ab Werk aus ------------------------------------------------------------

#[test]
fn ab_werk_ist_die_schnittstelle_aus() {
    // Das Einschalten **ist** die ausdrückliche Nutzeraktion, die Z-9 verlangt.
    // Eine Voreinstellung „an" wäre die Zusage gebrochen, bevor jemand sie
    // gelesen hat.
    let zugang = Zugang::default();

    assert!(!zugang.eingeschaltet);
    assert!(
        zugang.token.is_empty(),
        "Ohne Einschalten gibt es kein Kennwort"
    );
    assert_eq!(zugang.umfang, Umfang::NurLesen);
}

#[test]
fn die_voreinstellung_nach_dem_einschalten_ist_nur_lesen() {
    // Wer eine Drittanwendung anschließt, will meist lesen. Schreiben ist die
    // Ausnahme und muss eine Entscheidung sein, kein Nebeneffekt.
    let zugang = Zugang::einschalten().unwrap();

    assert!(zugang.eingeschaltet);
    assert_eq!(zugang.umfang, Umfang::NurLesen);
}

// --- Das Kennwort -----------------------------------------------------------

#[test]
fn das_kennwort_ist_lang_genug_und_jedes_mal_ein_anderes() {
    let eins = Zugang::einschalten().unwrap();
    let zwei = Zugang::einschalten().unwrap();

    assert!(
        eins.token.len() >= 32,
        "Das Kennwort ist nur {} Zeichen lang",
        eins.token.len()
    );
    assert_ne!(eins.token, zwei.token, "Zwei Kennwörter sind gleich");
}

#[test]
fn ohne_kennwort_gibt_es_keine_antwort() {
    let zugang = Zugang::einschalten().unwrap();

    assert!(zugang.darf(None, "item_detail").is_err());
    assert!(zugang.darf(Some(""), "item_detail").is_err());
}

#[test]
fn ein_falsches_kennwort_verraet_nicht_wie_falsch_es_war() {
    // Weder über den Text noch über die Zeit: eine Ablehnung, die bei „fast
    // richtig" länger braucht, ist ein Wegweiser.
    let zugang = Zugang::einschalten().unwrap();

    // Ein Zeichen anders — und zwar sicher anders. Hier stand `…x`, und wenn
    // das Kennwort zufällig auf `x` endete, war das „fast richtige" das
    // richtige: der Test schlug dann ohne Grund fehl, etwa jedes
    // vierundfünfzigste Mal. Ein Sicherheitstest, der grundlos fehlschlägt,
    // wird abgeschaltet statt gelesen.
    let letztes = zugang.token.chars().last().unwrap_or('a');
    let anders = if letztes == 'x' { 'y' } else { 'x' };
    let fast = format!("{}{anders}", &zugang.token[..zugang.token.len() - 1]);
    assert_ne!(fast, zugang.token);

    let a = zugang
        .darf(Some("völlig falsch"), "item_detail")
        .unwrap_err();
    let b = zugang.darf(Some(&fast), "item_detail").unwrap_err();

    assert_eq!(a.code(), b.code(), "Zwei Ablehnungen, zwei Meldungen");
}

#[test]
fn ein_neues_kennwort_macht_das_alte_ungueltig() {
    // Wer sein Kennwort weitergegeben hat und es zurücknehmen will, muss das
    // können, ohne die Schnittstelle abzuschalten.
    let mut zugang = Zugang::einschalten().unwrap();
    let alt = zugang.token.clone();

    zugang.neues_kennwort().unwrap();

    assert_ne!(zugang.token, alt);
    assert!(zugang.darf(Some(&alt), "item_detail").is_err());
    assert!(zugang
        .darf(Some(&zugang.token.clone()), "item_detail")
        .is_ok());
}

// --- Der Umfang -------------------------------------------------------------

#[test]
fn nur_lesen_heisst_nicht_schreiben() {
    let zugang = Zugang::einschalten().unwrap();
    let token = zugang.token.clone();

    assert!(zugang.darf(Some(&token), "item_search").is_ok());
    assert!(zugang.darf(Some(&token), "item_detail").is_ok());

    for schreibend in [
        "item_create",
        "item_update",
        "item_delete",
        "collection_create",
    ] {
        assert!(
            zugang.darf(Some(&token), schreibend).is_err(),
            "„{schreibend}“ ging trotz „nur lesen“ durch"
        );
    }
}

/// Die Befehle, an denen dieser Wächter aufgehängt ist.
///
/// Als Konstante und nicht als Schleifenliteral, damit
/// `jeder_hier_genannte_befehl_gibt_es` denselben Text prüfen kann. Zwei
/// Listen, von denen eine die andere meint, laufen auseinander — und hier ist
/// das Auseinanderlaufen nicht sichtbar, weil beide Fassungen grün sind.
const UNUMKEHRBAR: &[&str] = &[
    "backup_restore",
    "item_purge",
    // Hier standen bis 1.5.0 `trash_purge_expired` und `collection_remove`.
    // **Beide Namen gab es nie** (#482): die Zusicherung bestand über den
    // „unbekannter Befehl“-Zweig und nicht über `NIE`. Der Test sah strenger
    // aus, als er war — und hätte weitergegrünt, wenn jemand `collection_delete`
    // aus `NIE` genommen hätte.
    "collection_delete",
    "layout_delete",
    "plan_clear",
    // Und die beiden, die `plan_clear` **zusammensetzen** (Nachlese zu #497).
    //
    // Die Rücknahme ist für sich genommen umkehrbar — genau das stand bis
    // dahin an ihrem Arm in der Verteilung. Über die Leitung ist sie es nicht:
    // Wer bis zum leeren Plan zurückgeht, danach irgendeine erlaubte
    // Planänderung ausführt (die räumt den Wiederholen-Stapel weg) und diesen
    // einen Schritt zurücknimmt, hat den leeren Plan — unwiederbringlich. Bei
    // zwanzig Schritten Gedächtnis sind das zwanzig Änderungen.
    //
    // Dieselbe Kompositionslogik wie bei `plan_remove`, das nur **ein** Stück
    // entfernt und trotzdem hier steht: Ein Verbot, das sich durch
    // Wiederholung umgehen lässt, ist keines.
    "plan_undo",
    "plan_redo",
    "profile_remove",
    "profile_mfa_disable",
    "profile_unlock",
    // --- Was löscht oder zusammenführt -----------------------------
    //
    // `Umfang::LesenUndSchreiben` verspricht wörtlich „Nicht: löschen". Vier
    // Befehle haben das gebrochen, und alle vier auf dieselbe Weise: ein
    // einziger erlaubter Aufruf nimmt etwas weg, das über dieselbe Leitung
    // nicht zurückkommt.
    //
    // `catalog_delete(A, replacement = B)` schreibt **alle** A-Werte in
    // sämtlichen betroffenen Datensätzen auf B um und löscht dann den Eintrag
    // A. Danach lässt sich nicht mehr unterscheiden, welche B-Werte
    // ursprünglich B waren.
    "catalog_delete",
    // Und `catalog_map_value` ist genau diese Zusammenführung ohne das
    // Löschen des Eintrags: Es schreibt in einem Aufruf jeden Datensatz einer
    // Sammlung, der `from` trägt, auf `to` um. Nur `catalog_delete` zu
    // sperren hieße, die Wirkung unter dem anderen Namen weiter anzubieten.
    //
    // Der Unterschied zu `item_update`, das erlaubt bleibt und bleiben muss:
    // Dort nennt der Aufrufer **einen** Datensatz und den Wert, den er dort
    // haben will — die Wirkung ist, was er hingeschrieben hat. Hier nennt er
    // ein Merkmal, und die Menge, die es trifft, muss er nicht kennen.
    //
    // `catalog_rename` steht bewusst **nicht** hier: Es benennt um und führt
    // nicht zusammen — auf einen vorhandenen Wert umzubenennen verweigert der
    // Kern ausdrücklich —, der Eintrag bleibt bestehen, und der Weg zurück ist
    // dasselbe Umbenennen in die Gegenrichtung.
    "catalog_map_value",
    // Ein gelöschter Zug nimmt seine Zusammenstellung mit: `train_items`
    // hängt an `trains` und geht über die Kaskade mit weg. Das ist Wort für
    // Wort die Begründung, mit der `layout_delete` seit #405 hier steht — die
    // Stücke bleiben, die Zusammenstellung ist weg. `train_detach` bleibt
    // erlaubt, denn dort wird eine **Zuordnung** gelöst und `train_attach`
    // legt sie wieder.
    "train_delete",
    // Und `media_remove` löscht die Datei auf der Platte, nicht nur die
    // Zeile. Es gibt dafür keinen Papierkorb, und der Weg zurück —
    // `media_attach` — steht schon in dieser Liste, weil er einen Dateipfad
    // vom Aufrufer nimmt. Über die Leitung ist ein entferntes Bild deshalb
    // endgültig entfernt.
    "media_remove",
];

/// Befehle, die etwas wegnehmen — und der Befehl, der es zurückbringt.
///
/// Die Gegenliste zu [`UNUMKEHRBAR`]. Sie ist der Grund, warum
/// [`was_loescht_oder_zusammenfuehrt_ist_gesperrt_oder_umkehrbar`] nicht jeden
/// entfernenden Aufruf verbietet: Wo der Weg zurück über dieselbe Leitung
/// führt, ist das Wegnehmen keine Entscheidung, die ein Mensch treffen muss.
///
/// Wer hier etwas einträgt, trägt damit eine Behauptung ein — und die Zeile
/// daneben muss sie halten. Ein „Rückweg", der die Sache nicht wirklich
/// zurückbringt, ist schlimmer als kein Eintrag: er sieht aus wie eine Prüfung.
const MIT_RUECKWEG: &[(&str, &str)] = &[
    // Der Papierkorb, und er ist der Grund, dass es ihn gibt (Z-4).
    ("item_delete", "item_restore"),
    // Eine **Zuordnung**, kein Datensatz. Das Stück bleibt in der Sammlung.
    ("layout_remove", "layout_add"),
    ("train_detach", "train_attach"),
    // Wartung und Ersatzteil sind Inhalt, aber Inhalt, den der Aufrufer über
    // `maintenance_intervals` beziehungsweise `spare_part_stock` vorher lesen
    // kann und mit demselben Recht wieder anlegt.
    ("maintenance_remove", "maintenance_add"),
    ("spare_part_remove", "spare_part_add"),
    // Eine Einstellung, keine Nutzerdaten: Ohne sie gilt wieder die
    // Voreinstellung, und `catalog_set_setting` stellt sie zurück.
    ("catalog_clear_setting", "catalog_set_setting"),
];

/// Woran im Rumpf der Verteilung ein Aufruf zu erkennen ist, der wegnimmt.
///
/// Über den Namen des gerufenen Dienstes und nicht über den des Befehls: Der
/// Befehlsname lügt gelegentlich — `item_trash` **zeigt** den Papierkorb (#436)
/// —, der Dienst dahinter nicht. Grob ist das mit Absicht: Ein neuer Befehl,
/// der `.delete(` ruft, fällt lieber einmal zu viel auf.
const NIMMT_WEG: &[&str] = &[
    ".delete",
    ".remove",
    ".purge",
    ".loesen",
    ".detach",
    ".clear",
    // Kein Löschen, sondern die Zusammenführung — dieselbe Wirkung auf die
    // Datensätze wie ein `catalog_delete` mit Ersatzwert.
    ".map_value",
];

#[test]
fn was_nicht_rueckgaengig_zu_machen_ist_geht_nie_ueber_die_schnittstelle() {
    // Auch mit Schreibrecht nicht. Eine Sicherung zurückzuspielen, einen
    // Datensatz endgültig zu löschen oder eine Anlage samt Zuordnungen
    // wegzuwerfen macht der Mensch, der davorsitzt — nicht ein Programm, das
    // nur ein Kennwort hat.
    let mut zugang = Zugang::einschalten().unwrap();
    zugang.umfang = Umfang::LesenUndSchreiben;
    let token = zugang.token.clone();

    for verboten in UNUMKEHRBAR {
        assert!(
            zugang.darf(Some(&token), verboten).is_err(),
            "„{verboten}“ ging über die Schnittstelle durch"
        );
    }
}

/// Jeder Name, den der Wächter darüber nennt, ist ein Befehl, den es gibt.
///
/// Ohne das prüft er sich selbst weg: `zugang.darf(…)` weist einen
/// **unbekannten** Befehl genauso ab wie einen verbotenen, und beide Male ist
/// die Zusicherung grün. Genau so standen dort jahrelang `trash_purge_expired`
/// und `collection_remove` — zwei Namen, die es in dieser Anwendung nie gab
/// (#482).
///
/// Für `NIE` geschieht dasselbe weiter unten in `jeder_befehl_ist_eingeordnet`.
/// Dieselbe Falle, dieselbe Sicherung.
#[test]
fn jeder_hier_genannte_befehl_gibt_es() {
    for verboten in UNUMKEHRBAR {
        assert!(
            eisenbahn_api::BEFEHLE.contains(verboten),
            "„{verboten}“ steht in UNUMKEHRBAR, aber die Verteilung kennt ihn nicht.\n\
             Dann prüft der Wächter darüber den „unbekannter Befehl“-Zweig statt NIE — \
             er ist grün, und zwar aus dem falschen Grund."
        );
    }
}

#[test]
fn ein_befehl_den_es_nicht_gibt_wird_abgewiesen() {
    let zugang = Zugang::einschalten().unwrap();
    let token = zugang.token.clone();

    assert!(zugang.darf(Some(&token), "gibtsnicht").is_err());
}

// --- Nur der eigene Rechner -------------------------------------------------

#[test]
fn die_schnittstelle_lauscht_nur_auf_dem_eigenen_rechner() {
    // Die Adresse steht als Konstante da und wird nicht aus einer Einstellung
    // gelesen: was hier `0.0.0.0` würde, machte aus einer lokalen Schnittstelle
    // eine im Netz — und niemand merkte es, bis jemand von außen anklopft.
    assert_eq!(eisenbahn_api::server::ADRESSE, "127.0.0.1");
}

#[test]
fn die_quelle_kennt_keine_andere_adresse() {
    // Eine Zusage, die nur an einer Konstante hängt, ist eine, die der nächste
    // Umbau versehentlich löst.
    let quelle = include_str!("../src/server.rs");

    for weit in ["0.0.0.0", "::", "[::]"] {
        assert!(
            !quelle.contains(&format!("\"{weit}\"")),
            "Der Server kennt die Adresse {weit}"
        );
    }
}

// ---------------------------------------------------------------------------
// Die beiden Listen gegen den Rumpf der Verteilung.
//
// Beide Wächter lesen denselben Quelltext, den die Schnittstelle bedient. Eine
// Liste, die niemand nachhält, ist nach dem dritten neuen Befehl eine
// Behauptung — und bei einer Zugangsregel ist eine Behauptung ein Loch.
// ---------------------------------------------------------------------------

fn verteilung() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
        .expect("die Verteilung muss lesbar sein")
}

/// Der Rumpf von `dispatch`, in Arme zerlegt: Befehlsname → Quelltext des Arms.
fn arme() -> Vec<(String, String)> {
    let quelle = verteilung();
    let rumpf = quelle
        .split_once("pub fn dispatch(")
        .expect("dispatch muss es geben")
        .1
        .to_owned();

    let mut raus: Vec<(String, String)> = Vec::new();
    for stueck in rumpf.split("\n        \"").skip(1) {
        let Some((name, rest)) = stueck.split_once("\" =>") else {
            continue;
        };
        if !name
            .chars()
            .all(|z| z.is_ascii_lowercase() || z.is_ascii_digit() || z == '_')
        {
            continue;
        }
        raus.push((name.to_owned(), rest.to_owned()));
    }
    raus
}

/// Der Rumpf **eines** Arms, ohne den nächsten.
fn nur_dieser_arm(arm: &str) -> &str {
    arm.find("\n        \"")
        .map_or(arm, |bis| arm.split_at(bis).0)
}

/// Was wegnimmt, ist gesperrt — oder es hat einen benannten Weg zurück.
///
/// `Umfang::LesenUndSchreiben` verspricht
/// „Nicht: löschen", und `catalog_delete` stand trotzdem nicht in `NIE`: Ein
/// erlaubter Aufruf `catalog_delete(A, replacement = B)` schrieb alle A-Werte
/// auf B um und löschte den Eintrag. Mit ihm fielen `catalog_map_value`,
/// `train_delete` und `media_remove` auf — dieselbe Klasse, alle vier von
/// keiner Prüfung erfasst.
///
/// Die Liste von Hand nachzuziehen hat schon zweimal nicht gereicht
/// (`plan_remove`, dann `plan_undo`/`plan_redo`). Deshalb liest dieser Wächter
/// den **Rumpf der Verteilung**: Jeder Arm, der einen wegnehmenden Dienst ruft,
/// muss entweder in `NIE` stehen oder mit seinem Rückweg in [`MIT_RUECKWEG`].
/// Ein dritter Zustand — weder noch — ist ein Fehler, und zwar hier und nicht
/// beim Nutzer.
#[test]
fn was_loescht_oder_zusammenfuehrt_ist_gesperrt_oder_umkehrbar() {
    let mut offen: Vec<String> = Vec::new();
    let mut erkannt: Vec<String> = Vec::new();

    for (name, arm) in arme() {
        if name.starts_with("__") {
            continue;
        }
        let koerper = nur_dieser_arm(&arm);
        if !NIMMT_WEG.iter().any(|dienst| koerper.contains(dienst)) {
            continue;
        }
        erkannt.push(name.clone());
        if NIE.contains(&name.as_str()) {
            continue;
        }
        if MIT_RUECKWEG.iter().any(|(befehl, _)| *befehl == name) {
            continue;
        }
        offen.push(name);
    }

    // Erst die Gegenprobe: Ein Wächter, der nichts mehr erkennt, ist grün und
    // wertlos. Diese drei rufen unstrittig einen wegnehmenden Dienst; findet
    // er sie nicht, hat sich die Schreibweise der Verteilung geändert und
    // `NIMMT_WEG` gehört nachgezogen — nicht die Sperre gelockert.
    for sicher in ["item_purge", "collection_delete", "catalog_delete"] {
        assert!(
            erkannt.iter().any(|name| name == sicher),
            "„{sicher}“ nimmt etwas weg, wird von NIMMT_WEG aber nicht mehr erkannt. \
             Dieser Wächter ist damit blind. Erkannt wurden: {erkannt:?}"
        );
    }

    assert!(
        offen.is_empty(),
        "Diese Befehle nehmen etwas weg, stehen aber weder in NIE noch mit einem \
         Rückweg in MIT_RUECKWEG: {offen:?}.\n\
         `Umfang::LesenUndSchreiben` sagt dem Nutzer „Nicht: löschen“. Entweder \n\
         gehören sie in NIE, oder der Weg zurück wird benannt — und dann muss es \n\
         ihn geben."
    );
}

/// Und jeder benannte Rückweg ist ein Befehl, den es gibt.
///
/// Dieselbe Falle wie bei `UNUMKEHRBAR` vor #482: Eine Ausnahme, die auf einen
/// erfundenen Namen zeigt, ist keine Ausnahme, sondern ein Loch mit einer
/// Fußnote.
#[test]
fn jeder_rueckweg_ist_ein_befehl_den_es_gibt() {
    for (befehl, rueckweg) in MIT_RUECKWEG {
        assert!(
            eisenbahn_api::BEFEHLE.contains(befehl),
            "„{befehl}“ steht in MIT_RUECKWEG, aber die Verteilung kennt ihn nicht"
        );
        assert!(
            eisenbahn_api::BEFEHLE.contains(rueckweg),
            "„{befehl}“ beruft sich auf den Rückweg „{rueckweg}“, den es nicht gibt"
        );
        // Und der Rückweg muss selbst durchgehen. Ein Weg zurück, der in `NIE`
        // steht, ist keiner: `media_attach` ist genau daran gescheitert.
        assert!(
            !NIE.contains(rueckweg),
            "„{befehl}“ beruft sich auf „{rueckweg}“ — der steht selbst in NIE und \
             führt deshalb nicht zurück"
        );
    }
}

/// Wer einen Ersatzwert entgegennimmt, führt zusammen — und geht nicht durch.
///
/// Der Fingerabdruck der unumkehrbaren Zusammenführung, unabhängig vom Namen
/// des Befehls: Ein Aufruf, der einen Wert **an die Stelle** eines anderen
/// setzt, hinterlässt eine Sammlung, in der beide nicht mehr zu trennen sind.
/// Heute trifft das nur `catalog_delete`; der Wächter steht hier, damit der
/// nächste Befehl mit einem Ersatzwert nicht dieselbe Runde von vorn dreht.
#[test]
fn wer_einen_ersatzwert_kennt_geht_nicht_ueber_die_leitung() {
    let mut vergessen: Vec<String> = Vec::new();

    for (name, arm) in arme() {
        if name.starts_with("__") || NIE.contains(&name.as_str()) {
            continue;
        }
        if nur_dieser_arm(&arm).contains("\"replacement\"") {
            vergessen.push(name);
        }
    }

    assert!(
        vergessen.is_empty(),
        "Diese Befehle nehmen einen Ersatzwert entgegen, stehen aber nicht in NIE: \
         {vergessen:?}.\n\
         Ein Ersatzwert schreibt alle betroffenen Datensätze um. Danach ist nicht \n\
         mehr feststellbar, welche den neuen Wert schon vorher trugen."
    );
}

#[test]
fn pfadbefehle_stehen_alle_hier() {
    // Ein Befehl, der einen Dateipfad vom Aufrufer nimmt, ist über eine
    // Schnittstelle etwas anderes als in der Anwendung: dort steht ein
    // Dateidialog davor, hier steht nichts davor. `import_preview` gäbe den
    // Inhalt jeder Tabelle zurück, auf die jemand zeigt.
    let mut vergessen: Vec<String> = Vec::new();

    for (name, arm) in arme() {
        let naechster = arm
            .find("\n        \"")
            .map_or(arm.as_str(), |bis| arm.split_at(bis).0);

        let nimmt_pfad = ["\"path\"", "\"target\"", "\"filename\"", "\"source\""]
            .iter()
            .any(|schluessel| naechster.contains(schluessel));

        if nimmt_pfad && !NIE.contains(&name.as_str()) && !name.starts_with("__") {
            vergessen.push(name);
        }
    }

    assert!(
        vergessen.is_empty(),
        "Diese Befehle nehmen einen Dateipfad vom Aufrufer, stehen aber nicht in NIE: {vergessen:?}.\n\
         Über die Schnittstelle heißt das: eine beliebige Datei lesen oder schreiben.\n\
         Entweder gehören sie in NIE, oder der Pfad darf nicht vom Aufrufer kommen."
    );
}

#[test]
fn jeder_befehl_ist_eingeordnet() {
    // Zwei Richtungen. Erstens: kein Eintrag in einer der Listen zeigt ins
    // Leere — ein umbenannter Befehl soll auffallen und nicht stumm seine
    // Einordnung verlieren.
    let bekannt: Vec<&str> = eisenbahn_api::BEFEHLE.to_vec();

    for eintrag in NIE {
        assert!(
            bekannt.contains(eintrag),
            "„{eintrag}“ steht in NIE, aber die Verteilung kennt ihn nicht (umbenannt?)"
        );
    }

    // Zweitens: die Einordnung ist total. Das ist keine Tautologie, weil
    // `schreibt` im Zweifel „ja“ sagt — der Test hält fest, dass diese
    // Voreinstellung die sichere ist, und die Zählung darunter macht sichtbar,
    // wenn jemand die Leseliste unbemerkt aufbläht.
    let lesend = bekannt.iter().filter(|b| !schreibt(b)).count();
    let schreibend = bekannt.len() - lesend;
    assert!(
        schreibend > lesend,
        "Es gelten {lesend} Befehle als lesend und nur {schreibend} als schreibend.\n\
         Das ist nicht plausibel — die Leseliste ist vermutlich zu weit geraten."
    );

    // Und die Fälle, an denen die alte Endungs-Heuristik still gescheitert war.
    //
    // `item_trash` stand hier einmal mit und gehörte nie hierher (#436):
    // „Papierkorb“ ist an dieser Stelle das **Substantiv**. `ItemService::trash`
    // ist ein einzelnes `SELECT` und zeigt, was darin liegt; gelöscht wird mit
    // `item_delete`. Verb und Substantiv sind hier verwechselt worden, und der
    // Test hat die Verwechslung festgeschrieben.
    for schreibender in [
        "import_run",
        "item_change_area",
        "item_change_collection",
        "item_duplicate",
        "catalog_map_value",
    ] {
        assert!(
            schreibt(schreibender),
            "„{schreibender}“ verändert Daten, gilt hier aber als lesend"
        );
    }
}

/// Wer nur lesen darf, darf auch den Papierkorb und die Katalogeinstellung
/// lesen (#436).
///
/// Beide Befehle führen ausschließlich ein `SELECT` aus, standen aber nicht in
/// `LESEND` und galten damit als schreibend. Ein Nur-Lese-Zugang — der Fall,
/// für den ein Sprachmodell auf demselben Rechner gedacht ist — wurde
/// abgewiesen, und `api_commands` zeigte beide als ändernd an.
///
/// Der Kommentar über `LESEND` benennt genau diesen Preis: „wer einen Befehl
/// hinzufügt und diese Liste vergisst, verliert einen Lesezugriff — und merkt
/// es.“ Hier hat es zwei erwischt, und gemerkt hat es niemand.
#[test]
fn wer_nur_lesen_darf_kommt_an_papierkorb_und_katalogeinstellung() {
    for lesender in ["item_trash", "catalog_setting"] {
        assert!(
            !schreibt(lesender),
            "„{lesender}“ führt nur ein SELECT aus, gilt hier aber als schreibend"
        );
    }
}
