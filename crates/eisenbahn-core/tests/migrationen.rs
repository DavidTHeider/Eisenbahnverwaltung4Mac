//! Dass das Schema auf einem leeren Rechner wirklich entsteht (#120).
//!
//! #110 hat gezeigt, wie teuer diese Lücke ist: die Anwendung war auf **jedem**
//! fremden Mac unbenutzbar, und der Fehler konnte auf dem Entwicklungsrechner
//! nicht auffallen — dort steht `user_version` längst auf dem letzten Stand,
//! und `initial_schema` läuft nie wieder.
//!
//! Behoben ist die Ursache. Der blinde Fleck bleibt: dieselbe Falle steht bei
//! jeder künftigen Migration wieder offen. Diese Tests halten sie zu.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::{migrations, Database};

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-mig-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Alles, was nach dem Lauf in der Datei steht — Tabellen, Indizes, Auslöser.
///
/// Aus `sqlite_master` und nicht aus dem Migrations-SQL: verglichen wird, was
/// tatsächlich entstanden ist.
fn schema_of(datei: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(datei).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT type || ' ' || name || ' ' || COALESCE(sql, '') FROM sqlite_master \
             WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
        )
        .unwrap();
    let zeilen = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    zeilen
}

#[test]
fn every_migration_applies_to_an_empty_file() {
    // Der Fall, der auf jedem fremden Rechner eintritt und auf keinem
    // Entwicklungsrechner je wieder.
    let dir = temp_dir("leer");
    let datei = dir.join("eisenbahnverwaltung.db");

    let db = Database::open(&datei).expect("Auf einer leeren Datei muss das Schema entstehen");

    let erwartet = migrations::all().last().unwrap().version;
    assert_eq!(db.schema_version(), erwartet);
    db.close();

    assert!(
        !schema_of(&datei).is_empty(),
        "Der Datenstand steht, aber die Datei ist leer"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn starting_from_any_intermediate_version_reaches_the_same_schema() {
    // Wer von 1.2 auf 1.5 springt, überspringt Fassungen — nicht Migrationen.
    // Geprüft wird, dass jeder Zwischenstand am selben Schema herauskommt wie
    // ein Bau von Null. Läuft das auseinander, hat jemand eine Migration
    // geschrieben, die nur „vorwärts von hier" funktioniert.
    let referenz_dir = temp_dir("referenz");
    let referenz = referenz_dir.join("eisenbahnverwaltung.db");
    Database::open(&referenz).unwrap().close();
    let soll = schema_of(&referenz);

    let alle = migrations::all();
    for bis in 0..alle.len() {
        let dir = temp_dir(&format!("ab-{bis}"));
        let datei = dir.join("eisenbahnverwaltung.db");

        // Von Hand bis zum Zwischenstand bringen — so, wie eine ältere Fassung
        // die Datei hinterlassen hätte.
        {
            let conn = rusqlite::Connection::open(&datei).unwrap();
            // Wie die Anwendung: sie meldet `ebv_fold` an, bevor eine Migration
            // läuft. Eine Migration, die den Bestand normalisiert, braucht
            // dieselbe Faltung wie die Suche — sonst gäbe es zwei.
            eisenbahn_core::db::register_fold_function(&conn).unwrap();
            for migration in &alle[..bis] {
                conn.execute_batch(&format!(
                    "BEGIN; {} PRAGMA user_version = {}; COMMIT;",
                    migration.sql, migration.version
                ))
                .unwrap();
            }
        }

        let db = Database::open(&datei)
            .unwrap_or_else(|e| panic!("Von Stand {bis} aus scheitert die Aktualisierung: {e}"));
        assert_eq!(db.schema_version(), alle.last().unwrap().version);
        db.close();

        assert_eq!(
            schema_of(&datei),
            soll,
            "Von Zwischenstand {bis} aus entsteht ein anderes Schema als von Null"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&referenz_dir);
}

#[test]
fn migrations_are_numbered_without_gaps_and_in_order() {
    // Eine übersprungene Nummer heißt: eine Datenbank mit genau diesem Stand
    // wird nie wieder angefasst. Eine doppelte heißt: eine von beiden läuft nie.
    let alle = migrations::all();
    assert!(!alle.is_empty(), "Ohne Migration gibt es kein Schema");

    for (index, migration) in alle.iter().enumerate() {
        let erwartet = u32::try_from(index + 1).unwrap();
        assert_eq!(
            migration.version, erwartet,
            "Migration „{}“ trägt Stand {}, erwartet war {erwartet}",
            migration.name, migration.version
        );
    }
}

#[test]
fn every_migration_from_two_onwards_brings_a_way_back() {
    // Migration 1 baut das leere Schema; „zurück" hieße dort: keine Datenbank.
    // Ab der zweiten ändert eine Migration einen Bestand, den es schon gibt —
    // und ohne beschriebenen Gegenzug ist „rückwärts getestet" eine Behauptung.
    for migration in migrations::all().iter().filter(|m| m.version > 1) {
        assert!(
            migration.down_sql.is_some(),
            "Migration {} „{}“ hat keinen Rückweg",
            migration.version,
            migration.name
        );
    }
}

#[test]
fn back_and_forth_ends_at_the_same_schema() {
    // Ein Rückweg, der die Datei anders hinterlässt als sie vor der Migration
    // war, ist schlimmer als keiner: der nächste Hinweg läuft dann auf einen
    // Bestand, den nie jemand gesehen hat.
    //
    // Hier geht es allein um die **Gestalt** der Datei, und dafür ist die leere
    // die schärfere Probe: sie vergleicht `sqlite_master` zeichengenau, ohne
    // dass Inhalt etwas verdecken könnte. Dass jeder Rückweg auch auf einer
    // **gefüllten** Datei läuft — mit Fremdschlüsseln und mit einer geprüften
    // Ansage darüber, was er kostet —, steht in `migration_nutzlast.rs` (#500).
    let dir = temp_dir("hin-und-zurueck");
    let datei = dir.join("eisenbahnverwaltung.db");

    let alle = migrations::all();
    let mut staende: Vec<Vec<String>> = Vec::new();

    // Jeden Zwischenstand auf dem Hinweg festhalten.
    for bis in 1..=alle.len() {
        let _ = std::fs::remove_file(&datei);
        Database::open_with(&datei, &alle[..bis], None)
            .unwrap()
            .close();
        staende.push(schema_of(&datei));
    }

    // Einmal ganz hoch, dann Stufe für Stufe zurück.
    let _ = std::fs::remove_file(&datei);
    Database::open(&datei).unwrap().close();

    for migration in alle.iter().rev().filter(|m| m.version > 1) {
        let conn = rusqlite::Connection::open(&datei).unwrap();
        eisenbahn_core::db::register_fold_function(&conn).unwrap();
        let down = migration.down_sql.unwrap();
        conn.execute_batch(&format!(
            "BEGIN; {} PRAGMA user_version = {}; COMMIT;",
            down,
            migration.version - 1
        ))
        .unwrap_or_else(|e| panic!("Rückweg von {} scheitert: {e}", migration.version));
        drop(conn);

        let stand = usize::try_from(migration.version).unwrap() - 1;
        assert_eq!(
            schema_of(&datei),
            staende[stand - 1],
            "Nach dem Rückweg von {} sieht die Datei anders aus als auf Stand {stand}",
            migration.version
        );
    }

    // Und wieder hoch: derselbe Endstand wie beim ersten Mal.
    Database::open(&datei).unwrap().close();
    assert_eq!(
        schema_of(&datei),
        staende[alle.len() - 1],
        "Hin, zurück und wieder hin ergibt ein anderes Schema"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

fn datenstand(datei: &std::path::Path) -> u32 {
    let conn = rusqlite::Connection::open(datei).unwrap();
    let stand: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    u32::try_from(stand).unwrap()
}

#[test]
fn ein_abbruch_mitten_in_einer_migration_laesst_schema_und_stempel_unveraendert() {
    // Der Kern von #110: Schema und Datenstand müssen **gemeinsam** wirksam
    // werden. Lag dazwischen ein Fenster, stand die Datenbank vollständig
    // aufgebaut, aber ungestempelt da — und jeder weitere Start versuchte
    // `CREATE TABLE` ein zweites Mal. Die Anwendung startete nie wieder.
    //
    // Bis 1.5.0 stand hier eine Zeichenkettensuche in `db/mod.rs`, mit der
    // Begründung, ein Absturz zwischen zwei Anweisungen lasse sich nicht
    // nachstellen. Das stimmt für einen Absturz — nicht für einen **Abbruch**:
    // eine Migration, die mittendrin scheitert, führt zu genau demselben
    // Zustand, und den kann man herstellen. `Database::open_with` steht Tests
    // ausdrücklich für diesen Fall offen (`db/mod.rs`).
    //
    // Der Unterschied ist nicht kosmetisch. Die Zeichenkette prüfte, dass eine
    // bestimmte Formatierung im Quelltext steht; sie wäre auch dann grün
    // geblieben, wenn dieselbe Zeile in einem Zweig stünde, der nie läuft.
    let dir = temp_dir("abbruch");
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");

    // Eine Sammlung auf dem Stand von heute, mit Inhalt.
    let alle = migrations::all();
    let db = Database::open_with(&datei, alle, Some(&sicherungen)).unwrap();
    db.with_connection(|conn| {
        conn.execute_batch("INSERT INTO collections (id, name) VALUES (1, 'Kellerbahn');")
    })
    .unwrap();
    db.close();

    let schema_vorher = schema_of(&datei);
    let stand_vorher = datenstand(&datei);
    assert_eq!(stand_vorher, migrations::latest_version());

    // Und eine Migration, die **mittendrin** scheitert: die erste Anweisung
    // gelingt und ändert das Schema, die zweite verstößt gegen die
    // Eindeutigkeit von `collections.name`. Genau die Stelle, an der ein
    // Rechner ausgehen kann.
    let mut mit_abbruch: Vec<migrations::Migration> = alle.to_vec();
    mit_abbruch.push(migrations::Migration {
        version: migrations::latest_version() + 1,
        name: "abbruch_mitten_drin",
        sql: "CREATE TABLE halbfertig (id INTEGER PRIMARY KEY); \
              INSERT INTO collections (id, name) VALUES (2, 'Kellerbahn');",
        down_sql: Some("DROP TABLE IF EXISTS halbfertig;"),
    });

    let fehler = Database::open_with(&datei, &mit_abbruch, Some(&sicherungen))
        .expect_err("Eine Migration, die mittendrin scheitert, darf nicht als gelungen gelten");
    assert_eq!(fehler.to_user_error().code, "EBV-DB-0002");

    assert_eq!(
        schema_of(&datei),
        schema_vorher,
        "Nach dem Abbruch steht ein halbes Schema in der Datei. Beim nächsten \
         Start läuft dieselbe Migration wieder — auf einen Bestand, den nie \
         jemand gesehen hat (#110)."
    );
    assert_eq!(
        datenstand(&datei),
        stand_vorher,
        "Der Datenstand wurde gestempelt, obwohl die Migration abbrach. Damit \
         gilt ein Schema als hergestellt, das es nicht gibt (#110)."
    );

    // Z-7: und die Sicherung von vor dem Versuch liegt daneben.
    let gesichert = std::fs::read_dir(&sicherungen)
        .map(std::iter::Iterator::count)
        .unwrap_or(0);
    assert!(
        gesichert > 0,
        "Vor dem Versuch wurde nicht gesichert — dann hinge alles daran, dass \
         der Rückweg im Fehlerfall wirklich greift"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
