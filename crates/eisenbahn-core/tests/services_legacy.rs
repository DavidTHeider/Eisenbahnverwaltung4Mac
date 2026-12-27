//! Die Übernahme der Altsammlung — und ihre Grenze.
//!
//! Die alte Datei wählt der Nutzer selbst, aber sie kommt aus fremder Hand: sie
//! kann von einem alten Rechner stammen, aus einem Archiv, aus einer Mail. Was
//! in ihr steht, ist deshalb Eingabe und keine Wahrheit — insbesondere die
//! Pfade ihrer Anhänge. Z-9 verlangt, dass nichts in den Datenordner gerät, was
//! nicht dorthin gehört (#329).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use eisenbahn_core::db::Database;
use eisenbahn_core::services::legacy::LegacyImportService;
use eisenbahn_core::services::media::MAX_MEDIA_BYTES;
use eisenbahn_core::services::{CollectionService, MediaService, SearchQuery, SearchService};

struct Fixture {
    db: Database,
    data_dir: PathBuf,
    /// Der Ordner, in dem die alte Datenbank liegt — samt ihrer Anhänge.
    alt_dir: PathBuf,
    /// Ein Ordner **daneben**: alles hier drin ist für den Import tabu.
    fremd_dir: PathBuf,
}

fn fixture(label: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "ebv-legacy-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&root);

    let data_dir = root.join("daten");
    let alt_dir = root.join("alt");
    let fremd_dir = root.join("fremd");
    std::fs::create_dir_all(&alt_dir).unwrap();
    std::fs::create_dir_all(&fremd_dir).unwrap();

    let db = Database::open(&data_dir.join("eisenbahnverwaltung.db")).unwrap();
    CollectionService::new(&db).ensure_default().unwrap();

    Fixture {
        db,
        data_dir,
        alt_dir,
        fremd_dir,
    }
}

impl Fixture {
    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, &self.data_dir)
    }

    /// Die alte Datenbank, angelegt im Altordner.
    fn alte_datenbank(&self) -> PathBuf {
        let pfad = self.alt_dir.join("alt.db");
        old_database(&pfad);
        pfad
    }

    /// Legt einen Anhangsverweis mit genau diesem Pfad in die alte Datenbank.
    fn verweis(&self, datenbank: &Path, tabelle: &str, pfad: &str) {
        let conn = rusqlite::Connection::open(datenbank).unwrap();
        conn.execute(
            &format!("INSERT INTO {tabelle} (item_id, path) VALUES (1, ?1)"),
            [pfad],
        )
        .unwrap();
    }

    /// Wie viele Anhänge nach dem Import wirklich im Datenordner liegen.
    fn anhaenge_im_datenordner(&self) -> usize {
        let mut gefunden = 0;
        for unterordner in ["media", "documents"] {
            let ordner = self.data_dir.join(unterordner);
            let Ok(eintraege) = std::fs::read_dir(&ordner) else {
                continue;
            };
            for eintrag in eintraege.flatten() {
                if eintrag.path().is_dir() {
                    gefunden += std::fs::read_dir(eintrag.path())
                        .map(|inner| inner.flatten().count())
                        .unwrap_or(0);
                } else {
                    gefunden += 1;
                }
            }
        }
        gefunden
    }
}

/// Baut eine Datenbank in der Gestalt der Altanwendung, mit einem Datensatz.
fn old_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE collections (id INTEGER PRIMARY KEY, name TEXT, description TEXT, is_default INTEGER);
         CREATE TABLE items (
            id INTEGER PRIMARY KEY, collection_id INTEGER, area TEXT, name TEXT,
            inventory_number TEXT, catalog_name TEXT, catalog_number TEXT, article_number TEXT,
            manufacturer TEXT, category TEXT, gattung TEXT, railway_administration TEXT,
            operating_number TEXT, axle_arrangement TEXT, year_built INTEGER, scale TEXT,
            epoch TEXT, series TEXT, edition TEXT, digital_address TEXT, digital_system TEXT,
            drive_type TEXT, power_system TEXT, interface TEXT, coupling TEXT, train_class TEXT,
            storage_location TEXT, condition TEXT, color TEXT, geared TEXT,
            original_packaging TEXT, limited_edition TEXT, played TEXT, spring_buffer TEXT,
            traction_tires TEXT, interior_lighting TEXT, smoke_generator TEXT, sound TEXT,
            top_signal TEXT, length_mm REAL, weight_g REAL, model_description TEXT,
            prototype_description TEXT, notes TEXT, purchase_price REAL, sale_price REAL,
            collector_value REAL);
         CREATE TABLE trains (id INTEGER PRIMARY KEY, collection_id INTEGER, name TEXT);
         CREATE TABLE item_images (id INTEGER PRIMARY KEY, item_id INTEGER, path TEXT);
         CREATE TABLE item_documents (id INTEGER PRIMARY KEY, item_id INTEGER, path TEXT);
         CREATE TABLE value_lists (id INTEGER PRIMARY KEY, list_name TEXT, value TEXT);",
    )
    .unwrap();

    conn.execute(
        "INSERT INTO collections (id, name, description, is_default) VALUES (1, 'Hauptsammlung', 'Alt', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (id, collection_id, area, name) VALUES (1, 1, 'Sammlung', 'BR 01')",
        [],
    )
    .unwrap();
}

// --- Die Grenze des Altordners (#329) ---------------------------------------

#[test]
fn ein_anhang_neben_der_alten_datenbank_kommt_mit() {
    // Die Gegenprobe zu allem, was darunter steht: der gewöhnliche Fall bleibt
    // gewöhnlich. Eine Absicherung, die auch das Erlaubte abweist, ist keine.
    let f = fixture("normal");
    let alt = f.alte_datenbank();
    std::fs::write(f.alt_dir.join("Lok.jpg"), b"Bilddaten").unwrap();
    f.verweis(&alt, "item_images", "Lok.jpg");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.media_references, 1, "Der Anhang kam nicht mit");
    assert_eq!(bericht.skipped_attachments, 0);
    assert_eq!(bericht.missing_attachments, 0);
    assert_eq!(f.anhaenge_im_datenordner(), 1);
}

#[test]
fn ein_anhang_in_einem_unterordner_des_altordners_kommt_mit() {
    // Die Altanwendung legte Bilder in `media/`. Ein Unterordner ist innerhalb
    // der Grenze und muss es bleiben.
    let f = fixture("unterordner");
    let alt = f.alte_datenbank();
    std::fs::create_dir_all(f.alt_dir.join("media")).unwrap();
    std::fs::write(f.alt_dir.join("media/Lok.jpg"), b"Bilddaten").unwrap();
    f.verweis(&alt, "item_images", "media/Lok.jpg");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.media_references, 1);
    assert_eq!(bericht.skipped_attachments, 0);
}

#[test]
fn ein_anhang_ueber_zwei_punkte_ausserhalb_wird_uebersprungen() {
    // `../fremd/geheim.txt` — der klassische Ausbruch. Die Datei existiert,
    // ist lesbar und hat einen erlaubten Typ; nur gehört sie nicht zum
    // Altbestand.
    let f = fixture("punkte");
    let alt = f.alte_datenbank();
    std::fs::write(f.fremd_dir.join("geheim.txt"), b"Nicht fuer die Sammlung").unwrap();
    f.verweis(&alt, "item_documents", "../fremd/geheim.txt");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(
        bericht.media_references, 0,
        "Eine Datei von außerhalb des Altordners wurde übernommen"
    );
    assert_eq!(
        bericht.skipped_attachments, 1,
        "Der übersprungene Anhang steht nicht im Bericht"
    );
    assert_eq!(f.anhaenge_im_datenordner(), 0);
}

#[test]
fn ein_absoluter_anhangspfad_wird_uebersprungen() {
    // `Path::join` mit einem absoluten Pfad **ersetzt** den Altordner. Ohne
    // Prüfung ist damit jede lesbare Datei des Rechners erreichbar.
    let f = fixture("absolut");
    let alt = f.alte_datenbank();
    let fremd = f.fremd_dir.join("geheim.txt");
    std::fs::write(&fremd, b"Nicht fuer die Sammlung").unwrap();
    f.verweis(&alt, "item_documents", &fremd.to_string_lossy());

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.media_references, 0);
    assert_eq!(bericht.skipped_attachments, 1);
    assert_eq!(f.anhaenge_im_datenordner(), 0);
}

#[cfg(unix)]
#[test]
fn ein_symlink_aus_dem_altordner_heraus_wird_uebersprungen() {
    // Der Pfad ist unauffällig und bleibt es auch bei einer Prüfung, die nur
    // die Bestandteile ansieht. Erst das Auflösen zeigt, wohin er zeigt.
    let f = fixture("symlink");
    let alt = f.alte_datenbank();
    let fremd = f.fremd_dir.join("geheim.txt");
    std::fs::write(&fremd, b"Nicht fuer die Sammlung").unwrap();
    std::os::unix::fs::symlink(&fremd, f.alt_dir.join("Anhang.txt")).unwrap();
    f.verweis(&alt, "item_documents", "Anhang.txt");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(
        bericht.media_references, 0,
        "Ein Symlink führte aus dem Altordner heraus"
    );
    assert_eq!(bericht.skipped_attachments, 1);
    assert_eq!(f.anhaenge_im_datenordner(), 0);
}

#[cfg(unix)]
#[test]
fn ein_symlink_innerhalb_des_altordners_bleibt_erlaubt() {
    // Die Gegenprobe zur Symlink-Abwehr. Die Altanwendung durfte innerhalb ihres
    // eigenen Ordners verlinken; eine Prüfung, die auch das abweist, wirft
    // Bilder weg, die da sind.
    let f = fixture("symlink-innen");
    let alt = f.alte_datenbank();
    std::fs::create_dir_all(f.alt_dir.join("media")).unwrap();
    std::fs::write(f.alt_dir.join("media/Lok.jpg"), b"Bilddaten").unwrap();
    std::os::unix::fs::symlink(f.alt_dir.join("media/Lok.jpg"), f.alt_dir.join("Kurz.jpg"))
        .unwrap();
    f.verweis(&alt, "item_images", "Kurz.jpg");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(
        bericht.media_references, 1,
        "Ein erlaubter Symlink wurde abgewiesen"
    );
    assert_eq!(bericht.skipped_attachments, 0);
    assert_eq!(bericht.missing_attachments, 0);
}

#[test]
fn ein_fehlender_anhang_ist_kein_abgewiesener() {
    // Der Bericht darf nicht behaupten, eine Datei habe außerhalb gelegen, wenn
    // sie schlicht fehlt. Beides wird gezählt — aber getrennt, weil die
    // Oberfläche daraus zwei verschiedene Sätze macht.
    let f = fixture("fehlend");
    let alt = f.alte_datenbank();
    f.verweis(&alt, "item_images", "Nie-Dagewesen.jpg");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.media_references, 0);
    assert_eq!(
        bericht.skipped_attachments, 0,
        "Eine fehlende Datei ist kein Ausbruchsversuch"
    );
    assert_eq!(bericht.missing_attachments, 1);
}

#[test]
fn ein_zu_grosser_anhang_ist_kein_abgewiesener() {
    // `MediaService::attach` lehnt ab, was zu groß ist. Das ist ein Grund, aber
    // nicht der Grund „lag außerhalb" — und die Meldung darf ihn nicht
    // behaupten.
    let f = fixture("zu-gross");
    let alt = f.alte_datenbank();
    let riesig = vec![0_u8; (MAX_MEDIA_BYTES + 1) as usize];
    std::fs::write(f.alt_dir.join("Riesig.jpg"), &riesig).unwrap();
    f.verweis(&alt, "item_images", "Riesig.jpg");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.media_references, 0);
    assert_eq!(bericht.skipped_attachments, 0);
    assert_eq!(bericht.missing_attachments, 1);
}

#[test]
fn ein_anhang_ohne_pfad_verschwindet_nicht_aus_der_zaehlung() {
    // Das Altschema erlaubt `path IS NULL`. Eine solche Zeile zählte weder als
    // übernommen noch als übersprungen — sie fiel aus dem Bericht heraus, und
    // die Zahlen stimmten nicht mehr mit dem überein, was `inspect()` zeigt.
    let f = fixture("null-pfad");
    let alt = f.alte_datenbank();
    {
        let conn = rusqlite::Connection::open(&alt).unwrap();
        conn.execute(
            "INSERT INTO item_images (item_id, path) VALUES (1, NULL)",
            [],
        )
        .unwrap();
    }

    let vorschau = LegacyImportService::new(&f.db).inspect(&alt).unwrap();
    assert_eq!(vorschau.media_references, 1, "Die Vorschau zählt die Zeile");

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(
        bericht.media_references + bericht.skipped_attachments + bericht.missing_attachments,
        1,
        "Die Zeile ist aus dem Bericht verschwunden"
    );
    assert_eq!(bericht.missing_attachments, 1);
}

#[test]
fn der_datensatz_kommt_auch_dann_mit_wenn_sein_anhang_abgewiesen_wird() {
    // Ein abgewiesener Anhang ist kein Grund, den Datensatz fallenzulassen.
    let f = fixture("datensatz-bleibt");
    let alt = f.alte_datenbank();
    f.verweis(&alt, "item_documents", "../fremd/geheim.txt");

    LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    let sammlung = CollectionService::new(&f.db)
        .list()
        .unwrap()
        .into_iter()
        .find(|eintrag| eintrag.name == "Hauptsammlung")
        .expect("Die alte Sammlung fehlt");
    let treffer = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(sammlung.id))
        .unwrap();
    assert_eq!(treffer.len(), 1);
    assert_eq!(treffer[0].fields.name, "BR 01");
}

// --- Der Bericht sagt, was nicht ankam (#343) --------------------------------

#[test]
fn zwei_zuege_mit_demselben_namen_kommen_beide_an() {
    // Festgehalten, weil es beim Bauen von #343 überrascht hat: Zugnamen sind
    // **nicht** eindeutig. Der Versuch, einen abgewiesenen Zug für den Bericht
    // zu erzeugen, ging deshalb ins Leere — und `skipped_trains` steigt heute
    // nur bei einem technischen Fehlschlag.
    //
    // Das steht so auch im Kern. Ein Zähler, von dem niemand weiß, dass er
    // praktisch nie steigt, wird beim nächsten Lesen für kaputt gehalten.
    let f = fixture("zuege-doppelt");
    let alt = f.alte_datenbank();
    let conn = rusqlite::Connection::open(&alt).unwrap();
    conn.execute(
        "INSERT INTO trains (id, collection_id, name) VALUES (1, 1, 'Rheingold')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO trains (id, collection_id, name) VALUES (2, 1, 'Rheingold')",
        [],
    )
    .unwrap();
    drop(conn);

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.trains, 2);
    assert_eq!(bericht.skipped_trains, 0);
}

#[test]
fn ein_katalogwert_der_nicht_ankommt_steht_im_bericht() {
    let f = fixture("werte-doppelt");
    let alt = f.alte_datenbank();
    let conn = rusqlite::Connection::open(&alt).unwrap();

    // Ein Feld, das es nicht gibt: der Wert kann nirgends hin.
    conn.execute(
        "INSERT INTO value_lists (id, list_name, value) VALUES (1, 'gibtsnicht', 'Wert')",
        [],
    )
    .unwrap();
    drop(conn);

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert!(
        bericht.skipped_value_list_entries >= 1,
        "der übersprungene Katalogwert steht nicht im Bericht ({bericht:?})"
    );
}

#[test]
fn ein_sauberer_import_meldet_nichts_uebersprungenes() {
    // Die Gegenprobe. Ein Bericht, der bei jedem Import etwas zu vermelden hat,
    // wird nicht mehr gelesen.
    let f = fixture("sauber");
    let alt = f.alte_datenbank();
    let conn = rusqlite::Connection::open(&alt).unwrap();
    conn.execute(
        "INSERT INTO trains (id, collection_id, name) VALUES (1, 1, 'Rheingold')",
        [],
    )
    .unwrap();
    drop(conn);

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.trains, 1);
    assert_eq!(bericht.skipped_trains, 0);
    assert_eq!(bericht.skipped_value_list_entries, 0);
    assert_eq!(bericht.skipped_train_items, 0);
}

#[test]
fn eine_zuordnung_die_nicht_haelt_steht_ebenfalls_im_bericht() {
    // Ein Zug, dessen Wagen auf einen Datensatz zeigt, den es in der
    // Altsammlung nicht gibt. Der Zug kommt an, der Wagen nicht — und genau
    // das muss dastehen.
    let f = fixture("zuordnung");
    let alt = f.alte_datenbank();
    let conn = rusqlite::Connection::open(&alt).unwrap();
    conn.execute(
        "INSERT INTO trains (id, collection_id, name) VALUES (1, 1, 'Rheingold')",
        [],
    )
    .unwrap();
    conn.execute(
        "CREATE TABLE train_items (id INTEGER PRIMARY KEY, train_id INTEGER, item_id INTEGER)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO train_items (id, train_id, item_id) VALUES (1, 1, 999)",
        [],
    )
    .unwrap();
    drop(conn);

    let bericht = LegacyImportService::new(&f.db)
        .import(&alt, &f.media())
        .unwrap();

    assert_eq!(bericht.trains, 1);
    assert_eq!(
        bericht.skipped_train_items, 1,
        "die nicht haltbare Zuordnung steht nicht im Bericht ({bericht:?})"
    );
}
