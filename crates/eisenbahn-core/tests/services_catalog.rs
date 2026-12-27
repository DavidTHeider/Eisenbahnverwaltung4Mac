//! Was ein Feld in einer Sammlung zur Auswahl stellt (#151).
//!
//! Der Kern dieser Datei ist die Auflösung: aus einer Einstellung, globalen und
//! sammlungsspezifischen Einträgen, Ausblendungen und deaktivierten Werten wird
//! **eine** Liste. Sie ist das, was der Nutzer im Formular sieht — jede Regel
//! hier hat drüben eine sichtbare Folge.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{
    normalize, CatalogOrigin, CatalogScope, CatalogService, CATALOGABLE_FIELDS, FREE_TEXT_FIELDS,
    IDENTIFIER_FIELDS, MANAGED_FIELDS,
};
use eisenbahn_core::services::CollectionService;

struct Aufbau {
    db: Database,
    dir: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-cat-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("test.db")).unwrap();
    Aufbau { db, dir }
}

/// Eine weitere Sammlung neben der Standardsammlung.
fn sammlung(db: &Database, name: &str) -> i64 {
    CollectionService::new(db).create(name, None).unwrap().id
}

fn standard(db: &Database) -> i64 {
    CollectionService::new(db).ensure_default().unwrap().id
}

/// Einen Eintrag von Hand anlegen. Das Pflegen ist #152; hier wird gelesen.
fn eintrag(db: &Database, feld: &str, sammlung: Option<i64>, wert: &str, position: i64) -> i64 {
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_entries \
             (field_name, collection_id, value, normalized, sort_order) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![feld, sammlung, wert, normalize(wert), position],
        )?;
        Ok(conn.last_insert_rowid())
    })
    .unwrap()
}

fn einstellung(db: &Database, feld: &str, sammlung: Option<i64>, an: bool, bereich: &str) {
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![feld, sammlung, i64::from(an), bereich],
        )
    })
    .unwrap();
}

fn werte(eintraege: &[eisenbahn_core::services::catalog::CatalogEntry]) -> Vec<&str> {
    eintraege.iter().map(|e| e.value.as_str()).collect()
}

// --- Ein oder aus ------------------------------------------------------------

#[test]
fn a_field_nobody_configured_reports_the_catalogue_as_off() {
    // „Aus" und „an, aber leer" müssen unterscheidbar sein: im ersten Fall
    // zeigt das Formular ein Textfeld, im zweiten eine leere Auswahl. Käme
    // beides als leere Liste zurück, wäre der Unterschied verloren.
    let a = aufbau("unkonfiguriert");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let stand = dienst.setting("manufacturer", sammlung).unwrap();

    assert!(!stand.enabled);
    assert!(!stand.collection_specific);
    assert_eq!(stand.scope, CatalogScope::Combined);
}

#[test]
fn a_setting_for_one_collection_beats_the_general_one() {
    let a = aufbau("spezifisch");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    einstellung(&a.db, "manufacturer", None, true, "combined");
    einstellung(&a.db, "manufacturer", Some(andere), false, "global");

    assert!(dienst.setting("manufacturer", eine).unwrap().enabled);

    let besonders = dienst.setting("manufacturer", andere).unwrap();
    assert!(!besonders.enabled, "Die spezifische Zeile gilt");
    assert!(besonders.collection_specific);
    assert_eq!(besonders.scope, CatalogScope::Global);
}

// --- Die Quellen -------------------------------------------------------------

#[test]
fn each_scope_offers_exactly_its_own_sources() {
    let a = aufbau("quellen");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    eintrag(&a.db, "manufacturer", None, "Märklin", 0);
    eintrag(&a.db, "manufacturer", Some(sammlung), "Piko", 0);

    for (bereich, erwartet) in [
        ("global", vec!["Märklin"]),
        ("collection", vec!["Piko"]),
        ("combined", vec!["Märklin", "Piko"]),
    ] {
        a.db.with_connection(|conn| conn.execute("DELETE FROM catalog_fields", []))
            .unwrap();
        einstellung(&a.db, "manufacturer", None, true, bereich);

        let liste = dienst.entries("manufacturer", sammlung).unwrap();
        assert_eq!(
            werte(&liste),
            erwartet,
            "Geltungsbereich „{bereich}“ liefert das Falsche"
        );
    }
}

#[test]
fn the_collections_own_entry_wins_a_duplicate() {
    // Zwei Schreibweisen desselben Werts, eine global, eine in der Sammlung.
    // Der spezifischere Eintrag schlägt den allgemeinen — sonst hätte das
    // Anlegen eines eigenen Werts keine Wirkung.
    let a = aufbau("dublette");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    einstellung(&a.db, "manufacturer", None, true, "combined");
    eintrag(&a.db, "manufacturer", None, "MÄRKLIN", 0);
    eintrag(&a.db, "manufacturer", Some(sammlung), "Märklin", 5);

    let liste = dienst.entries("manufacturer", sammlung).unwrap();

    assert_eq!(
        werte(&liste),
        vec!["Märklin"],
        "Einmal, und zwar der eigene"
    );
    assert_eq!(liste[0].origin, CatalogOrigin::Collection);
}

#[test]
fn a_globally_hidden_entry_disappears_only_where_it_was_hidden() {
    let a = aufbau("ausgeblendet");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    einstellung(&a.db, "manufacturer", None, true, "combined");
    let id = eintrag(&a.db, "manufacturer", None, "Märklin", 0);
    eintrag(&a.db, "manufacturer", None, "Roco", 1);

    a.db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_hidden (entry_id, collection_id) VALUES (?1, ?2)",
            rusqlite::params![id, eine],
        )
    })
    .unwrap();

    assert_eq!(
        werte(&dienst.entries("manufacturer", eine).unwrap()),
        vec!["Roco"]
    );
    assert_eq!(
        werte(&dienst.entries("manufacturer", andere).unwrap()),
        vec!["Märklin", "Roco"],
        "In anderen Sammlungen bleibt er"
    );
}

#[test]
fn a_deactivated_entry_is_not_offered_any_more() {
    let a = aufbau("deaktiviert");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    einstellung(&a.db, "manufacturer", None, true, "combined");
    let id = eintrag(&a.db, "manufacturer", None, "Märklin", 0);
    eintrag(&a.db, "manufacturer", None, "Roco", 1);
    a.db.with_connection(|conn| {
        conn.execute("UPDATE catalog_entries SET active = 0 WHERE id = ?1", [id])
    })
    .unwrap();

    assert_eq!(
        werte(&dienst.entries("manufacturer", sammlung).unwrap()),
        vec!["Roco"]
    );
    assert_eq!(
        dienst.all_entries("manufacturer", sammlung).unwrap().len(),
        2,
        "In der Pflege muss er sichtbar bleiben — er steht noch in Datensätzen"
    );
}

// --- Reihenfolge und Herkunft ------------------------------------------------

#[test]
fn the_order_is_position_then_value_and_origin_does_not_break_it() {
    // Die Herkunft wird angezeigt, ordnet aber nicht. Sortierte man nach ihr,
    // zerfiele die Liste in zwei Blöcke, und der Nutzer suchte in beiden.
    let a = aufbau("reihenfolge");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    einstellung(&a.db, "manufacturer", None, true, "combined");
    eintrag(&a.db, "manufacturer", None, "Roco", 2);
    eintrag(&a.db, "manufacturer", Some(sammlung), "Piko", 1);
    eintrag(&a.db, "manufacturer", None, "Brawa", 1);
    eintrag(&a.db, "manufacturer", Some(sammlung), "Trix", 0);

    let liste = dienst.entries("manufacturer", sammlung).unwrap();

    assert_eq!(werte(&liste), vec!["Trix", "Brawa", "Piko", "Roco"]);
    assert_eq!(
        liste.iter().map(|e| e.origin).collect::<Vec<_>>(),
        vec![
            CatalogOrigin::Collection,
            CatalogOrigin::Global,
            CatalogOrigin::Collection,
            CatalogOrigin::Global,
        ],
        "Die Herkunft muss ablesbar sein, ohne die Reihenfolge zu bestimmen"
    );
}

// --- Welche Felder überhaupt ------------------------------------------------

#[test]
fn a_field_that_cannot_carry_a_catalogue_is_refused_with_a_readable_error() {
    let a = aufbau("unzulaessig");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    for feld in [
        "year_built",
        "purchase_price",
        "notes",
        "name",
        "deleted_at",
    ] {
        let fehler = dienst.entries(feld, sammlung).unwrap_err().to_user_error();
        assert!(
            fehler.code.starts_with("EBV-CAT-"),
            "„{feld}“ muss mit einem Katalogfehler abgewiesen werden, kam: {}",
            fehler.code
        );
    }
}

#[test]
fn a_field_name_that_is_not_a_column_never_reaches_a_statement() {
    let a = aufbau("einschleusung");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    assert!(dienst
        .entries("manufacturer'; DROP TABLE items; --", sammlung)
        .is_err());
    assert!(dienst.entries("", sammlung).is_err());
    assert!(dienst.setting("gibtsnicht", sammlung).is_err());
}

#[test]
fn every_text_column_of_a_record_is_accounted_for() {
    // Selbsterhaltend: eine neue Textspalte in `items` bricht diesen Test, bis
    // jemand entschieden hat, wohin sie gehört. Ohne das würde ein Feld
    // stillschweigend nie einen Katalog bekommen können.
    let a = aufbau("vollstaendig");

    let spalten: Vec<(String, String)> =
        a.db.with_connection(|conn| {
            let mut stmt = conn.prepare("SELECT name, type FROM pragma_table_info('items')")?;
            let zeilen = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(zeilen)
        })
        .unwrap();

    let text: std::collections::BTreeSet<&str> = spalten
        .iter()
        .filter(|(_, typ)| typ == "TEXT")
        .map(|(name, _)| name.as_str())
        .collect();

    let eingeteilt: std::collections::BTreeSet<&str> = CATALOGABLE_FIELDS
        .iter()
        .chain(FREE_TEXT_FIELDS)
        .chain(IDENTIFIER_FIELDS)
        .chain(MANAGED_FIELDS)
        .copied()
        .collect();

    assert_eq!(
        text, eingeteilt,
        "Textspalten von `items` und die vier Einteilungen decken sich nicht"
    );

    let summe = CATALOGABLE_FIELDS.len()
        + FREE_TEXT_FIELDS.len()
        + IDENTIFIER_FIELDS.len()
        + MANAGED_FIELDS.len();
    assert_eq!(summe, eingeteilt.len(), "Ein Feld steht in zwei Listen");
    assert_eq!(
        CATALOGABLE_FIELDS.len(),
        37,
        "Die freigegebene Feldauswahl umfasst 37 Felder (Entscheidung F1, erweitert mit #271, #264, #267, #266, #441)"
    );
}

// --- Die Formel --------------------------------------------------------------

#[test]
fn normalising_follows_exactly_what_the_search_does() {
    // Die eine Schreibstelle für die Formel. Liefe sie auseinander, wären
    // „Märklin" und „marklin" beim Suchen eins und beim Auswählen zwei.
    for wert in [
        "  Märklin ",
        "MÄRKLIN",
        "Güterwagen",
        "Straße",
        "BR 01",
        "H0",
    ] {
        assert_eq!(
            normalize(wert),
            eisenbahn_core::services::search::fold(wert.trim()),
            "Die Faltung weicht ab bei „{wert}“"
        );
    }
    assert_eq!(normalize("  Märklin "), "marklin");
}

// --- Tempo -------------------------------------------------------------------

#[test]
fn a_catalogue_with_five_thousand_entries_resolves_briskly() {
    // Z-2 gibt 20 ms vor. Die Schranke hier ist bewusst weiter — der Test läuft,
    // während der Rechner übersetzt, und ein Tor, das aus solchen Gründen rot
    // wird, wird nach dem dritten Mal ignoriert. Gemessen wird mit `just bench`.
    let a = aufbau("tempo");
    let sammlung = standard(&a.db);
    let dienst = CatalogService::new(&a.db);
    einstellung(&a.db, "manufacturer", None, true, "combined");

    a.db.with_connection(|conn| {
        let tx = conn.unchecked_transaction()?;
        for i in 0..5000 {
            let wert = format!("Hersteller {i:05}");
            tx.execute(
                "INSERT INTO catalog_entries \
                 (field_name, collection_id, value, normalized, sort_order) \
                 VALUES ('manufacturer', NULL, ?1, ?2, ?3)",
                rusqlite::params![wert, normalize(&wert), i],
            )?;
        }
        tx.commit()
    })
    .unwrap();

    let begonnen = std::time::Instant::now();
    let liste = dienst.entries("manufacturer", sammlung).unwrap();
    let gedauert = begonnen.elapsed();

    assert_eq!(liste.len(), 5000);
    assert!(
        gedauert < std::time::Duration::from_millis(400),
        "Die Auflösung von 5000 Einträgen dauerte {gedauert:?}"
    );
}

#[test]
fn the_scope_crosses_the_bridge_in_the_spelling_the_far_side_expects() {
    // Serde nimmt sonst den Namen der Variante: `"Combined"` geht hinaus, und
    // die Oberfläche schickt ihn unverändert zurück — wo die Umwandlung ihn
    // nicht kennt. Das fällt erst im gebauten Programm auf.
    for (bereich, erwartet) in [
        (CatalogScope::Global, "\"global\""),
        (CatalogScope::Collection, "\"collection\""),
        (CatalogScope::Combined, "\"combined\""),
    ] {
        assert_eq!(serde_json::to_string(&bereich).unwrap(), erwartet);
    }
}

#[test]
fn the_origin_crosses_the_bridge_in_the_spelling_the_far_side_expects() {
    // Anders als der Geltungsbereich reist die Herkunft mit großem Anfang —
    // so steht sie in `CatalogsModel.swift` und so vergleicht die Katalogpflege. Wer sie
    // „aus Konsistenz" kleinschreibt, dreht jede Herkunftsmarke auf „überall",
    // ohne dass irgendein Test rot würde. Ab hier schon.
    assert_eq!(
        serde_json::to_string(&CatalogOrigin::Global).unwrap(),
        "\"Global\""
    );
    assert_eq!(
        serde_json::to_string(&CatalogOrigin::Collection).unwrap(),
        "\"Collection\""
    );
}
