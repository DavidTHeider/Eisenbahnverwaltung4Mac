//! Files written by an earlier release must stay readable (Z-9).
//!
//! `tests/fixtures/altbestand` was written by release 1.5.2 with argon2 0.5,
//! aes-gcm 0.10 and SQLCipher from rusqlite 0.40. Round-trip tests cannot catch
//! an incompatible crypto upgrade: they write and read with the *same* version
//! and stay green while every existing backup becomes unreadable.
//!
//! `erzeugen` is ignored and only documents how the files came to be. Running
//! it again with newer libraries would defeat the purpose.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use eisenbahn_core::db::{Database, Schluessel};
use eisenbahn_core::services::backup::{BackupKind, BackupService};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService, SearchService};

const KENNWORT: &str = "Beispielkennwort 1.5.2";
const NAME: &str = "BR 01 1102 aus 1.5.2";

fn ablage() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/altbestand")
}

fn arbeitsordner(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebv-alt-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
#[ignore = "documents how the fixtures were written; must not run with newer libraries"]
fn erzeugen() {
    let dir = arbeitsordner("erzeugen");
    let pfad = dir.join("eisenbahnverwaltung.db");
    let db = Database::open(&pfad).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    ItemService::new(&db)
        .create(sammlung, Area::Sammlung, &ItemFields::named(NAME))
        .unwrap();
    let sicherung = BackupService::new(&dir)
        .create_verschluesselt(&db, BackupKind::Manual, KENNWORT)
        .unwrap();
    std::fs::copy(
        dir.join("backups").join(&sicherung.filename),
        ablage().join("sicherung.zip"),
    )
    .unwrap();
    db.close();

    let codes = Database::umstellen_mit_ausweg(
        &pfad,
        &Schluessel::Offen,
        &Schluessel::Kennwort(KENNWORT.to_owned()),
    )
    .unwrap();
    std::fs::copy(&pfad, ablage().join("sammlung.verschlossen")).unwrap();
    std::fs::copy(
        dir.join("eisenbahnverwaltung.schluessel"),
        ablage().join("eisenbahnverwaltung.schluessel"),
    )
    .unwrap();
    std::fs::write(ablage().join("code.txt"), &codes[0]).unwrap();
}

fn verschlossene_kopie(label: &str) -> PathBuf {
    let dir = arbeitsordner(label);
    // Stored under another name: `*.db` is ignored by git, on purpose.
    for (quelle, ziel) in [
        ("sammlung.verschlossen", "eisenbahnverwaltung.db"),
        (
            "eisenbahnverwaltung.schluessel",
            "eisenbahnverwaltung.schluessel",
        ),
    ] {
        std::fs::copy(ablage().join(quelle), dir.join(ziel)).unwrap();
    }
    dir.join("eisenbahnverwaltung.db")
}

fn enthaelt_den_datensatz(db: &Database) {
    let sammlung = CollectionService::new(db).ensure_default().unwrap().id;
    let abfrage = serde_json::from_value(serde_json::json!({
        "collection_id": sammlung, "area": null, "text": null, "filters": [], "sort": []
    }))
    .unwrap();
    let treffer = SearchService::new(db).summaries(&abfrage, 0, 0).unwrap();
    assert_eq!(treffer.len(), 1);
    assert_eq!(treffer[0].name, NAME);
}

#[test]
fn eine_verschlossene_sammlung_aus_1_5_2_geht_mit_dem_kennwort_auf() {
    let pfad = verschlossene_kopie("kennwort");
    assert!(Database::ist_verschluesselt(&pfad));
    let db = Database::mit_kennwort(&pfad, KENNWORT).unwrap();
    enthaelt_den_datensatz(&db);
    db.close();
}

#[test]
fn und_mit_einem_wiederherstellungscode() {
    let pfad = verschlossene_kopie("code");
    let code = std::fs::read_to_string(ablage().join("code.txt")).unwrap();
    let db = Database::mit_wiederherstellungscode(&pfad, code.trim()).unwrap();
    enthaelt_den_datensatz(&db);
    db.close();
}

#[test]
fn eine_verschluesselte_sicherung_aus_1_5_2_laesst_sich_oeffnen() {
    let roh = std::fs::read(ablage().join("sicherung.zip")).unwrap();
    assert!(eisenbahn_core::services::tresor::ist_verschluesselt(&roh));
    let offen = eisenbahn_core::services::tresor::oeffnen(&roh, KENNWORT).unwrap();
    assert!(offen.starts_with(b"PK"), "a ZIP archive was expected");
    let mut archiv = zip::ZipArchive::new(std::io::Cursor::new(offen)).unwrap();
    assert!((0..archiv.len()).any(|i| archiv
        .by_index(i)
        .unwrap()
        .name()
        .unwrap()
        .ends_with(".db")));
    assert!(eisenbahn_core::services::tresor::oeffnen(&roh, "falsch").is_err());
}
