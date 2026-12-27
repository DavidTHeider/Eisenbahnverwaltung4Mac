//! How a locked collection is recognised before anyone has the key (#428, #471).
//!
//! The files here only *look* locked: random bytes in the right shape. That is
//! all the recognition may rely on, because it runs before the password is known.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_core::db::Database;

/// Legt eine Datei an, die wie eine verschlossene Sammlung **aussieht**.
///
/// Sechzehn Bytes, die nicht `SQLite format 3\0` sind — mehr prüft
/// `ist_verschluesselt` nicht, und mehr braucht es hier auch nicht. Der Witz
/// ist, dass diese Datei **ohne** SQLCipher herstellbar ist: sonst ließe sich
/// die Fassung ohne Schloss gar nicht in die Lage bringen, um die es geht.
fn sieht_verschlossen_aus(name: &str) -> std::path::PathBuf {
    let ordner = std::env::temp_dir().join(format!(
        "ebv-schloss-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&ordner);
    std::fs::create_dir_all(&ordner).unwrap();
    let pfad = ordner.join("eisenbahnverwaltung.db");
    std::fs::write(&pfad, b"\x9c\x1f\x00\x11nicht SQLite\x00\x00\x00\x00").unwrap();
    pfad
}

/// So eine Datei gilt in beiden Fassungen als verschlossen.
///
/// Das ist die Voraussetzung dafür, dass die Fassung ohne Schloss überhaupt
/// merkt, woran sie ist: Sie kann nicht entschlüsseln, aber sie kann **sehen**,
/// dass da etwas zu entschlüsseln wäre.
#[test]
fn eine_verschlossene_sammlung_wird_auch_ohne_schloss_erkannt() {
    let pfad = sieht_verschlossen_aus("erkennen");
    assert!(
        Database::ist_verschluesselt(&pfad),
        "Eine verschlossene Sammlung wird nicht als solche erkannt — dann \
         meldet die Anwendung „beschädigt“ für eine Datei, die in Ordnung ist"
    );
    let _ = std::fs::remove_dir_all(pfad.parent().unwrap());
}

/// Und die Sicherung wird nur angeboten, wo sie sich auch öffnen ließe (#471).
///
/// Seit #471 erkennt `inspect_bare` eine verschlossene Sammlung und bietet an,
/// sie zurückzuspielen. Das ist richtig — aber nur, wo diese Fassung sie
/// hinterher aufschließen kann.
///
/// Ohne Schloss wäre es die schlechtere Hälfte beider Welten: Der Nutzer
/// ersetzte seinen heutigen Stand durch eine Datei, die diese Fassung nie
/// öffnen wird, und die Rückfrage vorher versprach ihm noch, er werde beim
/// nächsten Start nach dem Kennwort gefragt. Gefragt wird er dort nicht — dort
/// steht „diese Fassung kann das nicht".
///
/// Die Datei ist deshalb nicht verloren: sie liegt weiter im Sicherungsordner,
/// und eine Fassung mit Schloss öffnet sie. Genau das sagt die Meldung.
#[test]
fn eine_verschlossene_sicherung_wird_ohne_schloss_nicht_angeboten() {
    use eisenbahn_core::services::BackupService;

    let pfad = sieht_verschlossen_aus("sicherung");
    let ordner = pfad.parent().unwrap().to_path_buf();
    let sicherungen = ordner.join("backups");
    std::fs::create_dir_all(&sicherungen).unwrap();
    let sicherung = sicherungen.join("vor-migration-v1-20260101-120000-000.db");
    // Groß genug für die Formprüfung aus #471: ganze Seiten zu 4096 Byte.
    let mut inhalt = b"\x9c\x1f\x00\x11nicht SQLite\x00\x00\x00\x00".to_vec();
    inhalt.resize(8192, 0);
    std::fs::write(&sicherung, &inhalt).unwrap();

    let ergebnis = BackupService::new(&ordner).inspect(&sicherung);

    let inhalt = ergebnis.expect("Eine verschlossene Sammlung ist heil — also anbieten");
    assert!(inhalt.verschlossene_sammlung);
    assert!(inhalt.is_restorable());

    let _ = std::fs::remove_dir_all(&ordner);
}

/// Dasselbe für die Sicherung aus dem Dialog (#474).
///
/// #471 hat den `.db`-Weg geregelt, dieser Test hat ihn abgesichert — und der
/// ZIP-Weg blieb dabei außen vor. Er ist der häufigere: `.db` entsteht nur vor
/// einer Migration, `.zip` bei jedem Griff zu „Sicherungen …".
///
/// Der Aufbau kommt ohne SQLCipher aus, damit dieser Test in **beiden**
/// Fassungen läuft: eine verschlossene Sammlung ist ab dem Salz Zufall, und
/// Zufall lässt sich hinschreiben.
#[test]
fn eine_verschlossene_sicherung_im_archiv_wird_ohne_schloss_nicht_angeboten() {
    use std::io::Write as _;

    use eisenbahn_core::services::BackupService;

    let pfad = sieht_verschlossen_aus("archiv");
    let ordner = pfad.parent().unwrap().to_path_buf();
    let sicherungen = ordner.join("backups");
    std::fs::create_dir_all(&sicherungen).unwrap();

    let sicherung = sicherungen.join("sicherung-20260101-120000-000.zip");
    {
        let datei = std::fs::File::create(&sicherung).unwrap();
        let mut archiv = zip::ZipWriter::new(datei);
        archiv
            .start_file::<_, ()>("database/eisenbahnverwaltung.db", Default::default())
            .unwrap();
        // Dieselbe Form wie oben: kein SQLite-Kopf, ganze Seiten zu 4096 Byte.
        let mut inhalt = b"\x9c\x1f\x00\x11nicht SQLite\x00\x00\x00\x00".to_vec();
        inhalt.resize(8192, 0);
        archiv.write_all(&inhalt).unwrap();
        archiv.finish().unwrap();
    }

    let ergebnis = BackupService::new(&ordner).inspect(&sicherung);

    let inhalt = ergebnis.expect("Eine verschlossene Sammlung ist heil — also anbieten");
    assert!(
        inhalt.verschlossene_sammlung,
        "damit der Dialog sagen kann, warum keine Zahlen dastehen: {inhalt:?}"
    );
    assert!(
        inhalt.is_restorable(),
        "Eine verschlossene Sammlung ist eine Sammlung: {inhalt:?}"
    );
    assert_eq!((inhalt.items, inhalt.collections), (None, None));

    let _ = std::fs::remove_dir_all(&ordner);
}

/// Und die Gegenprobe, damit die Formprüfung nicht zum Scheunentor wird.
///
/// Ein Archiv mit zwölf Byte Text unter dem Namen der Sammlung galt bis #224
/// als wiederherstellbar. Die Erkennung aus #474 darf das nicht wieder
/// aufmachen: „nicht zu zählen" heißt nur dort „verschlossen", wo die Form
/// stimmt.
#[test]
fn ein_archiv_mit_muell_gilt_weiterhin_nicht_als_sammlung() {
    use std::io::Write as _;

    use eisenbahn_core::services::BackupService;

    let pfad = sieht_verschlossen_aus("muell");
    let ordner = pfad.parent().unwrap().to_path_buf();
    let sicherungen = ordner.join("backups");
    std::fs::create_dir_all(&sicherungen).unwrap();

    let sicherung = sicherungen.join("sicherung-20260101-120000-001.zip");
    {
        let datei = std::fs::File::create(&sicherung).unwrap();
        let mut archiv = zip::ZipWriter::new(datei);
        archiv
            .start_file::<_, ()>("database/eisenbahnverwaltung.db", Default::default())
            .unwrap();
        archiv.write_all(b"kein SQLite").unwrap();
        archiv.finish().unwrap();
    }

    let inhalt = BackupService::new(&ordner).inspect(&sicherung).unwrap();
    assert!(
        !inhalt.is_restorable(),
        "Elf Byte Text sind keine Sammlung: {inhalt:?}"
    );
    assert!(!inhalt.verschlossene_sammlung, "{inhalt:?}");

    let _ = std::fs::remove_dir_all(&ordner);
}
