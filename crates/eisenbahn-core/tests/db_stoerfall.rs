//! Der Störfall an der Sammlung: gehaltene Datei, fehlender Sicherungsordner (#501).
//!
//! Drei Zusagen standen bis hierher ohne Netz da.
//!
//! `busy_timeout` wird beim Öffnen gesetzt und nie zurückgelesen — ein Pragma,
//! das jemand versehentlich entfernt, fällt in keinem Test auf, und die
//! Anwendung gäbe ab dann sofort auf, wo sie fünf Sekunden warten sollte.
//!
//! `EBV-DB-0001` sagt dem Nutzer „schließen Sie andere Programme". Geprüft war
//! bisher nur der **Text** dieses Katalogeintrags (`error_catalog.rs`), nie der
//! **Zustand**: dass ein wirklich gehaltener Schreibvorgang dort landet und
//! nicht in einem Abbruch.
//!
//! Und Z-7 — „vor jeder Migration eine Sicherung" — hing an einem `if let`
//! ohne `else`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::{migrations, Database};
use eisenbahn_core::error::AppError;

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-stoerfall-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Was `db/mod.rs` setzt, muss die geöffnete Sammlung auch tragen.
///
/// Fünf Sekunden sind nicht beliebig: sie sind die Spanne, in der sich ein
/// kurzer Schreibvorgang eines zweiten Fensters von selbst erledigt. Ohne den
/// Pragma steht SQLite bei 0 — jeder gleichzeitige Schreibvorgang scheitert
/// sofort, und der Nutzer bekäme `EBV-DB-0001` für eine Sperre, die eine
/// Zehntelsekunde gedauert hätte.
#[test]
fn busy_timeout_betraegt_fuenf_sekunden() {
    let dir = temp_dir("busy-timeout");
    let db = Database::open(&dir.join("eisenbahnverwaltung.db")).unwrap();

    let gesetzt: i64 = db
        .with_connection(|conn| conn.query_row("PRAGMA busy_timeout", [], |zeile| zeile.get(0)))
        .unwrap();

    assert_eq!(
        gesetzt, 5000,
        "Die Sammlung wartet {gesetzt} ms auf eine gehaltene Datei statt 5000 ms."
    );
}

/// Ein wirklich gehaltener Schreibvorgang — kein nachgestellter Fehlerwert.
///
/// Die zweite Verbindung nimmt den Schreibzugriff und gibt ihn nicht wieder
/// her; das ist genau der Fall, den `docs/Wenn-etwas-klemmt.md` als
/// Hauptursache von `EBV-DB-0001` nennt: die Anwendung läuft ein zweites Mal.
///
/// Zwei Dinge werden festgehalten: dass die Anwendung **wartet und dann
/// aufgibt** statt abzustürzen, und dass der Zustand als `EBV-DB-0001` beim
/// Nutzer ankommt. Ein `panic!` an dieser Stelle wäre unter `panic = "abort"`
/// (Release-Profil) das Ende des Fensters — mit einer Sammlung, die völlig in
/// Ordnung ist.
#[test]
fn ein_gehaltener_schreibvorgang_wird_zu_ebv_db_0001() {
    let dir = temp_dir("gehalten");
    let datei = dir.join("eisenbahnverwaltung.db");
    let db = Database::open(&datei).unwrap();

    // Der Halter: eigene Verbindung, eigener Schreibzugriff, kein Warten.
    let halter = rusqlite::Connection::open(&datei).unwrap();
    halter.pragma_update(None, "busy_timeout", 0).unwrap();
    halter
        .execute_batch("BEGIN IMMEDIATE; CREATE TABLE ebv_sperrprobe (x INTEGER);")
        .unwrap();

    let begonnen = std::time::Instant::now();
    // `catch_unwind`, weil „nicht abstürzen" die halbe Zusage ist. Ohne das
    // wäre ein `unwrap()` im Schreibweg ein roter Test mit einer Ausgabe, die
    // nach einem Testfehler aussieht statt nach dem Befund, der er ist.
    let lauf = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        db.with_connection(|conn| conn.execute("CREATE TABLE ebv_zweiter (x INTEGER)", []))
    }));
    let gewartet = begonnen.elapsed();

    let ergebnis = lauf.expect(
        "Ein gehaltener Schreibvorgang hat die Anwendung abgebrochen. \
         Unter `panic = \"abort\"` ist das das Ende des Fensters.",
    );
    let sqlite_fehler = ergebnis.expect_err("die gehaltene Datei ließ den Schreibvorgang durch");

    let fehler = AppError::new(eisenbahn_core::db::failure_spec(&sqlite_fehler));
    assert_eq!(
        fehler.code(),
        "EBV-DB-0001",
        "Eine gehaltene Sammlung ergibt {} statt EBV-DB-0001 — der Nutzer bekäme \
         einen Rat, der auf seine Lage nicht passt.",
        fehler.code()
    );

    // Und sie hat gewartet, statt sofort aufzugeben: der Pragma aus dem Test
    // darüber ist damit nicht nur gesetzt, sondern wirksam. Vier Sekunden statt
    // fünf, damit eine langsame Maschine den Test nicht kippt.
    assert!(
        gewartet >= std::time::Duration::from_secs(4),
        "Der Schreibvorgang gab nach {gewartet:?} auf — `busy_timeout` wirkt nicht."
    );

    halter.execute_batch("ROLLBACK;").unwrap();
}

/// Z-7 ohne Netz: die Sicherung vor der Migration hing an einem `if let`.
///
/// `Database::open_with(path, migrations, None)` migrierte einen vorhandenen
/// Bestand **stillschweigend ohne Sicherung** — der Zweig hatte kein `else`,
/// und ein fehlender Sicherungsordner sah aus wie „keine Sicherung nötig".
///
/// Im Produktivpfad kann das nicht eintreten (`open_mit` setzt den Ordner
/// immer). Genau deshalb stand es da: der Testpfad war der einzige, der es
/// erreichte, und er beschwerte sich nicht.
#[test]
fn ohne_sicherungsordner_wird_ein_nichtleerer_bestand_nicht_migriert() {
    let dir = temp_dir("ohne-sicherungsordner");
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");

    // Ein Bestand auf Stand 1 mit einem Datensatz darin — etwas, das verloren
    // gehen kann.
    {
        let alt = Database::open_with(&datei, &migrations::all()[..1], Some(&sicherungen)).unwrap();
        alt.with_connection(|conn| {
            conn.execute(
                "INSERT INTO collections (name) VALUES (?1)",
                rusqlite::params!["Vor der Migration"],
            )
        })
        .unwrap();
        alt.close();
    }

    let fehler = Database::open_with(&datei, migrations::all(), None).expect_err(
        "Eine Migration ohne Sicherungsordner lief durch — Z-7 sagt, es gibt \
         keine Migration ohne Rückweg.",
    );

    assert_eq!(
        fehler.code(),
        "EBV-DB-0002",
        "Die verweigerte Migration meldet {} statt EBV-DB-0002.",
        fehler.code()
    );

    // Und die Sammlung ist unangetastet: derselbe Datenstand wie vorher.
    let stand: u32 = {
        let conn = rusqlite::Connection::open(&datei).unwrap();
        conn.query_row("PRAGMA user_version", [], |zeile| zeile.get(0))
            .unwrap()
    };
    assert_eq!(
        stand, 1,
        "Der Bestand steht auf {stand} — er wurde trotz Weigerung angefasst."
    );
}

/// Ein leerer Bestand darf weiterhin ohne Sicherungsordner entstehen.
///
/// Die Weigerung oben gilt dem **nichtleeren** Bestand. Eine Datei, die es
/// noch gar nicht gibt, hat nichts zu verlieren; wäre auch sie betroffen,
/// müsste jeder Testaufbau einen Ordner mitschleppen, den niemand ansieht —
/// und eine Regel, die überall im Weg steht, wird irgendwann umgangen.
#[test]
fn ein_leerer_bestand_braucht_keinen_sicherungsordner() {
    let dir = temp_dir("leer-ohne-ordner");
    let datei = dir.join("eisenbahnverwaltung.db");

    let db = Database::open_with(&datei, migrations::all(), None)
        .expect("ein frischer Bestand hat nichts zu sichern");

    assert!(db.schema_version() > 0);
}
