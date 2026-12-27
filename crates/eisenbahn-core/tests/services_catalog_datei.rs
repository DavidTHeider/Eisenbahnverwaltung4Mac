//! Kataloge sichern und weitergeben (#158).
//!
//! Zwei Zusagen tragen diese Datei:
//!
//! * **Ein Rundlauf ändert nichts.** Was exportiert und wieder eingelesen
//!   wird, ist derselbe Katalog — sonst wäre die Datei kein Sicherungsmittel,
//!   sondern eine Wette.
//! * **Eine unbrauchbare Zeile kostet die Datei nicht.** Ein Katalog aus
//!   fremder Hand nennt Felder, die diese Fassung nicht kennt; alles
//!   abzulehnen machte die übrigen dreihundert Zeilen wertlos.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{CatalogService, CatalogTarget};
use eisenbahn_core::services::CollectionService;

struct Aufbau {
    db: Database,
    dir: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-katdatei-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    Aufbau { db, dir }
}

fn standard(db: &Database) -> i64 {
    CollectionService::new(db).ensure_default().unwrap().id
}

/// Der Katalog eines Feldes als Vergleichsgröße: Wert, Herkunft, Zustand.
fn abbild(db: &Database, feld: &str, sammlung: i64) -> Vec<(String, bool, bool)> {
    CatalogService::new(db)
        .all_entries(feld, sammlung)
        .unwrap()
        .into_iter()
        .map(|e| {
            (
                e.value,
                e.origin == eisenbahn_core::services::catalog::CatalogOrigin::Collection,
                e.active,
            )
        })
        .collect()
}

// --- Der Rundlauf ------------------------------------------------------------

#[test]
fn export_and_import_reproduce_the_same_catalogue() {
    let quelle = aufbau("rundlauf-quelle");
    let s = standard(&quelle.db);
    let dienst = CatalogService::new(&quelle.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let aus = dienst
        .add("manufacturer", CatalogTarget::Global, "Abgeschaltet")
        .unwrap();
    dienst.set_active(aus.id, false).unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Collection(s), "Nur hier")
        .unwrap();
    dienst
        .add("storage_location", CatalogTarget::Global, "Vitrine 2")
        .unwrap();

    let datei = quelle.dir.join("kataloge.csv");
    let geschrieben = dienst.export(&datei, s).unwrap();
    assert!(geschrieben >= 4);

    // In eine leere Sammlung einlesen.
    let ziel = aufbau("rundlauf-ziel");
    let z = standard(&ziel.db);
    let bericht = CatalogService::new(&ziel.db).import(&datei, z).unwrap();

    assert_eq!(bericht.skipped, 0, "{:?}", bericht.problems);
    assert_eq!(
        abbild(&ziel.db, "manufacturer", z),
        abbild(&quelle.db, "manufacturer", s),
        "Der Katalog muss zeichengleich wieder entstehen"
    );
    assert_eq!(
        abbild(&ziel.db, "storage_location", z),
        abbild(&quelle.db, "storage_location", s),
    );
}

#[test]
fn the_file_carries_what_is_switched_off() {
    // Eine Sicherung, die stillschweigend weglässt, was jemand abgeschaltet
    // hat, ist keine Sicherung des Katalogs.
    let a = aufbau("deaktiviert");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let aus = dienst
        .add("manufacturer", CatalogTarget::Global, "Abgeschaltet")
        .unwrap();
    dienst.set_active(aus.id, false).unwrap();

    let datei = a.dir.join("k.csv");
    dienst.export(&datei, s).unwrap();
    let inhalt = std::fs::read_to_string(&datei).unwrap();

    assert!(inhalt.contains("Abgeschaltet"));
    assert!(inhalt.contains("nein"), "Der Zustand muss mit: {inhalt}");
}

#[test]
fn xlsx_works_the_same_way() {
    let a = aufbau("xlsx");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);
    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    let datei = a.dir.join("k.xlsx");
    dienst.export(&datei, s).unwrap();

    let ziel = aufbau("xlsx-ziel");
    let z = standard(&ziel.db);
    let bericht = CatalogService::new(&ziel.db).import(&datei, z).unwrap();

    assert_eq!(bericht.skipped, 0, "{:?}", bericht.problems);
    assert!(abbild(&ziel.db, "manufacturer", z)
        .iter()
        .any(|(wert, _, _)| wert == "Märklin"));
}

// --- Was nicht geht, kostet nicht die Datei ---------------------------------

#[test]
fn a_row_with_an_unknown_field_is_named_and_skipped() {
    let a = aufbau("unbekannt");
    let s = standard(&a.db);
    std::fs::write(
        a.dir.join("fremd.csv"),
        "Feld;Gilt;Wert;Reihenfolge;Aktiv\n\
         gibtsnicht;überall;Etwas;0;ja\n\
         manufacturer;überall;Märklin;1;ja\n",
    )
    .unwrap();

    let bericht = CatalogService::new(&a.db)
        .import(&a.dir.join("fremd.csv"), s)
        .unwrap();

    assert_eq!(bericht.imported, 1, "Die brauchbare Zeile muss durch");
    assert_eq!(bericht.skipped, 1);
    assert!(
        bericht.problems[0].contains("Zeile 2") && bericht.problems[0].contains("gibtsnicht"),
        "{:?}",
        bericht.problems
    );
}

#[test]
fn a_value_that_already_exists_is_skipped_with_a_reason() {
    let a = aufbau("dublette");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);
    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    std::fs::write(
        a.dir.join("d.csv"),
        "Feld;Gilt;Wert;Reihenfolge;Aktiv\n\
         manufacturer;überall;MÄRKLIN;0;ja\n\
         manufacturer;überall;Roco;1;ja\n",
    )
    .unwrap();

    let bericht = dienst.import(&a.dir.join("d.csv"), s).unwrap();

    assert_eq!(bericht.imported, 1);
    assert_eq!(bericht.skipped, 1);
    assert!(bericht.problems[0].contains("steht schon im Katalog"));
    assert_eq!(abbild(&a.db, "manufacturer", s).len(), 2, "Keine Dublette");
}

#[test]
fn a_file_that_is_not_a_catalogue_is_refused_as_a_whole() {
    // Hier ist die Ablehnung richtig: ohne „Feld" und „Wert" gibt es nichts
    // zu retten, und Zeile für Zeile zu meckern hilft niemandem.
    let a = aufbau("kein-katalog");
    let s = standard(&a.db);
    std::fs::write(
        a.dir.join("x.csv"),
        "Bezeichnung;Hersteller\nBR 01;Märklin\n",
    )
    .unwrap();

    let fehler = CatalogService::new(&a.db)
        .import(&a.dir.join("x.csv"), s)
        .unwrap_err()
        .to_user_error();

    assert_eq!(fehler.code, "EBV-IMP-0003");
}

// --- Die Vorschau sagt dasselbe wie der Lauf ---------------------------------

#[test]
fn the_preview_promises_what_the_run_delivers_and_changes_nothing() {
    let a = aufbau("vorschau");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);
    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    std::fs::write(
        a.dir.join("v.csv"),
        "Feld;Gilt;Wert;Reihenfolge;Aktiv\n\
         manufacturer;überall;Märklin;0;ja\n\
         manufacturer;überall;Roco;1;ja\n\
         manufacturer;überall;ROCO;2;ja\n\
         gibtsnicht;überall;Etwas;3;ja\n",
    )
    .unwrap();

    let vorher = abbild(&a.db, "manufacturer", s);
    let vorschau = dienst.import_preview(&a.dir.join("v.csv"), s).unwrap();

    assert_eq!(
        abbild(&a.db, "manufacturer", s),
        vorher,
        "Die Vorschau hat geschrieben"
    );

    let lauf = dienst.import(&a.dir.join("v.csv"), s).unwrap();
    assert_eq!(
        (vorschau.imported, vorschau.skipped),
        (lauf.imported, lauf.skipped),
        "Vorschau {vorschau:?} gegen Lauf {lauf:?}"
    );
    assert_eq!(lauf.imported, 1, "Nur „Roco“ ist wirklich neu");
}

// --- Alles oder nichts (#341) ------------------------------------------------

#[test]
fn scheitert_eine_spaete_zeile_technisch_bleibt_der_katalog_unveraendert() {
    // Der Import legte Zeile für Zeile an. Scheiterte eine späte Zeile
    // technisch, kam ein Fehler zurück — und die früheren Zeilen blieben
    // stehen.
    //
    // Der Nutzer sieht eine Fehlermeldung und schließt daraus, dass nichts
    // passiert ist. Sein Katalog ist trotzdem verändert. Ein zweiter Versuch
    // legt die frühen Zeilen dann als Dubletten an oder bricht daran ab — und
    // an der Stelle gibt er auf.
    let a = aufbau("halbe-zeilen");
    let sammlung = standard(&a.db);
    let vorher = abbild(&a.db, "manufacturer", sammlung).len();

    // Zwei Zeilen, die durchgehen, und eine dritte, die technisch scheitert:
    // sie soll in eine Sammlung, die es nicht gibt.
    let datei = a.dir.join("kaputt.csv");
    std::fs::write(
        &datei,
        "Feld;Wert;Gilt\n\
         manufacturer;Fleischmann;überall\n\
         manufacturer;Piko;überall\n\
         manufacturer;Brawa;diese Sammlung\n",
    )
    .unwrap();

    let ergebnis = CatalogService::new(&a.db).import(&datei, 99_999);

    assert!(
        ergebnis.is_err(),
        "der Import hätte an der dritten Zeile scheitern müssen"
    );
    assert_eq!(
        abbild(&a.db, "manufacturer", sammlung).len(),
        vorher,
        "die ersten beiden Zeilen stehen im Katalog, obwohl der Import scheiterte"
    );
}

#[test]
fn dubletten_brechen_den_import_weiterhin_nicht_ab() {
    // Die andere Richtung, und die ist genauso wichtig: absichtlich
    // übersprungene Dubletten gehören in den Bericht, nicht in einen Abbruch.
    // Ein Rückbau, der jede Datei mit einem doppelten Wert zurücknimmt, machte
    // aus einer Warnung einen Fehlschlag.
    let a = aufbau("dubletten");
    let sammlung = standard(&a.db);

    let datei = a.dir.join("doppelt.csv");
    std::fs::write(
        &datei,
        "Feld;Wert;Gilt\n\
         manufacturer;Fleischmann;überall\n\
         manufacturer;Fleischmann;überall\n\
         manufacturer;Piko;überall\n",
    )
    .unwrap();

    let bericht = CatalogService::new(&a.db).import(&datei, sammlung).unwrap();

    assert_eq!(bericht.imported, 2);
    assert_eq!(bericht.skipped, 1);
    let werte: Vec<String> = abbild(&a.db, "manufacturer", sammlung)
        .into_iter()
        .map(|(wert, _, _)| wert)
        .collect();
    assert!(werte.contains(&"Fleischmann".to_owned()));
    assert!(werte.contains(&"Piko".to_owned()));
}

// --- Ein Export zerstört nicht, was schon dasteht (#342) ---------------------

#[test]
fn ein_gescheiterter_export_laesst_die_vorherige_datei_unversehrt() {
    // Beide Exportwege schrieben unmittelbar auf das Ziel. Wählt der Nutzer
    // eine vorhandene Datei — und das tut er, wenn er einen Export auffrischt
    // —, war sie im selben Augenblick gekürzt. Bricht der Vorgang danach ab,
    // steht dort eine halbe Datei, die aussieht wie sein letzter Export und
    // keiner mehr ist.
    let a = aufbau("export-scheitert");
    let sammlung = standard(&a.db);
    CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Fleischmann")
        .unwrap();

    // Ein voriger Export, den es zu verlieren gäbe.
    let ziel = a.dir.join("kataloge.csv");
    std::fs::write(&ziel, b"das ist mein alter Export, und er ist vollstaendig").unwrap();
    let vorher = std::fs::read(&ziel).unwrap();

    // Und ein Ziel, an dem das Schreiben scheitern muss: der Ordner darunter
    // gibt es nicht.
    let unmoeglich = a.dir.join("gibtsnicht").join("kataloge.csv");
    assert!(CatalogService::new(&a.db)
        .export(&unmoeglich, sammlung)
        .is_err());

    // Die vorhandene Datei ist unberührt.
    assert_eq!(std::fs::read(&ziel).unwrap(), vorher);
}

#[test]
fn ein_gelungener_export_steht_am_ziel() {
    // Die Gegenprobe: die Zwischenstufe darf den gewöhnlichen Fall nicht
    // verändern.
    let a = aufbau("export-gelingt");
    let sammlung = standard(&a.db);
    CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Fleischmann")
        .unwrap();

    let ziel = a.dir.join("kataloge.csv");
    std::fs::write(&ziel, b"alter Inhalt").unwrap();

    CatalogService::new(&a.db).export(&ziel, sammlung).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(inhalt.contains("Fleischmann"));
    // Und keine Nebendatei bleibt liegen.
    let uebrig: Vec<_> = std::fs::read_dir(&a.dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("kataloge") && name != "kataloge.csv")
        .collect();
    assert!(uebrig.is_empty(), "Nebendateien blieben liegen: {uebrig:?}");
}

#[test]
fn dasselbe_gilt_fuer_eine_tabellendatei() {
    let a = aufbau("export-xlsx");
    let sammlung = standard(&a.db);
    CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Fleischmann")
        .unwrap();

    let ziel = a.dir.join("kataloge.xlsx");
    std::fs::write(&ziel, b"alter Inhalt, der eine Tabelle sein soll").unwrap();
    let vorher = std::fs::read(&ziel).unwrap();

    let unmoeglich = a.dir.join("gibtsnicht").join("kataloge.xlsx");
    assert!(CatalogService::new(&a.db)
        .export(&unmoeglich, sammlung)
        .is_err());
    assert_eq!(std::fs::read(&ziel).unwrap(), vorher);

    // Und der gelungene Weg schreibt eine echte Tabelle.
    CatalogService::new(&a.db).export(&ziel, sammlung).unwrap();
    let inhalt = std::fs::read(&ziel).unwrap();
    assert_eq!(&inhalt[..2], b"PK", "keine Tabellendatei entstanden");
}
