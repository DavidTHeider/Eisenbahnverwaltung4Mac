//! Was die Anwendung sagt, wenn der Platz ausgeht (#479).
//!
//! Bis 1.5.0 wurde jeder Fehler der Datenbank auf `EBV-DB-0001` abgebildet, und
//! dessen Empfehlung lautet „schließen Sie andere Programme". Bei einer vollen
//! Platte ist das schlimmer als keine Empfehlung: sie beschäftigt den Nutzer,
//! ohne ihn weiterzubringen (Z-5).
//!
//! **Wie der Platzmangel hier entsteht:** über `PRAGMA max_page_count`. Das ist
//! der einzige Weg, der ohne Root-Rechte, ohne eigenes Dateisystem und auf
//! jedem der drei Zielsysteme gleich funktioniert — und er erzeugt **denselben**
//! Fehler wie eine volle Platte: SQLite meldet `SQLITE_FULL`, genau wie bei
//! `ENOSPC`. Damit der Test nicht versehentlich an einem anderen Fehler grün
//! wird, prüft `der_erzwungene_platzmangel_ist_wirklich_ein_platzmangel` das
//! ausdrücklich nach, bevor die übrigen Tests darauf bauen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Probe {
    db: Database,
    collection_id: i64,
    pfad: std::path::PathBuf,
}

fn probe(label: &str) -> Probe {
    let dir = std::env::temp_dir().join(format!(
        "ebv-platz-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let pfad = dir.join("test.db");
    let db = Database::open(&pfad).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Probe {
        db,
        collection_id,
        pfad,
    }
}

/// Deckelt die Sammlung auf ihre jetzige Größe.
///
/// Danach bekommt der nächste Schreibvorgang, der eine neue Seite braucht,
/// keine mehr — dasselbe, was ein volles Dateisystem bewirkt.
fn kein_platz_mehr(db: &Database) {
    db.with_connection(|conn| {
        let seiten: i64 = conn.query_row("PRAGMA page_count", [], |row| row.get(0))?;
        conn.query_row(&format!("PRAGMA max_page_count = {seiten}"), [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|_| ())
    })
    .unwrap();
}

/// Legt Datensätze an, bis es klemmt, und gibt den Fehler zurück.
fn bis_es_klemmt(probe: &Probe) -> eisenbahn_core::error::AppError {
    let items = ItemService::new(&probe.db);
    // Lange Bezeichnungen, damit die Seiten schnell voll sind statt in
    // Zehntausenden von Durchläufen.
    let fuellung = "Güterwagen mit reichlich langer Bezeichnung ".repeat(20);
    for nummer in 0..5_000 {
        let felder = ItemFields::named(&format!("{fuellung}{nummer}"));
        if let Err(fehler) = items.create(probe.collection_id, Area::Sammlung, &felder) {
            return fehler;
        }
    }
    panic!("Die gedeckelte Sammlung nahm 5000 Datensätze an — der Platzmangel greift nicht");
}

#[test]
fn der_erzwungene_platzmangel_ist_wirklich_ein_platzmangel() {
    // Die Voraussetzung aller anderen Tests hier, deshalb einzeln geprüft: was
    // `kein_platz_mehr` auslöst, muss der Code sein, den auch ein volles
    // Dateisystem liefert.
    let probe = probe("nachweis");
    kein_platz_mehr(&probe.db);

    let mut roh = None;
    for nummer in 0..5_000 {
        let ergebnis = probe.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO items (collection_id, area, name) VALUES (?1, 'sammlung', ?2)",
                rusqlite::params![
                    probe.collection_id,
                    format!("Füllung {nummer} {}", "x".repeat(400))
                ],
            )
        });
        if let Err(fehler) = ergebnis {
            roh = Some(fehler);
            break;
        }
    }

    match roh.expect("Die gedeckelte Sammlung nahm 5000 Zeilen an") {
        rusqlite::Error::SqliteFailure(inner, _) => assert_eq!(
            inner.code,
            rusqlite::ErrorCode::DiskFull,
            "Der Test erzwingt einen anderen Fehler als eine volle Platte"
        ),
        anderer => panic!("Erwartet war ein Fehler von SQLite selbst, gekommen ist {anderer:?}"),
    }
}

#[test]
fn platzmangel_beim_speichern_nennt_den_speicherplatz() {
    let probe = probe("speichern");
    kein_platz_mehr(&probe.db);

    let fehler = bis_es_klemmt(&probe);
    let gezeigt = fehler.to_user_error();

    assert_eq!(
        gezeigt.code, "EBV-DB-0008",
        "Ein Platzmangel bekommt weiterhin den Code des Sperrfalls"
    );
    assert!(
        !gezeigt.remedy.contains("andere Programme"),
        "Die Empfehlung schickt den Nutzer weiterhin zu anderen Programmen: {:?}",
        gezeigt.remedy
    );
    assert!(
        gezeigt.remedy.contains("Platz"),
        "Die Empfehlung muss den Speicherplatz nennen: {:?}",
        gezeigt.remedy
    );
}

#[test]
fn ein_sperrfall_bleibt_beim_alten_code_und_beim_alten_rat() {
    // Gegenprobe: `EBV-DB-0001` behält den Fall, für den seine Empfehlung
    // richtig ist — eine Datei, die ein anderer Zugriff festhält.
    let probe = probe("sperre");

    // Ohne Wartezeit, sonst hängt der Test fünf Sekunden an `busy_timeout`.
    probe
        .db
        .with_connection(|conn| conn.pragma_update(None, "busy_timeout", 0i64))
        .unwrap();

    let sperre = rusqlite::Connection::open(&probe.pfad).unwrap();
    sperre.busy_timeout(std::time::Duration::ZERO).unwrap();
    sperre
        .execute_batch("BEGIN EXCLUSIVE; CREATE TABLE sperrprobe (x);")
        .unwrap();

    let fehler = ItemService::new(&probe.db)
        .create(
            probe.collection_id,
            Area::Sammlung,
            &ItemFields::named("Während die Datei belegt ist"),
        )
        .expect_err("Eine belegte Sammlung darf keinen Datensatz annehmen");

    assert_eq!(fehler.code(), "EBV-DB-0001");
    assert!(
        fehler.to_user_error().remedy.contains("andere Programme"),
        "Der Sperrfall hat seine Empfehlung verloren"
    );
}

/// Die Unterscheidung steht an **einer** Stelle, die alle Dienste benutzen.
///
/// Neunmal derselbe `match` in neun Diensten wäre neunmal die Gelegenheit, ihn
/// verschieden zu schreiben. Der Test greift deshalb genau die Funktion, an der
/// die Entscheidung hängt.
#[test]
fn eine_stelle_entscheidet_zwischen_belegt_und_voll() {
    use eisenbahn_core::db::failure_spec;

    let von_sqlite = |code: std::os::raw::c_int| {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None)
    };

    assert_eq!(
        failure_spec(&von_sqlite(rusqlite::ffi::SQLITE_FULL)).code,
        "EBV-DB-0008"
    );
    // `SQLITE_IOERR_WRITE` stand hier
    // ebenfalls auf `EBV-DB-0008`. Es deckt aber **jeden** gescheiterten
    // Schreibvorgang ab — ein abgezogenes Laufwerk, einen Dateisystemfehler,
    // ein entzogenes Recht. „Kein Platz mehr" nennt dort eine Ursache, die
    // nicht belegt ist, und verspricht obendrein, der Stand sei unverändert.
    assert_eq!(
        failure_spec(&von_sqlite(rusqlite::ffi::SQLITE_IOERR_WRITE)).code,
        "EBV-DB-0001"
    );
    assert_eq!(
        failure_spec(&von_sqlite(rusqlite::ffi::SQLITE_BUSY)).code,
        "EBV-DB-0001"
    );
    assert_eq!(
        failure_spec(&von_sqlite(rusqlite::ffi::SQLITE_LOCKED)).code,
        "EBV-DB-0001"
    );
    // Was SQLite gar nicht selbst meldet, bleibt beim allgemeinen Fall.
    assert_eq!(
        failure_spec(&rusqlite::Error::QueryReturnedNoRows).code,
        "EBV-DB-0001"
    );
}

/// Ein Platzmangel bricht den Import weiterhin ab (#344, #479).
///
/// `EBV-DB-0001` steht in `ABORTS_IMPORT` **wegen** der vollen Platte — das ist
/// der Fall, den #344 dort hineingeschrieben hat. Wird er in einen eigenen Code
/// ausgelagert und die Liste nicht nachgezogen, sähe eine nicht mehr
/// beschreibbare Sammlung wieder aus wie eine Datei voller fehlerhafter Zeilen.
#[test]
fn platzmangel_bricht_einen_import_ab_statt_jede_zeile_zu_verwerfen() {
    use eisenbahn_core::error::{catalog, AppError};

    assert!(
        AppError::new(&catalog::DATABASE_DISK_FULL).aborts_import(),
        "Ein Platzmangel wiederholt sich bei jeder weiteren Zeile und muss den \
         Import abbrechen"
    );
}

/// Jeder der neun Dienste geht über die gemeinsame Stelle (#479).
///
/// Ein Dienst, der `DATABASE_UNREACHABLE` weiterhin selbst benennt, würde bei
/// voller Platte wieder den falschen Rat geben — und das fiele erst dem Nutzer
/// auf. Geprüft wird deshalb der Quelltext.
#[test]
fn kein_dienst_benennt_den_zugriffsfehler_noch_selbst() {
    const DIENSTE: &[&str] = &[
        "item",
        "collection",
        "train",
        "search",
        "maintenance",
        "settings",
        "media",
        "layout",
        "plan",
    ];

    for dienst in DIENSTE {
        let pfad = format!("{}/src/services/{dienst}.rs", env!("CARGO_MANIFEST_DIR"));
        let quelle = std::fs::read_to_string(&pfad).unwrap();
        assert!(
            !quelle.contains("catalog::DATABASE_UNREACHABLE"),
            "{dienst}.rs bildet Datenbankfehler noch selbst ab, statt über \
             `db::failure_spec` zu gehen — bei voller Platte gibt es dort wieder \
             den Rat, andere Programme zu schließen"
        );
    }
}

// ---------------------------------------------------------------------------
// Was SQLite selbst meldet
// ---------------------------------------------------------------------------

/// Ein Schaden bleibt ein Schaden, auch wenn ihn SQLite selbst meldet.
///
/// `verify_intact` liest `PRAGMA integrity_check(1)` und vergleicht die Antwort
/// mit `ok`. Scheitert die Abfrage aber **selbst** mit `SQLITE_CORRUPT` oder
/// `SQLITE_NOTADB`, gibt es gar keine Antwort — und der Fehler wurde bis hierher
/// zu `EBV-DB-0001` („schließen Sie andere Programme"). Damit greift das
/// Beiseitelegen aus #476 nicht, das an `EBV-DB-0003` hängt: Eine wirklich
/// beschädigte Sammlung könnte den empfohlenen Rettungsweg weiterhin blockieren.
#[test]
fn ein_gemeldeter_schaden_heisst_schaden_und_nicht_belegt() {
    use eisenbahn_core::db::failure_spec;

    for code in [
        rusqlite::ErrorCode::DatabaseCorrupt,
        rusqlite::ErrorCode::NotADatabase,
    ] {
        let fehler = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code,
                extended_code: std::num::NonZero::<i32>::MIN,
            },
            None,
        );
        assert_eq!(
            failure_spec(&fehler).code,
            "EBV-DB-0003",
            "{code:?} heißt: die Datei ist beschädigt — nicht: sie ist belegt"
        );
    }
}

/// Und ein Schreibfehler ist noch kein voller Datenträger.
///
/// `SQLITE_IOERR_WRITE` deckt jeden Schreibfehler ab —
/// ein abgezogenes Laufwerk, ein Dateisystemfehler, ein entzogenes Recht. Ihn
/// als „kein Platz mehr" auszugeben, setzt eine Ursache vor den Nutzer, die
/// nicht belegt ist, und dazu die Zusage, sein Stand sei unverändert.
///
/// Voll heißt voll: `SQLITE_FULL`. Alles andere behält den allgemeinen Code.
#[test]
fn ein_schreibfehler_ist_noch_kein_voller_datentraeger() {
    use eisenbahn_core::db::failure_spec;

    let schreibfehler = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ErrorCode::SystemIoFailure,
            extended_code: std::num::NonZero::new(rusqlite::ffi::SQLITE_IOERR_WRITE).unwrap(),
        },
        None,
    );
    assert_ne!(
        failure_spec(&schreibfehler).code,
        "EBV-DB-0008",
        "Ein Schreibfehler belegt keinen Platzmangel"
    );

    let voll = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ErrorCode::DiskFull,
            extended_code: std::num::NonZero::<i32>::MIN,
        },
        None,
    );
    assert_eq!(failure_spec(&voll).code, "EBV-DB-0008");
}
