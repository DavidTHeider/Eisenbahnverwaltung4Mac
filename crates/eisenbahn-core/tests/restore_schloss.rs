//! Sicherungen verschlossener Sammlungen, und was beim Zurückspielen sonst
//! verlorenging (#593).
//!
//! Bis 1.5.2 lag die Schlüsselablage in keiner Sicherung. Auf einem neuen
//! Rechner, oder nachdem das Schloss gewechselt worden war, ließ sich eine
//! zurückgespielte Sammlung deshalb mit nichts mehr öffnen — weder mit dem
//! Kennwort noch mit einem der zehn Codes.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use eisenbahn_core::db::{Database, Schluessel};
use eisenbahn_core::error::AppError;
use eisenbahn_core::services::backup::{Ausgang, BackupKind, BackupService, RestoreService};
use eisenbahn_core::services::schluesselbund::{Schluesselbund, ABLAGE};
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService,
};

const KENNWORT: &str = "ein ganzer Satz";
const DB_IM_ARCHIV: &str = "database/eisenbahnverwaltung.db";

struct Rechner {
    dir: PathBuf,
}

impl Drop for Rechner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rechner {
    fn neu(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ebv-schloss-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("backups")).unwrap();
        Self { dir }
    }

    fn datei(&self) -> PathBuf {
        self.dir.join("eisenbahnverwaltung.db")
    }

    fn sicherungen(&self) -> BackupService<'_> {
        BackupService::new(&self.dir)
    }

    fn sicherung(&self, name: &str) -> PathBuf {
        self.dir.join("backups").join(name)
    }

    fn mit_stueck(&self, name: &str) {
        let db = Database::open(&self.datei()).unwrap();
        lege_an(&db, name);
        db.close();
    }

    fn verschliesse(&self, kennwort: &str) -> Vec<String> {
        Database::umstellen_mit_ausweg(
            &self.datei(),
            &Schluessel::Offen,
            &Schluessel::Kennwort(kennwort.to_owned()),
        )
        .unwrap()
    }

    fn spiele_zurueck(&self, db: &Database, name: &str, kennwort: Option<&str>) -> Ausgang {
        RestoreService::new(&self.dir).zurueckspielen_mit(db, name, kennwort)
    }

    fn automatische(&self) -> Vec<String> {
        self.sicherungen()
            .list()
            .unwrap()
            .into_iter()
            .filter(|datei| datei.kind == BackupKind::Automatic)
            .map(|datei| datei.filename)
            .collect()
    }
}

fn lege_an(db: &Database, name: &str) {
    let sammlung = CollectionService::new(db).ensure_default().unwrap().id;
    ItemService::new(db)
        .create(sammlung, Area::Sammlung, &ItemFields::named(name))
        .unwrap();
}

fn namen(db: &Database) -> Vec<String> {
    let sammlung = CollectionService::new(db).ensure_default().unwrap().id;
    SearchService::new(db)
        .find(&SearchQuery::in_collection(sammlung))
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.fields.name)
        .collect()
}

fn gelungen(ausgang: Ausgang) {
    assert!(
        matches!(ausgang, Ausgang::Wiederhergestellt),
        "erwartet „wiederhergestellt“, bekam {ausgang:?}"
    );
}

/// Eine Sicherung, wie 1.5.2 sie geschrieben hat: ohne Schlüsselablage.
fn wie_von_frueher(von: &Path, nach: &Path) {
    let mut archiv = zip::ZipArchive::new(std::fs::File::open(von).unwrap()).unwrap();
    let mut inhalt = Vec::new();
    archiv
        .by_name(DB_IM_ARCHIV)
        .unwrap()
        .read_to_end(&mut inhalt)
        .unwrap();
    let mut neu = zip::ZipWriter::new(std::fs::File::create(nach).unwrap());
    neu.start_file(DB_IM_ARCHIV, zip::write::SimpleFileOptions::default())
        .unwrap();
    neu.write_all(&inhalt).unwrap();
    neu.finish().unwrap();
}

#[test]
fn eine_verschlossene_sammlung_geht_auf_einem_neuen_rechner_wieder_auf() {
    let alt = Rechner::neu("alter-rechner");
    alt.mit_stueck("BR 01");
    let codes = alt.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&alt.datei(), KENNWORT).unwrap();
    let datei = alt
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    db.close();

    let neu = Rechner::neu("neuer-rechner");
    std::fs::copy(alt.sicherung(&datei), neu.sicherung(&datei)).unwrap();
    let leer = Database::open(&neu.datei()).unwrap();
    gelungen(neu.spiele_zurueck(&leer, &datei, None));

    let mit_kennwort = Database::mit_kennwort(&neu.datei(), KENNWORT).unwrap();
    assert_eq!(namen(&mit_kennwort), ["BR 01"]);
    mit_kennwort.close();
    let mit_code = Database::mit_wiederherstellungscode(&neu.datei(), &codes[3]).unwrap();
    assert_eq!(namen(&mit_code), ["BR 01"]);
}

#[test]
fn nach_einem_neuen_schloss_geht_die_alte_sicherung_mit_dem_alten_kennwort_auf() {
    let a = Rechner::neu("schlosswechsel");
    a.mit_stueck("BR 01");
    a.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    let alte = a
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    db.close();

    // Schloss weg, neues dran.
    let roh = Schluesselbund::laden(&a.datei())
        .unwrap()
        .mit_kennwort(KENNWORT)
        .unwrap();
    Database::umstellen(&a.datei(), &Schluessel::Roh(roh), &Schluessel::Offen).unwrap();
    a.verschliesse("das neue Kennwort");
    let db = Database::mit_kennwort(&a.datei(), "das neue Kennwort").unwrap();
    lege_an(&db, "BR 44");

    gelungen(a.spiele_zurueck(&db, &alte, None));
    let alt = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    assert_eq!(namen(&alt), ["BR 01"]);

    // Und der Weg zurück: das Netz trägt seine eigene Ablage.
    let netz = a.automatische().remove(0);
    gelungen(a.spiele_zurueck(&alt, &netz, None));
    let neu = Database::mit_kennwort(&a.datei(), "das neue Kennwort").unwrap();
    assert_eq!(namen(&neu).len(), 2);
}

#[test]
fn eine_fruehere_sicherung_ohne_ablage_geht_unter_demselben_schloss_noch() {
    let a = Rechner::neu("frueher-gleich");
    a.mit_stueck("BR 01");
    a.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    let neue = a
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    let fruehere = "sicherung-20250101-120000-000.zip";
    wie_von_frueher(&a.sicherung(&neue), &a.sicherung(fruehere));
    lege_an(&db, "BR 44");

    gelungen(a.spiele_zurueck(&db, fruehere, None));
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    assert_eq!(namen(&db), ["BR 01"]);
}

/// Was sich danach mit nichts mehr öffnen ließe, wird gar nicht erst
/// hereingeholt — und die Sammlung bleibt offen, wie sie war.
#[test]
fn eine_sicherung_zu_der_niemand_den_schluessel_hat_wird_abgewiesen() {
    let fremd = Rechner::neu("frueher-fremd");
    fremd.mit_stueck("BR 01");
    fremd.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&fremd.datei(), KENNWORT).unwrap();
    let neue = fremd
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    db.close();

    let hier = Rechner::neu("frueher-hier");
    hier.mit_stueck("Mein Bestand");
    let fruehere = "sicherung-20250101-120000-000.zip";
    wie_von_frueher(&fremd.sicherung(&neue), &hier.sicherung(fruehere));
    let db = Database::open(&hier.datei()).unwrap();

    let ausgang = hier.spiele_zurueck(&db, fruehere, None);
    assert_eq!(grund(&ausgang).code(), "EBV-BACK-0009");
    assert_eq!(namen(&db), ["Mein Bestand"]);
    assert!(hier.automatische().is_empty(), "es gab nichts zu sichern");
}

fn grund(ausgang: &Ausgang) -> &AppError {
    match ausgang {
        Ausgang::Unveraendert { grund }
        | Ausgang::AlterBestandWiederGeoeffnet { grund, .. }
        | Ausgang::Geschlossen { grund } => grund,
        Ausgang::Wiederhergestellt => panic!("hätte scheitern müssen"),
    }
}

/// Die Kopie vor einer Aktualisierung ist eine nackte Datei. Ihre Ablage liegt
/// daneben und taucht in der Liste nicht auf.
#[test]
fn auch_die_kopie_vor_einer_aktualisierung_behaelt_ihren_schluessel() {
    let a = Rechner::neu("migration");
    a.mit_stueck("BR 01");
    a.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    let kopie = a.sicherungen().back_up_before_migration(&db, 1).unwrap();
    db.close();
    assert_eq!(a.sicherungen().list().unwrap().len(), 1);

    let neu = Rechner::neu("migration-neu");
    for eintrag in std::fs::read_dir(a.dir.join("backups")).unwrap().flatten() {
        std::fs::copy(
            eintrag.path(),
            neu.dir.join("backups").join(eintrag.file_name()),
        )
        .unwrap();
    }
    let leer = Database::open(&neu.datei()).unwrap();
    gelungen(neu.spiele_zurueck(&leer, &kopie, None));
    let db = Database::mit_kennwort(&neu.datei(), KENNWORT).unwrap();
    assert_eq!(namen(&db), ["BR 01"]);

    // Beim Aufräumen geht die Ablage mit ihrer Kopie.
    for _ in 0..4 {
        neu.sicherungen().back_up_before_migration(&db, 1).unwrap();
    }
    let ablagen = std::fs::read_dir(neu.dir.join("backups"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "schluessel"))
        .count();
    assert_eq!(ablagen, 3);
}

/// Eine offene Sicherung über einer verschlossenen Sammlung: die Ablage gehört
/// zu keinem Stand mehr und wird beiseitegelegt, nicht gelöscht.
#[test]
fn die_ablage_einer_ersetzten_sammlung_geht_nicht_verloren() {
    let a = Rechner::neu("ablage-bleibt");
    a.mit_stueck("BR 01");
    let db = Database::open(&a.datei()).unwrap();
    let offene = a
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    db.close();
    a.verschliesse(KENNWORT);
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    let neue = a
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    let fruehere = "sicherung-20250101-120000-000.zip";
    wie_von_frueher(&a.sicherung(&neue), &a.sicherung(fruehere));

    gelungen(a.spiele_zurueck(&db, &offene, None));
    assert!(!a.dir.join(ABLAGE).exists());
    let db = Database::open(&a.datei()).unwrap();

    // Die Sicherung ohne eigene Ablage findet ihre im Aufgehobenen.
    gelungen(a.spiele_zurueck(&db, fruehere, None));
    let db = Database::mit_kennwort(&a.datei(), KENNWORT).unwrap();
    assert_eq!(namen(&db), ["BR 01"]);
}

// --- Was vor dem Zurückspielen geschieht ------------------------------------

#[test]
fn die_aelteste_automatische_sicherung_ueberlebt_ihr_eigenes_zurueckspielen() {
    let a = Rechner::neu("aelteste");
    a.mit_stueck("BR 01");
    let db = Database::open(&a.datei()).unwrap();
    let vorlage = a
        .sicherungen()
        .create(&db, BackupKind::Manual)
        .unwrap()
        .filename;
    for monat in 1..=10 {
        let name = format!("auto-2025{monat:02}01-120000-000.zip");
        std::fs::copy(a.sicherung(&vorlage), a.sicherung(&name)).unwrap();
    }
    let aelteste = "auto-20250101-120000-000.zip";

    gelungen(a.spiele_zurueck(&db, aelteste, None));
    assert!(a.sicherung(aelteste).exists());
}

#[test]
fn ein_falsches_kennwort_kostet_keine_sicherung_und_schliesst_nichts() {
    let a = Rechner::neu("falsches-kennwort");
    a.mit_stueck("BR 01");
    a.verschliesse("Schloss und Riegel");
    let db = Database::mit_kennwort(&a.datei(), "Schloss und Riegel").unwrap();
    let datei = a
        .sicherungen()
        .create_verschluesselt(&db, BackupKind::Manual, KENNWORT)
        .unwrap()
        .filename;

    for _ in 0..3 {
        let ausgang = a.spiele_zurueck(&db, &datei, Some("vertippt"));
        assert_eq!(grund(&ausgang).code(), "EBV-BACK-0007");
        assert!(matches!(ausgang, Ausgang::Unveraendert { .. }));
    }
    assert!(a.automatische().is_empty());
    assert_eq!(namen(&db), ["BR 01"]);

    gelungen(a.spiele_zurueck(&db, &datei, Some(KENNWORT)));
    let db = Database::mit_kennwort(&a.datei(), "Schloss und Riegel").unwrap();
    assert_eq!(namen(&db), ["BR 01"]);
}

// --- Ein Abbruch mittendrin -------------------------------------------------

/// Die Anwendung wurde mitten im Tausch beendet. Beim nächsten Start legte sie
/// eine leere Sammlung an, und der Bestand lag unsichtbar daneben.
#[test]
fn nach_einem_abbruch_kommt_der_alte_bestand_zurueck() {
    let a = Rechner::neu("abbruch");
    a.mit_stueck("BR 01");
    std::fs::rename(a.datei(), a.dir.join(".eisenbahnverwaltung.db-alt")).unwrap();
    std::fs::create_dir_all(a.dir.join(".wiederherstellung/database")).unwrap();

    a.sicherungen().raeume_abgebrochenes_auf().unwrap();

    let db = Database::open(&a.datei()).unwrap();
    assert_eq!(namen(&db), ["BR 01"]);
    assert!(!a.dir.join(".wiederherstellung").exists());
}

#[test]
fn ein_gescheitertes_auspacken_laesst_keinen_ordner_liegen() {
    let a = Rechner::neu("reste");
    a.mit_stueck("BR 01");
    let db = Database::open(&a.datei()).unwrap();
    let gut = a.sicherungen().create(&db, BackupKind::Manual).unwrap();
    // Mitten im letzten Eintrag abgeschnitten, das Verzeichnis dahinter heil:
    // eine kaputte Prüfsumme fällt erst beim Auspacken auf.
    let mut bytes = std::fs::read(a.sicherung(&gut.filename)).unwrap();
    for byte in bytes.iter_mut().skip(200).take(400) {
        *byte ^= 0xFF;
    }
    let kaputt = "sicherung-20250101-120000-000.zip";
    std::fs::write(a.sicherung(kaputt), bytes).unwrap();

    let ausgang = a.spiele_zurueck(&db, kaputt, None);
    assert!(
        matches!(ausgang, Ausgang::Unveraendert { .. }),
        "{ausgang:?}"
    );
    assert!(!a.dir.join(".wiederherstellung").exists());
    assert_eq!(namen(&db), ["BR 01"]);
}
