//! Verschlüsselte Sicherungen (#374).
//!
//! Eine Sicherung ist das, was das Haus verlässt: sie liegt auf einem Stick, in
//! einer Wolke, auf der Platte eines Bekannten. Alles andere bleibt im
//! Datenordner, den das Betriebssystem schützt.
//!
//! Deshalb ist das hier die erste Stufe von #374 und nicht die dritte: der
//! kleinste Eingriff mit dem größten Gewinn.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read as _;
use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::backup::{BackupKind, BackupService};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Aufbau {
    db: Database,
    dir: PathBuf,
    sammlung: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-sicher-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("eisenbahnverwaltung.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    ItemService::new(&db)
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields::named("Streng geheime Dampflok"),
        )
        .unwrap();
    Aufbau { db, dir, sammlung }
}

fn roh(pfad: &std::path::Path) -> Vec<u8> {
    let mut datei = std::fs::File::open(pfad).unwrap();
    let mut inhalt = Vec::new();
    datei.read_to_end(&mut inhalt).unwrap();
    inhalt
}

// ---------------------------------------------------------------------------
// Ohne Kennwort bleibt alles, wie es war
// ---------------------------------------------------------------------------

#[test]
fn ohne_kennwort_entsteht_eine_gewoehnliche_sicherung() {
    // Die wichtigste Zusage des ganzen Vorhabens. Wer nichts einstellt, merkt
    // nichts: dieselbe Datei, derselbe Weg zurück. Eine Absicherung, die den
    // gewöhnlichen Fall verändert, wird abgeschaltet.
    let a = aufbau("ohne");
    let sicherung = a.backups().create(&a.db, BackupKind::Manual).unwrap();
    let pfad = a.dir.join("backups").join(&sicherung.filename);

    // Ein ZIP fängt mit `PK` an. Wer das liest, kann hineinsehen.
    let inhalt = roh(&pfad);
    assert_eq!(&inhalt[..2], b"PK");

    // Und zurückspielen geht ohne Kennwort.
    a.backups().restore(&pfad, None).unwrap();
}

// ---------------------------------------------------------------------------
// Mit Kennwort ist nichts mehr zu lesen
// ---------------------------------------------------------------------------

#[test]
fn mit_kennwort_ist_nicht_einmal_ein_dateiname_zu_erkennen() {
    // Die Abnahme aus dem Auftrag: „ohne Kennwort ist nichts daraus lesbar —
    // auch keine Dateinamen."
    //
    // Deshalb wird das **ganze Archiv** verschlüsselt und nicht jeder Eintrag
    // für sich. Ein ZIP mit verschlüsselten Einträgen verrät im Verzeichnis
    // weiterhin, wie die Dateien heißen und wie groß sie sind — bei einer
    // Sammlung wäre das schon die Auskunft, wie viele Bilder jemand hat.
    let a = aufbau("mit");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "ein gutes Kennwort")
        .unwrap();
    let pfad = a.dir.join("backups").join(&sicherung.filename);

    let inhalt = roh(&pfad);
    let text = String::from_utf8_lossy(&inhalt);

    assert!(
        !text.contains("Dampflok"),
        "der Inhalt steht im Klartext da"
    );
    assert!(
        !text.contains("eisenbahnverwaltung.db"),
        "ein Dateiname ist lesbar"
    );
    assert!(!text.contains("database/"), "die Ordnerstruktur ist lesbar");
    assert_ne!(
        &inhalt[..2],
        b"PK",
        "es sieht noch aus wie ein gewöhnliches Archiv"
    );
}

#[test]
fn zweimal_dasselbe_kennwort_ergibt_nicht_zweimal_dieselbe_datei() {
    // Salz und Nonce müssen je Sicherung neu sein. Zwei gleiche Dateien
    // verrieten, dass sich zwischen ihnen nichts geändert hat — und bei
    // gleichem Schlüssel und gleicher Nonce ist AES-GCM gebrochen, nicht
    // geschwächt.
    let a = aufbau("zweimal");
    let eins = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "dasselbe")
        .unwrap();
    let zwei = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "dasselbe")
        .unwrap();

    let a1 = roh(&a.dir.join("backups").join(&eins.filename));
    let a2 = roh(&a.dir.join("backups").join(&zwei.filename));
    assert_ne!(
        a1, a2,
        "zwei Sicherungen mit demselben Kennwort sind gleich"
    );
}

// ---------------------------------------------------------------------------
// Zurück
// ---------------------------------------------------------------------------

#[test]
fn mit_dem_richtigen_kennwort_kommt_alles_zurueck() {
    let a = aufbau("zurueck");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "richtig")
        .unwrap();
    let pfad = a.dir.join("backups").join(&sicherung.filename);

    // Etwas dazwischen ändern, damit das Zurückspielen etwas zu tun hat.
    ItemService::new(&a.db)
        .create(a.sammlung, Area::Sammlung, &ItemFields::named("Danach"))
        .unwrap();
    a.db.close();

    a.backups()
        .restore_verschluesselt(&pfad, None, "richtig")
        .unwrap();

    let db = Database::open(&a.dir.join("eisenbahnverwaltung.db")).unwrap();
    let namen: Vec<String> = eisenbahn_core::services::SearchService::new(&db)
        .find(&eisenbahn_core::services::SearchQuery::in_collection(
            a.sammlung,
        ))
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.fields.name)
        .collect();
    assert_eq!(namen, vec!["Streng geheime Dampflok".to_owned()]);
    db.close();
}

#[test]
fn ein_falsches_kennwort_sagt_das_verstaendlich() {
    // Die Abnahme: „mit Fehlerkennung, und probiert nicht endlos."
    let a = aufbau("falsch");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "richtig")
        .unwrap();
    let pfad = a.dir.join("backups").join(&sicherung.filename);

    let fehler = a
        .backups()
        .restore_verschluesselt(&pfad, None, "falsch")
        .unwrap_err();

    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

#[test]
fn eine_veraenderte_sicherung_wird_abgewiesen() {
    // Nicht nur verschlüsselt, sondern **beglaubigt**. Ohne das ließe sich der
    // Inhalt gezielt verändern, ohne dass es auffällt — und was aus einer
    // Sicherung zurückkommt, ersetzt die ganze Sammlung.
    let a = aufbau("verbogen");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "richtig")
        .unwrap();
    let pfad = a.dir.join("backups").join(&sicherung.filename);

    let mut inhalt = roh(&pfad);
    let mitte = inhalt.len() / 2;
    inhalt[mitte] ^= 0xff;
    std::fs::write(&pfad, &inhalt).unwrap();

    let fehler = a
        .backups()
        .restore_verschluesselt(&pfad, None, "richtig")
        .unwrap_err();
    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

#[test]
fn eine_verschluesselte_sicherung_ist_als_solche_zu_erkennen() {
    // Der Nutzer wählt eine Datei aus. Die Anwendung muss vorher wissen, ob sie
    // nach einem Kennwort fragen muss — sonst kommt „das ist keine gültige
    // Sicherung" für eine Datei, die vollkommen in Ordnung ist.
    let a = aufbau("erkennen");

    let offen = a.backups().create(&a.db, BackupKind::Manual).unwrap();
    let zu = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "kennwort")
        .unwrap();

    assert!(!a
        .backups()
        .ist_verschluesselt(&a.dir.join("backups").join(&offen.filename)));
    assert!(a
        .backups()
        .ist_verschluesselt(&a.dir.join("backups").join(&zu.filename)));
}

#[test]
fn eine_verschluesselte_sicherung_steht_in_der_liste_und_sagt_es() {
    let a = aufbau("liste");
    a.backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "kennwort")
        .unwrap();

    let liste = a.backups().list().unwrap();
    assert_eq!(liste.len(), 1);
    assert!(
        liste[0].verschluesselt,
        "die Liste sagt nicht, dass ein Kennwort nötig ist"
    );
}

#[test]
fn ein_leeres_kennwort_wird_abgewiesen() {
    // Sonst entstünde eine Datei, die aussieht wie geschützt und es nicht ist.
    let a = aufbau("leer");
    let fehler = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "   ")
        .unwrap_err();
    assert_eq!(fehler.code(), "EBV-BACK-0008");
}

impl Aufbau {
    fn backups(&self) -> BackupService<'_> {
        BackupService::new(&self.dir)
    }
}

// ---------------------------------------------------------------------------
// Der ganze Ablauf (#340) mit Kennwort
// ---------------------------------------------------------------------------

use eisenbahn_core::services::backup::{Ausgang, RestoreService};

#[test]
fn der_ablauf_kommt_mit_einer_verschluesselten_sicherung_zurecht() {
    // `inspect` prüft ein ZIP. Eine verschlüsselte Sicherung ist keins mehr —
    // ohne Sonderweg meldete der Ablauf „das ist keine gültige Sicherung" für
    // eine Datei, die vollkommen in Ordnung ist.
    let a = aufbau("ablauf-zu");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "kennwort")
        .unwrap();

    let ausgang = RestoreService::new(&a.dir).zurueckspielen_mit(
        &a.db,
        &sicherung.filename,
        Some("kennwort"),
    );

    assert!(
        matches!(ausgang, Ausgang::Wiederhergestellt),
        "erwartet „wiederhergestellt“, bekam {ausgang:?}"
    );
}

#[test]
fn ohne_kennwort_sagt_der_ablauf_dass_eines_fehlt() {
    // Und nicht „beschädigt". Eine falsche Diagnose ist schlimmer als gar
    // keine: der Nutzer sucht nach einer anderen Sicherung, statt sein
    // Kennwort einzugeben.
    let a = aufbau("ablauf-ohne");
    let sicherung = a
        .backups()
        .create_verschluesselt(&a.db, BackupKind::Manual, "kennwort")
        .unwrap();

    match RestoreService::new(&a.dir).zurueckspielen_mit(&a.db, &sicherung.filename, None) {
        Ausgang::Unveraendert { grund } => {
            assert_eq!(grund.code(), "EBV-BACK-0008");
        }
        anderer => panic!("erwartet „alter Bestand wieder geöffnet“, bekam {anderer:?}"),
    }
}

/// Unter dem endgültigen Namen liegt zu keinem Zeitpunkt Klartext (#512).
///
/// `create_verschluesselt` legte die Sicherung in drei Schritten an: `create()` schrieb eine **vollständige,
/// unverschlüsselte** Sicherung unter ihrem **endgültigen** Namen, las sie
/// wieder ein und überschrieb sie verschlüsselt.
///
/// Dazwischen lag die ganze Sammlung im Klartext auf der Platte — unter einem
/// Namen, den der Sicherungsdialog anbietet. Ein Prozessabbruch, ein
/// Stromausfall, ein `kill`: die Aufräumpfade greifen dann nicht.
///
/// Wie lang das Fenster war, hing an der Größe der Sammlung. Also genau die
/// Zeit, in der ein Rechner in den Ruhezustand geht oder der Nutzer die
/// Anwendung abwürgt, weil sie „hängt".
///
/// # Wie das hier gemessen wird
///
/// Nicht am Ablauf, sondern **an der Datei**: Ein zweiter Faden sieht dem
/// Sicherungsordner beim Entstehen zu und merkt sich jede Datei, die den
/// endgültigen Namen trägt (also **kein** `.imbau`) und mit `PK\x03\x04`
/// beginnt — der Kennung jedes ZIP.
///
/// Die Sammlung ist dafür groß genug gemacht, dass das Verschlüsseln messbar
/// dauert. Findet der Beobachter nichts, heißt das nicht „unmöglich", sondern
/// „in diesem Lauf nicht beobachtet" — deshalb prüft der Test zusätzlich, dass
/// er überhaupt etwas gesehen hat: die fertige, verschlüsselte Datei.
#[test]
fn unter_dem_endgueltigen_namen_liegt_nie_klartext() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let a = aufbau("kein-klartext");
    // Genug Inhalt, dass Packen und Verschlüsseln messbar dauern.
    for nummer in 0..800 {
        ItemService::new(&a.db)
            .create(
                a.sammlung,
                Area::Sammlung,
                &ItemFields::named(&format!("Datensatz {nummer} mit reichlich Text im Namen")),
            )
            .unwrap();
    }

    let dienst = BackupService::new(&a.dir);
    let ordner = dienst.backup_dir().to_path_buf();
    std::fs::create_dir_all(&ordner).unwrap();

    let laeuft = Arc::new(AtomicBool::new(true));
    let gesehen: Arc<std::sync::Mutex<(Vec<String>, usize)>> =
        Arc::new(std::sync::Mutex::new((Vec::new(), 0)));

    let beobachter = {
        let laeuft = Arc::clone(&laeuft);
        let gesehen = Arc::clone(&gesehen);
        let ordner = ordner.clone();
        std::thread::spawn(move || {
            while laeuft.load(Ordering::Relaxed) {
                {
                    let mut stand = gesehen.lock().unwrap_or_else(|v| v.into_inner());
                    stand.1 += 1;
                }
                if let Ok(eintraege) = std::fs::read_dir(&ordner) {
                    for eintrag in eintraege.flatten() {
                        let name = eintrag.file_name().to_string_lossy().into_owned();
                        if !name.ends_with(".zip") {
                            continue;
                        }
                        let Ok(inhalt) = std::fs::read(eintrag.path()) else {
                            continue;
                        };
                        let mut stand = gesehen.lock().unwrap_or_else(|v| v.into_inner());
                        if inhalt.starts_with(b"PK\x03\x04") && !stand.0.contains(&name) {
                            stand.0.push(name);
                        }
                    }
                }
                std::thread::yield_now();
            }
        })
    };

    let datei = dienst
        .create_verschluesselt(&a.db, BackupKind::Manual, "ein gutes Kennwort")
        .unwrap();

    laeuft.store(false, Ordering::Relaxed);
    beobachter.join().unwrap();

    let stand = gesehen.lock().unwrap_or_else(|v| v.into_inner());
    assert!(
        stand.1 > 10,
        "Der Beobachter ist zu selten gelaufen ({}× ) — dann beweist er nichts. \
         Wird die Sicherung schneller als die Beobachtung, gehört die Probe größer.",
        stand.1
    );
    assert!(
        stand.0.is_empty(),
        "Unter dem endgültigen Namen lag Klartext: {:?}. Der Weg muss lauten: packen, \
         verschlüsseln, umbenennen.",
        stand.0
    );

    // Und was am Ende dasteht, ist wirklich verschlossen.
    let inhalt = roh(&ordner.join(&datei.filename));
    assert!(!inhalt.starts_with(b"PK\x03\x04"));
    assert!(datei.verschluesselt);
}
