//! Der Weg zurück, wenn die Sammlung schon beschädigt ist (#476).
//!
//! # Was hier schiefging
//!
//! Zwei Regeln, jede für sich richtig:
//!
//! - **Eine beschädigte Sammlung darf nicht zur Sicherung werden** (#104).
//!   `BackupService::create` beginnt deshalb mit `verify_intact`.
//! - **Vor dem Tausch ein Netz** (#340). `RestoreService::zurueckspielen_mit`
//!   legt deshalb erst eine automatische Sicherung an.
//!
//! Ihre Verkettung sperrte den Nutzer aus. Ist die Sammlung beschädigt,
//! scheitert das Netz, und der ganze Vorgang endet mit `EBV-DB-0003` — dessen
//! Empfehlung lautet:
//!
//! > Bitte stellen Sie über „Sicherung wiederherstellen" die letzte
//! > funktionierende Sicherung wieder her.
//!
//! Genau die Handlung, die gerade abgewiesen wurde. Die Daten waren schon
//! beschädigt; verhindert wurde die Rettung.
//!
//! # Die Regel
//!
//! Ist die Sammlung beschädigt, wird sie **nicht gesichert, sondern
//! beiseitegelegt**: Die Datei bleibt erhalten, sie heißt nur nicht Sicherung.
//! Damit gilt #104 weiter — eine beschädigte Datei wird nie als
//! wiederherstellbare Sicherung angeboten — und das Zurückspielen läuft.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use eisenbahn_core::db::Database;
use eisenbahn_core::services::backup::{Ausgang, BackupKind, BackupService, RestoreService};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Aufbau {
    dir: PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-rettung-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Aufbau { dir }
}

impl Aufbau {
    fn pfad(&self) -> PathBuf {
        self.dir.join("eisenbahnverwaltung.db")
    }
}

/// Überschreibt eine Seite in der Mitte der Datei.
///
/// Der Kopf bleibt heil — sonst scheiterte schon das Öffnen, und der Test
/// prüfte etwas anderes als das, worum es geht.
fn beschaedige(pfad: &Path) {
    use std::io::{Seek, SeekFrom, Write};
    let mut datei = std::fs::OpenOptions::new().write(true).open(pfad).unwrap();
    let laenge = datei.metadata().unwrap().len();
    assert!(laenge > 8192, "Die Probe ist zu klein zum Beschädigen");
    datei.seek(SeekFrom::Start(laenge / 2)).unwrap();
    datei.write_all(&[0xAB; 4096]).unwrap();
}

/// Die Ordner, in denen ein beiseitegelegter Stand liegt.
fn rettungsordner(dir: &Path) -> Vec<PathBuf> {
    let mut raus: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|eintrag| eintrag.path())
        .filter(|pfad| {
            pfad.is_dir()
                && pfad
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("beschaedigt-"))
        })
        .collect();
    raus.sort();
    raus
}

fn namen(pfad: &Path) -> Vec<String> {
    use eisenbahn_core::services::{SearchQuery, SearchService};
    let db = Database::open(pfad).unwrap();
    let namen = SearchService::new(&db)
        .find(&SearchQuery::in_collection(1))
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.fields.name)
        .collect();
    db.close();
    namen
}

/// Eine beschädigte Sammlung lässt sich über eine heile Sicherung retten.
#[test]
fn eine_beschaedigte_sammlung_laesst_sich_zurueckspielen() {
    let a = aufbau("beschaedigt");

    // Ein Bestand mit genug Seiten, dass die Beschädigung den Baum trifft.
    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        for nummer in 0..200 {
            ItemService::new(&db)
                .create(
                    sammlung,
                    Area::Sammlung,
                    &ItemFields::named(&format!("Stück {nummer}")),
                )
                .unwrap();
        }
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    beschaedige(&a.pfad());

    // Die Sammlung öffnet weiterhin: `Database::open` prüft `sqlite_master`,
    // nicht jede Seite. Genau deshalb steht der Nutzer vor einem Fenster, das
    // arbeitet, und einer Sicherung, die er zurückspielen will.
    let db = Database::open(&a.pfad()).unwrap();

    let ausgang = RestoreService::new(&a.dir).zurueckspielen(&db, &sicherung);
    match ausgang {
        Ausgang::Wiederhergestellt => {}
        anderer => {
            panic!("Die Rettung wurde abgewiesen — mit dem Rat, sie durchzuführen: {anderer:?}")
        }
    }

    assert_eq!(namen(&a.pfad()).len(), 200, "Der Bestand ist wieder da");
}

/// Und der beschädigte Stand ist nicht weg — er heißt nur nicht Sicherung.
///
/// #104 gilt weiter: Was `integrity_check` nicht besteht, wird der Anwendung
/// nie als wiederherstellbare Sicherung angeboten. Verloren geht es trotzdem
/// nicht, denn der Nutzer soll die Wahl behalten, es woanders anzusehen.
#[test]
fn der_beschaedigte_stand_wird_beiseitegelegt() {
    let a = aufbau("beiseite");

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        for nummer in 0..200 {
            ItemService::new(&db)
                .create(
                    sammlung,
                    Area::Sammlung,
                    &ItemFields::named(&format!("Stück {nummer}")),
                )
                .unwrap();
        }
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    beschaedige(&a.pfad());

    let db = Database::open(&a.pfad()).unwrap();
    let _ = RestoreService::new(&a.dir).zurueckspielen(&db, &sicherung);

    let beiseite = rettungsordner(&a.dir);
    assert_eq!(
        beiseite.len(),
        1,
        "Genau ein beiseitegelegter Stand, gefunden: {beiseite:?}"
    );
    // Beiseitelegen heißt: **dieser** Stand, nicht irgendeiner. Der Beleg ist
    // die Beschädigung selbst — die Seite aus lauter 0xAB steht darin.
    let beiseitegelegt = std::fs::read(beiseite[0].join("eisenbahnverwaltung.db")).unwrap();
    assert!(
        beiseitegelegt
            .windows(4096)
            .any(|fenster| fenster.iter().all(|byte| *byte == 0xAB)),
        "Die beiseitegelegte Datei trägt den Schaden, ist also der Stand von eben"
    );

    // Und sie steht **nicht** in der Sicherungsliste — sonst hätte #104 nur
    // den Namen gewechselt.
    let liste = BackupService::new(&a.dir).list().unwrap();
    assert!(
        !liste
            .iter()
            .any(|eintrag| eintrag.filename.starts_with("beschaedigt-")),
        "Der beschädigte Stand ist keine Sicherung: {liste:?}"
    );
}

/// Scheitert das Netz aus einem **anderen** Grund, bleibt es beim Abbruch.
///
/// Die Ausnahme gilt genau einer Sache: einer Sammlung, die `integrity_check`
/// nicht besteht. Wer sie zu „das Netz darf reißen" verallgemeinert, nimmt dem
/// Zurückspielen die Sicherung, für die es sie gibt.
#[test]
fn ein_anderer_fehlschlag_des_netzes_bricht_weiterhin_ab() {
    let a = aufbau("netzriss");

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named("Heil"))
            .unwrap();
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    let db = Database::open(&a.pfad()).unwrap();

    // Der Sicherungsordner ist plötzlich eine Datei: das Netz lässt sich nicht
    // knüpfen, und die Sammlung ist dabei vollkommen in Ordnung.
    let ordner = dienst.backup_dir();
    std::fs::remove_dir_all(ordner).unwrap();
    std::fs::write(ordner, b"kein Ordner").unwrap();

    match RestoreService::new(&a.dir).zurueckspielen(&db, &sicherung) {
        Ausgang::Wiederhergestellt => {
            panic!("Ohne Netz wird nicht getauscht — die Sammlung ist heil und bleibt es")
        }
        Ausgang::Unveraendert { .. } => {
            CollectionService::new(&db).ensure_default().unwrap();
        }
        anderer => panic!("Die Sammlung hätte offen bleiben müssen: {anderer:?}"),
    }

    let _ = std::fs::remove_file(ordner);
}

/// Und wenn die Sammlung sich gar nicht mehr öffnen lässt (#477).
///
/// Das ist der Zustand, in dem der Nutzer die Sicherung am dringendsten
/// braucht: eine gescheiterte Migration (`EBV-DB-0002`), eine unlesbare Datei
/// (`EBV-DB-0003`), eine Sammlung aus einer neueren Fassung. In allen dreien
/// gibt es keine offene Sammlung — und der Weg zurück verlangte eine.
///
/// Ein Netz gibt es dann nicht zu knüpfen: Was sich nicht öffnen lässt, lässt
/// sich nicht sichern. Beiseitegelegt wird der Stand trotzdem, aus demselben
/// Grund wie oben.
#[test]
fn ohne_offene_sammlung_laesst_sich_trotzdem_zurueckspielen() {
    let a = aufbau("ohne-sammlung");

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named("Gerettet"))
            .unwrap();
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    // So unlesbar, dass nicht einmal `Database::open` durchkommt.
    std::fs::write(a.pfad(), b"das ist keine Sammlung").unwrap();
    assert!(
        Database::open(&a.pfad()).is_err(),
        "Der Aufbau taugt nur, wenn die Sammlung wirklich nicht mehr aufgeht"
    );

    match RestoreService::new(&a.dir).zurueckspielen_ohne_sammlung(&sicherung, None) {
        Ausgang::Wiederhergestellt => {}
        anderer => panic!("abgewiesen: {anderer:?}"),
    }

    assert_eq!(namen(&a.pfad()), vec!["Gerettet".to_owned()]);

    let beiseite = std::fs::read_dir(&a.dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|eintrag| {
            eintrag
                .file_name()
                .to_string_lossy()
                .starts_with("beschaedigt-")
        })
        .count();
    assert_eq!(beiseite, 1, "Auch der unlesbare Stand wird beiseitegelegt");
}

// ---------------------------------------------------------------------------
// Was ein Rettungsfall ist — und was nur so aussieht
// ---------------------------------------------------------------------------

/// Ein Schloss ist kein Rettungsfall.
///
/// (#477) `AppState::database()` liefert auch dann ein
/// `Err`, wenn die Sammlung **absichtlich** zu ist. Wer jedes `Err` in den
/// Rettungsweg ließe, machte das Schloss umgehbar — `collection_lock` legt
/// unmittelbar vor dem Verschließen eine **unverschlüsselte** Sicherung an, und
/// die ließe sich ohne Kennwort über den verschlüsselten Stand legen.
///
/// Der Rettungsweg gilt deshalb genau den Fällen, in denen die Datei sich
/// nicht als Sammlung dieser Anwendung öffnen lässt.
#[test]
fn ein_schloss_ist_kein_rettungsfall() {
    use eisenbahn_core::error::{catalog, ist_rettungsfall};

    for spec in [
        &catalog::DATABASE_MIGRATION_FAILED,
        &catalog::DATABASE_CORRUPT,
        &catalog::DATABASE_NOT_OURS,
        &catalog::DATABASE_FROM_THE_FUTURE,
    ] {
        assert!(
            ist_rettungsfall(spec.code),
            "{} bedeutet: es gibt keine Sammlung, und der Weg zurück ist die Sicherung",
            spec.code
        );
    }

    for spec in [&catalog::DATABASE_LOCKED, &catalog::PROFILE_LOCKED] {
        assert!(
            !ist_rettungsfall(spec.code),
            "{} heißt: die Sammlung ist in Ordnung und absichtlich zu. Sie über eine \
             Sicherung zu ersetzen, umginge das Schloss.",
            spec.code
        );
    }
}

/// Zwei Rettungen kurz hintereinander legen zwei Dateien beiseite.
///
/// Der Name trägt Millisekunden, und `fs::copy`
/// überschreibt. Zwei Läufe in derselben Millisekunde — oder eine
/// zurückgestellte Systemuhr — ersetzten sonst still den älteren, womöglich
/// besser rettbaren Stand.
#[test]
fn zwei_beiseitegelegte_staende_ueberschreiben_einander_nicht() {
    let a = aufbau("zweimal");

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named("Heil"))
            .unwrap();
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    for _ in 0..2 {
        std::fs::write(a.pfad(), b"das ist keine Sammlung").unwrap();
        let _ = RestoreService::new(&a.dir).zurueckspielen_ohne_sammlung(&sicherung, None);
    }

    assert_eq!(
        rettungsordner(&a.dir).len(),
        2,
        "Jeder Stand bekommt seinen eigenen Ordner"
    );
}

/// Und die Anhänge gehen dabei nicht verloren.
///
/// Ohne offene Sammlung gibt es kein
/// vollständiges Netz, und das Zurückspielen ersetzt `media` und `documents`
/// mitsamt allem, was seit der Sicherung dazugekommen ist. Beiseitegelegt wird
/// deshalb nicht nur die Sammlung, sondern der ganze Stand.
#[test]
fn der_beiseitegelegte_stand_umfasst_bilder_und_unterlagen() {
    let a = aufbau("anhaenge");

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open(&a.pfad()).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named("Heil"))
            .unwrap();
        let datei = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        datei.filename
    };

    // Nach der Sicherung aufgenommen — genau das, was sonst verschwände.
    std::fs::create_dir_all(a.dir.join("media")).unwrap();
    std::fs::write(a.dir.join("media/neues-bild.jpg"), b"JPEG").unwrap();
    std::fs::create_dir_all(a.dir.join("documents")).unwrap();
    std::fs::write(a.dir.join("documents/rechnung.pdf"), b"PDF").unwrap();

    std::fs::write(a.pfad(), b"das ist keine Sammlung").unwrap();
    let _ = RestoreService::new(&a.dir).zurueckspielen_ohne_sammlung(&sicherung, None);

    let gerettet = rettungsordner(&a.dir);
    assert_eq!(gerettet.len(), 1, "{gerettet:?}");
    let stand = &gerettet[0];

    assert_eq!(
        std::fs::read(stand.join("media/neues-bild.jpg")).unwrap(),
        b"JPEG",
        "Die Bilder gehören zum beiseitegelegten Stand"
    );
    assert_eq!(
        std::fs::read(stand.join("documents/rechnung.pdf")).unwrap(),
        b"PDF",
        "Die Unterlagen ebenso"
    );
    // Und das Zurückspielen hat trotzdem stattgefunden.
    assert_eq!(namen(&a.pfad()), vec!["Heil".to_owned()]);
}

/// Eine offene Sammlung mit zerstörtem Inhalt ist beschädigt, nicht verschlossen.
///
/// Bis 1.5.2 kam hier `EBV-DB-0005` heraus: Der Nutzer wurde nach einem Kennwort
/// gefragt, das es nie gab, und weil „verschlossen" kein Rettungsfall ist, blieb
/// ihm auch der Weg zur Sicherung versperrt.
#[test]
fn zerstoerter_inhalt_heisst_beschaedigt_und_nicht_verschlossen() {
    let a = aufbau("kopf-heil");
    let pfad = a.pfad();
    Database::open(&pfad).unwrap().close();
    let mut inhalt = std::fs::read(&pfad).unwrap();
    // Der Kopf bleibt heil — daran erkennt man, dass nichts verschlossen ist.
    inhalt.iter_mut().skip(100).for_each(|byte| *byte = 0xAB);
    std::fs::write(&pfad, inhalt).unwrap();

    let fehler = Database::open(&pfad).unwrap_err();
    assert_eq!(
        fehler.code(),
        eisenbahn_core::error::catalog::DATABASE_CORRUPT.code
    );
    assert!(eisenbahn_core::error::ist_rettungsfall(fehler.code()));
}
