//! Import and export against real files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::import_export::{IMPORTABLE_FIELDS, MAX_IMPORT_BYTES};
use eisenbahn_core::services::{
    Area, CollectionService, ImportExportService, ItemFields, ItemService, SearchQuery,
    SearchService,
};

struct Fixture {
    db: Database,
    dir: PathBuf,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "ebv-io-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Fixture {
        db,
        dir,
        collection_id,
    }
}

impl Fixture {
    fn io(&self) -> ImportExportService<'_> {
        ImportExportService::new(&self.db)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    /// Writes a CSV with a leading byte-order mark, the way Excel does.
    fn write_with_bom(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.dir.join(name);
        let mut bytes = b"\xef\xbb\xbf".to_vec();
        bytes.extend_from_slice(contents.as_bytes());
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        SearchService::new(&self.db)
            .find(&SearchQuery::in_collection(self.collection_id))
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect()
    }
}

fn mapping(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(column, field)| ((*column).to_owned(), (*field).to_owned()))
        .collect()
}

// --- Preview ----------------------------------------------------------------

#[test]
fn the_preview_shows_what_is_in_the_file_before_anything_is_written() {
    let f = fixture("preview");
    let path = f.write(
        "liste.csv",
        "Bezeichnung;Hersteller;Kategorie\nBR 01;Märklin;Dampfloks\nBR 44;Roco;Dampfloks\n",
    );

    let preview = f.io().preview(&path).unwrap();

    assert_eq!(
        preview.columns,
        vec!["Bezeichnung", "Hersteller", "Kategorie"]
    );
    assert_eq!(preview.total_rows, 2);
    assert_eq!(preview.rows[0], vec!["BR 01", "Märklin", "Dampfloks"]);
    assert!(f.names().is_empty(), "Die Vorschau hat bereits geschrieben");
}

#[test]
fn german_headings_are_recognised_and_unknown_ones_are_shown() {
    // Guessing a column wrong produces a collection that looks right and is
    // wrong — so anything unclear is surfaced instead.
    let f = fixture("guess");
    let path = f.write(
        "liste.csv",
        "Bezeichnung;Hersteller;Regalbrett;Nenngröße\nBR 01;Märklin;links;H0\n",
    );

    let preview = f.io().preview(&path).unwrap();

    assert_eq!(
        preview
            .suggested_mapping
            .get("Bezeichnung")
            .map(String::as_str),
        Some("name")
    );
    assert_eq!(
        preview
            .suggested_mapping
            .get("Hersteller")
            .map(String::as_str),
        Some("manufacturer")
    );
    assert_eq!(
        preview
            .suggested_mapping
            .get("Nenngröße")
            .map(String::as_str),
        Some("scale")
    );
    assert_eq!(preview.unmatched_columns, vec!["Regalbrett"]);
}

#[test]
fn a_byte_order_mark_does_not_break_the_first_heading() {
    // Excel writes one. Left in, it would turn „Bezeichnung" into something
    // that matches no field, and every import would fail on the name column.
    // The CSV reader handles it today; this test guards the outcome, not the
    // implementation, so replacing the reader cannot reintroduce the problem.
    let f = fixture("bom");
    let path = f.write_with_bom("excel.csv", "Bezeichnung;Hersteller\nBR 01;Märklin\n");

    let preview = f.io().preview(&path).unwrap();

    assert_eq!(preview.columns[0], "Bezeichnung");
    assert_eq!(
        preview
            .suggested_mapping
            .get("Bezeichnung")
            .map(String::as_str),
        Some("name")
    );
}

#[test]
fn commas_semicolons_and_tabs_are_all_understood() {
    let f = fixture("separators");
    for (name, contents) in [
        ("semikolon.csv", "Bezeichnung;Hersteller\nBR 01;Märklin\n"),
        ("komma.csv", "Bezeichnung,Hersteller\nBR 01,Märklin\n"),
        ("tab.csv", "Bezeichnung\tHersteller\nBR 01\tMärklin\n"),
    ] {
        let path = f.write(name, contents);
        let preview = f.io().preview(&path).unwrap();
        assert_eq!(
            preview.columns,
            vec!["Bezeichnung", "Hersteller"],
            "Trennzeichen in {name} nicht erkannt"
        );
    }
}

// --- Import -----------------------------------------------------------------

#[test]
fn a_clean_file_imports_completely() {
    let f = fixture("import");
    let path = f.write(
        "liste.csv",
        "Bezeichnung;Hersteller;Kaufpreis\nBR 01;Märklin;249,90\nBR 44;Roco;180,00\n",
    );

    let report = f
        .io()
        .import(
            &path,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[
                ("Bezeichnung", "name"),
                ("Hersteller", "manufacturer"),
                ("Kaufpreis", "purchase_price"),
            ]),
        )
        .unwrap();

    assert_eq!(report.imported, 2);
    assert_eq!(report.skipped, 0);
    assert!(report.problems.is_empty());

    let items = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap();
    assert_eq!(items[0].fields.purchase_price, Some(249.90));
    assert_eq!(items[0].area, Area::Sammlung);
}

#[test]
fn one_bad_row_does_not_cost_the_user_the_other_399() {
    let f = fixture("partial");
    let path = f.write(
        "liste.csv",
        "Bezeichnung;Kaufpreis\nBR 01;249,90\nBR 44;teuer\n;100,00\nBR 50;180,00\n",
    );

    let report = f
        .io()
        .import(
            &path,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[("Bezeichnung", "name"), ("Kaufpreis", "purchase_price")]),
        )
        .unwrap();

    // The row with the unreadable price arrives without it. Only the one that
    // has no name cannot become a record.
    assert_eq!(report.imported, 3);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.problems.len(), 2);
    assert_eq!(report.problems_en.len(), 2);
    // The row number has to be the one the user sees when they open the file.
    assert!(
        report.problems[0].starts_with("Zeile 3:"),
        "{:?}",
        report.problems
    );
    assert!(report.problems[0].contains("teuer"));
    assert!(report.problems[0].contains("Kaufpreis"));
    assert!(report.problems[1].starts_with("Zeile 4:"));
    assert!(report.problems_en[0].starts_with("Row 3:"));
    assert_eq!(f.names(), vec!["BR 01", "BR 44", "BR 50"]);
}

#[test]
fn what_does_not_fit_its_field_moves_to_the_notes() {
    // The report is gone once it is closed. What the file said is not.
    let f = fixture("import-leftovers");
    let path = f.write(
        "liste.csv",
        "Bezeichnung;Kaufpreis;Gekauft am;Baujahr;Bemerkungen\n\
         VT 11.5;viel;31.02.2020;um 1957;Erbstück\n",
    );
    let service = f.io();
    let mapping = service.preview(&path).unwrap().suggested_mapping;
    let report = service
        .import(&path, f.collection_id, Area::Sammlung, &mapping)
        .unwrap();
    assert_eq!((report.imported, report.skipped), (1, 0));
    assert_eq!(report.problems.len(), 3);

    let items = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap();
    let fields = &items[0].fields;
    assert_eq!(fields.purchase_price, None);
    assert_eq!(fields.purchase_date, None);
    assert_eq!(fields.year_built, None);
    assert_eq!(
        fields.notes.as_deref(),
        Some("Erbstück\nKaufpreis: viel\nGekauft am: 31.02.2020\nBaujahr: um 1957")
    );
}

#[test]
fn common_headings_are_recognised() {
    let f = fixture("import-headings");
    for (heading, field) in [
        ("Artikel-Nr.", "article_number"),
        ("Art.-Nr.", "article_number"),
        ("Bestellnummer", "article_number"),
        ("Art", "category"),
        ("Standort", "storage_location"),
        ("Notizen", "notes"),
        ("Preis (€)", "purchase_price"),
        ("Kaufdatum", "purchase_date"),
        ("Händler", "seller"),
        ("Spur", "scale"),
        ("OVP", "original_packaging"),
        ("Länge (mm)", "length_mm"),
        ("Manufacturer", "manufacturer"),
        ("Storage location", "storage_location"),
    ] {
        let path = f.write("kopf.csv", &format!("Bezeichnung;{heading}\nBR 01;x\n"));
        let preview = f.io().preview(&path).unwrap();
        assert_eq!(
            preview.suggested_mapping.get(heading).map(String::as_str),
            Some(field),
            "{heading}"
        );
    }
    // The exact caption wins over a mere synonym, wherever it stands.
    let path = f.write("zwei.csv", "Modell;Bezeichnung;Preis;Kaufpreis\na;b;1;2\n");
    let preview = f.io().preview(&path).unwrap();
    assert_eq!(preview.unmatched_columns, vec!["Modell", "Preis"]);
}

#[test]
fn an_import_without_a_name_column_is_refused_before_it_starts() {
    let f = fixture("noname");
    let path = f.write("liste.csv", "Hersteller\nMärklin\n");

    let shown = f
        .io()
        .import(
            &path,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[("Hersteller", "manufacturer")]),
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-IMP-0004");
    assert!(shown.remedy.contains("Bezeichnung"));
    assert!(f.names().is_empty());
}

#[test]
fn imported_records_land_in_the_area_the_user_chose() {
    let f = fixture("area");
    let path = f.write("wunsch.csv", "Bezeichnung\nV 200\n");

    f.io()
        .import(
            &path,
            f.collection_id,
            Area::Suchliste,
            &mapping(&[("Bezeichnung", "name")]),
        )
        .unwrap();

    let items = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap();
    assert_eq!(items[0].area, Area::Suchliste);
}

#[test]
fn an_unknown_target_field_is_refused_rather_than_silently_dropped() {
    let f = fixture("badfield");
    let path = f.write("liste.csv", "Bezeichnung;X\nBR 01;y\n");

    let shown = f
        .io()
        .import(
            &path,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[("Bezeichnung", "name"), ("X", "gibt_es_nicht")]),
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-IMP-0003");
}

#[test]
fn a_file_that_is_not_a_table_is_reported_readably() {
    let f = fixture("garbage");
    let path = f.write("kaputt.xlsx", "Das hier ist kein Excel.");

    let shown = f.io().preview(&path).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-IMP-0002");
    assert!(!shown.message.contains("Error"));
}

#[test]
fn an_unsupported_file_type_names_what_would_work() {
    let f = fixture("wrongtype");
    let path = f.write("bild.png", "x");

    let shown = f.io().preview(&path).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-IMP-0001");
    assert!(shown.remedy.contains("csv"));
    assert!(shown.remedy.contains("xlsx"));
}

// --- Export -----------------------------------------------------------------

#[test]
fn an_export_and_a_re_import_lose_nothing() {
    // The strongest statement about both directions at once: what comes out
    // must be exactly what goes back in.
    //
    // Der Datensatz kommt aus `common::jedes_feld_eigen()` und trägt in
    // **jedem** Feld einen eigenen Wert (#333). Vorher waren es zehn von
    // achtundfünfzig — und die vierzehn Felder, die mit 1.4.3 dazukamen, fehlten
    // still in `IMPORTABLE_FIELDS`. Ein Export war damit keine Sicherung: wer
    // ihn zurückspielte, verlor Decoder, Inventur, Handel und Bewertung, ohne
    // dass irgendwo etwas dazu stand.
    let f = fixture("roundtrip");
    let fields = common::jedes_feld_eigen();
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();

    let exported = f.dir.join("export.csv");
    let all: Vec<String> = IMPORTABLE_FIELDS.iter().map(|s| (*s).to_owned()).collect();
    let count = f
        .io()
        .export(
            &exported,
            &SearchQuery::in_collection(f.collection_id),
            &all,
            false,
        )
        .unwrap();
    assert_eq!(count, 1);

    // Import back into a second collection and compare field by field.
    let target = CollectionService::new(&f.db)
        .create("Zurück", None)
        .unwrap();
    let preview = f.io().preview(&exported).unwrap();
    assert!(
        preview.unmatched_columns.is_empty(),
        "Eigene Exportspalten nicht wiedererkannt: {:?}",
        preview.unmatched_columns
    );

    let report = f
        .io()
        .import(
            &exported,
            target.id,
            Area::Sammlung,
            &preview.suggested_mapping,
        )
        .unwrap();
    assert_eq!(report.imported, 1, "{:?}", report.problems);

    let back = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(target.id))
        .unwrap();
    assert_eq!(back[0].fields, fields);
}

#[test]
fn the_user_decides_which_columns_the_export_has_and_in_what_order() {
    // The old application exported six fixed fields in one fixed order.
    let f = fixture("columns");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                manufacturer: Some("Märklin".to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let path = f.dir.join("export.csv");
    f.io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id),
            &["manufacturer".to_owned(), "name".to_owned()],
            false,
        )
        .unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    let heading = text.lines().next().unwrap_or_default();
    assert!(
        heading.contains("Hersteller;Bezeichnung"),
        "Kopfzeile: {heading}"
    );
}

#[test]
fn the_export_carries_the_german_captions_not_the_column_names() {
    let f = fixture("captions");
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &ItemFields::named("BR 01"))
        .unwrap();

    let path = f.dir.join("export.csv");
    f.io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id),
            &["railway_administration".to_owned()],
            false,
        )
        .unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Bahnverwaltung"));
    assert!(!text.contains("railway_administration"));
}

#[test]
fn a_csv_export_opens_in_a_german_excel_with_correct_umlauts() {
    let f = fixture("excel");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields::named("Güterwagen Öchsle"),
        )
        .unwrap();

    let path = f.dir.join("export.csv");
    f.io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id),
            &[],
            false,
        )
        .unwrap();

    let bytes = std::fs::read(&path).unwrap();
    assert!(
        bytes.starts_with(b"\xef\xbb\xbf"),
        "Ohne BOM zeigt Excel Umlaute falsch"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("Güterwagen Öchsle"));
    assert!(text.contains(';'), "Deutsches Excel erwartet Semikolon");
}

#[test]
fn an_xlsx_export_can_be_read_back() {
    let f = fixture("xlsx");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                manufacturer: Some("Märklin".to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let path = f.dir.join("export.xlsx");
    f.io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id),
            &["name".to_owned(), "manufacturer".to_owned()],
            false,
        )
        .unwrap();

    let preview = f.io().preview(&path).unwrap();
    assert_eq!(preview.columns, vec!["Bezeichnung", "Hersteller"]);
    assert_eq!(preview.rows[0], vec!["BR 01", "Märklin"]);
}

#[test]
fn the_export_follows_the_current_search_not_the_whole_collection() {
    let f = fixture("filtered");
    let items = ItemService::new(&f.db);
    items
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields::named("Bleibt"),
        )
        .unwrap();
    items
        .create(
            f.collection_id,
            Area::Suchliste,
            &ItemFields::named("Gefiltert"),
        )
        .unwrap();

    let path = f.dir.join("export.csv");
    let count = f
        .io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id).in_area(Area::Sammlung),
            &["name".to_owned()],
            false,
        )
        .unwrap();

    assert_eq!(count, 1);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Bleibt"));
    assert!(!text.contains("Gefiltert"));
}

#[test]
fn an_export_of_an_empty_result_still_writes_the_headings() {
    // An empty file with no headings looks like the export failed.
    let f = fixture("empty");
    let path = f.dir.join("export.csv");

    let count = f
        .io()
        .export(
            &path,
            &SearchQuery::in_collection(f.collection_id),
            &["name".to_owned()],
            false,
        )
        .unwrap();

    assert_eq!(count, 0);
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("Bezeichnung"));
}

#[test]
fn only_the_headings_follow_the_language_never_the_contents() {
    // Eine Datei, deren **Inhalt** von einer Oberflächeneinstellung abhängt,
    // wäre eine Falle: wer sie in einem halben Jahr wieder einliest, weiß
    // nicht mehr, in welcher Sprache er damals stand (#162).
    //
    // Seit #504 gilt das für den **Text** der Datensätze — „Märklin" bleibt
    // „Märklin". Die **Schreibweise einer Zahl** folgt dagegen der Sprache,
    // wie in der Oberfläche auch; der Wert ändert sich dabei nicht, und der
    // Import liest beide Trenner. Die Prüfung dazu steht weiter unten unter
    // `die_zahlen_im_export_folgen_derselben_sprache_wie_die_ueberschriften`.
    let f = fixture("export-sprache");
    let (db, dir, collection) = (&f.db, f.dir.clone(), f.collection_id);
    ItemService::new(db)
        .create(
            collection,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                manufacturer: Some("Märklin".to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let felder = vec!["name".to_owned(), "manufacturer".to_owned()];
    let service = ImportExportService::new(db);
    let query = SearchQuery::in_collection(collection);

    let deutsch = dir.join("de.csv");
    let englisch = dir.join("en.csv");
    service.export(&deutsch, &query, &felder, false).unwrap();
    service.export(&englisch, &query, &felder, true).unwrap();

    let de = std::fs::read_to_string(&deutsch).unwrap();
    let en = std::fs::read_to_string(&englisch).unwrap();

    assert!(de.contains("Bezeichnung") && de.contains("Hersteller"));
    assert!(en.contains("Name") && en.contains("Manufacturer"));
    // Der Inhalt ist in beiden derselbe.
    assert!(de.contains("BR 01") && de.contains("Märklin"));
    assert!(en.contains("BR 01") && en.contains("Märklin"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_import_mapping_survives_a_change_of_language() {
    // Die Zuordnung hängt am **Schlüssel**, nicht an der Beschriftung. Sonst
    // bräche ein Importprofil, sobald jemand die Sprache umstellt.
    let f = fixture("import-sprache");
    let (db, dir, collection) = (&f.db, f.dir.clone(), f.collection_id);
    let datei = dir.join("english.csv");
    std::fs::write(&datei, "Name;Manufacturer\nBR 01;Märklin\n").unwrap();

    let mapping: std::collections::BTreeMap<String, String> = [
        ("Name".to_owned(), "name".to_owned()),
        ("Manufacturer".to_owned(), "manufacturer".to_owned()),
    ]
    .into_iter()
    .collect();

    let bericht = ImportExportService::new(db)
        .import(&datei, collection, Area::Sammlung, &mapping)
        .unwrap();

    assert_eq!(bericht.imported, 1);
    assert_eq!(bericht.skipped, 0);

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Grenzen und stille Änderungen (#227) -----------------------------------

#[test]
fn eine_uebergrosse_datei_wird_benannt_statt_gelesen() {
    // `read_csv` las die ganze Datei mit `fs::read` in den Speicher, bevor
    // irgendetwas geprüft war. Wer versehentlich eine 2-GB-Datei auswählt,
    // bekam keinen Hinweis, sondern eine Anwendung, die verschwindet (#227).
    let f = fixture("import-zu-gross");
    let datei = f.dir.join("riesig.csv");
    // Knapp über die Grenze, ohne wirklich Gigabyte zu schreiben: die Prüfung
    // sieht die Dateigröße, nicht den Inhalt.
    let zeile = format!("{}\n", "x".repeat(1024));
    let mut inhalt = String::from("Bezeichnung\n");
    while inhalt.len() as u64 <= MAX_IMPORT_BYTES {
        inhalt.push_str(&zeile);
    }
    std::fs::write(&datei, inhalt).unwrap();

    let shown = ImportExportService::new(&f.db)
        .preview(&datei)
        .expect_err("Eine übergroße Datei wurde eingelesen")
        .to_user_error();

    assert_eq!(shown.code, "EBV-IO-0004");
}

#[test]
fn files_from_older_spreadsheets_keep_their_umlauts() {
    // „CSV" without further ado is Windows-1252 from Excel on Windows and Mac
    // Roman from Excel on a Mac. Both used to be refused, with the advice to
    // convert the file first — a hurdle for exactly those who need the import.
    let f = fixture("import-encodings");
    let windows: &[u8] = b"Bezeichnung;Notizen\nK\xf6f \x84Gr\xfcn\x93;149,00 \x80 \x96 gro\xdf\n";
    let mac: &[u8] = b"Bezeichnung;Notizen\rK\x9af \xe3Gr\x9fn\xd2;149,00 \xdb \xd0 gro\xa7\r";
    let utf16: Vec<u8> = "\u{feff}Bezeichnung;Notizen\r\nKöf „Grün“;149,00 € – groß\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for (name, bytes) in [("windows", windows), ("mac", mac), ("utf16", &utf16)] {
        let file = f.dir.join(format!("{name}.csv"));
        std::fs::write(&file, bytes).unwrap();
        let preview = ImportExportService::new(&f.db).preview(&file).unwrap();
        assert_eq!(preview.columns, vec!["Bezeichnung", "Notizen"], "{name}");
        assert_eq!(
            preview.rows,
            vec![vec!["Köf „Grün“", "149,00 € – groß"]],
            "{name}"
        );
    }
}

#[test]
fn a_file_that_is_no_text_is_named_and_not_taken_apart() {
    let f = fixture("import-binary");
    let file = f.dir.join("bild.csv");
    std::fs::write(&file, b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\xff").unwrap();

    let shown = ImportExportService::new(&f.db)
        .preview(&file)
        .expect_err("Eine Bilddatei wurde als Tabelle eingelesen")
        .to_user_error();

    assert_eq!(shown.code, "EBV-IO-0005");
}

#[test]
fn zwei_spalten_auf_dasselbe_feld_werden_benannt() {
    // Ohne Prüfung gewann die spätere Spalte, und die frühere verschwand
    // lautlos (#227).
    let f = fixture("import-doppelt");
    let datei = f.dir.join("doppelt.csv");
    std::fs::write(&datei, "Name;Bezeichnung\nBR 01;BR 01 anders\n").unwrap();

    let mut mapping = BTreeMap::new();
    mapping.insert("Name".to_owned(), "name".to_owned());
    mapping.insert("Bezeichnung".to_owned(), "name".to_owned());

    let shown = ImportExportService::new(&f.db)
        .import(&datei, f.collection_id, Area::Sammlung, &mapping)
        .expect_err("Zwei Spalten auf dasselbe Feld wurden angenommen")
        .to_user_error();

    assert_eq!(shown.code, "EBV-IO-0006");
}

#[test]
fn ein_gescheiterter_export_laesst_die_vorherige_datei_stehen() {
    // Geschrieben wurde direkt auf das Ziel: CSV kürzt die vorhandene Datei
    // sofort und schreibt sie für den BOM ein zweites Mal. Ein Abbruch
    // dazwischen ließ eine zerschnittene Datei zurück, wo vorher eine gute lag
    // (#227).
    let f = fixture("export-abbruch");
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &ItemFields::named("BR 01"))
        .unwrap();

    // Ein Ziel in einem Ordner, den es nicht gibt: das Schreiben scheitert.
    let ziel = f.dir.join("gibtesnicht").join("export.csv");
    let vorher = f.dir.join("vorhanden.csv");
    std::fs::write(&vorher, "wichtig\n").unwrap();

    assert!(f
        .io()
        .export(
            &ziel,
            &SearchQuery::in_collection(f.collection_id),
            &["name".to_owned()],
            false,
        )
        .is_err());

    // Und die danebenliegende Datei ist unangetastet.
    assert_eq!(std::fs::read_to_string(&vorher).unwrap(), "wichtig\n");
    assert!(!f.dir.join("gibtesnicht").exists());
}

// --- Der Import erkennt Bekanntes (#265) -------------------------------------

#[test]
fn a_row_whose_inventory_number_is_already_there_is_skipped_and_named() {
    // Wer eine Tabelle zweimal einliest — weil der erste Lauf abgebrochen
    // schien —, hatte seine Sammlung doppelt. Es fiel erst in der Preistabelle
    // auf, und dann war die Summe falsch.
    let f = fixture("import-dublette");
    let datei = f.write(
        "modelle.csv",
        "Bezeichnung;Inventarnummer\nBR 01 1102;A-100\nV 200 007;A-200\n",
    );
    let zuordnung = mapping(&[
        ("Bezeichnung", "name"),
        ("Inventarnummer", "inventory_number"),
    ]);

    let erster = f
        .io()
        .import(&datei, f.collection_id, Area::Sammlung, &zuordnung)
        .unwrap();
    assert_eq!(erster.imported, 2);

    let zweiter = f
        .io()
        .import(&datei, f.collection_id, Area::Sammlung, &zuordnung)
        .unwrap();

    assert_eq!(zweiter.imported, 0, "Nichts doppelt angelegt");
    assert_eq!(zweiter.skipped, 2);
    assert!(
        zweiter.problems.iter().any(|zeile| zeile.contains("A-100")),
        "Der Bericht nennt die Nummer, damit der Nutzer weiß, welche gemeint ist: {:?}",
        zweiter.problems
    );
    assert_eq!(f.names().len(), 2);
}

#[test]
fn the_same_number_twice_inside_one_file_is_caught_as_well() {
    // Sonst legt derselbe Lauf an, was er im nächsten Schritt beanstandet
    // hätte.
    let f = fixture("import-dublette-datei");
    let datei = f.write(
        "modelle.csv",
        "Bezeichnung;Inventarnummer\nBR 01;A-100\nBR 01 nochmal;a-100 \n",
    );

    let bericht = f
        .io()
        .import(
            &datei,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[
                ("Bezeichnung", "name"),
                ("Inventarnummer", "inventory_number"),
            ]),
        )
        .unwrap();

    assert_eq!(bericht.imported, 1);
    assert_eq!(bericht.skipped, 1);
}

#[test]
fn rows_without_an_inventory_number_are_imported_as_before() {
    // Zwei leere Felder sind nicht dieselbe Nummer. Ohne diese Grenze bliebe
    // von einer Tabelle ohne Inventarnummern genau eine Zeile übrig.
    let f = fixture("import-ohne-nummer");
    let datei = f.write(
        "modelle.csv",
        "Bezeichnung;Inventarnummer\nBR 01;\nBR 44;\nV 200;\n",
    );

    let bericht = f
        .io()
        .import(
            &datei,
            f.collection_id,
            Area::Sammlung,
            &mapping(&[
                ("Bezeichnung", "name"),
                ("Inventarnummer", "inventory_number"),
            ]),
        )
        .unwrap();

    assert_eq!(bericht.imported, 3);
    assert_eq!(bericht.skipped, 0);
}

// --- Die Nebendatei trifft keine fremde Datei (#331) ------------------------

#[test]
fn ein_export_laesst_eine_gleichnamige_nebendatei_unangetastet() {
    // Es wird erst nach `*.imbau` geschrieben und dann umbenannt, damit am Ziel
    // nie eine halbe Datei liegt. Der Name der Nebendatei wurde dabei aus dem
    // Ziel abgeleitet, ohne nachzusehen, ob es sie schon gibt — und die
    // vorhandene wortlos entfernt.
    let f = fixture("nebendatei-export");
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &ItemFields::named("BR 01"))
        .unwrap();

    let ziel = f.dir.join("sammlung.csv");
    let fremde = f.dir.join("sammlung.csv.imbau");
    std::fs::write(&fremde, b"Etwas, das dem Nutzer gehoert").unwrap();

    f.io()
        .export(
            &ziel,
            &SearchQuery::in_collection(f.collection_id),
            &["name".to_owned()],
            false,
        )
        .unwrap();

    assert!(ziel.is_file(), "Der Export ist nicht entstanden");
    assert_eq!(
        std::fs::read(&fremde).unwrap(),
        b"Etwas, das dem Nutzer gehoert",
        "Die fremde Nebendatei wurde überschrieben oder gelöscht"
    );
}

#[test]
fn ein_ziel_mit_unbekannter_endung_laesst_keine_reservierung_liegen() {
    // Reserviert wurde, bevor das Format geprüft war. Ein Ziel ohne bekannte
    // Endung kehrte zurück und ließ die leere Nebendatei liegen — hundert
    // solche Versuche, und der Export wäre an diesem Ort dauerhaft unmöglich
    // gewesen (#331).
    let f = fixture("nebendatei-leck");
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &ItemFields::named("BR 01"))
        .unwrap();

    let ziel = f.dir.join("sammlung.pdf");
    for _ in 0..3 {
        assert!(
            f.io()
                .export(
                    &ziel,
                    &SearchQuery::in_collection(f.collection_id),
                    &["name".to_owned()],
                    false,
                )
                .is_err(),
            "Ein unbekanntes Format muss abgelehnt werden"
        );
    }

    let liegengeblieben: Vec<String> = std::fs::read_dir(&f.dir)
        .unwrap()
        .flatten()
        .map(|eintrag| eintrag.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".imbau"))
        .collect();

    assert!(
        liegengeblieben.is_empty(),
        "Reservierungen sind liegengeblieben: {liegengeblieben:?}"
    );
}

#[test]
fn jedes_feld_des_datensatzes_laesst_sich_exportieren_und_importieren() {
    // Die Wache über dem Rundlauf. Mit 1.4.3 kamen vierzehn Felder dazu, und
    // keines von ihnen stand in `IMPORTABLE_FIELDS` — ein Export war damit keine
    // Sicherung, ohne dass irgendwo etwas dazu stand (#333).
    //
    // Gezählt wird über die Serialisierung: sie nennt jedes Feld genau einmal
    // und vergisst keines, wenn eines dazukommt.
    let alle = serde_json::to_value(common::jedes_feld_eigen()).unwrap();
    let bekannt: std::collections::BTreeSet<&str> = IMPORTABLE_FIELDS.iter().copied().collect();

    let fehlend: Vec<&String> = alle
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| !bekannt.contains(name.as_str()))
        .collect();

    assert!(
        fehlend.is_empty(),
        "Diese Felder des Datensatzes lassen sich weder exportieren noch importieren: {fehlend:?}"
    );
}

#[test]
fn in_der_exportdatei_steht_jeder_wert_unter_seiner_eigenen_ueberschrift() {
    // Der Rundlauf allein reicht nicht (#333): vertauscht man zwei
    // Felder in `read_field` **und** in `assign`, hebt sich der Fehler beim
    // Reimport auf. Die Datei wäre falsch, der Vergleich am Ende grün — und
    // wer sie in einer Tabellenkalkulation öffnet, liest das Kaufdatum unter
    // „Verkauft am".
    //
    // Deshalb hier ein Blick in die Datei selbst. Möglich wird er dadurch, dass
    // jeder Textwert seinen eigenen Feldnamen trägt: „Wert für seller" darf nur
    // unter der Überschrift stehen, die zu `seller` gehört.
    let f = fixture("spalten-treue");
    ItemService::new(&f.db)
        .create(f.collection_id, Area::Sammlung, &common::jedes_feld_eigen())
        .unwrap();

    let datei = f.dir.join("alles.csv");
    let alle: Vec<String> = IMPORTABLE_FIELDS.iter().map(|s| (*s).to_owned()).collect();
    f.io()
        .export(
            &datei,
            &SearchQuery::in_collection(f.collection_id),
            &alle,
            false,
        )
        .unwrap();

    let text = std::fs::read_to_string(&datei).unwrap();
    let mut zeilen = text.lines();
    // Die Exportdatei trägt eine Byte-Reihenfolge-Marke, damit eine deutsche
    // Tabellenkalkulation sie als UTF-8 liest.
    let kopf = zeilen.next().unwrap().trim_start_matches('\u{feff}');
    let ueberschriften: Vec<&str> = kopf.split(';').collect();
    let werte: Vec<&str> = zeilen.next().unwrap().split(';').collect();
    assert_eq!(ueberschriften.len(), alle.len(), "Spaltenzahl weicht ab");
    assert_eq!(werte.len(), alle.len());

    let mut verrutscht = Vec::new();
    for (spalte, ueberschrift) in ueberschriften.iter().enumerate() {
        // Von der Überschrift zurück auf das Feld — denselben Weg geht der
        // Import, wenn er eine fremde Datei liest.
        let feld = alle
            .iter()
            .find(|feld| eisenbahn_core::services::settings::default_label(feld) == *ueberschrift)
            .unwrap_or_else(|| panic!("Überschrift „{ueberschrift}“ gehört zu keinem Feld"));

        let wert = werte[spalte].trim_matches('"');
        // Nur die Textfelder tragen ihren Namen; Zahlen und Daten sind über
        // ihre Eindeutigkeit im Rundlauf abgedeckt.
        if wert.starts_with("Wert für ") && wert != format!("Wert für {feld}") {
            verrutscht.push(format!(
                "Spalte „{ueberschrift}“ (= {feld}) enthält „{wert}“"
            ));
        }
    }

    assert!(
        verrutscht.is_empty(),
        "Werte stehen unter der falschen Überschrift: {verrutscht:#?}"
    );
}

// --- Wann ein Import abbricht und wann er überspringt (#344) -----------------

#[test]
fn ein_datenbankfehler_ist_keine_uebersprungene_zeile() {
    // Jeder Fehler aus `ItemService::create` wurde zu „Zeile n übersprungen".
    // Eine nicht schreibbare Datenbank sah damit aus wie eine Datei voller
    // fehlerhafter Zeilen: „412 von 412 Zeilen übersprungen." Der Nutzer suchte
    // den Fehler in seiner Datei. Er lag an seiner Platte.
    let f = fixture("import-technisch");
    let pfad = f.write("liste.csv", "Bezeichnung\nBR 01\nBR 44\n");

    // Kein Datensatz kommt durch — der technische Fehlerfall.
    f.db.with_connection(|conn| {
        conn.execute_batch(
            "CREATE TRIGGER kein_anlegen BEFORE INSERT ON items \
             BEGIN SELECT RAISE(ABORT, 'gesperrt'); END",
        )
    })
    .unwrap();

    let fehler = f
        .io()
        .import(
            &pfad,
            f.collection_id,
            Area::Sammlung,
            &BTreeMap::from([("Bezeichnung".to_owned(), "name".to_owned())]),
        )
        .expect_err("Ein Datenbankfehler darf nicht als Erfolg zurückkommen")
        .to_user_error();

    assert!(
        fehler.code.starts_with("EBV-"),
        "Der Fehler trägt keine Kennung: {fehler:?}"
    );
    assert!(
        fehler
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("Zeile"),
        "Der Abbruch nennt nicht, wo er stattfand: {fehler:?}"
    );
}

#[test]
fn ein_abbruch_nennt_die_zeilen_die_schon_durch_sind() {
    // Der Import ist nicht rückholbar: was vor dem Abbruch durchkam, steht in
    // der Sammlung. Ein Fehler ohne diese Zahl ließe den Nutzer glauben, es sei
    // nichts geschehen — und beim zweiten Versuch legte er alles doppelt an
    // (#344).
    let f = fixture("import-abbruch-stand");
    let pfad = f.write(
        "liste.csv",
        "Bezeichnung\nBR 01\nBR 44\nStolperstein\nBR 50\n",
    );

    f.db.with_connection(|conn| {
        conn.execute_batch(
            "CREATE TRIGGER kein_stolperstein BEFORE INSERT ON items \
             WHEN NEW.name = 'Stolperstein' \
             BEGIN SELECT RAISE(ABORT, 'gesperrt'); END",
        )
    })
    .unwrap();

    let fehler = f
        .io()
        .import(
            &pfad,
            f.collection_id,
            Area::Sammlung,
            &BTreeMap::from([("Bezeichnung".to_owned(), "name".to_owned())]),
        )
        .expect_err("Der Testaufbau taugt nicht")
        .to_user_error();

    let grund = fehler.reason.unwrap_or_default();
    assert!(
        grund.contains("Zeile 4"),
        "Der Abbruch nennt die falsche Zeile: {grund}"
    );
    assert!(
        grund.contains("2 Datensätze"),
        "Der Abbruch nennt nicht, was schon durch ist: {grund}"
    );

    // Und die beiden stehen wirklich schon da.
    assert_eq!(
        SearchService::new(&f.db)
            .find(&SearchQuery::in_collection(f.collection_id))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn eine_zeile_ohne_bezeichnung_bleibt_eine_uebersprungene_zeile() {
    // Die Gegenprobe: fachliche Ablehnungen sind übersprungene Zeilen und
    // sollen es bleiben. Sonst bräche ein Import an der ersten krummen Zeile ab,
    // statt die anderen vierhundert zu übernehmen.
    let f = fixture("import-fachlich");
    let pfad = f.write("liste.csv", "Bezeichnung\nBR 01\n   \nBR 44\n");

    let bericht = f
        .io()
        .import(
            &pfad,
            f.collection_id,
            Area::Sammlung,
            &BTreeMap::from([("Bezeichnung".to_owned(), "name".to_owned())]),
        )
        .unwrap();

    assert_eq!(bericht.imported, 2);
    assert_eq!(bericht.skipped, 1);
}

#[test]
fn eine_uebersprungene_zeile_nennt_ihre_fehlerkennung() {
    // Ohne Kennung lässt sich nicht nachschlagen, was dahintersteckt — Z-5
    // verlangt sie auch hier, nicht nur in der Fehlerkarte.
    let f = fixture("import-kennung");
    let pfad = f.write("liste.csv", "Bezeichnung;Baujahr\nBR 01;99999\n");

    let bericht = f
        .io()
        .import(
            &pfad,
            f.collection_id,
            Area::Sammlung,
            &BTreeMap::from([
                ("Bezeichnung".to_owned(), "name".to_owned()),
                ("Baujahr".to_owned(), "year_built".to_owned()),
            ]),
        )
        .unwrap();

    assert_eq!(bericht.skipped, 1);
    assert!(
        bericht.problems[0].contains("EBV-"),
        "Die übersprungene Zeile nennt keine Fehlerkennung: {}",
        bericht.problems[0]
    );
}

// --- Ein Datum bleibt ein Datum (#370) ---------------------------------------

#[test]
fn ein_formatiertes_datum_kommt_als_datum_an_und_nicht_als_zahl() {
    // `calamine` stellt ein formatiertes Excel-Datum als `Data::DateTime` dar,
    // und dessen `Display` gibt die **Seriennummer** aus. Ein Datum, das in
    // Excel als 01.01.2026 dasteht, landete damit als „46023" im Datensatz.
    //
    // Still. An der Stelle steht etwas, es ist nur nicht, was der Nutzer
    // gesehen hat. Vor 1.4.4 fiel das nicht auf, weil es kein importierbares
    // Datumsfeld gab; mit #333 sind vier dazugekommen.
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};

    let f = fixture("datum");
    let datei = f.dir.join("mit-datum.xlsx");

    // Eine Datei, wie Excel sie schreibt: ein echtes Datum mit Zahlenformat.
    let mut mappe = Workbook::new();
    let blatt = mappe.add_worksheet();
    blatt.write_string(0, 0, "Bezeichnung").unwrap();
    blatt.write_string(0, 1, "Zuletzt gesehen").unwrap();
    blatt.write_string(1, 0, "BR 01").unwrap();
    let format = Format::new().set_num_format("dd.mm.yyyy");
    blatt
        .write_datetime_with_format(1, 1, ExcelDateTime::from_ymd(2026, 1, 1).unwrap(), &format)
        .unwrap();
    mappe.save(&datei).unwrap();

    let vorschau = f.io().preview(&datei).unwrap();

    assert_eq!(vorschau.columns, vec!["Bezeichnung", "Zuletzt gesehen"]);
    let wert = &vorschau.rows[0][1];
    assert!(
        wert.starts_with("2026-01-01"),
        "das Datum kam als „{wert}“ an — erwartet wurde ein ISO-Datum"
    );
    assert!(
        !wert.chars().all(|z| z.is_ascii_digit()),
        "das Datum kam als Seriennummer an: „{wert}“"
    );
}

#[test]
fn die_zahlen_im_export_folgen_derselben_sprache_wie_die_ueberschriften() {
    // Bis 1.5.0 stand „249,90" unter der Überschrift „Purchase price" (#504).
    // Das ist keine Schönheitsfrage: eine englische Tabellenkalkulation liest
    // das Komma nicht als Dezimaltrenner, sondern als Text oder — schlimmer —
    // als Tausendertrennung. Aus 249,90 € werden dann 24 990.
    //
    // Der **Wert** ändert sich dabei nicht, nur seine Schreibweise. Genau so
    // hält es die Oberfläche über `Intl`, und der Import liest beide
    // Schreibweisen, damit ein Rundlauf in keiner Richtung etwas verliert.
    let f = fixture("export-trennzeichen");
    let (db, dir, collection) = (&f.db, f.dir.clone(), f.collection_id);
    ItemService::new(db)
        .create(
            collection,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                purchase_price: Some(249.90),
                // Ein Messwert, kein Geldbetrag: er wird nicht gerundet und
                // muss trotzdem denselben Trenner tragen.
                track_radius_mm: Some(437.5),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let felder = vec![
        "name".to_owned(),
        "purchase_price".to_owned(),
        "track_radius_mm".to_owned(),
    ];
    let service = ImportExportService::new(db);
    let query = SearchQuery::in_collection(collection);

    let deutsch = dir.join("de.csv");
    let englisch = dir.join("en.csv");
    service.export(&deutsch, &query, &felder, false).unwrap();
    service.export(&englisch, &query, &felder, true).unwrap();

    let de = std::fs::read_to_string(&deutsch).unwrap();
    let en = std::fs::read_to_string(&englisch).unwrap();

    assert!(de.contains("249,90"), "deutsch mit Komma:\n{de}");
    assert!(de.contains("437,5"), "deutsch mit Komma:\n{de}");
    assert!(en.contains("249.90"), "englisch mit Punkt:\n{en}");
    assert!(en.contains("437.5"), "englisch mit Punkt:\n{en}");
    assert!(
        !en.contains("249,90"),
        "kein deutsches Komma im Englischen:\n{en}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Was eine Tabelle eindeutig sagt, wird nicht geraten (#593) -------------

/// „14.875" als **Text** ist nach deutscher Gewohnheit vierzehntausend. Eine
/// Zahlenzelle hat keine Schreibweise: 14,875 ist dort 14,875.
#[test]
fn eine_zahlenzelle_wird_nicht_als_tausender_gelesen() {
    let f = fixture("zahlenzelle");
    let datei = f.dir.join("preise.xlsx");
    let mut mappe = rust_xlsxwriter::Workbook::new();
    let blatt = mappe.add_worksheet();
    for (spalte, kopf) in ["Name", "Kaufpreis"].iter().enumerate() {
        blatt.write_string(0, spalte as u16, *kopf).unwrap();
    }
    blatt.write_string(1, 0, "Zahl").unwrap();
    blatt.write_number(1, 1, 14.875).unwrap();
    blatt.write_string(2, 0, "Text").unwrap();
    blatt.write_string(2, 1, "1.250").unwrap();
    mappe.save(&datei).unwrap();

    let dienst = ImportExportService::new(&f.db);
    let zuordnung = dienst.preview(&datei).unwrap().suggested_mapping;
    dienst
        .import(&datei, f.collection_id, Area::Sammlung, &zuordnung)
        .unwrap();
    let preise: Vec<Option<f64>> = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.purchase_price)
        .collect();
    assert!(preise.contains(&Some(14.875)), "{preise:?}");
    assert!(preise.contains(&Some(1250.0)), "{preise:?}");
}

/// Zwei Spalten „Bemerkung": Die Zuordnung kennt Spalten beim Namen, und die
/// zweite überschrieb die erste, ohne dass es jemand erfuhr.
#[test]
fn gleichnamige_spalten_verlieren_nichts_wortlos() {
    let f = fixture("gleichnamig");
    let datei = f.dir.join("doppelt.csv");
    std::fs::write(
        &datei,
        "Name;Bemerkung;Bemerkung;;\nLok A;von Opa geerbt;Kupplung defekt;x;y\n",
    )
    .unwrap();
    let dienst = ImportExportService::new(&f.db);
    let vorschau = dienst.preview(&datei).unwrap();
    assert_eq!(vorschau.columns[1..3], ["Bemerkung", "Bemerkung (2)"]);
    let eindeutig: std::collections::HashSet<&String> = vorschau.columns.iter().collect();
    assert_eq!(eindeutig.len(), vorschau.columns.len());
    // Die zweite steht dem Nutzer vor Augen, statt still zu gewinnen.
    assert!(vorschau
        .unmatched_columns
        .contains(&"Bemerkung (2)".to_owned()));

    dienst
        .import(
            &datei,
            f.collection_id,
            Area::Sammlung,
            &vorschau.suggested_mapping,
        )
        .unwrap();
    let stueck = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .remove(0);
    assert_eq!(stueck.fields.notes.as_deref(), Some("von Opa geerbt"));
}
