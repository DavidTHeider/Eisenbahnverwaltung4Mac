//! Die Sicherung vor einer Aktualisierung — erreichbar statt nur vorhanden (#196).
//!
//! Vor einer Migration legt der Kern eine Kopie der Datenbankdatei ab. Sie lag
//! bisher als nackte `.db` im Sicherungsordner, und der ganze Sicherungsweg
//! kannte nur ZIP: sie stand in keiner Liste, ließ sich über keinen Knopf
//! zurückspielen und wurde von keiner Aufbewahrungsregel je wieder entfernt.
//!
//! Diese Datei hält drei Zusagen fest:
//!
//! * **Sie steht in der Liste**, als eigene Art erkennbar.
//! * **Sie lässt sich zurückspielen** — und rührt dabei die Bilder nicht an,
//!   denn sie enthält keine.
//! * **Sie wächst nicht unbegrenzt.**
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use eisenbahn_core::db::{migrations, Database};
use eisenbahn_core::services::backup::{BackupKind, BackupService, MIGRATION_BACKUP_COUNT};
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService,
};

struct Aufbau {
    db: Database,
    dir: PathBuf,
    sammlung: i64,
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-migsich-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("eisenbahnverwaltung.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    Aufbau { db, dir, sammlung }
}

impl Aufbau {
    fn dienst(&self) -> BackupService<'_> {
        BackupService::new(&self.dir)
    }

    fn anlegen(&self, name: &str) -> i64 {
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
            .id
    }

    fn namen(&self) -> Vec<String> {
        SearchService::new(&self.db)
            .find(&SearchQuery::in_collection(self.sammlung))
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect()
    }
}

/// Legt eine Migrationssicherung an, wie `Database::open` es täte.
fn sichern(a: &Aufbau, von: u32) -> String {
    a.dienst().back_up_before_migration(&a.db, von).unwrap()
}

// --- Der ganze Weg, wie er wirklich läuft ------------------------------------

#[test]
fn a_real_migration_leaves_a_backup_the_dialog_can_offer_and_restore() {
    // Die übrigen Tests rufen `back_up_before_migration` selbst auf. Dieser
    // geht den Weg, den die Anwendung geht: `Database::open` migriert, sichert
    // dabei — und was dabei entsteht, muss in derselben Liste stehen und sich
    // über denselben Knopf zurückspielen lassen. Genau diese Naht fehlte, und
    // deshalb kannte der Sicherungsdialog die Datei nicht (#196).
    let dir = std::env::temp_dir().join(format!(
        "ebv-migsich-ganzerweg-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");

    // Ein Stand von vor den Katalogen, mit einem Datensatz darin.
    let alt = Database::open_with(&datei, &migrations::all()[..1], Some(&sicherungen)).unwrap();
    let sammlung = CollectionService::new(&alt).ensure_default().unwrap().id;
    // Von Hand und nicht über den Dienst: `ItemService` schreibt immer das
    // **heutige** Schema, und dieser Stand ist absichtlich ein alter. Sobald
    // eine Migration eine Spalte an `items` ergänzt, kennt der Dienst sie und
    // das alte Schema nicht (#271).
    alt.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', ?2)",
            rusqlite::params![sammlung, "Vor der Migration"],
        )
    })
    .unwrap();
    alt.close();

    // Und jetzt der Start mit der neuen Fassung: er migriert und sichert.
    let neu = Database::open_with(&datei, migrations::all(), Some(&sicherungen)).unwrap();
    assert_eq!(neu.schema_version(), migrations::latest_version());
    neu.close();

    let dienst = BackupService::new(&dir);
    let liste = dienst.list().unwrap();
    let eintrag = liste
        .iter()
        .find(|e| e.kind == BackupKind::Migration)
        .expect("Die Sicherung der echten Migration fehlt im Dialog");

    // Der Dialog zeigt sie mit ihrem Inhalt …
    let inhalt = dienst
        .inspect(&dienst.backup_dir().join(&eintrag.filename))
        .unwrap();
    assert_eq!(inhalt.items, Some(1));
    assert!(inhalt.is_restorable());

    // … und spielt sie zurück. Danach steht der alte Datenstand da.
    dienst
        .restore(&dienst.backup_dir().join(&eintrag.filename), None)
        .unwrap();
    let zurueck = rusqlite::Connection::open(&datei).unwrap();
    let stand: i64 = zurueck
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        stand, 1,
        "Zurückgespielt wurde der Stand von vor der Migration"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Sie steht in der Liste --------------------------------------------------

#[test]
fn a_migration_backup_appears_in_the_list_as_its_own_kind() {
    let a = aufbau("liste");
    a.anlegen("BR 01");
    let datei = sichern(&a, 1);

    let liste = a.dienst().list().unwrap();

    let treffer = liste
        .iter()
        .find(|eintrag| eintrag.filename == datei)
        .expect("Die Migrationssicherung fehlt in der Liste");
    assert_eq!(treffer.kind, BackupKind::Migration);
    assert!(treffer.bytes > 0, "Eine Sicherung ohne Umfang ist keine");
}

#[test]
fn the_three_kinds_stay_apart() {
    // Die Art entscheidet, was der Dialog dazuschreibt und was die Aufbewahrung
    // damit tut. Werden zwei verwechselt, verdrängt die eine die andere.
    let a = aufbau("arten");
    a.anlegen("BR 01");
    a.dienst().create(&a.db, BackupKind::Manual).unwrap();
    a.dienst().create(&a.db, BackupKind::Automatic).unwrap();
    sichern(&a, 1);

    let mut arten: Vec<BackupKind> = a
        .dienst()
        .list()
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    arten.sort_by_key(|art| format!("{art:?}"));

    assert_eq!(
        arten,
        vec![
            BackupKind::Automatic,
            BackupKind::Manual,
            BackupKind::Migration
        ]
    );
}

#[test]
fn the_list_stays_sorted_by_age_across_the_two_name_formats() {
    // Die Zeitangabe steht bei allen dreien an derselben Stelle im Namen, aber
    // hinter verschiedenen Vorsilben. Sortierte man den ganzen Namen, stünde
    // jede Migrationssicherung vor jeder anderen — unabhängig vom Alter.
    let a = aufbau("sortierung");
    a.anlegen("BR 01");
    let dir = a.dienst().backup_dir().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sicherung-20260101-120000-000.zip"), b"alt").unwrap();
    std::fs::write(
        dir.join("vor-migration-v1-20260601-120000-000.db"),
        b"mittel",
    )
    .unwrap();
    std::fs::write(dir.join("auto-20261201-120000-000.zip"), b"neu").unwrap();

    let namen: Vec<String> = a
        .dienst()
        .list()
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();

    assert_eq!(
        namen,
        vec![
            "auto-20261201-120000-000.zip",
            "vor-migration-v1-20260601-120000-000.db",
            "sicherung-20260101-120000-000.zip",
        ],
        "Neueste zuerst, quer über beide Namensformen"
    );
}

// --- Sie lässt sich zurückspielen -------------------------------------------

/// Everything in the backup folder, sidecars included.
fn files(a: &Aufbau) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(a.dienst().backup_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The copy still says "write-ahead log" in its header, so a plain read-only
/// open puts `-shm` and `-wal` next to it, and nobody ever took them away.
#[test]
fn looking_into_a_migration_backup_leaves_nothing_beside_it() {
    let a = aufbau("vorschau spuren 100%");
    a.anlegen("BR 01");
    let datei = sichern(&a, 1);

    let inhalt = a
        .dienst()
        .inspect(&a.dienst().backup_dir().join(&datei))
        .unwrap();

    assert_eq!(inhalt.items, Some(1));
    assert_eq!(files(&a), vec![datei]);
}

/// Versions up to 1.5.2 did leave them, so clearing away takes them along.
#[test]
fn pruning_takes_the_sidecars_of_older_versions_along() {
    let a = aufbau("beidateien");
    a.anlegen("BR 01");
    // From another day: within one millisecond nothing says which is older.
    let datei = "vor-migration-v1-20260101-120000-000.db".to_owned();
    std::fs::rename(
        a.dienst().backup_dir().join(sichern(&a, 1)),
        a.dienst().backup_dir().join(&datei),
    )
    .unwrap();
    for ending in ["-shm", "-wal"] {
        std::fs::write(a.dienst().backup_dir().join(format!("{datei}{ending}")), "").unwrap();
    }

    for _ in 0..MIGRATION_BACKUP_COUNT {
        sichern(&a, 1);
    }

    let left = files(&a);
    assert_eq!(left.len(), MIGRATION_BACKUP_COUNT, "{left:?}");
    assert!(!left.iter().any(|name| name.starts_with(&datei)));
}

#[test]
fn a_migration_backup_can_be_inspected_before_it_replaces_anything() {
    let a = aufbau("vorschau");
    a.anlegen("BR 01");
    a.anlegen("V 200");
    let datei = sichern(&a, 1);

    let inhalt = a
        .dienst()
        .inspect(&a.dienst().backup_dir().join(&datei))
        .unwrap();

    assert!(inhalt.is_restorable());
    assert_eq!(inhalt.kind, BackupKind::Migration);
    assert_eq!(
        inhalt.items,
        Some(2),
        "Die Zahl der Datensätze muss stimmen"
    );
    assert_eq!(inhalt.collections, Some(1));
    // Keine Bilder, keine Dokumente — und das muss der Dialog sagen können.
    assert_eq!(inhalt.images, 0);
    assert_eq!(inhalt.documents, 0);
}

#[test]
fn restoring_a_migration_backup_brings_the_records_back() {
    let a = aufbau("zurueck");
    a.anlegen("BR 01");
    let datei = sichern(&a, 1);

    a.anlegen("Nach der Sicherung");
    assert_eq!(a.namen().len(), 2);

    a.db.close();
    a.dienst()
        .restore(&a.dienst().backup_dir().join(&datei), None)
        .unwrap();

    let wieder = Database::open(&a.dir.join("eisenbahnverwaltung.db")).unwrap();
    let sammlung = CollectionService::new(&wieder).ensure_default().unwrap().id;
    let namen: Vec<String> = SearchService::new(&wieder)
        .find(&SearchQuery::in_collection(sammlung))
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();
    assert_eq!(namen, vec!["BR 01"]);
}

#[test]
fn restoring_a_migration_backup_leaves_the_pictures_alone() {
    // Der Kern der Entscheidung aus #196: die Migrationssicherung enthält keine
    // Bilder. Sie beim Zurückspielen zu löschen, kostete Bilder, die nie kaputt
    // waren — und die Datensätze, die auf sie zeigen, kommen ja zurück.
    let a = aufbau("bilder");
    a.anlegen("BR 01");
    let datei = sichern(&a, 1);

    let medien = a.dir.join("media");
    std::fs::create_dir_all(&medien).unwrap();
    std::fs::write(medien.join("werksfoto.png"), b"nicht wirklich ein PNG").unwrap();

    a.db.close();
    a.dienst()
        .restore(&a.dienst().backup_dir().join(&datei), None)
        .unwrap();

    assert!(
        medien.join("werksfoto.png").exists(),
        "Das Bild wurde gelöscht, obwohl die Sicherung gar keine Bilder kennt"
    );
}

#[test]
fn a_file_that_is_not_a_collection_is_refused() {
    let a = aufbau("fremd");
    a.anlegen("BR 01");
    let dir = a.dienst().backup_dir().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let fremd = dir.join("vor-migration-v1-20260101-120000-000.db");
    std::fs::write(&fremd, b"Das ist keine SQLite-Datei.").unwrap();

    let fehler = a.dienst().inspect(&fremd).unwrap_err().to_user_error();

    assert_eq!(fehler.code, "EBV-BACK-0002");
    assert_eq!(
        a.namen(),
        vec!["BR 01"],
        "Die vorhandene Sammlung darf dabei unangetastet bleiben"
    );
}

/// Auch dann nicht, wenn die fremde Datei die Größe einer Sammlung hat.
///
/// Seit #471 gilt eine Datei ohne SQLite-Kopf nicht mehr rundweg als „keine
/// Sammlung" — sie könnte eine **verschlossene** sein, und die abzuweisen war
/// der Befund. Der Preis dafür ist diese zweite Prüfung: verschlossen erkannt
/// wird nur, was auch die Form einer Sammlung hat. Ein Bild, ein PDF, ein
/// Textdokument sind es nicht, und sie dürfen es auch dann nicht werden, wenn
/// sie zufällig groß genug sind.
#[test]
fn a_large_foreign_file_is_refused_too() {
    let a = aufbau("fremd-gross");
    a.anlegen("BR 01");
    let dir = a.dienst().backup_dir().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let fremd = dir.join("vor-migration-v1-20260101-120000-000.db");
    // Kein SQLite-Kopf, aber 100 000 Byte — und kein Vielfaches der Seitengröße.
    std::fs::write(&fremd, vec![7_u8; 100_000]).unwrap();

    let fehler = a.dienst().inspect(&fremd).unwrap_err().to_user_error();

    assert_eq!(fehler.code, "EBV-BACK-0002");
    assert_eq!(a.namen(), vec!["BR 01"]);
}

// --- Sie wächst nicht unbegrenzt --------------------------------------------

#[test]
fn old_migration_backups_are_pruned() {
    // Ohne diese Regel bliebe jede Migrationssicherung für immer liegen: die
    // Aufbewahrung lief über `list()`, und `list()` sah nur ZIP-Dateien.
    let a = aufbau("aufbewahrung");
    a.anlegen("BR 01");

    for durchgang in 0..(MIGRATION_BACKUP_COUNT + 3) {
        sichern(&a, durchgang as u32);
    }

    let uebrig = a
        .dienst()
        .list()
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == BackupKind::Migration)
        .count();

    assert_eq!(uebrig, MIGRATION_BACKUP_COUNT);
}

#[test]
fn pruning_migration_backups_does_not_touch_the_others() {
    let a = aufbau("aufbewahrung-getrennt");
    a.anlegen("BR 01");
    a.dienst().create(&a.db, BackupKind::Manual).unwrap();

    for durchgang in 0..(MIGRATION_BACKUP_COUNT + 2) {
        sichern(&a, durchgang as u32);
    }

    let manuell = a
        .dienst()
        .list()
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == BackupKind::Manual)
        .count();

    assert_eq!(manuell, 1, "Die selbst angelegte Sicherung wurde verdrängt");
}

#[test]
fn eine_beschaedigte_sammlung_wird_nicht_migriert() {
    // Die gewöhnliche Sicherung prüft seit #104 die Unversehrtheit: „eine
    // beschädigte Sammlung darf nicht zur Sicherung werden." Die Sicherung
    // **vor einer Migration** tat es nicht — dabei ist sie die eine, auf die es
    // ankommt (#260).
    //
    // Beim Öffnen wird nur `SELECT count(*) FROM sqlite_master` ausgeführt; das
    // gelingt auch, wenn andere Seiten beschädigt sind.
    let dir = std::env::temp_dir().join(format!(
        "ebv-migr-kaputt-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pfad = dir.join("eisenbahnverwaltung.db");

    // Eine Datei mit Datenstand 1 und einer zerschossenen Seite.
    {
        let conn = rusqlite::Connection::open(&pfad).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = DELETE;
             CREATE TABLE probe (id INTEGER PRIMARY KEY, wert TEXT);
             CREATE INDEX idx_probe ON probe(wert);
             WITH RECURSIVE zaehler(n) AS (
                 SELECT 1 UNION ALL SELECT n + 1 FROM zaehler WHERE n < 2000
             )
             INSERT INTO probe (wert) SELECT 'Wert ' || n FROM zaehler;
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }
    beschaedige(&pfad);

    let ergebnis = Database::open(&pfad);

    let shown = ergebnis
        .expect_err("Eine beschädigte Sammlung wurde migriert")
        .to_user_error();
    assert_eq!(
        shown.code, "EBV-DB-0003",
        "Der Nutzer erfährt nicht, dass seine Sammlung beschädigt ist"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Überschreibt eine Seite in der Mitte der Datei.
///
/// Der Kopf bleibt heil — sonst scheiterte schon das Öffnen, und der Test
/// prüfte etwas anderes als das, worum es geht.
fn beschaedige(pfad: &std::path::Path) {
    use std::io::{Seek, SeekFrom, Write};
    let mut datei = std::fs::OpenOptions::new().write(true).open(pfad).unwrap();
    let laenge = datei.metadata().unwrap().len();
    assert!(laenge > 4096, "Die Probe ist zu klein zum Beschädigen");
    // In die Mitte, nicht ans Ende: dort liegen die Seiten des Baums, und
    // `integrity_check` bemerkt sie. Am Ende steht womöglich nur freier Raum.
    datei.seek(SeekFrom::Start(laenge / 2)).unwrap();
    datei.write_all(&[0xAB; 4096]).unwrap();
}

/// Der Weg, den ein Nutzer der Fassung 1.4.6 wirklich geht (#471).
///
/// Die Prüfung darüber startet bei Schema 1 mit **einem** Datensatz. Das ist
/// der weiteste Weg, aber nicht der wahrscheinlichste: die allermeisten
/// Sammlungen stehen auf dem Schema der zuletzt ausgelieferten Fassung, und
/// 1.4.6 ist Schema 9. Von dort führen die beiden neuen Migrationen — die vier
/// Gleiskennzahlen und die Tabelle des Gleisplans.
///
/// Und mit **zehntausend** Datensätzen, weil daran zwei Dinge hängen, die bei
/// einem einzigen nicht auffallen: dass `ALTER TABLE ADD COLUMN` in SQLite die
/// Zeilen nicht anfasst, und dass die Sicherung davor eine Datei dieser Größe
/// wirklich schreibt.
#[test]
fn eine_sammlung_aus_der_vorfassung_mit_zehntausend_saetzen_wandert_vollstaendig() {
    let dir = std::env::temp_dir().join(format!(
        "ebv-mig-1046-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");

    // Der Stand von 1.4.6: Schema 9, die Anlagen sind da, die Gleiskennzahlen
    // noch nicht.
    let neun = migrations::all()
        .iter()
        .position(|m| m.version == 9)
        .expect("Schema 9 ist der Stand von 1.4.6")
        + 1;
    let alt = Database::open_with(&datei, &migrations::all()[..neun], Some(&sicherungen)).unwrap();
    assert_eq!(alt.schema_version(), 9);

    let sammlung = CollectionService::new(&alt).ensure_default().unwrap().id;
    // Von Hand, aus demselben Grund wie oben: `ItemService` schreibt das
    // heutige Schema, und dieser Stand ist der von gestern.
    alt.with_connection(|conn| {
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO items (collection_id, area, name, inventory_number) \
                 VALUES (?1, 'Sammlung', ?2, ?3)",
            )?;
            for nummer in 0..10_000 {
                stmt.execute(rusqlite::params![
                    sammlung,
                    format!("Modell {nummer}"),
                    format!("EBV-{nummer:05}")
                ])?;
            }
        }
        // Und eine Anlage mit Zuordnung: sie muss die Migration überleben.
        tx.execute(
            "INSERT INTO layouts (collection_id, name, gauge) VALUES (?1, 'Kellerbahn', 'H0')",
            [sammlung],
        )?;
        tx.execute(
            "INSERT INTO layout_items (layout_id, item_id, role, quantity) \
             VALUES (1, 1, 'verbaut', 12)",
            [],
        )?;
        tx.commit()
    })
    .unwrap();
    alt.close();

    // Der erste Start mit 1.5.0.
    let neu = Database::open_with(&datei, migrations::all(), Some(&sicherungen)).unwrap();

    assert_eq!(neu.schema_version(), migrations::latest_version());

    // Alle zehntausend sind noch da, und die neuen Spalten stehen leer statt
    // gefüllt zu raten.
    let (anzahl, mit_kennzahl): (i64, i64) = neu
        .with_connection(|conn| {
            let anzahl = conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0))?;
            let mit = conn.query_row(
                "SELECT count(*) FROM items WHERE track_kind IS NOT NULL \
                 OR track_length_mm IS NOT NULL OR track_radius_mm IS NOT NULL \
                 OR track_angle_deg IS NOT NULL",
                [],
                |row| row.get(0),
            )?;
            Ok((anzahl, mit))
        })
        .unwrap();
    assert_eq!(anzahl, 10_000);
    assert_eq!(mit_kennzahl, 0, "Eine Migration erfindet keine Maße");

    // Die Anlage samt Zuordnung hat den Weg überstanden.
    let anlagen = eisenbahn_core::services::layout::LayoutService::new(&neu);
    let inhalt = anlagen.inhalt(1).unwrap();
    assert_eq!(inhalt.len(), 1);
    assert_eq!(inhalt[0].quantity, 12);

    // Und der Gleisplan ist da und leer — nicht abwesend.
    let leer: i64 = neu
        .with_connection(|conn| {
            conn.query_row("SELECT count(*) FROM track_segments", [], |row| row.get(0))
        })
        .unwrap();
    assert_eq!(leer, 0);
    neu.close();

    // Die Sicherung davor ist geschrieben — und sie trägt den Stand von vorher.
    let dienst = BackupService::new(&dir);
    let liste = dienst.list().unwrap();
    assert!(
        !liste.is_empty(),
        "Vor jeder Migration eine Sicherung — auch bei zehntausend Datensätzen"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
