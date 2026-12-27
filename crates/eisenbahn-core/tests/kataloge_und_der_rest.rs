//! Der Nachweis: mit Katalog wie ohne (#159).
//!
//! Ein Katalog ist eine **Eingabehilfe**. Er entscheidet, was beim Erfassen zur
//! Auswahl steht — und sonst nichts. Was in einem Datensatz steht, ist Text,
//! und Suche, Filter, Sortierung und Export sehen denselben Text wie zuvor.
//!
//! Diese Datei baut jede Prüfung zweimal auf: einmal ohne Katalog, einmal mit,
//! und vergleicht die Ergebnisse gegeneinander. Ein Unterschied ist ein Fehler,
//! auch wenn beide Seiten für sich plausibel aussehen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{
    CatalogScope, CatalogService, CatalogTarget, CATALOGABLE_FIELDS,
};
use eisenbahn_core::services::item::ItemFields;
use eisenbahn_core::services::{
    Area, CollectionService, ImportExportService, ItemService, SearchQuery, SearchService, SortBy,
};

struct Aufbau {
    db: Database,
    dir: std::path::PathBuf,
    sammlung: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Dieselbe Sammlung, zweimal: einmal ohne Katalog, einmal mit.
///
/// Die Datensätze sind zeichengleich, damit der Vergleich etwas bedeutet.
fn sammlung(label: &str, mit_katalog: bool) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-nachweis-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;

    for (name, hersteller) in [
        ("BR 01", "Märklin"),
        ("BR 03", "MÄRKLIN"),
        ("V 200", "Roco"),
        ("ICE 1", "Fleischmann"),
        ("Güterwagen", "Roco"),
    ] {
        ItemService::new(&db)
            .create(
                sammlung,
                Area::Sammlung,
                &ItemFields {
                    name: name.to_owned(),
                    manufacturer: Some(hersteller.to_owned()),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }

    if mit_katalog {
        let dienst = CatalogService::new(&db);
        // Nur zwei der drei Hersteller — „Fleischmann" bleibt katalogfremd.
        dienst
            .add("manufacturer", CatalogTarget::Global, "Märklin")
            .unwrap();
        dienst
            .add("manufacturer", CatalogTarget::Global, "Roco")
            .unwrap();
        dienst
            .set_setting("manufacturer", None, true, CatalogScope::Combined)
            .unwrap();
    }

    Aufbau { db, dir, sammlung }
}

fn namen(items: &[eisenbahn_core::services::Item]) -> Vec<String> {
    items.iter().map(|item| item.fields.name.clone()).collect()
}

// --- Suche und Sortierung ----------------------------------------------------

#[test]
fn the_same_search_finds_the_same_records_in_the_same_order() {
    let ohne = sammlung("suche-ohne", false);
    let mit = sammlung("suche-mit", true);

    for text in ["marklin", "Roco", "BR", "güterwagen", "zeppelin"] {
        let frage = |a: &Aufbau| {
            SearchService::new(&a.db)
                .find(&SearchQuery::in_collection(a.sammlung).matching(text))
                .unwrap()
        };
        assert_eq!(
            namen(&frage(&ohne)),
            namen(&frage(&mit)),
            "Die Suche nach „{text}“ liefert mit Katalog etwas anderes"
        );
    }
}

#[test]
fn the_same_sort_order_comes_out_the_same() {
    let ohne = sammlung("sortierung-ohne", false);
    let mit = sammlung("sortierung-mit", true);

    for sortierung in [
        SortBy::ascending("manufacturer"),
        SortBy::descending("name"),
    ] {
        let frage = |a: &Aufbau| {
            SearchService::new(&a.db)
                .find(&SearchQuery::in_collection(a.sammlung).sorted_by(sortierung.clone()))
                .unwrap()
        };
        assert_eq!(namen(&frage(&ohne)), namen(&frage(&mit)));
    }
}

#[test]
fn a_filter_on_a_catalogued_field_finds_the_same_records() {
    let ohne = sammlung("filter-ohne", false);
    let mit = sammlung("filter-mit", true);

    for wert in ["Märklin", "MÄRKLIN", "Roco", "Fleischmann"] {
        let frage = |a: &Aufbau| {
            SearchService::new(&a.db)
                .find(&SearchQuery::in_collection(a.sammlung).filtered_by("manufacturer", wert))
                .unwrap()
        };
        assert_eq!(
            namen(&frage(&ohne)),
            namen(&frage(&mit)),
            "Der Filter auf „{wert}“ trifft mit Katalog etwas anderes"
        );
    }
}

#[test]
fn the_filter_values_include_what_the_catalogue_does_not_know() {
    // „Fleischmann" steht in einem Datensatz, aber in keinem Katalog. Fiele er
    // aus der Filterliste, wäre der Datensatz über den Filter nicht mehr
    // erreichbar — obwohl er da ist.
    let mit = sammlung("filterwerte", true);
    let werte = SearchService::new(&mit.db)
        .distinct_values(mit.sammlung, "manufacturer")
        .unwrap();

    assert!(
        werte.iter().any(|w| w == "Fleischmann"),
        "Katalogfremde Werte müssen filterbar bleiben: {werte:?}"
    );
}

// --- Export und Import -------------------------------------------------------

#[test]
fn the_export_writes_the_values_of_the_records_not_the_catalogue() {
    let ohne = sammlung("export-ohne", false);
    let mit = sammlung("export-mit", true);

    let schreibe = |a: &Aufbau, name: &str| {
        let datei = a.dir.join(name);
        ImportExportService::new(&a.db)
            .export(
                &datei,
                &SearchQuery::in_collection(a.sammlung).sorted_by(SortBy::ascending("name")),
                &["name".to_owned(), "manufacturer".to_owned()],
                false,
            )
            .unwrap();
        std::fs::read_to_string(&datei).unwrap()
    };

    let a = schreibe(&ohne, "ohne.csv");
    let b = schreibe(&mit, "mit.csv");

    assert_eq!(a, b, "Der Export unterscheidet sich mit Katalog");
    // Und zwar mit dem Text der Datensätze, nicht mit einer Kennung.
    assert!(b.contains("MÄRKLIN") && b.contains("Fleischmann"));
}

#[test]
fn an_import_may_bring_a_value_the_catalogue_does_not_know() {
    // Ein Import verliert nichts. Der fremde Wert kommt hinein und taucht
    // danach im Bericht auf — sichtbar, aber nicht verworfen.
    let mit = sammlung("import", true);
    let datei = mit.dir.join("neu.csv");
    std::fs::write(&datei, "Bezeichnung;Hersteller\nBR 44;Piko\n").unwrap();

    let bericht = ImportExportService::new(&mit.db)
        .import(
            &datei,
            mit.sammlung,
            Area::Sammlung,
            &[
                ("Bezeichnung".to_owned(), "name".to_owned()),
                ("Hersteller".to_owned(), "manufacturer".to_owned()),
            ]
            .into_iter()
            .collect(),
        )
        .unwrap();

    assert_eq!(bericht.imported, 1);
    assert_eq!(bericht.skipped, 0);

    let fremd = CatalogService::new(&mit.db)
        .foreign_values("manufacturer", mit.sammlung)
        .unwrap();
    assert!(
        fremd.iter().any(|w| w.value == "Piko"),
        "Der eingelesene Wert muss im Bericht stehen: {fremd:?}"
    );
    // Und im Datensatz, unverändert.
    let treffer = SearchService::new(&mit.db)
        .find(&SearchQuery::in_collection(mit.sammlung).matching("BR 44"))
        .unwrap();
    assert_eq!(treffer[0].fields.manufacturer.as_deref(), Some("Piko"));
}

// --- Was die Sichten sehen ---------------------------------------------------

#[test]
fn the_short_form_the_lists_show_is_the_same_either_way() {
    // Trefferliste, Liste, Preistabelle und Katalog zeigen alle dieselbe
    // Kurzfassung. Käme dort mit Katalog etwas anderes an, zeigten die Sichten
    // etwas anderes als das Formular.
    let ohne = sammlung("kurz-ohne", false);
    let mit = sammlung("kurz-mit", true);

    let kurz = |a: &Aufbau| {
        SearchService::new(&a.db)
            .summaries(
                &SearchQuery::in_collection(a.sammlung).sorted_by(SortBy::ascending("name")),
                0,
                0,
            )
            .unwrap()
            .into_iter()
            .map(|s| (s.name, s.manufacturer))
            .collect::<Vec<_>>()
    };

    assert_eq!(kurz(&ohne), kurz(&mit));
}

// --- Tempo -------------------------------------------------------------------

#[test]
fn the_overview_the_form_needs_stays_inside_the_view_change_budget() {
    // Z-2 gibt dem Sichtwechsel 120 ms. Die Übersicht wird beim Start und bei
    // jedem Sammlungswechsel geholt; sie fragt 29 Felder ab. Die Schranke hier
    // ist bewusst weiter — der Test läuft, während der Rechner übersetzt.
    // Gemessen wird mit `just bench`.
    let a = sammlung("tempo", true);
    let dienst = CatalogService::new(&a.db);

    // Ein Katalog, wie ihn eine gepflegte Sammlung hat: jedes Feld gefüllt.
    for feld in eisenbahn_core::services::catalog::CATALOGABLE_FIELDS {
        for i in 0..40 {
            let _ = dienst.add(feld, CatalogTarget::Global, &format!("Wert {i:03}"));
        }
    }

    let begonnen = std::time::Instant::now();
    let uebersicht = dienst.overview(a.sammlung).unwrap();
    let gedauert = begonnen.elapsed();

    // Nicht die Zahl 29, sondern die Liste: sie wächst mit jedem neuen
    // katalogfähigen Feld, und der Test soll dann nicht scheitern, sondern
    // weiter das messen, wofür er da ist.
    assert_eq!(uebersicht.len(), CATALOGABLE_FIELDS.len());
    assert!(
        gedauert < std::time::Duration::from_millis(500),
        "Die Übersicht über {} Felder dauerte {gedauert:?}",
        CATALOGABLE_FIELDS.len()
    );
}
