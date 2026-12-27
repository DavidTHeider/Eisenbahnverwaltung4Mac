//! Searching, filtering, sorting — and the promise that every view agrees.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::Instant;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::search::{FILTERABLE_FIELDS, QUICK_SEARCH_FIELDS, SORTABLE_FIELDS};
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService, SortBy,
};

struct Fixture {
    db: Database,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "ebv-search-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("test.db")).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Fixture { db, collection_id }
}

impl Fixture {
    fn add(&self, area: Area, fields: ItemFields) -> i64 {
        ItemService::new(&self.db)
            .create(self.collection_id, area, &fields)
            .unwrap()
            .id
    }

    fn search(&self) -> SearchService<'_> {
        SearchService::new(&self.db)
    }

    fn names(&self, query: &SearchQuery) -> Vec<String> {
        self.search()
            .find(query)
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect()
    }

    fn query(&self) -> SearchQuery {
        SearchQuery::in_collection(self.collection_id)
    }

    /// Ein Datensatz mit Hersteller und Sammlerwert — für die Auswertung (#269).
    fn item_with(&self, name: &str, hersteller: Option<&str>, wert: Option<f64>) -> i64 {
        self.add(
            Area::Sammlung,
            ItemFields {
                name: name.to_owned(),
                manufacturer: hersteller.map(str::to_owned),
                collector_value: wert,
                ..ItemFields::default()
            },
        )
    }
}

/// A small collection with the variety a real one has.
fn populate(f: &Fixture) {
    f.add(
        Area::Sammlung,
        ItemFields {
            name: "BR 01 1102".to_owned(),
            manufacturer: Some("Märklin".to_owned()),
            category: Some("Dampfloks".to_owned()),
            epoch: Some("III".to_owned()),
            collector_value: Some(320.0),
            ..ItemFields::default()
        },
    );
    f.add(
        Area::Sammlung,
        ItemFields {
            name: "Güterwagen Gbs 254".to_owned(),
            manufacturer: Some("Fleischmann".to_owned()),
            category: Some("Güterwagen".to_owned()),
            epoch: Some("IV".to_owned()),
            collector_value: Some(28.5),
            ..ItemFields::default()
        },
    );
    f.add(
        Area::Suchliste,
        ItemFields {
            name: "V 200 gesucht".to_owned(),
            manufacturer: Some("Roco".to_owned()),
            category: Some("Dieselloks".to_owned()),
            notes: Some("Gerne mit Sound".to_owned()),
            ..ItemFields::default()
        },
    );
    f.add(
        Area::Verkaeufe,
        ItemFields {
            name: "Donnerbüchse".to_owned(),
            manufacturer: Some("Märklin".to_owned()),
            category: Some("Personenwagen".to_owned()),
            sale_price: Some(45.0),
            ..ItemFields::default()
        },
    );
}

// --- Quick search -----------------------------------------------------------

#[test]
fn quick_search_forgives_german_spelling() {
    // The whole point: someone typing without umlauts still finds their model.
    let f = fixture("umlaut");
    populate(&f);

    for term in ["Güterwagen", "guterwagen", "GÜTERWAGEN", "gUtErWaGeN"] {
        let found = f.names(&f.query().matching(term));
        assert_eq!(
            found,
            vec!["Güterwagen Gbs 254"],
            "Suchbegriff {term:?} fand nichts"
        );
    }
}

#[test]
fn quick_search_matches_anywhere_in_a_field() {
    let f = fixture("substring");
    populate(&f);

    assert_eq!(f.names(&f.query().matching("1102")), vec!["BR 01 1102"]);
    assert_eq!(f.names(&f.query().matching("büchse")), vec!["Donnerbüchse"]);
}

#[test]
fn quick_search_finds_words_spread_over_the_fields() {
    // „marklin dampf“ is how people search; no field holds both words.
    let f = fixture("words");
    populate(&f);
    let hits = |text: &str| f.names(&f.query().matching(text));

    assert_eq!(hits("marklin dampf"), vec!["BR 01 1102"]);
    assert_eq!(hits("Dampfloks  Märklin"), vec!["BR 01 1102"]);
    assert_eq!(hits("roco lok sound"), vec!["V 200 gesucht"]);
    assert_eq!(hits("märklin büchse"), vec!["Donnerbüchse"]);
    assert!(hits("märklin güterwagen").is_empty(), "every word counts");
}

#[test]
fn short_words_match_only_where_a_word_begins() {
    // Otherwise „BR 01“ also finds every „BR“ with a 01 somewhere in its number.
    let f = fixture("short");
    for (name, number) in [
        ("BR 01 1102", "L-1"),
        ("BR 44 481", "L-001"),
        ("BR 64", "01"),
    ] {
        f.add(
            Area::Sammlung,
            ItemFields {
                inventory_number: Some(number.to_owned()),
                ..ItemFields::named(name)
            },
        );
    }
    assert_eq!(
        f.names(&f.query().matching("br 01")),
        vec!["BR 01 1102", "BR 64"]
    );
}

#[test]
fn wildcards_are_ordinary_characters() {
    let f = fixture("wildcards");
    f.add(Area::Sammlung, ItemFields::named("Rabatt 100%"));
    f.add(Area::Sammlung, ItemFields::named("Ohne"));
    assert_eq!(f.names(&f.query().matching("%")), vec!["Rabatt 100%"]);
    assert!(f.names(&f.query().matching("_")).is_empty());
}

#[test]
fn quick_search_covers_every_field_it_advertises() {
    // A field on the list that is not actually searched is worse than one that
    // is missing: the user is told it works.
    let f = fixture("fields");
    let unique = "ZZQQXX";

    for field in QUICK_SEARCH_FIELDS {
        let mut fields = ItemFields::named(&format!("Träger für {field}"));
        let marker = format!("{unique}{field}");
        match *field {
            "name" => fields.name = marker.clone(),
            "inventory_number" => fields.inventory_number = Some(marker.clone()),
            "manufacturer" => fields.manufacturer = Some(marker.clone()),
            "category" => fields.category = Some(marker.clone()),
            "gattung" => fields.gattung = Some(marker.clone()),
            "catalog_number" => fields.catalog_number = Some(marker.clone()),
            "article_number" => fields.article_number = Some(marker.clone()),
            "operating_number" => fields.operating_number = Some(marker.clone()),
            "series" => fields.series = Some(marker.clone()),
            "railway_administration" => fields.railway_administration = Some(marker.clone()),
            "storage_location" => fields.storage_location = Some(marker.clone()),
            "notes" => fields.notes = Some(marker.clone()),
            other => panic!("Feld `{other}` ist in der Suchliste, aber nicht in diesem Test"),
        }
        f.add(Area::Sammlung, fields);

        let hits = f.search().find(&f.query().matching(&marker)).unwrap();
        assert_eq!(hits.len(), 1, "Feld `{field}` wird nicht durchsucht");
    }
}

#[test]
fn an_empty_search_term_shows_everything() {
    // "Alle anzeigen" must actually mean all.
    let f = fixture("empty-term");
    populate(&f);

    assert_eq!(f.search().find(&f.query()).unwrap().len(), 4);
    assert_eq!(
        f.search().find(&f.query().matching("   ")).unwrap().len(),
        4
    );
}

#[test]
fn search_never_reaches_into_the_trash() {
    let f = fixture("trash");
    populate(&f);
    let id = f.add(Area::Sammlung, ItemFields::named("Gelöschtes Modell"));
    ItemService::new(&f.db).delete(id).unwrap();

    assert!(f.names(&f.query().matching("Gelöschtes")).is_empty());
    assert_eq!(f.search().count(&f.query()).unwrap(), 4);
}

#[test]
fn search_stays_inside_the_current_collection() {
    let f = fixture("scope");
    populate(&f);
    let other = CollectionService::new(&f.db).create("Fremd", None).unwrap();
    ItemService::new(&f.db)
        .create(
            other.id,
            Area::Sammlung,
            &ItemFields::named("Märklin Fremdling"),
        )
        .unwrap();

    let hits = f.names(&f.query().matching("Märklin"));

    assert_eq!(
        hits.len(),
        2,
        "Ergebnisse aus einer anderen Sammlung: {hits:?}"
    );
}

// --- Areas and filters ------------------------------------------------------

#[test]
fn each_area_can_be_looked_at_on_its_own() {
    let f = fixture("areas");
    populate(&f);

    assert_eq!(
        f.search()
            .find(&f.query().in_area(Area::Sammlung))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        f.search()
            .find(&f.query().in_area(Area::Suchliste))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        f.search()
            .find(&f.query().in_area(Area::Verkaeufe))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn filters_combine_with_each_other_and_with_the_search_term() {
    let f = fixture("combine");
    populate(&f);

    let hits = f.names(
        &f.query()
            .matching("Märklin")
            .filtered_by("category", "Dampfloks"),
    );

    assert_eq!(hits, vec!["BR 01 1102"]);
}

#[test]
fn an_empty_filter_value_finds_what_is_missing() {
    // „Which models have no storage place yet?" — and the count has to be the
    // one the statistics name for that group.
    let f = fixture("missing");
    populate(&f);
    f.add(
        Area::Sammlung,
        ItemFields {
            manufacturer: Some("Piko".to_owned()),
            ..ItemFields::named("Ohne Kategorie")
        },
    );
    assert_eq!(
        f.names(&f.query().filtered_by("category", "")),
        vec!["Ohne Kategorie"]
    );
    assert_eq!(
        f.names(
            &f.query()
                .filtered_by("epoch", "")
                .filtered_by("manufacturer", "Roco")
        ),
        vec!["V 200 gesucht"]
    );
}

#[test]
fn a_filter_value_that_matches_nothing_yields_an_empty_list_not_an_error() {
    let f = fixture("no-match");
    populate(&f);

    assert!(f
        .search()
        .find(&f.query().filtered_by("category", "Zugsets"))
        .unwrap()
        .is_empty());
}

#[test]
fn the_filter_drop_downs_only_offer_values_that_exist() {
    // Offering a manufacturer the collection does not contain leads to an empty
    // result and a puzzled user.
    let f = fixture("distinct");
    populate(&f);

    let manufacturers = f
        .search()
        .distinct_values(f.collection_id, "manufacturer")
        .unwrap();

    assert_eq!(manufacturers, vec!["Fleischmann", "Märklin", "Roco"]);
}

#[test]
fn a_real_column_that_is_not_on_the_allow_list_is_still_refused() {
    // The important half of the defence. `deleted_at` is a genuine column, so
    // without the allow-list the statement would be valid SQL and would quietly
    // succeed — only a name that breaks the syntax would ever be noticed.
    let f = fixture("not-allowed");
    populate(&f);

    let error = f
        .search()
        .find(&f.query().filtered_by("deleted_at", ""))
        .unwrap_err();

    assert!(error.to_user_error().code.starts_with("EBV-"));
}

#[test]
fn an_injected_filter_field_cannot_damage_the_database() {
    let f = fixture("bad-field");
    populate(&f);

    assert!(f
        .search()
        .find(&f.query().filtered_by("notes; DROP TABLE items", "x"))
        .is_err());
    assert_eq!(f.search().count(&f.query()).unwrap(), 4);
}

#[test]
fn a_real_column_that_is_not_sortable_is_still_refused() {
    // Same reasoning as for filters: `notes` is a genuine column, so without
    // the allow-list `ORDER BY notes` would be valid SQL and would quietly
    // succeed. Only a name that breaks the syntax would ever be noticed.
    let f = fixture("not-sortable");
    populate(&f);

    assert!(f
        .search()
        .find(&f.query().sorted_by(SortBy::ascending("notes")))
        .is_err());
}

#[test]
fn an_injected_sort_field_cannot_damage_the_database() {
    let f = fixture("bad-sort");
    populate(&f);

    assert!(f
        .search()
        .find(
            &f.query()
                .sorted_by(SortBy::ascending("name; DROP TABLE items"))
        )
        .is_err());
    assert_eq!(f.search().count(&f.query()).unwrap(), 4);
}

// --- Sorting ----------------------------------------------------------------

#[test]
fn without_a_sort_records_come_back_by_name() {
    let f = fixture("default-sort");
    populate(&f);

    assert_eq!(
        f.names(&f.query()),
        vec![
            "BR 01 1102",
            "Donnerbüchse",
            "Güterwagen Gbs 254",
            "V 200 gesucht"
        ]
    );
}

#[test]
fn sorting_by_a_number_orders_by_value_not_by_text() {
    let f = fixture("numeric-sort");
    populate(&f);

    let sorted = f.names(&f.query().sorted_by(SortBy::descending("collector_value")));

    // 320 before 28.5 — as text, "28.5" would sort after "320".
    assert_eq!(sorted[0], "BR 01 1102");
    assert_eq!(sorted[1], "Güterwagen Gbs 254");
}

#[test]
fn a_second_sort_field_decides_ties_in_the_first() {
    let f = fixture("multi-sort");
    f.add(
        Area::Sammlung,
        ItemFields {
            name: "Zebra".to_owned(),
            manufacturer: Some("Märklin".to_owned()),
            ..ItemFields::default()
        },
    );
    f.add(
        Area::Sammlung,
        ItemFields {
            name: "Adler".to_owned(),
            manufacturer: Some("Märklin".to_owned()),
            ..ItemFields::default()
        },
    );
    f.add(
        Area::Sammlung,
        ItemFields {
            name: "Möwe".to_owned(),
            manufacturer: Some("Roco".to_owned()),
            ..ItemFields::default()
        },
    );

    let sorted = f.names(
        &f.query()
            .sorted_by(SortBy::ascending("manufacturer"))
            .sorted_by(SortBy::descending("name")),
    );

    assert_eq!(sorted, vec!["Zebra", "Adler", "Möwe"]);
}

#[test]
fn sorting_ignores_case_so_names_do_not_split_into_two_blocks() {
    let f = fixture("case-sort");
    for name in ["ice", "Adler", "ICE 3", "adler II"] {
        f.add(Area::Sammlung, ItemFields::named(name));
    }

    let sorted = f.names(&f.query().sorted_by(SortBy::ascending("name")));

    assert_eq!(sorted, vec!["Adler", "adler II", "ice", "ICE 3"]);
}

#[test]
fn repeating_the_same_search_gives_the_same_order() {
    // Without a final tie-break, "next record" could loop instead of advancing.
    let f = fixture("stable");
    for _ in 0..5 {
        f.add(Area::Sammlung, ItemFields::named("Gleicher Name"));
    }

    let first: Vec<i64> = f
        .search()
        .find(&f.query())
        .unwrap()
        .into_iter()
        .map(|i| i.id)
        .collect();
    let second: Vec<i64> = f
        .search()
        .find(&f.query())
        .unwrap()
        .into_iter()
        .map(|i| i.id)
        .collect();

    assert_eq!(first, second);
}

#[test]
fn every_advertised_sort_field_actually_works() {
    let f = fixture("all-sorts");
    populate(&f);

    for field in SORTABLE_FIELDS {
        assert!(
            f.search()
                .find(&f.query().sorted_by(SortBy::ascending(field)))
                .is_ok(),
            "Sortierung nach `{field}` schlägt fehl"
        );
    }
}

#[test]
fn every_advertised_filter_field_actually_works() {
    let f = fixture("all-filters");
    populate(&f);

    for field in FILTERABLE_FIELDS {
        assert!(
            f.search()
                .find(&f.query().filtered_by(field, "irgendwas"))
                .is_ok(),
            "Filter nach `{field}` schlägt fehl"
        );
        assert!(
            f.search().distinct_values(f.collection_id, field).is_ok(),
            "Filterwerte für `{field}` lassen sich nicht laden"
        );
    }
}

// --- Consistency across views (docs/Architektur.md § 3) -------------------------------

#[test]
fn count_and_find_always_agree() {
    // The toolbar shows "1 von 137" from `count`, the list renders `find`.
    // If the two disagree the user sees a number that does not match what is
    // in front of them.
    let f = fixture("count");
    populate(&f);

    let queries = [
        f.query(),
        f.query().matching("Märklin"),
        f.query().in_area(Area::Sammlung),
        f.query().filtered_by("category", "Dampfloks"),
        f.query()
            .matching("a")
            .in_area(Area::Sammlung)
            .sorted_by(SortBy::descending("name")),
    ];

    for query in queries {
        let found = f.search().find(&query).unwrap().len() as i64;
        let counted = f.search().count(&query).unwrap();
        assert_eq!(found, counted, "count und find weichen ab: {query:?}");
    }
}

// --- Performance (Z-2) ------------------------------------------------------

#[test]
fn quick_search_over_ten_thousand_records_stays_under_the_budget() {
    // Z-2: 80 ms at p95. Run here rather than only in a benchmark so the budget
    // cannot quietly slip between releases. The test profile in the workspace
    // manifest is optimised on purpose — an unoptimised build compiles the
    // embedded SQLite without optimisation and measures a different program.
    let f = fixture("perf");
    let service = ItemService::new(&f.db);

    f.db.with_connection(|conn| conn.execute_batch("BEGIN"))
        .unwrap();
    for index in 0..10_000 {
        service
            .create(
                f.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: format!("Modell {index} Güterwagen"),
                    manufacturer: Some(if index % 2 == 0 { "Märklin" } else { "Roco" }.to_owned()),
                    category: Some("Güterwagen".to_owned()),
                    notes: Some(format!("Notiz zu Datensatz {index}")),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }
    f.db.with_connection(|conn| conn.execute_batch("COMMIT"))
        .unwrap();

    let mut timings = Vec::new();
    for term in ["guterwagen", "Märklin", "9876", "Notiz zu Datensatz 42"] {
        let started = Instant::now();
        let hits = f.search().find(&f.query().matching(term)).unwrap();
        timings.push(started.elapsed());
        assert!(!hits.is_empty(), "Suchbegriff {term:?} fand nichts");
    }

    let slowest = timings.iter().max().copied().unwrap_or_default();

    // Die Zahl steht immer da, auch wenn sie unter der Schranke bleibt: eine
    // Verschlechterung von 15 auf 70 ms ist noch grün und trotzdem eine
    // Verschlechterung.
    println!(
        "Langsamste Suche über 10 000 Datensätze: {} ms",
        slowest.as_millis()
    );

    assert!(
        slowest.as_millis() <= budget_ms(),
        "Langsamste Suche über 10 000 Datensätze: {} ms, Schranke {} ms (Z-2). Alle: {timings:?}",
        slowest.as_millis(),
        budget_ms()
    );
}

/// Die Schranke, gegen die dieser Lauf misst.
///
/// Bewusst weiter als die 80 ms aus Z-2 — und überall gleich, ohne Sonderfall
/// für fremde Rechner.
///
/// Dieser Test ist ein Stolperdraht, keine Messung. Er läuft mitten in
/// `just check`, während der Rechner übersetzt; auf einem geteilten Läufer
/// teilen sich außerdem mehrere Aufträge dieselben Kerne. Eine Schranke genau
/// auf dem Budget wird unter solcher Last rot, ohne dass am Programm etwas
/// schlechter geworden wäre — und ein Tor, das aus solchen Gründen rot wird,
/// wird nach dem dritten Mal ignoriert. Dann fängt es gar nichts mehr. Genau
/// das ist beim Einbau zweimal passiert, hier und im Benchmark.
///
/// Gefangen wird hier deshalb die Größenordnung: eine Suche, die eine halbe
/// Sekunde braucht, ist auch für einen Nutzer zu langsam. Das Budget aus Z-2
/// misst `just bench` — auf einem ruhigen Rechner und mit p95 statt einem
/// einzelnen Lauf. Die gemessene Zahl steht auch hier in jedem Protokoll.
fn budget_ms() -> u128 {
    500
}

// --- Seitenweises Laden (Z-2) ------------------------------------------------

#[test]
fn eine_seite_liefert_genau_den_ausschnitt_in_der_richtigen_reihenfolge() {
    // Z-2: Das Fenster soll benutzbar sein, bevor 10 000 Datensätze über die
    // Brücke gegangen sind. Dafür muss ein Ausschnitt derselben Reihenfolge
    // folgen wie die Gesamtliste — sonst springt die Auswahl beim Nachladen.
    let f = fixture("seite");
    let service = ItemService::new(&f.db);
    for name in ["Delta", "Alpha", "Charlie", "Bravo", "Echo"] {
        service
            .create(
                f.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: name.to_owned(),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }

    let query = f.query();
    let alle: Vec<String> = f
        .search()
        .find(&query)
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();

    let erste: Vec<String> = f
        .search()
        .page(&query, 0, 2)
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    let zweite: Vec<String> = f
        .search()
        .page(&query, 2, 2)
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();

    assert_eq!(erste, alle[0..2], "Die erste Seite weicht ab");
    assert_eq!(zweite, alle[2..4], "Die zweite Seite weicht ab");
}

#[test]
fn eine_seite_hinter_dem_ende_ist_leer_statt_ein_fehler() {
    // Beim Nachladen fragt die Oberfläche notfalls einmal zu weit. Das ist kein
    // Fehlerfall, sondern das Ende der Liste.
    let f = fixture("seite-ende");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "Einziger".to_owned(),
                ..ItemFields::default()
            },
        )
        .unwrap();

    assert!(f.search().page(&f.query(), 50, 10).unwrap().is_empty());
}

#[test]
fn eine_seite_ohne_grenze_ist_die_ganze_liste() {
    let f = fixture("seite-alles");
    let service = ItemService::new(&f.db);
    for index in 0..5 {
        service
            .create(
                f.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: format!("Modell {index}"),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }

    assert_eq!(f.search().page(&f.query(), 0, 0).unwrap().len(), 5);
}

// --- Kurzfassungen für die Trefferliste (#96) --------------------------------

#[test]
fn die_kurzfassung_folgt_derselben_reihenfolge_wie_die_volle_suche() {
    // docs/Architektur.md § 3: alle Sichten zeigen dieselbe Ergebnismenge in derselben
    // Sortierung. Die Kurzfassung lässt Felder weg, keine Zeilen — und sie
    // ordnet nicht anders.
    let f = fixture("kurzfassung-reihenfolge");
    let service = ItemService::new(&f.db);
    for name in ["Delta", "Alpha", "Charlie", "Bravo", "Echo"] {
        service
            .create(
                f.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: name.to_owned(),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }

    let query = f.query();
    let voll: Vec<i64> = f
        .search()
        .find(&query)
        .unwrap()
        .into_iter()
        .map(|i| i.id)
        .collect();
    let kurz: Vec<i64> = f
        .search()
        .summaries(&query, 0, 0)
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();

    assert_eq!(kurz, voll, "Kurzfassung und volle Suche ordnen verschieden");
}

#[test]
fn die_kurzfassung_traegt_alles_was_die_listensichten_zeigen() {
    // Ein Feld, das eine Sicht anzeigt und die Kurzfassung nicht mitbringt,
    // steht in der Liste als Leerstelle — und niemand merkt, woran es liegt.
    let f = fixture("kurzfassung-felder");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01 1102".to_owned(),
                manufacturer: Some("Märklin".to_owned()),
                category: Some("Dampfloks".to_owned()),
                inventory_number: Some("INV-1".to_owned()),
                scale: Some("H0".to_owned()),
                epoch: Some("III".to_owned()),
                storage_location: Some("Vitrine 2".to_owned()),
                condition: Some("neuwertig".to_owned()),
                purchase_price: Some(249.9),
                sale_price: Some(300.0),
                collector_value: Some(320.0),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let kurz = f.search().summaries(&f.query(), 0, 0).unwrap();
    let eintrag = kurz.first().expect("ein Datensatz");

    assert_eq!(eintrag.name, "BR 01 1102");
    assert_eq!(eintrag.manufacturer.as_deref(), Some("Märklin"));
    assert_eq!(eintrag.category.as_deref(), Some("Dampfloks"));
    assert_eq!(eintrag.inventory_number.as_deref(), Some("INV-1"));
    assert_eq!(eintrag.scale.as_deref(), Some("H0"));
    assert_eq!(eintrag.epoch.as_deref(), Some("III"));
    assert_eq!(eintrag.storage_location.as_deref(), Some("Vitrine 2"));
    assert_eq!(eintrag.condition.as_deref(), Some("neuwertig"));
    assert_eq!(eintrag.purchase_price, Some(249.9));
    assert_eq!(eintrag.sale_price, Some(300.0));
    assert_eq!(eintrag.collector_value, Some(320.0));
    assert_eq!(eintrag.area, Area::Sammlung);
}

#[test]
fn die_kurzfassung_laesst_sich_seitenweise_holen() {
    let f = fixture("kurzfassung-seiten");
    let service = ItemService::new(&f.db);
    for index in 0..5 {
        service
            .create(
                f.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: format!("Modell {index}"),
                    ..ItemFields::default()
                },
            )
            .unwrap();
    }

    let query = f.query();
    let alle = f.search().summaries(&query, 0, 0).unwrap();
    let seite = f.search().summaries(&query, 2, 2).unwrap();

    assert_eq!(seite.len(), 2);
    assert_eq!(seite[0].id, alle[2].id);
    assert_eq!(seite[1].id, alle[3].id);
}

#[test]
fn die_kurzfassung_ist_deutlich_kleiner_als_der_volle_datensatz() {
    // Der Grund für ihre Existenz. Ohne diese Prüfung könnte jemand ein Feld
    // nach dem anderen ergänzen, bis der Unterschied verschwunden ist.
    let f = fixture("kurzfassung-groesse");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01 1102".to_owned(),
                notes: Some("N".repeat(400)),
                model_description: Some("M".repeat(400)),
                prototype_description: Some("V".repeat(400)),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let query = f.query();
    let voll = serde_json::to_string(&f.search().find(&query).unwrap()).unwrap();
    let kurz = serde_json::to_string(&f.search().summaries(&query, 0, 0).unwrap()).unwrap();

    assert!(
        kurz.len() * 2 < voll.len(),
        "Kurzfassung {} Bytes, vollständig {} Bytes — der Unterschied trägt nicht mehr",
        kurz.len(),
        voll.len()
    );
}

// --- Auswertungen (#269) -----------------------------------------------------

#[test]
fn the_statistics_count_and_sum_over_the_result_set() {
    let f = fixture("auswertung");
    for (name, hersteller, wert) in [
        ("BR 01", Some("Märklin"), Some(450.0)),
        ("BR 44", Some("Märklin"), Some(300.0)),
        ("V 200", Some("Roco"), Some(200.0)),
    ] {
        f.item_with(name, hersteller, wert);
    }

    let auswertung = f
        .search()
        .statistics(&SearchQuery::in_collection(f.collection_id))
        .unwrap();

    let hersteller = auswertung
        .iter()
        .find(|feld| feld.field == "manufacturer")
        .expect("Hersteller fehlt");
    // Der häufigste zuerst — danach fragt man zuerst.
    assert_eq!(hersteller.groups[0].value, "Märklin");
    assert_eq!(hersteller.groups[0].count, 2);
    assert!((hersteller.groups[0].collector_value - 750.0).abs() < f64::EPSILON);
}

#[test]
fn the_statistics_follow_the_narrowed_search_and_not_the_whole_collection() {
    // Eine Auswertung, die über einen anderen Bestand rechnet als die Liste
    // daneben, wäre schlimmer als keine: sie sähe aus wie eine Antwort.
    let f = fixture("auswertung-eingegrenzt");
    f.item_with("BR 01", Some("Märklin"), Some(450.0));
    f.item_with("V 200", Some("Roco"), Some(200.0));

    let auswertung = SearchService::new(&f.db)
        .statistics(
            &SearchQuery::in_collection(f.collection_id).filtered_by("manufacturer", "Roco"),
        )
        .unwrap();

    let hersteller = auswertung
        .iter()
        .find(|feld| feld.field == "manufacturer")
        .expect("Hersteller fehlt");
    assert_eq!(hersteller.groups.len(), 1);
    assert_eq!(hersteller.groups[0].value, "Roco");
}

#[test]
fn records_without_a_value_form_their_own_group_instead_of_vanishing() {
    // Sonst gehen die Anzahlen nicht mehr zur Trefferzahl auf, und der Nutzer
    // zählt zu Recht nach.
    let f = fixture("auswertung-ohne");
    f.item_with("BR 01", Some("Märklin"), Some(450.0));
    f.item_with("Namenlos", None, None);

    let auswertung = SearchService::new(&f.db)
        .statistics(&SearchQuery::in_collection(f.collection_id))
        .unwrap();

    let hersteller = auswertung
        .iter()
        .find(|feld| feld.field == "manufacturer")
        .expect("Hersteller fehlt");
    let summe: i64 = hersteller.groups.iter().map(|gruppe| gruppe.count).sum();
    assert_eq!(summe, 2, "Jeder Treffer steht in genau einer Gruppe");
    assert!(hersteller
        .groups
        .iter()
        .any(|gruppe| gruppe.value.is_empty()));
}
