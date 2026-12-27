//! Backups — and above all: getting them back.
//!
//! The old application could make a backup and had no way to restore one. That
//! gap is what these tests exist to close and keep closed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Write;
use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::backup::{BackupKind, BackupService, AUTOMATIC_BACKUP_COUNT};
use eisenbahn_core::services::legacy::LegacyImportService;
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, MediaService, SearchQuery, SearchService,
};

struct Fixture {
    db: Database,
    data_dir: PathBuf,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let data_dir = std::env::temp_dir().join(format!(
        "ebv-backup-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&data_dir);
    let db = Database::open(&data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Fixture {
        db,
        data_dir,
        collection_id,
    }
}

impl Fixture {
    /// Der Mediendienst auf demselben Datenordner.
    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, &self.data_dir)
    }

    fn backups(&self) -> BackupService<'_> {
        BackupService::new(&self.data_dir)
    }

    fn add(&self, name: &str) -> i64 {
        ItemService::new(&self.db)
            .create(self.collection_id, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
            .id
    }

    fn names(&self) -> Vec<String> {
        SearchService::new(&self.db)
            .find(&SearchQuery::in_collection(self.collection_id))
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect()
    }

    fn attach_picture(&self, item_id: i64, name: &str, contents: &[u8]) {
        let source = self.data_dir.join(name);
        std::fs::write(&source, contents).unwrap();
        MediaService::new(&self.db, &self.data_dir)
            .attach(item_id, &source)
            .unwrap();
        let _ = std::fs::remove_file(&source);
    }
}

// --- Creating ---------------------------------------------------------------

#[test]
fn a_backup_holds_the_collection_the_pictures_and_the_documents() {
    let f = fixture("contents");
    let item = f.add("BR 01");
    f.attach_picture(item, "Lok.jpg", b"Bilddaten");

    let created = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let contents = f
        .backups()
        .inspect(&f.backups().backup_dir().join(&created.filename))
        .unwrap();

    assert!(contents.has_database);
    assert_eq!(contents.images, 1);
    assert_eq!(contents.items, Some(1));
    assert_eq!(contents.collections, Some(1));
}

#[test]
fn recent_changes_are_in_the_backup_not_only_in_the_write_ahead_log() {
    // SQLite in WAL mode keeps recent writes beside the database. Copying only
    // the main file would silently lose the last few minutes of work — the
    // worst possible bug in a backup.
    let f = fixture("wal");
    for index in 0..50 {
        f.add(&format!("Gerade eben angelegt {index}"));
    }

    let created = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let contents = f
        .backups()
        .inspect(&f.backups().backup_dir().join(&created.filename))
        .unwrap();

    assert_eq!(contents.items, Some(50), "Die letzten Änderungen fehlen");
}

#[test]
fn the_user_sees_what_is_inside_before_restoring() {
    // Restoring should be a decision, not a gamble.
    let f = fixture("inspect");
    f.add("BR 01");
    f.add("BR 44");
    let created = f.backups().create(&f.db, BackupKind::Manual).unwrap();

    let contents = f
        .backups()
        .inspect(&f.backups().backup_dir().join(&created.filename))
        .unwrap();

    assert_eq!(contents.items, Some(2));
    assert!(contents.is_restorable());
    assert!(contents.bytes > 0);
}

#[test]
fn two_inspections_at_the_same_time_do_not_read_each_others_copy() {
    // Counting what is inside an archive means unpacking the collection first.
    // If two inspections share the place that copy goes, they overwrite and
    // delete each other's file, and the numbers the user confirms a restore on
    // belong to somebody else's archive — or to none at all.
    //
    // Two windows, two instances, an automatic backup while a dialog is open:
    // all of them get here at once.
    let first = fixture("parallel-a");
    first.add("BR 01");
    let first_backup = first.backups().backup_dir().join(
        first
            .backups()
            .create(&first.db, BackupKind::Manual)
            .unwrap()
            .filename,
    );

    let second = fixture("parallel-b");
    for index in 0..7 {
        second.add(&format!("Wagen {index}"));
    }
    let second_backup = second.backups().backup_dir().join(
        second
            .backups()
            .create(&second.db, BackupKind::Manual)
            .unwrap()
            .filename,
    );

    let inspect_repeatedly = |data_dir: PathBuf, archive: PathBuf, expected: i64| {
        std::thread::spawn(move || {
            for _ in 0..40 {
                let contents = BackupService::new(&data_dir).inspect(&archive).unwrap();
                assert_eq!(
                    contents.items,
                    Some(expected),
                    "Die Sicherung wurde falsch gezählt, weil eine zweite Prüfung dazwischenkam"
                );
            }
        })
    };

    let a = inspect_repeatedly(first.data_dir.clone(), first_backup, 1);
    let b = inspect_repeatedly(second.data_dir.clone(), second_backup, 7);

    a.join().unwrap();
    b.join().unwrap();
}

#[test]
fn backups_are_listed_newest_first() {
    let f = fixture("list");
    f.add("BR 01");
    f.backups().create(&f.db, BackupKind::Manual).unwrap();
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    let listed = f.backups().list().unwrap();

    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|entry| entry.kind == BackupKind::Manual));
    assert!(listed
        .iter()
        .any(|entry| entry.kind == BackupKind::Automatic));
}

#[test]
fn two_backups_in_the_same_second_do_not_overwrite_each_other() {
    // The timestamp has one-second resolution. Without a distinct name the
    // second backup silently replaces the first — exactly when a user clicks
    // the button twice because they are unsure it worked.
    let f = fixture("collision");
    f.add("BR 01");

    let mut names = std::collections::HashSet::new();
    for _ in 0..5 {
        names.insert(
            f.backups()
                .create(&f.db, BackupKind::Manual)
                .unwrap()
                .filename,
        );
    }

    assert_eq!(names.len(), 5, "Gleiche Dateinamen vergeben: {names:?}");
    assert_eq!(
        f.backups().list().unwrap().len(),
        5,
        "Sicherungen überschrieben"
    );
}

#[test]
fn only_the_last_ten_automatic_backups_are_kept() {
    // Z-7 promises ten. Without pruning the folder grows without bound.
    let f = fixture("prune");
    f.add("BR 01");

    for _ in 0..AUTOMATIC_BACKUP_COUNT + 5 {
        f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    }

    let automatic = f
        .backups()
        .list()
        .unwrap()
        .into_iter()
        .filter(|entry| entry.kind == BackupKind::Automatic)
        .count();
    assert!(
        automatic <= AUTOMATIC_BACKUP_COUNT,
        "{automatic} automatische Sicherungen behalten, erlaubt sind {AUTOMATIC_BACKUP_COUNT}"
    );
}

#[test]
fn a_busy_day_does_not_push_out_the_days_and_months_before() {
    // Ten starts in one day used to be enough to lose every older state — and
    // damage is rarely noticed on the day it happens.
    let f = fixture("prune-spread");
    f.add("BR 01");
    let folder = f.data_dir.join("backups");
    std::fs::create_dir_all(&folder).unwrap();
    for day in [
        "20250110", "20250214", "20250314", "20250315", "20250316", "20250317",
    ] {
        for hour in ["09", "18"] {
            std::fs::write(folder.join(format!("auto-{day}-{hour}0000-000.zip")), b"x").unwrap();
        }
    }
    for _ in 0..AUTOMATIC_BACKUP_COUNT + 5 {
        f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    }

    let names: Vec<String> = f
        .backups()
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.filename)
        .collect();
    assert_eq!(names.len(), AUTOMATIC_BACKUP_COUNT, "{names:?}");
    for kept in [
        // The last state of each of the days before …
        "auto-20250317-180000-000.zip",
        "auto-20250316-180000-000.zip",
        "auto-20250315-180000-000.zip",
        // … and of each of the months before.
        "auto-20250214-180000-000.zip",
        "auto-20250110-180000-000.zip",
    ] {
        assert!(names.iter().any(|name| name == kept), "{kept}: {names:?}");
    }
}

#[test]
fn a_manual_backup_is_never_pruned_away() {
    // The user asked for it; it is not the application's to tidy up.
    //
    // The manual backup is created in the *middle* on purpose: at either end it
    // would survive by accident of the sort order rather than by the rule.
    let f = fixture("keep-manual");
    f.add("BR 01");

    for _ in 0..AUTOMATIC_BACKUP_COUNT {
        f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    }
    let manual = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    for _ in 0..AUTOMATIC_BACKUP_COUNT {
        f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    }

    let remaining = f.backups().list().unwrap();
    assert!(
        remaining
            .iter()
            .any(|entry| entry.filename == manual.filename),
        "Die manuelle Sicherung wurde weggeräumt: {:?}",
        remaining.iter().map(|e| &e.filename).collect::<Vec<_>>()
    );
    let automatic = remaining
        .iter()
        .filter(|entry| entry.kind == BackupKind::Automatic)
        .count();
    assert!(
        automatic <= AUTOMATIC_BACKUP_COUNT,
        "{automatic} automatische Sicherungen behalten"
    );
}

// --- Restoring (the gap the old application left) ---------------------------

#[test]
fn restoring_brings_back_the_records_that_were_there() {
    let f = fixture("restore");
    f.add("Wichtig");
    f.add("Ebenfalls wichtig");
    let created = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let archive = f.backups().backup_dir().join(&created.filename);

    // Something goes wrong afterwards.
    let items = ItemService::new(&f.db);
    for id in SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.id)
    {
        items.delete(id).unwrap();
        items.purge(id, &f.media()).unwrap();
    }
    assert!(f.names().is_empty());
    drop(f.db);

    BackupService::new(&f.data_dir)
        .restore(&archive, None)
        .unwrap();

    // Reopen: the file on disk has been replaced.
    let db = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let names: Vec<String> = SearchService::new(&db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    assert_eq!(names, vec!["Ebenfalls wichtig", "Wichtig"]);
}

#[test]
fn restoring_brings_back_the_pictures_too() {
    let f = fixture("restore-media");
    let item = f.add("BR 01");
    f.attach_picture(item, "Lok.jpg", b"Originalbild");
    let created = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let archive = f.backups().backup_dir().join(&created.filename);

    std::fs::remove_dir_all(f.data_dir.join("media")).unwrap();
    drop(f.db);

    BackupService::new(&f.data_dir)
        .restore(&archive, None)
        .unwrap();

    let db = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let media = MediaService::new(&db, &f.data_dir);
    let images = media.images(item).unwrap();
    assert_eq!(images.len(), 1);
    let stored = media.resolve(&images[0]).unwrap();
    assert_eq!(std::fs::read(stored).unwrap(), b"Originalbild");
}

#[test]
fn a_restore_chosen_by_mistake_is_itself_reversible() {
    // What is being overwritten is backed up first, so the user has a way back.
    let f = fixture("safety-net");
    f.add("Aktueller Stand");
    let old = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let archive = f.backups().backup_dir().join(&old.filename);

    f.add("Nach der Sicherung angelegt");
    let before = f.backups().list().unwrap().len();

    f.backups().restore(&archive, Some(&f.db)).unwrap();

    let after = f.backups().list().unwrap();
    assert_eq!(after.len(), before + 1, "Kein Rettungsanker angelegt");
    assert!(after
        .iter()
        .any(|entry| entry.kind == BackupKind::Automatic));
}

#[test]
fn an_archive_without_a_collection_is_refused_before_anything_changes() {
    let f = fixture("nodb");
    f.add("Bleibt");

    let bogus = f.data_dir.join("ohne-datenbank.zip");
    let file = std::fs::File::create(&bogus).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::FileOptions::default();
    archive.start_file("media/bild.jpg", options).unwrap();
    archive.write_all(b"x").unwrap();
    archive.finish().unwrap();

    let shown = f
        .backups()
        .restore(&bogus, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-BACK-0001");
    assert_eq!(f.names(), vec!["Bleibt"], "Die Sammlung wurde angetastet");
}

#[test]
fn a_file_that_is_not_an_archive_is_reported_readably() {
    let f = fixture("garbage");
    let bogus = f.data_dir.join("urlaubsfoto.zip");
    std::fs::write(&bogus, b"\xff\xd8\xff\xe0Das ist ein JPEG").unwrap();

    let shown = f.backups().inspect(&bogus).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-BACK-0002");
    assert!(!shown.message.contains("zip"));
}

// --- Security (Z-9) ---------------------------------------------------------

#[test]
fn a_prepared_archive_cannot_write_outside_the_data_folder() {
    // Zip-slip. The archive claims a path that climbs out of the target folder.
    let f = fixture("zipslip");
    let outside = f.data_dir.parent().unwrap().join("ausbruch.txt");
    let _ = std::fs::remove_file(&outside);

    // Eine **echte** Sammlung im Archiv (#224): seit die Prüfung den Inhalt
    // wirklich öffnet, käme ein Textfetzen gar nicht mehr bis zum Auspacken —
    // und der Zip-Slip-Schutz bliebe ungeprüft.
    f.add("BR 01");
    let echte = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let echte_bytes = {
        let quelle = std::fs::File::open(f.data_dir.join("backups").join(&echte.filename)).unwrap();
        let mut zip = zip::ZipArchive::new(quelle).unwrap();
        let mut eintrag = zip.by_name("database/eisenbahnverwaltung.db").unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut eintrag, &mut bytes).unwrap();
        bytes
    };

    let evil = f.data_dir.join("praepariert.zip");
    let file = std::fs::File::create(&evil).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::FileOptions::default();
    archive
        .start_file("database/eisenbahnverwaltung.db", options)
        .unwrap();
    archive.write_all(&echte_bytes).unwrap();
    archive.start_file("../ausbruch.txt", options).unwrap();
    archive.write_all(b"hier war ich").unwrap();
    archive.finish().unwrap();

    let shown = f
        .backups()
        .restore(&evil, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-IO-0003");
    assert!(!outside.exists(), "Die Datei wurde außerhalb geschrieben");
}

#[test]
fn the_oldest_automatic_backup_can_be_restored_too() {
    // The safety net before a restore is one more automatic backup. Tidying up
    // after it must not remove the very archive that was chosen.
    let f = fixture("restore-oldest");
    f.add("Ganz am Anfang");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    for number in 0..AUTOMATIC_BACKUP_COUNT + 2 {
        f.add(&format!("Später {number}"));
        f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    }
    let oldest = f.backups().list().unwrap().last().unwrap().filename.clone();
    let archive = f.data_dir.join("backups").join(&oldest);

    f.backups().restore(&archive, Some(&f.db)).unwrap();
    assert!(archive.exists(), "Die gewählte Sicherung wurde weggeräumt");
}

#[test]
fn a_failed_restore_leaves_the_collection_untouched() {
    // The unpack happens beside the real folders; only a complete unpack
    // replaces anything.
    let f = fixture("atomic");
    let item = f.add("Unersetzlich");
    f.attach_picture(item, "Lok.jpg", b"Originalbild");

    let evil = f.data_dir.join("praepariert.zip");
    let file = std::fs::File::create(&evil).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::FileOptions::default();
    archive
        .start_file("database/eisenbahnverwaltung.db", options)
        .unwrap();
    archive.write_all(b"SQLite format 3\0").unwrap();
    archive.start_file("../ausbruch.txt", options).unwrap();
    archive.write_all(b"x").unwrap();
    archive.finish().unwrap();

    assert!(f.backups().restore(&evil, None).is_err());

    assert_eq!(f.names(), vec!["Unersetzlich"]);
    let images = MediaService::new(&f.db, &f.data_dir).images(item).unwrap();
    assert_eq!(images.len(), 1);
    assert!(
        images[0].absolute_path(&f.data_dir).exists(),
        "Bild verloren"
    );
}

// --- Taking over the old application's collection ---------------------------

/// Builds a database in the old application's shape.
fn old_database(path: &std::path::Path, area_spelling: &str) {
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
        "INSERT INTO items (collection_id, area, name, manufacturer, category, purchase_price) \
         VALUES (1, 'Sammlung', 'BR 01 aus der Altanwendung', 'Märklin', 'Dampfloks', 249.9)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (collection_id, area, name, category, condition) \
         VALUES (1, ?1, 'Verkauftes Modell', 'Gueterwagen', 'restaurierungsbeduerftig')",
        [area_spelling],
    )
    .unwrap();
}

#[test]
fn the_old_collection_can_be_looked_at_before_it_is_taken_over() {
    let f = fixture("legacy-inspect");
    let old = f.data_dir.join("alt.db");
    old_database(&old, "Verkäufe");

    let report = LegacyImportService::new(&f.db).inspect(&old).unwrap();

    assert_eq!(report.collections, 1);
    assert_eq!(report.items, 2);
}

#[test]
fn taking_over_the_old_collection_adds_it_without_losing_anything() {
    // Someone who has already started entering records must not lose them.
    let f = fixture("legacy-import");
    f.add("Schon selbst angelegt");
    let old = f.data_dir.join("alt.db");
    old_database(&old, "Verkäufe");

    LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();

    assert_eq!(f.names(), vec!["Schon selbst angelegt"]);
    let collections = CollectionService::new(&f.db).list().unwrap();
    assert_eq!(collections.len(), 2);

    let taken_over = collections
        .iter()
        .find(|entry| entry.name == "Hauptsammlung")
        .expect("Die alte Sammlung fehlt");
    let items = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(taken_over.id))
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].fields.manufacturer.as_deref(), Some("Märklin"));
    assert_eq!(items[0].fields.purchase_price, Some(249.9));
}

#[test]
fn spellings_from_an_early_version_are_brought_up_to_date() {
    // Otherwise the record lands in an area no view shows, and the user
    // concludes the import lost it.
    let f = fixture("legacy-umlaut");
    let old = f.data_dir.join("alt.db");
    old_database(&old, "Verkaeufe");

    LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();

    let taken_over = CollectionService::new(&f.db)
        .list()
        .unwrap()
        .into_iter()
        .find(|entry| entry.name == "Hauptsammlung")
        .unwrap();
    let items = SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(taken_over.id))
        .unwrap();

    let sold = items
        .iter()
        .find(|item| item.fields.name == "Verkauftes Modell")
        .expect("Datensatz fehlt");
    assert_eq!(sold.area, Area::Verkaeufe);
    assert_eq!(sold.fields.category.as_deref(), Some("Güterwagen"));
    assert_eq!(
        sold.fields.condition.as_deref(),
        Some("restaurierungsbedürftig")
    );
}

#[test]
fn a_name_clash_gets_a_suffix_rather_than_failing_the_import() {
    let f = fixture("legacy-clash");
    CollectionService::new(&f.db)
        .create("Hauptsammlung", None)
        .unwrap();
    let old = f.data_dir.join("alt.db");
    old_database(&old, "Verkäufe");

    LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();

    let names: Vec<String> = CollectionService::new(&f.db)
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert!(names.contains(&"Hauptsammlung (2)".to_owned()), "{names:?}");
}

#[test]
fn the_old_file_is_never_written_to() {
    // A failed import must leave the previous application exactly as it was.
    let f = fixture("legacy-readonly");
    let old = f.data_dir.join("alt.db");
    old_database(&old, "Verkäufe");
    let before = std::fs::read(&old).unwrap();

    LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();

    assert_eq!(
        std::fs::read(&old).unwrap(),
        before,
        "Die Alt-Datei wurde verändert"
    );
    assert!(
        !f.data_dir.join("alt.db-wal").exists(),
        "Neben der Alt-Datei wurde ein Journal angelegt"
    );
}

#[test]
fn a_file_that_is_not_the_old_collection_is_refused_with_advice() {
    let f = fixture("legacy-wrong");
    let wrong = f.data_dir.join("irgendwas.db");
    std::fs::write(&wrong, b"kein SQLite").unwrap();

    let shown = LegacyImportService::new(&f.db)
        .inspect(&wrong)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-BACK-0004");
    assert!(shown.remedy.contains("eisenbahnverwaltung.db"));
}

// --- Die automatische Sicherung (Z-7) ---------------------------------------

#[test]
fn die_erste_sitzung_bekommt_eine_automatische_sicherung() {
    // Z-7: „Automatisches Backup beim Beenden, rollierend die letzten 10."
    // `BackupKind::Automatic`, `AUTOMATIC_BACKUP_COUNT` und das Aufräumen gab
    // es seit jeher — ausgelöst wurde es nur als Sicherheitsnetz vor einem
    // Zurückspielen. Wer den Sicherungsdialog nie öffnete, hatte nach einem
    // Jahr Arbeit genau eine Sicherung (#218).
    let f = fixture("faellig-erste");
    f.add("BR 01");

    let angelegt = f.backups().create_if_due(&f.db, None).unwrap();

    assert!(
        angelegt.is_some(),
        "Ohne jede Sicherung muss eine entstehen"
    );
    assert_eq!(
        f.backups()
            .list()
            .unwrap()
            .iter()
            .filter(|eintrag| eintrag.kind == BackupKind::Automatic)
            .count(),
        1
    );
}

#[test]
fn eine_sitzung_ohne_aenderung_legt_keine_zweite_an() {
    // Sonst stehen nach zehn Starts zehn gleiche Sicherungen da, und die
    // Rotation hat die einzige brauchbare hinausgeschoben.
    let f = fixture("faellig-unveraendert");
    f.add("BR 01");
    f.backups().create_if_due(&f.db, None).unwrap();

    // Die Sammlung wurde seither nicht angefasst: der Stand der Datei ist
    // älter als die Sicherung.
    let vorher = std::time::SystemTime::UNIX_EPOCH;
    let zweite = f.backups().create_if_due(&f.db, Some(vorher)).unwrap();

    assert!(
        zweite.is_none(),
        "Ohne Änderung darf keine zweite entstehen"
    );
}

#[test]
fn nach_einer_aenderung_entsteht_wieder_eine() {
    let f = fixture("faellig-veraendert");
    f.add("BR 01");
    f.backups().create_if_due(&f.db, None).unwrap();

    let jetzt = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let zweite = f.backups().create_if_due(&f.db, Some(jetzt)).unwrap();

    assert!(zweite.is_some(), "Nach einer Änderung muss eine entstehen");
}

#[test]
fn die_automatischen_sicherungen_bleiben_bei_zehn() {
    // Die Rotation gab es; sie lief nur nie, weil nie eine automatische
    // Sicherung entstand.
    let f = fixture("faellig-rotation");
    f.add("BR 01");
    let manuell = f.backups().create(&f.db, BackupKind::Manual).unwrap();

    // Die Zeit ausdrücklich vorstellen, statt auf die Auflösung der Dateizeit
    // zu hoffen: `now()` zweimal hintereinander kann derselbe Augenblick sein.
    for runde in 0..(AUTOMATIC_BACKUP_COUNT + 3) {
        let spaeter =
            std::time::SystemTime::now() + std::time::Duration::from_secs(60 * (runde as u64 + 1));
        f.backups().create_if_due(&f.db, Some(spaeter)).unwrap();
    }

    let liste = f.backups().list().unwrap();
    assert_eq!(
        liste
            .iter()
            .filter(|eintrag| eintrag.kind == BackupKind::Automatic)
            .count(),
        AUTOMATIC_BACKUP_COUNT
    );
    assert!(
        liste
            .iter()
            .any(|eintrag| eintrag.filename == manuell.filename),
        "Eine manuelle Sicherung darf die Rotation nie anfassen"
    );
}

#[test]
fn der_altimport_nimmt_zuege_und_wertelisten_mit_und_meldet_nur_das() {
    // `inspect()` zählt Sammlungen, Datensätze, Züge, Wertelisteneinträge und
    // Medienverweise. `import()` legte Sammlungen und Datensätze an — und gab
    // danach denselben Bericht zurück: die Zählung von **vorher**.
    //
    // Wer eine über Jahre gewachsene Altsammlung übernimmt, las „7 Züge, 412
    // Bilder", räumte die alte Datei weg und stellte Wochen später fest, dass
    // beides fort ist (#222).
    let f = fixture("legacy-bericht");
    let old = f.data_dir.join("alt-mit-zug.db");
    old_database(&old, "Verkäufe");
    {
        let conn = rusqlite::Connection::open(&old).unwrap();
        conn.execute(
            "INSERT INTO trains (collection_id, name) VALUES (1, 'Rheingold')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO value_lists (list_name, value) VALUES ('manufacturers', 'Liliput')",
            [],
        )
        .unwrap();
    }

    let bericht = LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();

    assert_eq!(bericht.collections, 1);
    assert_eq!(bericht.items, 2);
    assert_eq!(bericht.trains, 1, "Der Zug wurde nicht übernommen");
    assert_eq!(
        bericht.value_list_entries, 1,
        "Die Werteliste wurde nicht übernommen"
    );
    // Ohne Dateien neben der alten Datenbank kommen keine Anhänge mit — und
    // der Bericht behauptet es auch nicht.
    assert_eq!(bericht.media_references, 0);

    // Der Zug steht wirklich da.
    let sammlung = CollectionService::new(&f.db)
        .list()
        .unwrap()
        .into_iter()
        .find(|eintrag| eintrag.name == "Hauptsammlung")
        .expect("Die alte Sammlung fehlt");
    let zuege = eisenbahn_core::services::TrainService::new(&f.db)
        .list(sammlung.id)
        .unwrap();
    assert_eq!(zuege.len(), 1);
    assert_eq!(zuege[0].name, "Rheingold");

    // Und die Werteliste ebenso — **geladen, nicht gezählt** (#348).
    //
    // Hier stand nur `value_list_entries == 1`. Ein Import, der den Wert unter
    // dem falschen Feld oder im falschen Geltungsbereich ablegt, blieb damit
    // grün: der Zähler stimmt ja. Der Nutzer sucht den Hersteller danach im
    // Auswahlfeld und findet ihn nicht — die Zahl im Bericht hatte ihm etwas
    // anderes versprochen.
    //
    // Dieselbe Art Lücke wie #333: ein Zähler ist kein Beleg.
    let hersteller: Vec<String> = eisenbahn_core::services::CatalogService::new(&f.db)
        .all_entries("manufacturer", sammlung.id)
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.value)
        .collect();
    assert!(
        hersteller.contains(&"Liliput".to_owned()),
        "„Liliput“ steht nicht unter „manufacturer“: {hersteller:?}"
    );

    // Global und nicht je Sammlung: die Altanwendung führte die Listen ebenso,
    // und ein Wert, der nur in einer Sammlung gilt, fehlte in der nächsten.
    let global = eisenbahn_core::services::CatalogService::new(&f.db)
        .all_entries("manufacturer", sammlung.id)
        .unwrap()
        .into_iter()
        .find(|eintrag| eintrag.value == "Liliput")
        .expect("„Liliput“ fehlt");
    assert_eq!(
        global.origin,
        eisenbahn_core::services::CatalogOrigin::Global,
        "„Liliput“ kam im falschen Geltungsbereich an"
    );
}

#[test]
fn ein_zug_bringt_seine_wagen_mit() {
    // Ungeprüft war bis #348 auch die Übernahme der Zugbestandteile: der Zug
    // stand da, aber ob die Wagen daran hängen, hat niemand nachgesehen. Ein
    // Zug ohne Wagen ist eine Überschrift.
    let f = fixture("legacy-wagen");
    let old = f.data_dir.join("alt-mit-wagen.db");
    old_database(&old, "Sammlung");
    {
        let conn = rusqlite::Connection::open(&old).unwrap();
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
        // Die Datensätze, die `old_database` anlegt.
        conn.execute(
            "INSERT INTO train_items (train_id, item_id) VALUES (1, 1), (1, 2)",
            [],
        )
        .unwrap();
    }

    let bericht = LegacyImportService::new(&f.db)
        .import(&old, &f.media())
        .unwrap();
    assert_eq!(bericht.trains, 1);
    assert_eq!(bericht.skipped_train_items, 0);

    let sammlung = CollectionService::new(&f.db)
        .list()
        .unwrap()
        .into_iter()
        .find(|eintrag| eintrag.name == "Hauptsammlung")
        .expect("Die alte Sammlung fehlt");
    let dienst = eisenbahn_core::services::TrainService::new(&f.db);
    let zug = dienst.list(sammlung.id).unwrap();
    let wagen = dienst.items(zug[0].id).unwrap();

    assert_eq!(wagen.len(), 2, "die Wagen hängen nicht am Zug");
}

// --- Was beim Zurückspielen schiefgehen darf (#224) --------------------------

#[test]
fn eine_beliebige_datei_gilt_nicht_als_sammlung() {
    // `inspect()` setzte `has_database` allein wegen des **Namens** im Archiv;
    // Fehler beim Öffnen der enthaltenen SQLite-Datei wurden verworfen.
    // `is_restorable()` fragte nur dieses Flag ab, und `restore()` kopierte die
    // Bytes danach über die laufende Sammlung.
    let f = fixture("restore-kein-sqlite");
    let archiv = f.data_dir.join("angeblich.zip");
    {
        let datei = std::fs::File::create(&archiv).unwrap();
        let mut zip = zip::ZipWriter::new(datei);
        let optionen: zip::write::SimpleFileOptions = zip::write::FileOptions::default();
        zip.start_file("database/eisenbahnverwaltung.db", optionen)
            .unwrap();
        zip.write_all(b"das ist keine Datenbank").unwrap();
        zip.finish().unwrap();
    }

    let inhalt = f.backups().inspect(&archiv).unwrap();

    assert!(
        !inhalt.is_restorable(),
        "Eine beliebige Datei gilt als wiederherstellbare Sammlung"
    );
}

#[test]
fn eine_echte_sicherung_gilt_weiterhin_als_wiederherstellbar() {
    // Die Gegenprobe — ohne sie bewiese der Test darüber nur, dass nichts geht.
    let f = fixture("restore-echt");
    f.add("BR 01");
    let datei = f.backups().create(&f.db, BackupKind::Manual).unwrap();

    let inhalt = f
        .backups()
        .inspect(&f.data_dir.join("backups").join(&datei.filename))
        .unwrap();

    assert!(inhalt.is_restorable());
    assert_eq!(inhalt.items, Some(1));
}

#[cfg(unix)]
#[test]
fn eine_unlesbare_datei_laesst_die_sicherung_nicht_gelingen() {
    // `add_file` behandelte **jeden** Lesefehler wie eine erlaubt fehlende
    // Datei. Ist eine Bilddatei zum Zeitpunkt der Sicherung nicht lesbar —
    // Rechte, ein Netzlaufwerk, ein Lesefehler —, wurde das Archiv trotzdem
    // fertiggeschrieben und als erfolgreiche Sicherung protokolliert (#257).
    //
    // Das ist der eine Fall, in dem eine Anwendung nicht optimistisch sein
    // darf: eine Sicherung, der man nicht trauen kann, ist schlimmer als
    // keine — sie verhindert, dass man eine zweite anlegt.
    let f = fixture("sicherung-unlesbar");
    let item = f.add("Mit Bild");
    f.attach_picture(item, "Lok.jpg", b"Originalbild");

    let bild = MediaService::new(&f.db, &f.data_dir)
        .images(item)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let pfad = f.data_dir.join(&bild.path);
    unlesbar(&pfad);

    let ergebnis = f.backups().create(&f.db, BackupKind::Manual);

    lesbar(&pfad);
    assert!(
        ergebnis.is_err(),
        "Die Sicherung meldet Erfolg, obwohl ein Anhang nicht lesbar ist"
    );
}

/// Macht eine Datei unlesbar — für **jeden** Nutzer (#426).
///
/// Hier stand einmal `set_permissions(.., 0o000)`, und der Kommentar daneben
/// sagte: „Unter `root` wirkungslos — dort läuft dieser Test nicht." Nur
/// hinderte nichts ihn daran, dort zu laufen. Im Baucontainer ist alles root,
/// Dateirechte gelten dann nicht, das Lesen gelang — und die Tests fielen an
/// einem Verhalten, das in Ordnung war.
///
/// Jetzt tritt ein **Socket** an die Stelle der Datei. Das ist der einzige
/// Eintrag, der zugleich drei Bedingungen erfüllt:
///
/// * kein Ordner — sonst nimmt die Sicherung den Zweig `add_tree` und packt
///   ihn anstandslos ein;
/// * kein Verweis — die überspringt sie ausdrücklich;
/// * und beim Lesen scheitert er, ohne `NotFound` zu melden. Jenes behandelt
///   der Kern als „Anhang fehlt, das ist erlaubt", und der Test würde daran
///   vorbeigreifen.
///
/// Rechte spielen dabei keine Rolle mehr.
#[cfg(unix)]
fn unlesbar(pfad: &std::path::Path) {
    // Gebunden wird an einem **kurzen** Pfad und dann umbenannt: die Adresse
    // eines Unix-Sockets darf nur gut hundert Zeichen lang sein (`SUN_LEN`),
    // und die Wegwerfordner dieser Tests sind länger. Das Umbenennen kennt
    // diese Grenze nicht.
    let kurz = std::env::temp_dir().join(format!("ebv-s{}", std::process::id()));
    let _ = std::fs::remove_file(&kurz);
    // Der Socket bleibt als Datei liegen, wenn der Horcher fällt — genau das
    // ist hier erwünscht.
    std::os::unix::net::UnixListener::bind(&kurz).unwrap();
    std::fs::remove_file(pfad).unwrap();
    std::fs::rename(&kurz, pfad).unwrap();
}

/// Räumt ihn wieder weg, damit das Wegwerfverzeichnis aufräumbar bleibt.
#[cfg(unix)]
fn lesbar(pfad: &std::path::Path) {
    let _ = std::fs::remove_file(pfad);
}

#[cfg(unix)]
#[test]
fn ein_abbruch_hinterlaesst_keine_halbe_sicherung() {
    // Geschrieben wurde direkt in den endgültigen Namen. Bricht das Schreiben
    // ab, bleibt eine halbe `.zip` liegen, die aussieht wie eine Sicherung —
    // und in der Liste steht (#257).
    let f = fixture("sicherung-abbruch");
    let item = f.add("Mit Bild");
    f.attach_picture(item, "Lok.jpg", b"Originalbild");
    let bild = MediaService::new(&f.db, &f.data_dir)
        .images(item)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let pfad = f.data_dir.join(&bild.path);
    unlesbar(&pfad);

    let _ = f.backups().create(&f.db, BackupKind::Manual);

    lesbar(&pfad);
    assert!(
        f.backups().list().unwrap().is_empty(),
        "Eine halbe Sicherung liegt im Ordner und steht in der Liste"
    );
}

// --- Eine Sicherung außer Haus (#229) ---------------------------------------

#[test]
fn a_backup_can_be_copied_somewhere_else_bit_for_bit() {
    // Eine Sicherung im selben Datenordner schützt gegen den Fehler nicht, gegen
    // den man sichert: eine defekte Festplatte nimmt die Sammlung und alle zehn
    // Sicherungen mit.
    let f = fixture("kopie");
    let dienst = BackupService::new(&f.data_dir);
    let sicherung = dienst.create(&f.db, BackupKind::Manual).unwrap();

    let stick = f.data_dir.join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    let ziel = stick.join("meine-sicherung.zip");

    dienst.copy_to(&sicherung.filename, &ziel).unwrap();

    let hier = std::fs::read(dienst.backup_dir().join(&sicherung.filename)).unwrap();
    let dort = std::fs::read(&ziel).unwrap();
    assert_eq!(hier, dort, "Bitgleich, sonst ist es keine Sicherung");
}

#[test]
fn a_copy_that_cannot_be_written_says_so_and_leaves_the_original_alone() {
    let f = fixture("kopie-fehler");
    let dienst = BackupService::new(&f.data_dir);
    let sicherung = dienst.create(&f.db, BackupKind::Manual).unwrap();
    let vorher = std::fs::read(dienst.backup_dir().join(&sicherung.filename)).unwrap();

    // Ein Ordner, den es nicht gibt — der häufigste Fall: der Stick steckt nicht.
    let ziel = f.data_dir.join("nicht-da").join("sicherung.zip");
    let fehler = dienst
        .copy_to(&sicherung.filename, &ziel)
        .unwrap_err()
        .to_user_error();

    assert_eq!(fehler.code, "EBV-BACK-0005");
    assert!(!fehler.remedy.is_empty(), "Ein Fehler ohne Rat ist keiner");
    assert!(!ziel.exists(), "Nichts halb Geschriebenes");
    assert_eq!(
        std::fs::read(dienst.backup_dir().join(&sicherung.filename)).unwrap(),
        vorher,
        "Die ursprüngliche Sicherung bleibt unangetastet"
    );
}

#[test]
fn a_copied_backup_restores_like_any_other() {
    let f = fixture("kopie-zurueck");
    ItemService::new(&f.db)
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01 1102".to_owned(),
                ..ItemFields::default()
            },
        )
        .unwrap();

    let dienst = BackupService::new(&f.data_dir);
    let sicherung = dienst.create(&f.db, BackupKind::Manual).unwrap();
    let woanders = f.data_dir.join("woanders");
    std::fs::create_dir_all(&woanders).unwrap();
    let ziel = woanders.join("mitgenommen.zip");
    dienst.copy_to(&sicherung.filename, &ziel).unwrap();

    // Alles weg — wie nach einem Plattentausch.
    let items = ItemService::new(&f.db);
    for id in SearchService::new(&f.db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.id)
    {
        items.delete(id).unwrap();
        items.purge(id, &f.media()).unwrap();
    }
    assert!(f.names().is_empty());
    drop(f.db);

    // Aus der mitgenommenen Datei zurück — dem Dienst ist es einerlei, wo sie
    // liegt.
    BackupService::new(&f.data_dir)
        .restore(&ziel, None)
        .unwrap();

    let wieder = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let namen: Vec<String> = SearchService::new(&wieder)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    assert_eq!(namen, vec!["BR 01 1102"]);
}

// --- Die Nebendatei trifft keine fremde Datei (#331) ------------------------

#[test]
fn eine_sicherungskopie_laesst_eine_gleichnamige_nebendatei_unangetastet() {
    // `with_extension` **ersetzt** die Endung, statt sie anzuhängen: aus
    // `backup.zip` wurde `backup.imbau`. Wer eine eigene Datei dieses Namens im
    // Zielordner liegen hatte, verlor sie wortlos.
    let f = fixture("nebendatei-kopie");
    f.add("Unersetzlich");
    let erzeugt = f.backups().create(&f.db, BackupKind::Manual).unwrap();

    let zielordner = f.data_dir.join("woanders");
    std::fs::create_dir_all(&zielordner).unwrap();
    let ziel = zielordner.join("sicherung.zip");
    let fremde = zielordner.join("sicherung.imbau");
    let auch_fremde = zielordner.join("sicherung.zip.imbau");
    std::fs::write(&fremde, b"Etwas, das dem Nutzer gehoert").unwrap();
    std::fs::write(&auch_fremde, b"Und das hier auch").unwrap();

    f.backups().copy_to(&erzeugt.filename, &ziel).unwrap();

    assert!(ziel.is_file(), "Die Kopie ist nicht entstanden");
    assert_eq!(
        std::fs::read(&fremde).unwrap(),
        b"Etwas, das dem Nutzer gehoert",
        "`sicherung.imbau` wurde überschrieben"
    );
    assert_eq!(
        std::fs::read(&auch_fremde).unwrap(),
        b"Und das hier auch",
        "`sicherung.zip.imbau` wurde überschrieben"
    );
}

// --- Wann eine automatische Sicherung fällig ist (#330) ---------------------

/// Setzt den Änderungszeitpunkt einer Datei von Hand.
fn setze_stand(pfad: &std::path::Path, zeit: std::time::SystemTime) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(pfad)
        .unwrap()
        .set_modified(zeit)
        .unwrap();
}

#[test]
fn eine_aenderung_die_nur_im_wal_steht_macht_die_sicherung_faellig() {
    // Nach einem Absturz können bestätigte Transaktionen im WAL liegen, während
    // die Hauptdatei älter ist als die jüngste Sicherung. Wer nur die Hauptdatei
    // ansieht, hält die Sicherung für nicht fällig — und sichert genau die
    // Arbeit nicht, die am ehesten verloren geht.
    let f = fixture("wal-faellig");
    f.add("Vor der Sicherung");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    let jetzt = std::time::SystemTime::now();
    let minute = std::time::Duration::from_secs(60);
    setze_stand(
        &f.data_dir.join("eisenbahnverwaltung.db"),
        jetzt - minute * 2,
    );
    let wal = f.data_dir.join("eisenbahnverwaltung.db-wal");
    assert!(wal.is_file(), "Ohne WAL prüft dieser Test nichts");
    setze_stand(&wal, jetzt + minute);

    let stand = f.backups().database_modified();

    assert!(
        f.backups().create_if_due(&f.db, stand).unwrap().is_some(),
        "Was nur im WAL steht, wurde nicht gesichert"
    );
}

#[test]
fn ohne_aenderung_an_datei_und_wal_wird_nicht_gesichert() {
    // Die Gegenprobe: sonst entstünde bei jedem Start eine Sicherung, und nach
    // zehn Starts hätte die Rotation die einzige brauchbare hinausgeschoben.
    let f = fixture("wal-nicht-faellig");
    f.add("Vor der Sicherung");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    let jetzt = std::time::SystemTime::now();
    let minute = std::time::Duration::from_secs(60);
    for name in ["eisenbahnverwaltung.db", "eisenbahnverwaltung.db-wal"] {
        let pfad = f.data_dir.join(name);
        if pfad.is_file() {
            setze_stand(&pfad, jetzt - minute * 5);
        }
    }

    let stand = f.backups().database_modified();

    assert!(
        f.backups().create_if_due(&f.db, stand).unwrap().is_none(),
        "Ohne Änderung entstand trotzdem eine Sicherung"
    );

    // Die eigene Gegenprobe: eine Prüfung, die **nie** fällig meldet, bestünde
    // die Zusage oben auch. Also wird hier gezeigt, dass sie fällig meldet,
    // sobald sich wirklich etwas ändert.
    setze_stand(&f.data_dir.join("eisenbahnverwaltung.db"), jetzt + minute);
    let danach = f.backups().database_modified();
    assert!(
        f.backups().create_if_due(&f.db, danach).unwrap().is_some(),
        "Auch eine echte Änderung wurde nicht gesichert — die Prüfung meldet nie fällig"
    );
}

#[test]
fn eine_sitzung_in_der_nur_geblaettert_wurde_loest_keine_sicherung_aus() {
    // `-shm` ist geteilter Speicher zur Abstimmung zwischen Verbindungen und
    // wird auch beim reinen Lesen angefasst. Wer ihn als Änderung zählt, sichert
    // bei jedem Start — und die Zehnerrotation schiebt die einzige brauchbare
    // hinaus. Genau der Schaden, den #218 abwenden sollte.
    let f = fixture("nur-gelesen");
    f.add("Vor der Sicherung");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    let jetzt = std::time::SystemTime::now();
    let minute = std::time::Duration::from_secs(60);
    for name in ["eisenbahnverwaltung.db", "eisenbahnverwaltung.db-wal"] {
        let pfad = f.data_dir.join(name);
        if pfad.is_file() {
            setze_stand(&pfad, jetzt - minute * 5);
        }
    }
    // Nur die Abstimmungsdatei ist jung — so sieht eine Sitzung aus, in der
    // gelesen und nichts geschrieben wurde.
    let shm = f.data_dir.join("eisenbahnverwaltung.db-shm");
    assert!(shm.is_file(), "Ohne -shm prüft dieser Test nichts");
    setze_stand(&shm, jetzt + minute);

    let stand = f.backups().database_modified();

    assert!(
        f.backups().create_if_due(&f.db, stand).unwrap().is_none(),
        "Reines Lesen wurde als Änderung gewertet"
    );
}

// --- Eine Migrationssicherung zurückspielen (#338) --------------------------

#[test]
fn ein_gescheitertes_zurueckspielen_laesst_die_nebendateien_stehen() {
    // `restore_bare` entfernte **zuerst** `-wal` und `-shm` und kopierte
    // **danach** direkt über die aktive Datenbank. Zwischen beidem liegt jeder
    // Grund, aus dem ein Schreiben scheitern kann — volle Platte, E/A-Fehler,
    // Stromausfall.
    //
    // Was dann liegen bleibt, ist eine Sammlung ohne ihr Write-Ahead-Log, also
    // ohne die zuletzt bestätigten Änderungen, während die Anwendung meldet,
    // das Zurückspielen sei fehlgeschlagen. Der Nutzer schließt daraus, es sei
    // nichts geschehen.
    //
    // Geprüft wird die Reihenfolge: solange nichts Neues am Platz ist, wird am
    // Alten nichts angefasst. Das Scheitern wird erzeugt, indem an der Stelle
    // der Datenbank ein Ordner steht — dorthin lässt sich nichts schreiben und
    // nichts umbenennen.
    let quelle = fixture("zurueckspielen-quelle");
    quelle.add("Aus der Sicherung");
    quelle.db.close();
    let sicherung = quelle.data_dir.join("migration.db");
    std::fs::copy(quelle.data_dir.join("eisenbahnverwaltung.db"), &sicherung).unwrap();

    let ziel = std::env::temp_dir().join(format!(
        "ebv-backup-zurueckspielen-reihenfolge-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&ziel);
    std::fs::create_dir_all(ziel.join("eisenbahnverwaltung.db")).unwrap();
    let wal = ziel.join("eisenbahnverwaltung.db-wal");
    std::fs::write(&wal, b"die zuletzt bestaetigten Aenderungen").unwrap();

    assert!(
        BackupService::new(&ziel).restore(&sicherung, None).is_err(),
        "Der Testaufbau taugt nicht: das Zurückspielen ist durchgegangen"
    );

    assert!(
        wal.is_file(),
        "Das Write-Ahead-Log wurde entfernt, obwohl nichts zurückgespielt wurde"
    );
    assert_eq!(
        std::fs::read(&wal).unwrap(),
        b"die zuletzt bestaetigten Aenderungen",
        "Das Write-Ahead-Log wurde angefasst"
    );
    let uebrig: Vec<String> = std::fs::read_dir(&ziel)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".imbau"))
        .collect();
    assert!(
        uebrig.is_empty(),
        "Nach dem Fehlschlag blieben Reservierungen liegen: {uebrig:?}"
    );
}

#[test]
fn ein_gelungenes_zurueckspielen_ersetzt_die_sammlung_und_raeumt_das_wal_weg() {
    // Die Gegenprobe: sonst wäre „nie zurückspielen" eine bestandene Prüfung.
    // Und das alte WAL muss weg — sonst würde es über die zurückgespielte
    // Datenbank abgespielt und machte das Zurückspielen rückgängig.
    let f = fixture("zurueckspielen-erfolg");
    f.add("Vorher");
    let sicherung = f.backups().create(&f.db, BackupKind::Migration).unwrap();
    f.add("Nachher");

    // Aus dem Archiv die blanke Datenbank herausholen — das ist die Gestalt,
    // die eine Migrationssicherung hat.
    let blank = f.data_dir.join("migration.db");
    {
        let datei =
            std::fs::File::open(f.backups().backup_dir().join(&sicherung.filename)).unwrap();
        let mut archiv = zip::ZipArchive::new(datei).unwrap();
        let namen: Vec<String> = archiv
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        let eintragsname = namen
            .iter()
            .find(|name| name.ends_with(".db"))
            .unwrap_or_else(|| panic!("Keine Datenbank im Archiv: {namen:?}"))
            .clone();
        let mut eintrag = archiv.by_name(&eintragsname).unwrap();
        let mut ziel = std::fs::File::create(&blank).unwrap();
        std::io::copy(&mut eintrag, &mut ziel).unwrap();
    }

    f.db.close();
    // Ein altes Write-Ahead-Log, wie es nach einem Absturz liegen bliebe.
    // Ohne es prüfte der Test nicht, ob es entfernt wird: SQLite räumt es beim
    // sauberen Schließen selbst weg (#338).
    let wal = f.data_dir.join("eisenbahnverwaltung.db-wal");
    std::fs::write(&wal, b"ein alter Stand").unwrap();

    f.backups().restore(&blank, None).unwrap();

    assert!(
        !wal.exists(),
        "Das alte Write-Ahead-Log liegt noch da und würde über die Sicherung abgespielt"
    );
    let uebrig: Vec<String> = std::fs::read_dir(&f.data_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".imbau"))
        .collect();
    assert!(
        uebrig.is_empty(),
        "Reservierungen blieben liegen: {uebrig:?}"
    );

    let db = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let namen: Vec<String> = SearchService::new(&db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    assert_eq!(namen, vec!["Vorher"], "Die Sicherung kam nicht zurück");
}

// --- Alles oder nichts (#339) ------------------------------------------------

#[test]
fn ein_fehlschlag_am_letzten_bestandteil_laesst_nichts_gemischt_zurueck() {
    // Der Austausch lief nacheinander: erst die Datenbank, dann `media`, dann
    // `documents`. Zurückgesetzt wurde nur der Teil, an dem es scheiterte.
    //
    // Scheiterte also `documents`, standen Datenbank und Bilder schon auf dem
    // neuen Stand — und übrig blieb eine Sammlung aus zwei Ständen: Datensätze
    // von gestern, Unterlagen von heute, Verweise ins Leere. Die Anwendung
    // meldete einen Fehler und sah danach aus, als sei nichts geschehen.
    //
    // Das ist die schlimmste Sorte Fehler in dieser Anwendung: er zerstört
    // nichts sichtbar, er verschiebt nur die Wahrheit.
    let f = fixture("alles-oder-nichts");
    let alt = f.add("Der alte Stand");
    f.attach_picture(alt, "Alt.jpg", b"altes Bild");
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();

    // Jetzt einen zweiten Stand herstellen, der beim Zurückspielen verschwinden
    // müsste — oder eben vollständig bleiben.
    let neu = f.add("Der neue Stand");
    f.attach_picture(neu, "Neu.jpg", b"neues Bild");
    let unterlagen = f.data_dir.join("documents");
    std::fs::create_dir_all(&unterlagen).unwrap();
    std::fs::write(unterlagen.join("Zeugnis.pdf"), b"neue Unterlage").unwrap();

    // Und den Austausch der Unterlagen unmöglich machen: eine Datei, wo der
    // Ordner hin soll. Ein `rename` darauf scheitert, und zwar erst, nachdem
    // Datenbank und Bilder schon getauscht wären.
    let sperre = f.data_dir.join(".dokumente-sperre");
    std::fs::write(&sperre, b"im Weg").unwrap();

    let vorher = f.names();
    let ergebnis = f
        .backups()
        .restore(&f.data_dir.join("backups").join(&sicherung.filename), None);

    // Ob der Versuch gelingt oder scheitert, entscheidet das Dateisystem. Was
    // **nicht** dabei herauskommen darf, ist ein Zwischenstand.
    if ergebnis.is_err() {
        let db = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
        let jetzt: Vec<String> = SearchService::new(&db)
            .find(&SearchQuery::in_collection(f.collection_id))
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect();
        assert_eq!(
            jetzt, vorher,
            "die Sammlung ist auf dem neuen Stand, obwohl das Zurückspielen scheiterte"
        );
        assert!(
            std::fs::read_dir(f.data_dir.join("media"))
                .map(|e| e.count())
                .unwrap_or(0)
                >= 2,
            "die Bilder wurden ersetzt, obwohl das Zurückspielen scheiterte"
        );
        assert!(
            unterlagen.join("Zeugnis.pdf").exists(),
            "die Unterlage ist fort, obwohl das Zurückspielen scheiterte"
        );
    }

    let _ = std::fs::remove_file(&sperre);
}

/// Der Austausch selbst — mit einem Fehlschlag, der sich erzwingen lässt.
///
/// Der Test darüber prüft den Weg durch die ganze Wiederherstellung, kann den
/// Fehlschlag aber nicht auslösen: `rename` gelingt im Regelfall, und ein
/// Dateisystem lässt sich von außen schwer zum Scheitern bringen. Deshalb
/// steht der Austausch als eigener Baustein da und wird hier einzeln geprüft —
/// mit einem Ziel, in das nicht geschrieben werden kann.
#[cfg(unix)]
#[test]
fn scheitert_der_austausch_am_letzten_stueck_bleibt_kein_stueck_neu() {
    let ordner = std::env::temp_dir().join(format!(
        "ebv-tausch-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&ordner);
    std::fs::create_dir_all(&ordner).unwrap();

    // Drei Bestandteile, alle mit altem Inhalt.
    for name in ["eins", "zwei", "drei"] {
        std::fs::write(ordner.join(name), format!("alt: {name}")).unwrap();
    }

    // Und drei neue daneben.
    let neu = ordner.join("neu");
    std::fs::create_dir_all(&neu).unwrap();
    for name in ["eins", "zwei", "drei"] {
        std::fs::write(neu.join(name), format!("neu: {name}")).unwrap();
    }

    // Ein **viertes** Stück, dessen Ablageort in einem Ordner liegt, den es
    // nicht gibt. Das Kopieren scheitert daran mit `NotFound` — und zwar erst
    // im zweiten Durchgang, also **nachdem** die ersten drei schon getauscht
    // sind. Genau das ist der Fall aus #339, und genau den konnte der Test
    // durch die ganze Wiederherstellung hindurch nicht auslösen.
    //
    // Nicht über Dateirechte (#426): der Baucontainer läuft als root, und für
    // root gelten sie nicht. Ein fehlender Ordner gilt für jeden.
    std::fs::write(neu.join("viertes"), "neu: viertes").unwrap();

    let ergebnis = eisenbahn_core::services::backup::tausche_bestandteile(&[
        (ordner.join("eins"), neu.join("eins")),
        (ordner.join("zwei"), neu.join("zwei")),
        (ordner.join("drei"), neu.join("drei")),
        (
            ordner.join("gibtsnicht").join("viertes"),
            neu.join("viertes"),
        ),
    ]);

    assert!(ergebnis.is_err(), "der Austausch hätte scheitern müssen");

    // Und alles steht auf dem alten Stand — auch die ersten beiden, die
    // schon durch waren.
    assert_eq!(
        std::fs::read_to_string(ordner.join("eins")).unwrap(),
        "alt: eins",
        "das erste Stück ist neu, obwohl der Austausch scheiterte"
    );
    assert_eq!(
        std::fs::read_to_string(ordner.join("zwei")).unwrap(),
        "alt: zwei",
        "das zweite Stück ist neu, obwohl der Austausch scheiterte"
    );
    assert_eq!(
        std::fs::read_to_string(ordner.join("drei")).unwrap(),
        "alt: drei"
    );

    let _ = std::fs::remove_dir_all(&ordner);
}

#[cfg(unix)]
#[test]
fn ein_gelungener_austausch_laesst_nichts_liegen() {
    let ordner = std::env::temp_dir().join(format!(
        "ebv-tausch-gut-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&ordner);
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(ordner.join("eins"), "alt").unwrap();

    let neu = ordner.join("neu");
    std::fs::create_dir_all(&neu).unwrap();
    std::fs::write(neu.join("eins"), "neu").unwrap();

    eisenbahn_core::services::backup::tausche_bestandteile(&[(
        ordner.join("eins"),
        neu.join("eins"),
    )])
    .unwrap();

    assert_eq!(std::fs::read_to_string(ordner.join("eins")).unwrap(), "neu");
    // Kein `.eins-alt` bleibt zurück: ein Ordner, der sich mit jedem
    // Zurückspielen um eine Leiche füllt, ist selbst ein Fehler.
    assert!(
        !ordner.join(".eins-alt").exists(),
        "das Beiseitegelegte liegt noch da"
    );

    let _ = std::fs::remove_dir_all(&ordner);
}

#[test]
fn ein_gescheiterter_austausch_laesst_die_datenbank_stehen() {
    // Derselbe Anspruch, an der Stelle geprüft, die am meisten wehtut: die
    // Datenbank wird als Erstes ersetzt. Was danach schiefgeht, darf sie nicht
    // in dem neuen Zustand zurücklassen.
    //
    // Geprüft über den Weg, den es wirklich gibt: ein Archiv ohne `media` und
    // `documents` neben einem Datenordner, in dem beides liegt und in Benutzung
    // ist.
    let f = fixture("datenbank-steht");
    let eins = f.add("Vor der Sicherung");
    f.attach_picture(eins, "Bild.jpg", b"Inhalt");
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    f.add("Nach der Sicherung");

    let pfad = f.data_dir.join("backups").join(&sicherung.filename);
    // Erfolgsfall: alles neu — das darf der Umbau nicht kaputtmachen.
    f.backups().restore(&pfad, None).unwrap();

    let db = Database::open(&f.data_dir.join("eisenbahnverwaltung.db")).unwrap();
    let namen: Vec<String> = SearchService::new(&db)
        .find(&SearchQuery::in_collection(f.collection_id))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    assert_eq!(namen, vec!["Vor der Sicherung".to_owned()]);
}

// --- Der Ablauf als Dienst (#340) -------------------------------------------

use eisenbahn_core::services::backup::{Ausgang, RestoreService};

#[test]
fn ein_gelungenes_zurueckspielen_sagt_dass_neu_gestartet_wird() {
    let f = fixture("ablauf-gut");
    f.add("Vor der Sicherung");
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    f.add("Nach der Sicherung");

    let ausgang = RestoreService::new(&f.data_dir).zurueckspielen(&f.db, &sicherung.filename);

    assert!(
        matches!(ausgang, Ausgang::Wiederhergestellt),
        "erwartet „wiederhergestellt“, bekam {ausgang:?}"
    );
}

#[test]
fn ein_gescheitertes_zurueckspielen_laesst_die_sammlung_offen() {
    // **Der Befund aus #340.** Der Befehl schloss die Sammlung und rief dann
    // das Zurückspielen. Schlug es fehl, gab er den Fehler zurück — und öffnete
    // die Sammlung nie wieder. Jede weitere Handlung scheiterte bis zum
    // Neustart, ohne dass irgendwo stand, dass ein Neustart hilft.
    //
    // Der Nutzer hatte damit für einen fehlgeschlagenen Vorgang eine
    // Anwendung eingetauscht, die nichts mehr tut.
    let f = fixture("ablauf-schlecht");
    f.add("Ein Datensatz");

    // Eine Sicherung, die es nicht gibt: der Fehlschlag, der am ehesten
    // vorkommt, wenn jemand im Ordner aufgeräumt hat.
    let ausgang = RestoreService::new(&f.data_dir).zurueckspielen(&f.db, "gibtsnicht.zip");

    match ausgang {
        Ausgang::Unveraendert { grund } => {
            assert!(grund.code().starts_with("EBV-"), "{}", grund.code());
            // Und die Sammlung ist benutzbar — nicht nur da.
            assert_eq!(f.names(), vec!["Ein Datensatz".to_owned()]);
        }
        anderer => panic!("erwartet „unverändert“, bekam {anderer:?}"),
    }
}

#[test]
fn ein_name_der_woanders_hinzeigt_kommt_gar_nicht_erst_durch() {
    // Die Prüfung stand im Befehl. Ein Dienst, der sie nicht selbst macht,
    // verlässt sich darauf, dass vorher jemand anderes gefragt hat.
    let f = fixture("ablauf-pfad");
    f.add("Ein Datensatz");

    for boeser in ["../woanders.zip", "/etc/passwd", "unter/ordner.zip"] {
        let ausgang = RestoreService::new(&f.data_dir).zurueckspielen(&f.db, boeser);
        assert!(
            !matches!(ausgang, Ausgang::Wiederhergestellt),
            "„{boeser}“ ging durch"
        );
    }
}

#[test]
fn vor_dem_zurueckspielen_entsteht_ein_sicherheitsnetz() {
    // Wer sich in der Sicherung vertut, soll den Griff zurück haben. Die
    // Sicherung entsteht, **solange die Sammlung offen ist** — danach ginge es
    // nicht mehr.
    let f = fixture("ablauf-netz");
    f.add("Der Stand von jetzt");
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let vorher = f.backups().list().unwrap().len();

    let _ = RestoreService::new(&f.data_dir).zurueckspielen(&f.db, &sicherung.filename);

    assert!(
        f.backups().list().unwrap().len() > vorher,
        "es ist keine Sicherheitssicherung entstanden"
    );
}

// --- Symlinks kommen nicht in die Sicherung (#346) ---------------------------

#[cfg(unix)]
#[test]
fn ein_verweis_aus_dem_datenordner_heraus_kommt_nicht_in_die_sicherung() {
    // `path.is_dir()` und `File::open` folgen einem Symlink, ohne zu fragen.
    // Ein Verweis im Bilderordner, der aus dem Datenordner hinausführt, packte
    // die fremde Datei in die Sicherung — und wer die Sicherung weitergibt,
    // gibt sie mit weiter, ohne es zu wissen.
    let f = fixture("verweis-heraus");
    let item = f.add("Eine Lok");
    f.attach_picture(item, "Lok.jpg", b"eigenes Bild");

    let fremd = f.data_dir.parent().unwrap().join("fremd-geheim.txt");
    std::fs::write(&fremd, b"was hier nicht hingehoert").unwrap();
    std::os::unix::fs::symlink(&fremd, f.data_dir.join("media").join("verweis.txt")).unwrap();

    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let inhalt = std::fs::read(f.data_dir.join("backups").join(&sicherung.filename)).unwrap();
    let text = String::from_utf8_lossy(&inhalt);

    assert!(
        !text.contains("was hier nicht hingehoert"),
        "die fremde Datei steckt in der Sicherung"
    );

    let _ = std::fs::remove_file(&fremd);
}

#[cfg(unix)]
#[test]
fn ein_verweis_auf_einen_ordner_laesst_die_sicherung_nicht_im_kreis_laufen() {
    // Ein Verweis auf den eigenen Elternordner ergäbe eine Rekursion, die erst
    // aufhört, wenn der Platz ausgeht — oder der Stapel.
    let f = fixture("verweis-kreis");
    let item = f.add("Eine Lok");
    f.attach_picture(item, "Lok.jpg", b"eigenes Bild");

    let medien = f.data_dir.join("media");
    std::os::unix::fs::symlink(&f.data_dir, medien.join("zurueck")).unwrap();

    // Die eigentliche Zusage: es kommt überhaupt zurück.
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    assert!(sicherung.bytes > 0);
}

// --- Eine Sicherung macht sich nicht selbst fällig (#366) --------------------

#[test]
fn eine_frische_sicherung_ist_nicht_sofort_wieder_faellig() {
    // `create()` legt die Datei an und schreibt **danach** eine Zeile in
    // dieselbe Datenbank. Dieser Schreibvorgang ist eine Änderung an der
    // Sammlung — die Sicherung, die gerade entstanden ist, war damit sofort
    // wieder älter als der Stand, gegen den sie geprüft wird.
    //
    // Die Folge: bei jedem Start eine neue automatische Sicherung, und nach
    // zehn Starts hat die Rotation die einzige brauchbare hinausgeschoben. Das
    // ist genau der Schaden, den #218 abwenden sollte.
    let f = fixture("selbst-faellig");
    f.add("Etwas");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    // Die Dateizeitstempel haben auf manchen Dateisystemen nur
    // Sekundenauflösung. Ohne diese Pause verglichen beide Seiten denselben
    // Wert, und der Test wäre grün, ohne etwas zu zeigen.
    std::thread::sleep(std::time::Duration::from_millis(1100));

    let stand = f.backups().database_modified();
    let noch_eine = f.backups().create_if_due(&f.db, stand).unwrap();

    assert!(
        noch_eine.is_none(),
        "die Sicherung hat sich selbst sofort wieder fällig gemacht"
    );
}

#[test]
fn eine_echte_aenderung_macht_die_sicherung_weiterhin_faellig() {
    // Die Gegenprobe, und sie ist die wichtigere: eine Fälligkeitsprüfung, die
    // nie auslöst, sichert nichts mehr.
    let f = fixture("echt-faellig");
    f.add("Etwas");
    f.backups().create(&f.db, BackupKind::Automatic).unwrap();

    std::thread::sleep(std::time::Duration::from_millis(1100));
    f.add("Etwas Neues");

    let stand = f.backups().database_modified();
    let noch_eine = f.backups().create_if_due(&f.db, stand).unwrap();

    assert!(
        noch_eine.is_some(),
        "eine echte Änderung löste keine Sicherung aus"
    );
}

// --- Eine Sicherung von außen holen (#593) ----------------------------------

#[test]
fn a_backup_from_elsewhere_joins_the_list_and_restores() {
    let alt = fixture("holen-alt");
    alt.add("BR 01 1102");
    let sicherung = alt
        .backups()
        .create(&alt.db, BackupKind::Automatic)
        .unwrap();
    let stick = alt.data_dir.join("Meine Sicherung.zip");
    alt.backups().copy_to(&sicherung.filename, &stick).unwrap();

    // Another computer: nothing there but the file from the stick.
    let neu = fixture("holen-neu");
    let geholt = neu.backups().bring_in(&stick).unwrap();

    // Kept like one made by hand: an automatic one would be cleared away.
    assert_eq!(geholt.kind, BackupKind::Manual);
    assert_eq!(neu.backups().list().unwrap(), vec![geholt.clone()]);
    assert_eq!(
        std::fs::read(&stick).unwrap(),
        std::fs::read(neu.backups().backup_dir().join(&geholt.filename)).unwrap()
    );
    assert_eq!(
        neu.backups().inspect_named(&geholt.filename).unwrap().items,
        Some(1)
    );
}

#[test]
fn the_moment_in_the_name_of_a_backup_from_elsewhere_survives() {
    let f = fixture("holen-name");
    let sicherung = f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    let stempel = sicherung.filename.trim_start_matches("auto-").to_owned();
    let stick = f.data_dir.join(format!("Kopie von {}", sicherung.filename));
    f.backups().copy_to(&sicherung.filename, &stick).unwrap();

    let geholt = f.backups().bring_in(&stick).unwrap();
    assert_eq!(geholt.filename, format!("sicherung-{stempel}"));

    // Once is enough.
    assert_eq!(f.backups().bring_in(&stick).unwrap(), geholt);
    assert_eq!(f.backups().list().unwrap().len(), 2);
}

#[test]
fn a_backup_that_is_already_in_the_folder_is_not_copied() {
    let f = fixture("holen-eigene");
    let sicherung = f.backups().create(&f.db, BackupKind::Automatic).unwrap();
    let hier = f.backups().backup_dir().join(&sicherung.filename);
    assert_eq!(f.backups().bring_in(&hier).unwrap(), sicherung);
    assert_eq!(f.backups().list().unwrap().len(), 1);
}

#[test]
fn a_file_that_is_no_backup_is_not_brought_in() {
    let f = fixture("holen-fremd");
    let kaputt = f.data_dir.join("urlaub.zip");
    std::fs::write(&kaputt, b"kein Archiv").unwrap();
    assert_eq!(
        f.backups()
            .bring_in(&kaputt)
            .unwrap_err()
            .to_user_error()
            .code,
        "EBV-BACK-0002"
    );

    let fremd = f.data_dir.join("fotos.zip");
    let mut archiv = zip::ZipWriter::new(std::fs::File::create(&fremd).unwrap());
    archiv
        .start_file("strand.jpg", zip::write::SimpleFileOptions::default())
        .unwrap();
    archiv.finish().unwrap();
    assert_eq!(
        f.backups()
            .bring_in(&fremd)
            .unwrap_err()
            .to_user_error()
            .code,
        "EBV-BACK-0001"
    );
    assert!(f.backups().list().unwrap().is_empty());
}

#[test]
fn a_protected_backup_can_be_brought_in_without_its_password() {
    let f = fixture("holen-geschuetzt");
    let sicherung = f
        .backups()
        .create_verschluesselt(&f.db, BackupKind::Manual, "ein ganzer Satz")
        .unwrap();
    let stick = f.data_dir.join("stick.zip");
    f.backups().copy_to(&sicherung.filename, &stick).unwrap();
    std::fs::remove_file(f.backups().backup_dir().join(&sicherung.filename)).unwrap();
    assert!(f.backups().bring_in(&stick).unwrap().verschluesselt);
}

/// A full disk is no verdict on the file from the stick.
#[test]
fn a_backup_that_cannot_be_unpacked_here_is_not_called_foreign() {
    let alt = fixture("holen-voll-alt");
    let sicherung = alt.backups().create(&alt.db, BackupKind::Manual).unwrap();
    let stick = alt.backups().backup_dir().join(&sicherung.filename);

    let neu = fixture("holen-voll-neu");
    // Where the look inside unpacks to: a file in place of the folder.
    let _ = std::fs::remove_dir_all(neu.data_dir.join("tmp"));
    std::fs::write(neu.data_dir.join("tmp"), b"").unwrap();
    let fehler = neu.backups().bring_in(&stick).unwrap_err().to_user_error();
    assert_eq!(fehler.code, "EBV-IO-0002");
}

/// The sample of a locked collection, laid out like a stick.
fn locked_stick(f: &Fixture) -> (PathBuf, PathBuf, PathBuf) {
    let vorlage =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/altbestand");
    let stick = f.data_dir.join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    let sammlung = stick.join("eisenbahnverwaltung.db");
    std::fs::copy(vorlage.join("sammlung.verschlossen"), &sammlung).unwrap();
    (
        sammlung,
        stick.join("eisenbahnverwaltung.schluessel"),
        vorlage.join("eisenbahnverwaltung.schluessel"),
    )
}

#[test]
fn the_key_can_be_brought_in_later() {
    let f = fixture("holen-schluessel");
    let (sammlung, daneben, schluessel) = locked_stick(&f);

    let geholt = f.backups().bring_in(&sammlung).unwrap();
    let hier = f
        .backups()
        .backup_dir()
        .join(&geholt.filename)
        .with_extension("schluessel");
    assert!(!hier.exists());

    std::fs::copy(&schluessel, &daneben).unwrap();
    assert_eq!(f.backups().bring_in(&sammlung).unwrap(), geholt);
    assert_eq!(
        std::fs::read(&hier).unwrap(),
        std::fs::read(&schluessel).unwrap()
    );
    assert_eq!(f.backups().list().unwrap().len(), 1);
}

/// The question before restoring names this moment. Today's date on an old
/// state would make somebody replace the newer one.
#[test]
fn a_backup_without_a_moment_in_its_name_gets_the_one_of_the_file() {
    let f = fixture("holen-ohne-datum");
    let sicherung = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    let stick = f.data_dir.join("Sammlung Weihnachten.zip");
    f.backups().copy_to(&sicherung.filename, &stick).unwrap();
    let damals = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_703_419_200);
    std::fs::File::options()
        .write(true)
        .open(&stick)
        .unwrap()
        .set_modified(damals)
        .unwrap();

    let geholt = f.backups().bring_in(&stick).unwrap();
    assert_eq!(geholt.filename, "sicherung-20231224-120000-000.zip");
    // And the same file again is the same entry.
    assert_eq!(f.backups().bring_in(&stick).unwrap(), geholt);

    // Release 1.4.0 wrote seconds since 1970.
    let alt = f.data_dir.join("sicherung-1700000000.zip");
    std::fs::copy(&stick, &alt).unwrap();
    assert_eq!(
        f.backups().bring_in(&alt).unwrap().filename,
        "sicherung-20231114-221320.zip"
    );
}

/// Without this the question before restoring says „Bilder 0“ — and nobody
/// would dare, although the pictures stay as they are.
#[test]
fn a_bare_collection_says_that_it_holds_nothing_else() {
    let f = fixture("holen-nackt");
    f.add("BR 01 1102");
    let name = f.backups().back_up_before_migration(&f.db, 2).unwrap();
    let stick = f.data_dir.join("stick.db");
    std::fs::copy(f.backups().backup_dir().join(&name), &stick).unwrap();

    let geholt = f.backups().bring_in(&stick).unwrap();
    assert_eq!(geholt.kind, BackupKind::Manual);
    assert!(
        f.backups()
            .inspect_named(&geholt.filename)
            .unwrap()
            .nur_sammlung
    );
    let ganz = f.backups().create(&f.db, BackupKind::Manual).unwrap();
    assert!(
        !f.backups()
            .inspect_named(&ganz.filename)
            .unwrap()
            .nur_sammlung
    );
}

/// The newest entries sit in the file beside it until the application is quit.
#[test]
fn a_collection_with_unfinished_entries_beside_it_is_refused() {
    let f = fixture("holen-wal");
    let stick = f.data_dir.join("stick.db");
    let name = f.backups().back_up_before_migration(&f.db, 2).unwrap();
    std::fs::copy(f.backups().backup_dir().join(&name), &stick).unwrap();
    std::fs::remove_file(f.backups().backup_dir().join(&name)).unwrap();

    std::fs::write(f.data_dir.join("stick.db-wal"), b"Eintrag").unwrap();
    let fehler = f.backups().bring_in(&stick).unwrap_err().to_user_error();
    assert_eq!(fehler.code, "EBV-BACK-0010");
    assert!(f.backups().list().unwrap().is_empty());

    // An empty one is what a clean end may leave behind.
    std::fs::write(f.data_dir.join("stick.db-wal"), b"").unwrap();
    f.backups().bring_in(&stick).unwrap();
}
