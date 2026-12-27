//! Das Schema für die Feldkataloge, hin und zurück (#150).
//!
//! Zwei Zusagen stehen hier auf dem Spiel, und beide sind teuer, wenn sie
//! brechen:
//!
//! * **Nach der Aktualisierung verhält sich die Anwendung wie davor.** Die
//!   Migration ist rein hinzufügend: sie legt drei Tabellen an und übernimmt
//!   die vorhandenen Wertelisten als globale Einträge. Sie schaltet **nichts**
//!   ein. Wer vorher in ein Feld tippen konnte, kann es danach immer noch.
//! * **Es gibt einen Weg zurück.** Bis 1.3.4 kannten Migrationen nur die
//!   Richtung vorwärts; „rückwärts getestet" war nicht einlösbar.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::{migrations, Database};
use eisenbahn_core::services::SettingsService;

/// Was 1.3.4 mitlieferte — **eingefroren**.
///
/// Nicht `SYSTEM_VALUE_LISTS`: die Konstante bewegt sich mit dem Code, und seit
/// #488 liefert sie Listen aus, die es damals nicht gab. Ein Aufbau, der den
/// alten Zustand aus der heutigen Konstante herstellt, prüft am Ende nur sich
/// selbst — derselbe Grund, aus dem [`saee_wie_1_3_4`] nicht über den Dienst
/// geht.
const LISTEN_VON_1_3_4: &[(&str, &[&str])] = &[
    ("areas", &["Sammlung", "Suchliste", "Verkäufe"]),
    (
        "categories",
        &[
            "Dampfloks",
            "Dieselloks",
            "Eloks",
            "Triebwagen",
            "Personenwagen",
            "Güterwagen",
            "Zubehör",
            "Zugsets",
        ],
    ),
    (
        "conditions",
        &[
            "neu",
            "neuwertig",
            "gut",
            "gebraucht",
            "restaurierungsbedürftig",
        ],
    ),
    ("epochs", &["I", "II", "III", "IV", "V", "VI"]),
    ("scales", &["Z", "N", "TT", "H0", "0", "1"]),
];

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-kat-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Eine Datenbank auf Datenstand 1, so wie 1.3.4 sie hinterlassen hat.
fn auf_stand_eins(datei: &std::path::Path) -> Database {
    Database::open_with(datei, &migrations::all()[..1], None).unwrap()
}

/// Eine Datenbank auf Datenstand 2 — nach den Katalogtabellen, vor der
/// Umstellung der Hoheit (#157).
///
/// Die Tests unten beschreiben, was **Migration 2** tut. Sie gegen den jeweils
/// neuesten Stand laufen zu lassen hieße, sie bei jeder weiteren Migration neu
/// zu schreiben — und dann beschreiben sie irgendwann nichts mehr.
///
/// **Mit Sicherungsordner** (#501): Die meisten Aufrufer reichen hier eine
/// Datei herein, die schon auf Stand 1 steht und Daten trägt — das ist eine
/// Migration eines nichtleeren Bestands, und die gibt es seit #501 nur noch
/// mit einem Ort für die Sicherung davor. `auf_stand_eins` darüber braucht ihn
/// nicht: dort entsteht die Datei gerade erst.
fn auf_stand_zwei(datei: &std::path::Path) -> Database {
    let sicherungen = datei
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("backups");
    Database::open_with(datei, &migrations::all()[..2], Some(&sicherungen)).unwrap()
}

/// Die mitgelieferten Werte so säen, wie 1.3.4 es tat: nur in `value_lists`.
///
/// **Nicht** über `SettingsService::seed_system_values` — die Fassung von heute
/// schreibt auch in `catalog_entries`, und die Tabelle gibt es auf Stand 1
/// nicht. Ein Testaufbau, der die neue Anwendung benutzt, um den alten Zustand
/// herzustellen, prüft am Ende nur sich selbst.
fn saee_wie_1_3_4(db: &Database) {
    db.with_connection(|conn| {
        for (liste, werte) in LISTEN_VON_1_3_4 {
            for (position, wert) in werte.iter().enumerate() {
                conn.execute(
                    "INSERT INTO value_lists (list_name, value, sort_order, is_system) \
                     VALUES (?1, ?2, ?3, 1)",
                    rusqlite::params![liste, wert, position as i64],
                )?;
            }
        }
        Ok(())
    })
    .unwrap();
}

/// Der Rückweg einer Migration, ausgeführt wie der Hinweg: dieselben Pragmas,
/// eine Transaktion, Schema und Datenstand gemeinsam.
///
/// Die Pragmas sind nicht Zierde. Ohne `foreign_keys = ON` prüft SQLite beim
/// `DROP TABLE` keine Beziehungen, und ein Rückweg, der die Tabellen in der
/// falschen Reihenfolge fallen lässt, bliebe grün — bis ihn jemand auf einer
/// Datenbank mit Inhalt ausführt.
///
/// Die Anwendung fährt im Betrieb nicht zurück; `down_sql` ist der geprüfte
/// Gegenzug für die Entwicklung. Damit er geprüft **sein** kann, führt ihn
/// dieser Helfer aus.
fn zurueck(datei: &std::path::Path, migration: &migrations::Migration) {
    let conn = rusqlite::Connection::open(datei).unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    eisenbahn_core::db::register_fold_function(&conn).unwrap();

    let down = migration
        .down_sql
        .unwrap_or_else(|| panic!("Migration {} hat keinen Rückweg", migration.version));
    conn.execute_batch(&format!(
        "BEGIN; {} PRAGMA user_version = {}; COMMIT;",
        down,
        migration.version - 1
    ))
    .unwrap_or_else(|e| panic!("Rückweg von {} scheitert: {e}", migration.version));
}

fn tabellen(datei: &std::path::Path) -> std::collections::HashSet<String> {
    let conn = rusqlite::Connection::open(datei).unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn stand(datei: &std::path::Path) -> u32 {
    let conn = rusqlite::Connection::open(datei).unwrap();
    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .unwrap() as u32
}

/// Alle Einträge einer Werteliste, in Anzeigereihenfolge.
fn werteliste(db: &Database, liste: &str) -> Vec<(String, i64, bool)> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT value, sort_order, is_system FROM value_lists \
             WHERE list_name = ?1 ORDER BY sort_order, value",
        )?;
        let zeilen = stmt
            .query_map([liste], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(zeilen)
    })
    .unwrap()
}

/// Alle Katalogeinträge eines Feldes im globalen Geltungsbereich.
fn globale_eintraege(db: &Database, feld: &str) -> Vec<(String, String, i64, bool)> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT value, normalized, sort_order, is_system FROM catalog_entries \
             WHERE field_name = ?1 AND collection_id IS NULL ORDER BY sort_order, value",
        )?;
        let zeilen = stmt
            .query_map([feld], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(zeilen)
    })
    .unwrap()
}

// --- Das Schema entsteht ----------------------------------------------------

#[test]
fn a_fresh_database_carries_the_three_catalog_tables() {
    let dir = temp_dir("frisch");
    let datei = dir.join("test.db");
    let db = Database::open(&datei).unwrap();

    assert_eq!(
        db.schema_version(),
        migrations::latest_version(),
        "Datenstand nach voller Migration"
    );
    db.close();

    let vorhanden = tabellen(&datei);
    for name in ["catalog_fields", "catalog_entries", "catalog_hidden"] {
        assert!(vorhanden.contains(name), "Tabelle {name} fehlt");
    }
    // Die Bereichsaufzählung bleibt, wo sie ist.
    assert!(vorhanden.contains("value_lists"));

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Dubletten, auch über NULL hinweg ---------------------------------------

#[test]
fn two_global_entries_with_the_same_folded_value_are_refused() {
    // SQLite hält NULLs in einem UNIQUE für verschieden. Ein schlichtes
    // `UNIQUE (field_name, collection_id, normalized)` ließe deshalb beliebig
    // viele **globale** Dubletten zu — genau die Einträge, die überall
    // auftauchen. Dagegen stehen zwei Teilindizes.
    let dir = temp_dir("dublette-global");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let einfuegen = |wert: &str| {
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_entries (field_name, collection_id, value, normalized) \
                 VALUES ('manufacturer', NULL, ?1, ebv_fold(trim(?1)))",
                [wert],
            )
        })
    };

    einfuegen("Märklin").expect("Der erste Eintrag muss hineingehen");
    assert!(
        einfuegen("  marklin ").is_err(),
        "„  marklin “ ist nach Faltung dasselbe wie „Märklin“ und darf kein zweites Mal hinein"
    );
    assert!(
        einfuegen("Märklin").is_err(),
        "Derselbe Wert darf kein zweites Mal hinein"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_same_value_may_exist_once_globally_and_once_per_collection() {
    // Der sammlungsspezifische Eintrag ist kein Verstoß, sondern der Fall, für
    // den es den Geltungsbereich gibt: er schlägt später den globalen.
    let dir = temp_dir("dublette-sammlung");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let sammlung = eisenbahn_core::services::CollectionService::new(&db)
        .ensure_default()
        .unwrap();

    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_entries (field_name, collection_id, value, normalized) \
             VALUES ('manufacturer', NULL, 'Märklin', ebv_fold('Märklin'))",
            [],
        )
    })
    .unwrap();

    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_entries (field_name, collection_id, value, normalized) \
             VALUES ('manufacturer', ?1, 'Märklin', ebv_fold('Märklin'))",
            [sammlung.id],
        )
    })
    .expect("Global und sammlungsspezifisch dürfen denselben Wert tragen");

    // Innerhalb **einer** Sammlung dagegen nicht.
    assert!(
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_entries (field_name, collection_id, value, normalized) \
                 VALUES ('manufacturer', ?1, 'MÄRKLIN', ebv_fold('MÄRKLIN'))",
                [sammlung.id],
            )
        })
        .is_err(),
        "Zwei gleiche Werte in derselben Sammlung"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_field_has_at_most_one_global_setting() {
    let dir = temp_dir("einstellung");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let einfuegen = || {
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
                 VALUES ('manufacturer', NULL, 1, 'combined')",
                [],
            )
        })
    };

    einfuegen().unwrap();
    assert!(
        einfuegen().is_err(),
        "Zwei globale Einstellungen für dasselbe Feld — welche gälte?"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_the_three_known_scopes_are_accepted() {
    let dir = temp_dir("geltungsbereich");
    let db = Database::open(&dir.join("test.db")).unwrap();

    for bereich in ["global", "collection", "combined"] {
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
                 VALUES (?1, NULL, 1, ?2)",
                rusqlite::params![format!("feld_{bereich}"), bereich],
            )
        })
        .unwrap_or_else(|e| panic!("„{bereich}“ muss zulässig sein: {e}"));
    }

    assert!(
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
                 VALUES ('irgendwas', NULL, 1, 'ueberall')",
                [],
            )
        })
        .is_err(),
        "Ein unbekannter Geltungsbereich muss auffallen, solange er noch klein ist"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Übernahme der Wertelisten ----------------------------------------------

#[test]
fn the_shipped_value_lists_arrive_as_global_catalog_entries() {
    let dir = temp_dir("uebernahme");
    let datei = dir.join("test.db");

    // Ein Bestand, wie ihn 1.3.4 hinterlässt: die ausgelieferten Listen plus
    // ein selbst ergänzter Hersteller.
    {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        let settings = SettingsService::new(&alt);
        settings.add_value("manufacturers", "Fleischmann").unwrap();
        settings.add_value("manufacturers", "Märklin").unwrap();
        alt.close();
    }

    let db = auf_stand_zwei(&datei);
    assert_eq!(db.schema_version(), 2);

    // Die fünf Feldlisten sind da, mit Reihenfolge und Herkunft.
    let kategorien = globale_eintraege(&db, "category");
    let erwartet: Vec<&str> = LISTEN_VON_1_3_4
        .iter()
        .find(|(name, _)| *name == "categories")
        .map(|(_, werte)| werte.to_vec())
        .unwrap();
    assert_eq!(
        kategorien.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
        erwartet,
        "Die Kategorien müssen in derselben Reihenfolge ankommen"
    );
    assert!(
        kategorien.iter().all(|e| e.3),
        "Mitgelieferte Werte bleiben als solche erkennbar"
    );

    let hersteller = globale_eintraege(&db, "manufacturer");
    let namen: Vec<&str> = hersteller.iter().map(|e| e.0.as_str()).collect();
    assert!(namen.contains(&"Fleischmann") && namen.contains(&"Märklin"));
    assert!(
        hersteller.iter().all(|e| !e.3),
        "Selbst ergänzte Werte sind nicht mitgeliefert"
    );
    assert_eq!(
        hersteller
            .iter()
            .find(|e| e.0 == "Märklin")
            .map(|e| e.1.as_str()),
        Some("marklin"),
        "Die Faltung muss dieselbe sein wie in der Suche"
    );

    for (liste, feld) in [
        ("scales", "scale"),
        ("epochs", "epoch"),
        ("conditions", "condition"),
    ] {
        assert!(
            !globale_eintraege(&db, feld).is_empty(),
            "Aus „{liste}“ ist nichts bei „{feld}“ angekommen"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_area_list_is_not_a_field_catalogue_and_stays_where_it_is() {
    let dir = temp_dir("bereiche");
    let datei = dir.join("test.db");
    {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        alt.close();
    }

    let db = auf_stand_zwei(&datei);

    assert_eq!(
        werteliste(&db, "areas").len(),
        3,
        "Die Bereiche sind eine Aufzählung der Anwendung, kein Feldkatalog"
    );
    assert!(
        globale_eintraege(&db, "area").is_empty(),
        "„area“ darf keinen Katalog bekommen — der Bereich ist keine Eintragung"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_migration_switches_nothing_on() {
    // Das Wichtigste an dieser Migration ist, was sie **nicht** tut. Würde sie
    // die fünf Felder auf Katalogbetrieb stellen, wäre aus einem Feld, in das
    // man tippen konnte, über Nacht eine geschlossene Auswahl geworden — ohne
    // dass jemand danach gefragt hätte.
    let dir = temp_dir("nichts-an");
    let datei = dir.join("test.db");
    {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        alt.close();
    }

    let db = auf_stand_zwei(&datei);
    let eingeschaltet: i64 = db
        .with_connection(|conn| {
            conn.query_row("SELECT count(*) FROM catalog_fields", [], |row| row.get(0))
        })
        .unwrap();

    assert_eq!(
        eingeschaltet, 0,
        "Die Migration darf keinen einzigen Katalog einschalten"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_is_taken_out_of_the_value_lists() {
    // Rein hinzufügend: die Wertelisten bleiben unverändert, bis die
    // Oberfläche umgestellt ist. Solange sie die Quelle der Auswahlfelder
    // sind, wäre jedes Entfernen ein leeres Feld beim Nutzer.
    let dir = temp_dir("nichts-weg");
    let datei = dir.join("test.db");

    let vorher = {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        let settings = SettingsService::new(&alt);
        settings.add_value("manufacturers", "Fleischmann").unwrap();
        let stand: Vec<_> = ["areas", "categories", "conditions", "epochs", "scales"]
            .iter()
            .map(|liste| (liste.to_string(), werteliste(&alt, liste)))
            .collect();
        alt.close();
        stand
    };

    let db = auf_stand_zwei(&datei);
    for (liste, erwartet) in &vorher {
        assert_eq!(
            &werteliste(&db, liste),
            erwartet,
            "Die Werteliste „{liste}“ hat sich bei der Migration verändert"
        );
    }
    assert_eq!(
        werteliste(&db, "manufacturers")
            .iter()
            .map(|e| e.0.as_str())
            .collect::<Vec<_>>(),
        vec!["Fleischmann"],
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// --- Der Weg zurück ---------------------------------------------------------

#[test]
fn the_way_back_leaves_the_collection_exactly_as_it_was() {
    let dir = temp_dir("rueckweg");
    let datei = dir.join("test.db");

    let vorher = {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        let settings = SettingsService::new(&alt);
        settings.add_value("manufacturers", "Roco").unwrap();
        let stand: Vec<_> = ["areas", "categories", "manufacturers"]
            .iter()
            .map(|liste| (liste.to_string(), werteliste(&alt, liste)))
            .collect();
        alt.close();
        stand
    };

    // Der Rückweg muss auch dann tragen, wenn in allen drei Tabellen etwas
    // steht — sonst prüft er nur, ob `DROP TABLE` auf leeren Tabellen läuft,
    // und die Reihenfolge der drei Anweisungen wäre beliebig.
    {
        let db = auf_stand_zwei(&datei);
        assert_eq!(db.schema_version(), 2);
        let sammlung = eisenbahn_core::services::CollectionService::new(&db)
            .ensure_default()
            .unwrap();

        db.with_connection(|conn| {
            conn.execute_batch(&format!(
                "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
                     VALUES ('manufacturer', {id}, 1, 'collection');
                 INSERT INTO catalog_entries \
                     (field_name, collection_id, value, normalized) \
                     VALUES ('manufacturer', NULL, 'Trix', ebv_fold('Trix'));
                 INSERT INTO catalog_hidden (entry_id, collection_id) \
                     SELECT id, {id} FROM catalog_entries WHERE value = 'Trix';",
                id = sammlung.id
            ))
        })
        .unwrap();

        let versteckt: i64 = db
            .with_connection(|conn| {
                conn.query_row("SELECT count(*) FROM catalog_hidden", [], |row| row.get(0))
            })
            .unwrap();
        assert_eq!(versteckt, 1, "Der Aufbau für den Rückweg steht nicht");
        db.close();
    }

    let zwei = migrations::all()
        .iter()
        .find(|m| m.version == 2)
        .expect("Migration 2 muss es geben");
    zurueck(&datei, zwei);

    assert_eq!(stand(&datei), 1, "Der Datenstand muss mit zurückgehen");
    let vorhanden = tabellen(&datei);
    for name in ["catalog_fields", "catalog_entries", "catalog_hidden"] {
        assert!(!vorhanden.contains(name), "Tabelle {name} ist noch da");
    }

    let alt = auf_stand_eins(&datei);
    for (liste, erwartet) in &vorher {
        assert_eq!(
            &werteliste(&alt, liste),
            erwartet,
            "Nach dem Rückweg fehlt etwas in „{liste}“"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn colliding_spellings_collapse_to_a_named_winner() {
    // `value_lists` vergleicht zeichengenau: „Märklin" und „MÄRKLIN" stehen
    // dort beide. Ein Katalog **soll** sie zusammenfallen lassen — die Frage
    // ist nur, welche Schreibweise übrig bleibt, und die darf nicht dem
    // Abfrageplaner überlassen sein.
    let dir = temp_dir("kollision");
    let datei = dir.join("test.db");

    {
        let alt = auf_stand_eins(&datei);
        // Von Hand, weil `add_value` die Position selbst vergibt und dieser
        // Test genau über sie entscheidet.
        alt.with_connection(|conn| {
            conn.execute_batch(
                "INSERT INTO value_lists (list_name, value, sort_order, is_system) VALUES
                     ('manufacturers', 'MÄRKLIN', 0, 0),
                     ('manufacturers', 'Märklin', 1, 0),
                     ('manufacturers', 'marklin', 2, 0),
                     ('manufacturers', 'Roco',    3, 0);",
            )
        })
        .unwrap();
        alt.close();
    }

    let db = auf_stand_zwei(&datei);
    let hersteller = globale_eintraege(&db, "manufacturer");

    assert_eq!(
        hersteller.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
        vec!["MÄRKLIN", "Roco"],
        "Die kleinste Anzeigeposition gewinnt, und zwar genau einmal"
    );
    // Und der Nutzer verliert nichts: seine Wertelisten stehen unverändert da.
    assert_eq!(werteliste(&db, "manufacturers").len(), 4);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fresh_installation_ends_up_with_the_same_catalogue_as_an_upgraded_one() {
    // Die Migration übernimmt, was in `value_lists` steht. Auf einer frischen
    // Datenbank steht dort beim Migrieren **nichts** — gesät wird erst danach.
    // Ohne Gegenmaßnahme hätten zwei Rechner mit derselben Fassung verschiedene
    // Kataloge: der aktualisierte voll, der neue für immer leer.
    let neu_dir = temp_dir("neu");
    let neu = Database::open(&neu_dir.join("test.db")).unwrap();
    SettingsService::new(&neu).seed_system_values().unwrap();

    let alt_dir = temp_dir("aktualisiert");
    let alt_datei = alt_dir.join("test.db");
    {
        let alt = auf_stand_eins(&alt_datei);
        saee_wie_1_3_4(&alt);
        alt.close();
    }
    let aktualisiert = Database::open(&alt_datei).unwrap();
    SettingsService::new(&aktualisiert)
        .seed_system_values()
        .unwrap();

    for (_, feld) in eisenbahn_core::services::settings::SYSTEM_LIST_FIELDS {
        assert_eq!(
            globale_eintraege(&neu, feld),
            globale_eintraege(&aktualisiert, feld),
            "Neuinstallation und Aktualisierung unterscheiden sich bei „{feld}“"
        );
    }
    assert!(
        !globale_eintraege(&neu, "category").is_empty(),
        "Auf einer frischen Datenbank ist der Katalog leer geblieben"
    );

    let _ = std::fs::remove_dir_all(&neu_dir);
    let _ = std::fs::remove_dir_all(&alt_dir);
}

#[test]
fn seeding_twice_changes_nothing() {
    let dir = temp_dir("zweimal");
    let db = Database::open(&dir.join("test.db")).unwrap();
    let settings = SettingsService::new(&db);

    settings.seed_system_values().unwrap();
    let einmal = globale_eintraege(&db, "category");
    settings.seed_system_values().unwrap();

    assert_eq!(einmal, globale_eintraege(&db, "category"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_normalised_value_with_edge_whitespace_is_refused() {
    // Die Formel selbst kann die Datenbank nicht erzwingen — eine
    // anwendungsdefinierte Funktion in einer CHECK-Bedingung machte die Datei
    // für alles unbrauchbar, was sie nicht anmeldet. Was sie prüfen **kann**,
    // prüft sie: den Fehler, den eine vergessene Faltung zuerst macht.
    let dir = temp_dir("normalisiert");
    let db = Database::open(&dir.join("test.db")).unwrap();

    let einfuegen = |normalized: &str| {
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO catalog_entries (field_name, collection_id, value, normalized) \
                 VALUES ('manufacturer', NULL, 'Märklin', ?1)",
                [normalized],
            )
        })
    };

    assert!(einfuegen("marklin ").is_err(), "Leerzeichen am Rand");
    assert!(einfuegen("").is_err(), "Leer");
    einfuegen("marklin").expect("So ist es richtig");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_safety_copy_holds_what_was_still_in_the_write_ahead_log() {
    // Die Sicherung vor der Migration ist eine Dateikopie. Im WAL-Modus liegen
    // die letzten Schreibvorgänge in einer Nebendatei, die **nicht** mitkopiert
    // wird — ohne vorheriges Festschreiben wäre die Sicherung ein älterer Stand
    // als die Sammlung, die sie schützen soll. Auffallen würde das an dem
    // einen Tag, an dem sie gebraucht wird.
    //
    // Bis 1.3.4 lief dieser Zweig nie: mit einer einzigen Migration ist
    // `current < target` nur für eine leere Datei wahr, und eine leere Datei
    // wird nicht gesichert. Diese Migration macht ihn zum ersten Mal scharf.
    let dir = temp_dir("wal");
    let datei = dir.join("test.db");
    let sicherungen = dir.join("backups");

    // Offen halten: eine geschlossene Verbindung schreibt das WAL von selbst
    // fest, und der Test prüfte dann nichts.
    let offen = Database::open_with(&datei, &migrations::all()[..1], Some(&sicherungen)).unwrap();
    offen
        .with_connection(|conn| {
            conn.execute(
                "INSERT INTO collections (name) VALUES ('Erst im Nebenprotokoll')",
                [],
            )
        })
        .unwrap();

    // Zweite Verbindung: sie migriert und sichert dabei.
    let migriert = Database::open_with(&datei, migrations::all(), Some(&sicherungen)).unwrap();
    assert_eq!(migriert.schema_version(), migrations::latest_version());

    let kopie = std::fs::read_dir(&sicherungen)
        .unwrap()
        .filter_map(Result::ok)
        .map(|eintrag| eintrag.path())
        .find(|pfad| {
            pfad.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("vor-migration-"))
        })
        .expect("Vor der Migration muss eine Sicherung entstehen");

    let conn = rusqlite::Connection::open(&kopie).unwrap();
    let gefunden: i64 = conn
        .query_row(
            "SELECT count(*) FROM collections WHERE name = 'Erst im Nebenprotokoll'",
            [],
            |row| row.get(0),
        )
        .unwrap();

    assert_eq!(
        gefunden, 1,
        "Die Sicherung vor der Migration ist ein älterer Stand als die Sammlung"
    );

    drop(conn);
    migriert.close();
    offen.close();
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Migration 3: die Kataloge übernehmen (#157) -----------------------------

#[test]
fn the_take_over_empties_the_five_lists_and_leaves_the_areas() {
    let dir = temp_dir("uebernahme-3");
    let datei = dir.join("test.db");

    {
        let alt = auf_stand_eins(&datei);
        saee_wie_1_3_4(&alt);
        SettingsService::new(&alt)
            .add_value("manufacturers", "Fleischmann")
            .unwrap();
        alt.close();
    }

    let db = Database::open(&datei).unwrap();
    // Der Stand der letzten Migration — nicht die Zahl 3, die mit jeder neuen
    // fortschreibt.
    assert_eq!(db.schema_version(), migrations::latest_version());

    for liste in [
        "manufacturers",
        "categories",
        "conditions",
        "epochs",
        "scales",
    ] {
        assert!(
            werteliste(&db, liste).is_empty(),
            "Die Werteliste „{liste}“ ist noch da — jetzt gäbe es zwei Wahrheiten"
        );
    }
    assert_eq!(werteliste(&db, "areas").len(), 3, "Die Bereiche bleiben");

    // Nichts ist unterwegs verloren gegangen.
    let hersteller: Vec<String> = globale_eintraege(&db, "manufacturer")
        .into_iter()
        .map(|e| e.0)
        .collect();
    assert!(hersteller.iter().any(|w| w == "Fleischmann"));
    assert_eq!(globale_eintraege(&db, "category").len(), 8);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_the_user_added_between_the_two_versions_comes_over_too() {
    // Der Fall, den Migration 2 offen ließ: zwischen 1.4.0 und dieser Fassung
    // konnte der Nutzer über die alten Einstellungen weiter Werte anlegen.
    let dir = temp_dir("zwischenstand");
    let datei = dir.join("test.db");

    {
        let auf_zwei = auf_stand_zwei(&datei);
        SettingsService::new(&auf_zwei)
            .add_value("manufacturers", "Nur in der Werteliste")
            .unwrap();
        auf_zwei.close();
    }

    let db = Database::open(&datei).unwrap();
    let hersteller: Vec<String> = globale_eintraege(&db, "manufacturer")
        .into_iter()
        .map(|e| e.0)
        .collect();

    assert!(
        hersteller.iter().any(|w| w == "Nur in der Werteliste"),
        "Ein Wert der Zwischenzeit ist verloren gegangen: {hersteller:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn seeding_after_the_take_over_does_not_refill_the_old_table() {
    // Die Saat läuft bei jedem Start. Liefe sie weiter in `value_lists`, wäre
    // die gerade geleerte Tabelle beim nächsten Öffnen wieder voll.
    let dir = temp_dir("saat-nach-3");
    let db = Database::open(&dir.join("test.db")).unwrap();
    let settings = SettingsService::new(&db);

    settings.seed_system_values().unwrap();
    settings.seed_system_values().unwrap();

    for liste in ["categories", "conditions", "epochs", "scales"] {
        assert!(
            werteliste(&db, liste).is_empty(),
            "Die Saat hat „{liste}“ wieder angelegt"
        );
    }
    assert_eq!(werteliste(&db, "areas").len(), 3);
    assert_eq!(globale_eintraege(&db, "category").len(), 8);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_way_back_from_the_take_over_writes_the_lists_out_again() {
    let dir = temp_dir("rueckweg-3");
    let datei = dir.join("test.db");
    Database::open(&datei).unwrap().close();
    {
        let db = Database::open(&datei).unwrap();
        SettingsService::new(&db).seed_system_values().unwrap();
        db.close();
    }

    let drei = migrations::all()
        .iter()
        .find(|m| m.version == 3)
        .expect("Migration 3 muss es geben");
    zurueck(&datei, drei);

    assert_eq!(stand(&datei), 2);
    let db = auf_stand_zwei(&datei);
    assert_eq!(
        werteliste(&db, "categories").len(),
        8,
        "Nach dem Rückweg müssen die Kategorien wieder in der Werteliste stehen"
    );
    assert!(werteliste(&db, "categories").iter().all(|e| e.2));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_what_arrived_in_the_catalogue_is_removed_from_the_old_table() {
    // Die Kopplung von Einfügen und Löschen. Ohne sie entschiede `OR IGNORE`
    // allein darüber, ob ein Wert weiterlebt — was abprallt, stünde danach in
    // keiner der beiden Tabellen.
    let dir = temp_dir("gekoppelt");
    let datei = dir.join("test.db");

    {
        let auf_zwei = auf_stand_zwei(&datei);
        auf_zwei
            .with_connection(|conn| {
                conn.execute_batch(
                    // „Märklin“ und „marklin“ sind nach Faltung derselbe Wert:
                    // einer kommt an, und beide dürfen gehen. „   “ dagegen
                    // prallt an der CHECK-Bedingung ab — der muss bleiben.
                    "INSERT INTO value_lists (list_name, value, sort_order, is_system) VALUES
                         ('manufacturers', 'Märklin', 0, 0),
                         ('manufacturers', 'marklin', 1, 0),
                         ('manufacturers', '   ',     2, 0);",
                )
            })
            .unwrap();
        auf_zwei.close();
    }

    let db = Database::open(&datei).unwrap();

    assert_eq!(
        globale_eintraege(&db, "manufacturer")
            .iter()
            .map(|e| e.0.as_str())
            .collect::<Vec<_>>(),
        vec!["Märklin"],
    );
    assert_eq!(
        werteliste(&db, "manufacturers")
            .iter()
            .map(|e| e.0.as_str())
            .collect::<Vec<_>>(),
        vec!["   "],
        "Was drüben nicht angekommen ist, darf hier nicht gelöscht werden"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_way_back_writes_out_what_applies_everywhere_and_says_so() {
    // Der Rückweg ist kein vollständiges Gegenstück, und das soll nicht
    // Zufall sein: `value_lists` kennt keine Sammlung und kein „deaktiviert".
    // Was dort nicht abbildbar ist, bleibt im Katalog stehen — der Rückweg
    // löscht ihn ja nicht.
    let dir = temp_dir("rueckweg-3-grenzen");
    let datei = dir.join("test.db");
    Database::open(&datei).unwrap().close();

    let (sammlungseigen, deaktiviert, vorher) = {
        let db = Database::open(&datei).unwrap();
        SettingsService::new(&db).seed_system_values().unwrap();
        let sammlung = eisenbahn_core::services::CollectionService::new(&db)
            .ensure_default()
            .unwrap()
            .id;
        let dienst = eisenbahn_core::services::catalog::CatalogService::new(&db);

        let eigen = dienst
            .add(
                "manufacturer",
                eisenbahn_core::services::catalog::CatalogTarget::Collection(sammlung),
                "Nur hier",
            )
            .unwrap();
        let aus = dienst
            .add(
                "manufacturer",
                eisenbahn_core::services::catalog::CatalogTarget::Global,
                "Abgeschaltet",
            )
            .unwrap();
        dienst.set_active(aus.id, false).unwrap();
        // Gezählt statt geraten: wie viele Hersteller mitgeliefert werden, ist
        // eine Frage der Fassung (#488), und der Rückweg soll an *keinem* von
        // ihnen etwas ändern.
        let vorher = hersteller_im_katalog(&db);
        db.close();
        (eigen.value, aus.value, vorher)
    };

    let drei = migrations::all()
        .iter()
        .find(|m| m.version == 3)
        .expect("Migration 3 muss es geben");
    zurueck(&datei, drei);

    let db = auf_stand_zwei(&datei);
    let hersteller: Vec<String> = werteliste(&db, "manufacturers")
        .into_iter()
        .map(|e| e.0)
        .collect();

    assert!(
        !hersteller.contains(&sammlungseigen),
        "Ein sammlungseigener Eintrag hat in `value_lists` keinen Platz"
    );
    assert!(
        hersteller.contains(&deaktiviert),
        "Ein deaktivierter Eintrag kommt mit — `value_lists` kennt den Zustand nicht"
    );
    // Und beides steht weiterhin im Katalog: der Rückweg nimmt nichts weg.
    assert_eq!(hersteller_im_katalog(&db), vorher);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Wie viele Katalogeinträge das Feld „Hersteller" trägt — über alle Bereiche.
fn hersteller_im_katalog(db: &Database) -> i64 {
    db.with_connection(|conn| {
        conn.query_row(
            "SELECT count(*) FROM catalog_entries WHERE field_name = 'manufacturer'",
            [],
            |row| row.get(0),
        )
    })
    .unwrap()
}
