//! The database as the user's collection depends on it (Z-7, Z-9).
//!
//! The theme running through these tests is: **the user's data survives**.
//! Restarts, failed migrations, hostile input — none of them may lose a row.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::{migrations, Database, Migration};

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-db-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn table_names(db: &Database) -> Vec<String> {
    db.with_connection(|conn| {
        let mut stmt =
            conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()
    })
    .unwrap()
}

// --- Schema -----------------------------------------------------------------

#[test]
fn a_fresh_database_has_every_table_the_domain_needs() {
    let dir = temp_dir("fresh");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let tables = table_names(&db);

    // The entity list from docs/Architektur.md § 3. A missing table here means a whole
    // feature area has no home.
    for expected in [
        "collections",
        "items",
        "item_images",
        "item_documents",
        "trains",
        "train_items",
        "spare_parts",
        "maintenance_events",
        "value_lists",
        "field_labels",
        "import_export_profiles",
        "backup_metadata",
    ] {
        assert!(
            tables.iter().any(|t| t == expected),
            "Tabelle `{expected}` fehlt. Vorhanden: {tables:?}"
        );
    }
}

#[test]
fn search_fields_are_indexed() {
    // Z-2 caps quick search at 80 ms over 10 000 records. Without indexes that
    // is a full table scan on every keystroke.
    let dir = temp_dir("indexes");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let indexes: Vec<String> = db
        .with_connection(|conn| {
            let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'index'")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .unwrap();

    for expected in [
        "idx_items_collection",
        "idx_items_area",
        "idx_items_name",
        "idx_items_manufacturer",
        "idx_items_category",
        "idx_items_deleted_at",
    ] {
        assert!(
            indexes.iter().any(|i| i == expected),
            "Index `{expected}` fehlt. Vorhanden: {indexes:?}"
        );
    }
}

#[test]
fn write_ahead_logging_is_active() {
    // WAL keeps a reader from blocking the writer, which is what makes saving
    // feel instant while a long list is on screen.
    let dir = temp_dir("wal");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let mode: String = db
        .with_connection(|conn| conn.query_row("PRAGMA journal_mode", [], |row| row.get(0)))
        .unwrap();

    assert_eq!(mode.to_lowercase(), "wal");
}

#[test]
fn foreign_keys_are_enforced() {
    let dir = temp_dir("fk");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let result = db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (?1, ?2, ?3)",
            rusqlite::params![9999, "Sammlung", "Verwaiste Lok"],
        )
    });

    assert!(
        result.is_err(),
        "Ein Datensatz ohne gültige Sammlung darf nicht entstehen — sonst \
         tauchen Geisterzeilen in keiner Sicht mehr auf."
    );
}

#[test]
fn deleting_a_collection_takes_its_items_with_it() {
    let dir = temp_dir("cascade");
    let db = Database::open(&dir.join("test.db")).unwrap();

    db.with_connection(|conn| {
        conn.execute("INSERT INTO collections (id, name) VALUES (1, 'Test')", [])?;
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (1, 'Sammlung', 'Lok')",
            [],
        )?;
        conn.execute("DELETE FROM collections WHERE id = 1", [])
    })
    .unwrap();

    let remaining: i64 = db
        .with_connection(|conn| conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0)))
        .unwrap();

    assert_eq!(remaining, 0, "Verwaiste Datensätze zurückgelassen");
}

// --- Persistence ------------------------------------------------------------

#[test]
fn data_survives_a_restart() {
    let dir = temp_dir("restart");
    let path = dir.join("test.db");

    {
        let db = Database::open(&path).unwrap();
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO collections (name) VALUES ('Meine Sammlung')",
                [],
            )
        })
        .unwrap();
    }

    let db = Database::open(&path).unwrap();
    let name: String = db
        .with_connection(|conn| {
            conn.query_row("SELECT name FROM collections", [], |row| row.get(0))
        })
        .unwrap();

    assert_eq!(name, "Meine Sammlung");
}

#[test]
fn opening_twice_does_not_re_run_migrations() {
    let dir = temp_dir("idempotent");
    let path = dir.join("test.db");

    let first = Database::open(&path).unwrap().schema_version();
    drop(Database::open(&path).unwrap());
    let second = Database::open(&path).unwrap().schema_version();

    assert_eq!(first, second);
    assert_eq!(second, migrations::latest_version());
}

#[test]
fn a_fresh_database_is_stamped_with_the_latest_version() {
    let dir = temp_dir("version");
    let db = Database::open(&dir.join("test.db")).unwrap();

    assert_eq!(db.schema_version(), migrations::latest_version());
    assert!(migrations::latest_version() > 0);
}

// --- Migrations -------------------------------------------------------------

#[test]
fn migration_versions_are_unique_and_gapless() {
    let versions: Vec<u32> = migrations::all().iter().map(|m| m.version).collect();

    let mut sorted = versions.clone();
    sorted.sort_unstable();
    assert_eq!(
        versions, sorted,
        "Migrationen müssen aufsteigend sortiert sein"
    );

    let expected: Vec<u32> = (1..=versions.len() as u32).collect();
    assert_eq!(
        versions, expected,
        "Migrationsnummern müssen bei 1 beginnen und lückenlos sein — eine Lücke \
         macht unentscheidbar, ob eine Datenbank vollständig migriert ist."
    );
}

/// A second step on top of the real schema.
///
/// These tests bring their own step rather than lean on whichever migration
/// happens to be last: the runner is what is under test, not the schema, and a
/// test that changes meaning every time a migration is added is worth less than
/// one that does not.
fn with_extra_step() -> Vec<Migration> {
    let mut set = migrations::all().to_vec();
    set.push(Migration {
        version: migrations::latest_version() + 1,
        name: "test_zusatzspalte",
        sql: "ALTER TABLE collections ADD COLUMN test_note TEXT;",
        down_sql: Some("ALTER TABLE collections DROP COLUMN test_note;"),
    });
    set
}

#[test]
fn a_pending_migration_is_preceded_by_a_safety_backup() {
    // Z-7 promises a safety backup before every migration. This is the test
    // that keeps that promise honest.
    let dir = temp_dir("backup");
    let path = dir.join("test.db");
    let backups = dir.join("backups");

    // A fully migrated database with something worth losing in it.
    let db = Database::open_with(&path, migrations::all(), Some(&backups)).unwrap();
    db.with_connection(|conn| {
        conn.execute("INSERT INTO collections (name) VALUES ('Wertvoll')", [])
    })
    .unwrap();
    drop(db);

    assert!(
        !backups.exists() || std::fs::read_dir(&backups).unwrap().count() == 0,
        "Für eine frisch angelegte Datenbank gibt es nichts zu sichern"
    );

    // Now a new version of the application arrives with one more step.
    let db = Database::open_with(&path, &with_extra_step(), Some(&backups)).unwrap();
    assert_eq!(db.schema_version(), migrations::latest_version() + 1);
    drop(db);

    let saved: Vec<String> = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        saved.len(),
        1,
        "Vor der Migration wurde keine Sicherung angelegt: {saved:?}"
    );
    assert!(
        saved[0].contains(&format!("v{}", migrations::latest_version())),
        "Der Dateiname sollte den gesicherten Datenstand nennen: {saved:?}"
    );
}

#[test]
fn reopening_an_already_migrated_database_makes_no_further_backups() {
    // Otherwise every single start would leave another copy behind and the
    // folder would grow without bound.
    let dir = temp_dir("nobackup");
    let path = dir.join("test.db");
    let backups = dir.join("backups");
    let set = with_extra_step();

    drop(Database::open_with(&path, &set, Some(&backups)).unwrap());
    let after_first = std::fs::read_dir(&backups).map(|d| d.count()).unwrap_or(0);

    for _ in 0..3 {
        drop(Database::open_with(&path, &set, Some(&backups)).unwrap());
    }
    let after_more = std::fs::read_dir(&backups).map(|d| d.count()).unwrap_or(0);

    assert_eq!(after_first, after_more);
}

#[test]
fn a_failing_migration_leaves_the_users_data_untouched() {
    let dir = temp_dir("failing");
    let path = dir.join("test.db");
    let backups = dir.join("backups");

    let good = migrations::all().to_vec();
    let db = Database::open_with(&path, &good, Some(&backups)).unwrap();
    db.with_connection(|conn| {
        conn.execute("INSERT INTO collections (name) VALUES ('Unersetzlich')", [])
    })
    .unwrap();
    drop(db);

    let mut broken = good.clone();
    broken.push(Migration {
        version: good.len() as u32 + 1,
        name: "kaputt",
        sql: "DROP TABLE collections; THIS IS NOT SQL;",
        down_sql: None,
    });

    let result = Database::open_with(&path, &broken, Some(&backups));
    assert!(result.is_err(), "Eine kaputte Migration muss abbrechen");

    // The point of the whole exercise: the collection is still there.
    let db = Database::open_with(&path, &good, Some(&backups)).unwrap();
    let name: String = db
        .with_connection(|conn| {
            conn.query_row("SELECT name FROM collections", [], |row| row.get(0))
        })
        .unwrap();

    assert_eq!(
        name, "Unersetzlich",
        "Die Daten wurden von einer fehlgeschlagenen Migration beschädigt"
    );
}

#[test]
fn a_failing_migration_explains_itself_and_points_at_the_backup() {
    let dir = temp_dir("failmsg");
    let path = dir.join("test.db");

    let good = migrations::all().to_vec();
    drop(Database::open_with(&path, &good, Some(&dir.join("backups"))).unwrap());

    let mut broken = good.clone();
    broken.push(Migration {
        version: migrations::latest_version() + 1,
        name: "kaputt",
        sql: "THIS IS NOT SQL;",
        down_sql: None,
    });

    let error = Database::open_with(&path, &broken, Some(&dir.join("backups"))).unwrap_err();
    let shown = error.to_user_error();

    assert_eq!(shown.code, "EBV-DB-0002");
    // Die Empfehlung nennt die Sicherung und behauptet **nicht** mehr, alles sei
    // unverändert: eine Aktualisierung besteht aus mehreren Schritten mit je
    // eigener Transaktion, und die vorherigen bleiben stehen (#260).
    assert!(!shown.remedy.contains("unverändert"));
    assert!(
        shown.remedy.contains("Sicherung"),
        "Die Empfehlung muss dem Nutzer den Weg zur Sicherung zeigen: {:?}",
        shown.remedy
    );
    // Z-6: the log line names the migration, not the collection.
    assert!(error.to_string().contains("EBV-DB-0002"));
    assert!(!error.to_string().contains("Unersetzlich"));
}

/// Builds a healthy collection and stamps a schema version this build cannot
/// know — the file a newer installation leaves behind (#478).
///
/// The rollback journal is deliberately restored afterwards. A collection left
/// in WAL mode already carries the header bytes `configure` would write, so
/// nothing could be read off the file about whether it was touched. With the
/// rollback journal the difference is visible, and that is the whole point of
/// the promise `EBV-DB-0007` makes.
fn eine_sammlung_aus_der_zukunft(label: &str) -> std::path::PathBuf {
    let dir = temp_dir(label);
    let path = dir.join("test.db");

    drop(Database::open(&path).unwrap());
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "journal_mode", "DELETE").unwrap();
        conn.pragma_update(None, "user_version", 9999i64).unwrap();
    }
    path
}

#[test]
fn a_database_from_the_future_is_refused_rather_than_damaged() {
    // A user who opens an old version after using a newer one must not have
    // their collection silently downgraded — and must not be told it is broken.
    let path = eine_sammlung_aus_der_zukunft("future");

    let error = Database::open(&path).unwrap_err();
    let shown = error.to_user_error();

    assert_eq!(shown.code, "EBV-DB-0007");
    assert_eq!(
        shown.message,
        "Diese Sammlung stammt aus einer neueren Fassung der Eisenbahnverwaltung."
    );
    assert!(
        !shown.message.contains("beschädigt"),
        "Eine heile, neuere Sammlung darf nicht als beschädigt gemeldet werden: {:?}",
        shown.message
    );
    // Der Rat, der Daten kostete: „Sicherung wiederherstellen" hieß hier, eine
    // aktuelle Sammlung durch eine ältere zu ersetzen.
    assert!(
        !shown.remedy.contains("Sicherung wiederherstellen"),
        "Die Empfehlung schickt den Nutzer weiterhin ins Zurückspielen: {:?}",
        shown.remedy
    );
    assert!(
        shown.remedy.contains("installieren"),
        "Die Empfehlung muss die neuere Fassung nennen: {:?}",
        shown.remedy
    );
    assert!(
        shown.remedy.contains("Aktualisierung"),
        "Die Empfehlung muss den Weg über die Migrationssicherung zeigen: {:?}",
        shown.remedy
    );
    // Z-6: das Log nennt die beiden Datenstände und sonst nichts.
    assert!(
        error.to_string().contains("version_ahead current=9999"),
        "Das Log muss den Fall auffindbar machen: {error}"
    );
}

#[test]
fn a_database_from_the_future_is_left_byte_for_byte_as_it_was() {
    // Die Zusage ist „Ihre Datei wurde nicht verändert". Sie gilt nur, wenn die
    // Prüfung vor `configure` steht: der WAL-Modus schreibt in den Dateikopf.
    let path = eine_sammlung_aus_der_zukunft("future-bytes");
    let vorher = std::fs::read(&path).unwrap();

    let error = Database::open(&path).unwrap_err();
    let nachher = std::fs::read(&path).unwrap();
    assert!(
        vorher == nachher,
        "Die abgewiesene Sammlung wurde angefasst: {} Byte vorher, {} Byte nachher, \
         erste Abweichung bei {:?}",
        vorher.len(),
        nachher.len(),
        vorher.iter().zip(&nachher).position(|(a, b)| a != b)
    );

    for endung in ["-wal", "-shm"] {
        let mut begleiter = path.as_os_str().to_owned();
        begleiter.push(endung);
        let begleiter = std::path::PathBuf::from(begleiter);
        assert!(
            !begleiter.exists(),
            "Neben der abgewiesenen Sammlung liegt jetzt eine Begleitdatei {endung}"
        );
    }

    assert_eq!(error.to_user_error().code, "EBV-DB-0007");
}

/// Gegenprobe zu #478: der echte Schadensfall behält Code **und** Rat.
///
/// Dass `EBV-DB-0003` weiterhin ausgelöst wird, hält
/// `services_backup_migration.rs::eine_beschaedigte_sammlung_wird_nicht_migriert`
/// fest; hier steht, dass der neue Code ihm weder Text noch Empfehlung
/// weggenommen hat.
#[test]
fn der_schadensfall_behaelt_seinen_code_und_seinen_rat() {
    use eisenbahn_core::error::catalog;

    assert_eq!(catalog::DATABASE_CORRUPT.code, "EBV-DB-0003");
    assert!(catalog::DATABASE_CORRUPT.summary.contains("beschädigt"));
    assert!(catalog::DATABASE_CORRUPT
        .remedy
        .contains("Sicherung wiederherstellen"));

    assert_ne!(
        catalog::DATABASE_FROM_THE_FUTURE.code,
        catalog::DATABASE_CORRUPT.code,
        "Der Zukunftsfall braucht einen eigenen Code"
    );
    assert!(!catalog::DATABASE_FROM_THE_FUTURE
        .summary
        .contains("beschädigt"));
    assert!(!catalog::DATABASE_FROM_THE_FUTURE
        .remedy
        .contains("Sicherung wiederherstellen"));
}

// --- Hostile input ----------------------------------------------------------

#[test]
fn quoted_input_is_stored_as_text_not_executed() {
    // Z-9: SQL only ever parametrised. The classic payload is the cheapest way
    // to notice if someone ever concatenates a query by hand.
    let dir = temp_dir("injection");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let payload = "'); DROP TABLE items; --";
    db.with_connection(|conn| {
        conn.execute("INSERT INTO collections (name) VALUES (?1)", [payload])
    })
    .unwrap();

    let tables = table_names(&db);
    assert!(
        tables.iter().any(|t| t == "items"),
        "Tabelle `items` wurde durch eine Eingabe entfernt"
    );

    let stored: String = db
        .with_connection(|conn| {
            conn.query_row("SELECT name FROM collections", [], |row| row.get(0))
        })
        .unwrap();
    assert_eq!(
        stored, payload,
        "Die Eingabe muss unverändert gespeichert werden"
    );
}

#[test]
fn umlauts_and_typography_round_trip_unchanged() {
    let dir = temp_dir("umlaut");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let name = "Güterwagen „Öchsle“ – Baureihe 89½";
    db.with_connection(|conn| conn.execute("INSERT INTO collections (name) VALUES (?1)", [name]))
        .unwrap();

    let stored: String = db
        .with_connection(|conn| {
            conn.query_row("SELECT name FROM collections", [], |row| row.get(0))
        })
        .unwrap();

    assert_eq!(stored, name);
}

#[test]
fn a_file_that_is_not_a_database_is_reported_clearly() {
    let dir = temp_dir("notadb");
    let path = dir.join("test.db");
    std::fs::write(&path, b"Das hier ist ein Urlaubsfoto, keine Datenbank.").unwrap();

    let error = Database::open(&path).unwrap_err();
    let shown = error.to_user_error();

    assert!(shown.code.starts_with("EBV-DB-"));
    assert!(!shown.remedy.is_empty());
    assert!(
        !shown.message.contains("SQL"),
        "Kein Rohtext für den Nutzer"
    );
}

#[test]
fn a_missing_parent_directory_is_created() {
    let dir = temp_dir("mkdir").join("noch").join("nicht").join("da");
    let db = Database::open(&dir.join("test.db")).unwrap();

    assert_eq!(db.schema_version(), migrations::latest_version());
}

// --- Trash (Z-4) ------------------------------------------------------------

#[test]
fn items_carry_a_deletion_timestamp_for_the_trash() {
    // Z-4 promises 30 days of recovery. That needs a column, not a delete.
    let dir = temp_dir("trash");
    let db = Database::open(&dir.join("test.db")).unwrap();

    db.with_connection(|conn| {
        conn.execute("INSERT INTO collections (id, name) VALUES (1, 'Test')", [])?;
        conn.execute(
            "INSERT INTO items (collection_id, area, name, deleted_at) \
             VALUES (1, 'Sammlung', 'Weg damit', '2026-07-30T12:00:00Z')",
            [],
        )?;
        conn.query_row(
            "SELECT count(*) FROM items WHERE deleted_at IS NOT NULL",
            [],
            |row| row.get::<_, i64>(0),
        )
    })
    .map(|count| assert_eq!(count, 1))
    .unwrap();
}
// --- Closing for a restore ---------------------------------------------------

#[test]
fn eine_geschlossene_sammlung_beantwortet_keine_abfragen_mehr() {
    // Restoring a backup overwrites the file this connection is bound to. A
    // connection to the old file would write a stale journal over the restored
    // one. Closing is therefore part of restoring — and a query afterwards has
    // to fail loudly rather than quietly read the wrong file.
    let dir = temp_dir("geschlossen");
    let db = Database::open(&dir.join("sammlung.db")).expect("öffnen");

    db.with_connection(|conn| conn.execute_batch("SELECT 1"))
        .expect("vor dem Schließen muss die Abfrage gehen");

    db.close();

    let after = db.with_connection(|conn| conn.execute_batch("SELECT 1"));
    assert!(
        after.is_err(),
        "Nach dem Schließen darf keine Abfrage mehr durchgehen"
    );
}

#[test]
fn zweimal_schliessen_ist_kein_fehler() {
    // The restore path closes, then unpacks; if unpacking fails it reports the
    // failure and the application restarts. Nothing should turn a second close
    // into a panic on the way out.
    let dir = temp_dir("zweimal-geschlossen");
    let db = Database::open(&dir.join("sammlung.db")).expect("öffnen");

    db.close();
    db.close();
}

/// Die Sammlung geht niemanden etwas an, der denselben Rechner benutzt (#104).
///
/// Beim ersten Anlauf war die Datenbank `0600` und `-wal` `0644`: SQLite erbt
/// die Rechte der Hauptdatei in dem Moment, in dem es die Begleitdatei anlegt.
/// Der WAL enthält die zuletzt geschriebenen Datensätze — ihn offen liegen zu
/// lassen, während die Hauptdatei geschützt ist, wäre die halbe Wahrheit.
#[cfg(unix)]
#[test]
fn the_collection_and_its_write_ahead_log_are_private() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = temp_dir("rechte");
    let datei = dir.join("eisenbahnverwaltung.db");

    let db = Database::open(&datei).unwrap();
    db.with_connection(|conn| {
        conn.execute_batch("CREATE TABLE probe(x); INSERT INTO probe VALUES (1);")
    })
    .unwrap();

    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;

    assert_eq!(mode(&dir), 0o700, "Der Datenordner steht anderen offen");
    assert_eq!(mode(&datei), 0o600, "Die Sammlung steht anderen offen");

    let wal = dir.join("eisenbahnverwaltung.db-wal");
    assert!(wal.exists(), "Ohne WAL prüft dieser Test nichts");
    assert_eq!(mode(&wal), 0o600, "Der WAL liegt offen");

    db.close();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Der Schaden, der auf fremden Rechnern ausgeliefert wurde (#110).
///
/// Eine Datenbank, in der das Schema vollständig steht, deren `user_version`
/// aber noch 0 ist. So sah sie aus, wenn die Anwendung zwischen dem Commit des
/// Schemas und dem Stempeln des Datenstands beendet wurde — und jeder weitere
/// Start scheiterte danach mit `EBV-DB-0002`, für immer.
///
/// Hier steht genau **unser** Schema. Was passiert ist, ist damit klar, und die
/// Anwendung trägt den Datenstand nach, statt den Nutzer stehen zu lassen.
#[test]
fn an_unstamped_database_with_our_own_schema_is_adopted() {
    let dir = temp_dir("ungestempelt");
    std::fs::create_dir_all(&dir).unwrap();
    let datei = dir.join("eisenbahnverwaltung.db");

    // Den Schaden nachstellen: Schema anlegen, Stempel weglassen.
    {
        let roh = rusqlite::Connection::open(&datei).unwrap();
        roh.execute_batch(migrations::all()[0].sql).unwrap();
        let stand: i64 = roh
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stand, 0, "Der Schaden ist nur mit Stand 0 nachgestellt");
    }

    let db = Database::open(&datei).expect("Eine Datenbank mit unserem Schema muss sich öffnen");

    assert_eq!(
        db.schema_version(),
        migrations::all().last().unwrap().version
    );
    db.close();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Eine fremde Datei mit **passenden Tabellennamen** (#225).
///
/// `adopt_or_reject` verglich nur die Menge der Namen — nicht Spalten, nicht
/// Typen. Eine fremde SQLite-Datei, in der zufällig Tabellen dieser Namen
/// stehen, wurde damit auf Version 1 gestempelt und anschließend migriert. Sie
/// wurde also **verändert** — entgegen der Zusage aus docs/Architektur.md und entgegen
/// dem Text von `EBV-DB-0004`, der dem Nutzer sagt, seine Datei sei
/// unangetastet geblieben.
#[test]
fn eine_fremde_datei_mit_passenden_namen_wird_nicht_adoptiert() {
    let dir = temp_dir("fremd-namen");
    std::fs::create_dir_all(&dir).unwrap();
    let datei = dir.join("eisenbahnverwaltung.db");

    // Dieselben Tabellennamen wie unsere erste Migration, aber andere Spalten.
    let namen = tabellennamen(migrations::all()[0].sql);
    assert!(namen.len() > 3, "Die Probe braucht mehrere Tabellen");
    {
        let roh = rusqlite::Connection::open(&datei).unwrap();
        for name in &namen {
            roh.execute_batch(&format!(
                "CREATE TABLE {name} (irgendwas TEXT, noch_etwas INTEGER);"
            ))
            .unwrap();
        }
    }
    let vorher = std::fs::read(&datei).unwrap();

    let shown = Database::open(&datei)
        .expect_err("Eine fremde Datei wurde adoptiert")
        .to_user_error();

    assert_eq!(shown.code, "EBV-DB-0004");
    assert_eq!(
        std::fs::read(&datei).unwrap(),
        vorher,
        "Die fremde Datei wurde verändert"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Die Tabellennamen, die ein Migrationsskript anlegt.
fn tabellennamen(sql: &str) -> Vec<String> {
    sql.split(';')
        .filter_map(|anweisung| {
            let rest = anweisung.trim_start().strip_prefix("CREATE TABLE ")?;
            let name = rest.split_whitespace().next()?;
            Some(name.trim_matches('"').trim_matches('`').to_owned())
        })
        .collect()
}

/// Eine Datei, die nicht von dieser Anwendung stammt (#110).
///
/// Sie darf nicht überschrieben werden — und der Nutzer braucht einen Satz, mit
/// dem er etwas anfangen kann. „Der Schritt initial_schema ließ sich nicht
/// ausführen" ist keiner.
#[test]
fn a_foreign_database_is_left_alone_and_explained() {
    let dir = temp_dir("fremd");
    std::fs::create_dir_all(&dir).unwrap();
    let datei = dir.join("eisenbahnverwaltung.db");

    {
        let roh = rusqlite::Connection::open(&datei).unwrap();
        roh.execute_batch("CREATE TABLE rezepte (id INTEGER PRIMARY KEY, titel TEXT);")
            .unwrap();
        roh.execute("INSERT INTO rezepte (titel) VALUES ('Zwiebelkuchen')", [])
            .unwrap();
    }

    let fehler = Database::open(&datei).expect_err("Eine fremde Datei darf nicht bespielt werden");

    // Nicht die Migrationsmeldung: die erklärt dem Nutzer nichts.
    assert_ne!(fehler.code(), "EBV-DB-0002", "Meldung erklärt nichts");
    let fuer_den_nutzer = fehler.to_user_error();
    assert!(
        !fuer_den_nutzer.remedy.is_empty(),
        "Z-5 verlangt eine Handlungsempfehlung"
    );
    assert!(
        fuer_den_nutzer.reason.is_some(),
        "Z-5 verlangt, dass dasteht, warum"
    );

    // Und die fremden Daten stehen unverändert da.
    let roh = rusqlite::Connection::open(&datei).unwrap();
    let titel: String = roh
        .query_row("SELECT titel FROM rezepte", [], |row| row.get(0))
        .unwrap();
    assert_eq!(titel, "Zwiebelkuchen");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Nach einer Migration bleiben nie Tabellen ohne Stempel zurück (#110).
#[test]
fn schema_and_version_become_visible_together() {
    let dir = temp_dir("atomar");
    let datei = dir.join("eisenbahnverwaltung.db");

    let db = Database::open(&datei).unwrap();
    db.close();

    let roh = rusqlite::Connection::open(&datei).unwrap();
    let tabellen: i64 = roh
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='collections'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let stand: i64 = roh
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();

    assert_eq!(tabellen, 1);
    assert_ne!(
        stand, 0,
        "Tabellen stehen, der Datenstand nicht — genau der Zustand aus #110"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
