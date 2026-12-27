//! Die verschlüsselte Sammlung (#400).
//!
//! Was hier geprüft wird, sind vier Zusagen, und die dritte ist die, an der
//! alles hängt.
//!
//! 1. **Ab Werk aus.** Wer nichts einstellt, merkt nichts.
//! 2. **Verschlossen heißt verschlossen** — geprüft an der rohen Datei, nicht
//!    über die Anwendung.
//! 3. **Ein vergessenes Kennwort ist keine verlorene Sammlung.** Der
//!    Unterschied zur Sicherung: dort kostet der Fehler eine Datei, hier alles.
//! 4. **Eine abgebrochene Umstellung kostet nichts.**
//!
//! # Nur mit dem Merkmal (#428)
//!
//! Alles hier setzt SQLCipher voraus — ohne es lässt sich nicht einmal eine
//! verschlüsselte Sammlung **herstellen**, um sie zu prüfen. Was in der
//! Fassung ohne Schloss gilt, steht in `schloss_verfuegbarkeit.rs`; jene Datei
//! läuft in **beiden** Fassungen, damit die abgeschaltete Seite nicht
//! ungeprüft bleibt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use eisenbahn_core::db::{Database, Schluessel};
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService,
};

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
        "ebv-krypt-{label}-{}-{:?}",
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

    /// Legt eine Sammlung an und schreibt einen Datensatz hinein.
    fn mit_datensatz(&self, schluessel: &Schluessel, name: &str) {
        let db = Database::open_mit(&self.pfad(), schluessel).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        ItemService::new(&db)
            .create(sammlung, Area::Sammlung, &ItemFields::named(name))
            .unwrap();
        db.close();
    }

    fn namen(&self, schluessel: &Schluessel) -> Vec<String> {
        let db = Database::open_mit(&self.pfad(), schluessel).unwrap();
        let namen = SearchService::new(&db)
            .find(&SearchQuery::in_collection(1))
            .unwrap()
            .into_iter()
            .map(|eintrag| eintrag.fields.name)
            .collect();
        db.close();
        namen
    }
}

// ---------------------------------------------------------------------------
// Ab Werk aus
// ---------------------------------------------------------------------------

#[test]
fn ohne_kennwort_bleibt_alles_wie_es_war() {
    // Die wichtigste Zusage. Wer nichts einstellt, bekommt dieselbe Datei wie
    // bisher — lesbar mit jedem SQLite-Werkzeug, und ohne einen zusätzlichen
    // Schritt beim Start.
    let a = aufbau("ohne");
    a.mit_datensatz(&Schluessel::Offen, "Offene Sammlung");

    let roh = std::fs::read(a.pfad()).unwrap();
    assert!(
        roh.starts_with(b"SQLite format 3"),
        "eine offene Sammlung soll eine gewöhnliche SQLite-Datei sein"
    );
}

// ---------------------------------------------------------------------------
// Verschlossen heißt verschlossen
// ---------------------------------------------------------------------------

#[test]
fn mit_kennwort_steht_nichts_mehr_im_klartext() {
    // **An der rohen Datei geprüft**, nicht über die Anwendung. Eine
    // Verschlüsselung, die man nur daran erkennt, dass die Anwendung nach einem
    // Kennwort fragt, ist keine.
    let a = aufbau("mit");
    a.mit_datensatz(
        &Schluessel::Kennwort("ein ganzer Satz".to_owned()),
        "Streng geheime Dampflok",
    );

    let roh = std::fs::read(a.pfad()).unwrap();
    let text = String::from_utf8_lossy(&roh);

    assert!(
        !roh.starts_with(b"SQLite format 3"),
        "die Datei nennt sich SQLite"
    );
    assert!(
        !text.contains("Streng geheime"),
        "der Inhalt steht im Klartext da"
    );
    assert!(
        !text.contains("CREATE TABLE"),
        "das Schema steht im Klartext da"
    );
}

#[test]
fn mit_dem_richtigen_kennwort_ist_alles_da() {
    let a = aufbau("richtig");
    let schluessel = Schluessel::Kennwort("ein ganzer Satz".to_owned());
    a.mit_datensatz(&schluessel, "BR 01");

    assert_eq!(a.namen(&schluessel), vec!["BR 01".to_owned()]);
}

#[test]
fn ein_falsches_kennwort_sagt_das_verstaendlich() {
    let a = aufbau("falsch");
    a.mit_datensatz(&Schluessel::Kennwort("richtig".to_owned()), "BR 01");

    let fehler = Database::open_mit(&a.pfad(), &Schluessel::Kennwort("falsch".to_owned()))
        .err()
        .unwrap_or_else(|| panic!("ein falsches Kennwort darf die Sammlung nicht öffnen"));
    assert_eq!(fehler.code(), "EBV-DB-0005");
}

#[test]
fn ohne_kennwort_laesst_sich_eine_verschlossene_sammlung_nicht_oeffnen() {
    let a = aufbau("ohne-kennwort");
    a.mit_datensatz(&Schluessel::Kennwort("richtig".to_owned()), "BR 01");

    let fehler = Database::open_mit(&a.pfad(), &Schluessel::Offen)
        .err()
        .unwrap_or_else(|| {
            panic!("eine verschlossene Sammlung darf sich nicht ohne Kennwort öffnen")
        });
    assert_eq!(fehler.code(), "EBV-DB-0005");
}

#[test]
fn eine_verschlossene_sammlung_ist_als_solche_zu_erkennen() {
    // Die Anwendung muss **vor** dem Fragen wissen, ob sie fragen muss. Sonst
    // bekommt der Nutzer beim Start „Ihre Sammlung ist beschädigt" für eine
    // Datei, die vollkommen in Ordnung ist.
    let offen = aufbau("erkennen-offen");
    offen.mit_datensatz(&Schluessel::Offen, "Offen");
    assert!(!Database::ist_verschluesselt(&offen.pfad()));

    let zu = aufbau("erkennen-zu");
    zu.mit_datensatz(&Schluessel::Kennwort("kennwort".to_owned()), "Zu");
    assert!(Database::ist_verschluesselt(&zu.pfad()));
}

// ---------------------------------------------------------------------------
// Umstellen — und was passiert, wenn es schiefgeht
// ---------------------------------------------------------------------------

#[test]
fn eine_vorhandene_sammlung_laesst_sich_umstellen() {
    // Der Fall, auf den es ankommt: jemand pflegt seit Jahren eine offene
    // Sammlung und will sie schließen.
    let a = aufbau("umstellen");
    a.mit_datensatz(&Schluessel::Offen, "Seit Jahren gepflegt");

    let neu = Schluessel::Kennwort("ein ganzer Satz".to_owned());
    Database::umstellen(&a.pfad(), &Schluessel::Offen, &neu).unwrap();

    assert!(Database::ist_verschluesselt(&a.pfad()));
    assert_eq!(a.namen(&neu), vec!["Seit Jahren gepflegt".to_owned()]);
}

#[test]
fn eine_verschlossene_sammlung_laesst_sich_wieder_oeffnen() {
    // Die Gegenrichtung. Ohne sie wäre die Einstellung eine Falle: wer sie
    // einmal setzt, kommt nicht mehr heraus.
    let a = aufbau("zurueck");
    let alt = Schluessel::Kennwort("kennwort".to_owned());
    a.mit_datensatz(&alt, "BR 01");

    Database::umstellen(&a.pfad(), &alt, &Schluessel::Offen).unwrap();

    assert!(!Database::ist_verschluesselt(&a.pfad()));
    assert_eq!(a.namen(&Schluessel::Offen), vec!["BR 01".to_owned()]);
}

#[test]
fn eine_umstellung_mit_falschem_kennwort_laesst_die_sammlung_unberuehrt() {
    // Wer sich beim alten Kennwort vertut, darf nicht mit einer halben
    // Sammlung dastehen.
    let a = aufbau("umstellen-falsch");
    let richtig = Schluessel::Kennwort("richtig".to_owned());
    a.mit_datensatz(&richtig, "BR 01");

    let ergebnis = Database::umstellen(
        &a.pfad(),
        &Schluessel::Kennwort("falsch".to_owned()),
        &Schluessel::Offen,
    );

    assert!(ergebnis.is_err());
    // Und die Sammlung ist noch da, mit dem richtigen Kennwort zu öffnen.
    assert_eq!(a.namen(&richtig), vec!["BR 01".to_owned()]);
}

#[test]
fn eine_abgebrochene_umstellung_kostet_nichts() {
    // Dieselbe Sorgfalt wie bei #339: erst danebenschreiben, dann tauschen.
    // Bricht es mittendrin ab, steht der alte Stand da.
    //
    // # Wie der Abbruch erzwungen wird — und wie nicht (#423)
    //
    // Hier standen einmal Schreibrechte: Ordner auf `0o500`, und das
    // Danebenschreiben scheitert. Auf einem Entwicklungsrechner geht das auf.
    // **Im Container läuft alles als root**, und für root gelten Dateirechte
    // nicht: das Schreiben gelang, die Umstellung gelang, und der Test fiel —
    // an einem Verhalten, das in Ordnung war. Gefunden, als die Testsuite zum
    // ersten Mal als Administrator lief.
    //
    // Jetzt über die Namen selbst. `reserve_sidecar` probiert hundert —
    // `<datei>.imbau`, `.imbau1` … `.imbau99` — und gibt auf, wenn alle belegt
    // sind. Liegen dort **Ordner**, scheitert das Anlegen an jedem einzelnen,
    // und zwar für jeden Nutzer. Rechte spielen keine Rolle mehr.
    //
    // Ändert sich das Namensmuster, gelingt die Umstellung wieder und dieser
    // Test fällt. Das ist der richtige Ausgang: dann erzwingt er nichts mehr
    // und muss es erfahren.
    let a = aufbau("umstellen-abbruch");
    a.mit_datensatz(&Schluessel::Offen, "Seit Jahren gepflegt");
    let vorher = std::fs::read(a.pfad()).unwrap();

    let belegt = versperre_die_nebendateien(&a.pfad());

    let ergebnis = Database::umstellen(
        &a.pfad(),
        &Schluessel::Offen,
        &Schluessel::Kennwort("neu".to_owned()),
    );

    for ordner in &belegt {
        let _ = std::fs::remove_dir(ordner);
    }
    assert!(ergebnis.is_err(), "die Umstellung hätte scheitern müssen");

    assert_eq!(std::fs::read(a.pfad()).unwrap(), vorher);
    assert_eq!(
        a.namen(&Schluessel::Offen),
        vec!["Seit Jahren gepflegt".to_owned()]
    );
}

// ---------------------------------------------------------------------------
// Der Weg zurück, wenn das Kennwort weg ist
// ---------------------------------------------------------------------------

#[test]
fn ein_wiederherstellungscode_oeffnet_die_sammlung() {
    // **Der Unterschied zur Sicherung.** Dort kostet ein vergessenes Kennwort
    // eine Datei, und neun andere liegen daneben. Hier kostet es die Sammlung.
    //
    // Z-4 verspricht, dass nichts verlorengeht. Ohne einen Weg zurück wäre
    // diese Einstellung die größte Falle, die diese Anwendung je hatte — und
    // sie sähe aus wie ein Sicherheitsgewinn.
    let a = aufbau("wiederherstellung");
    let kennwort = Schluessel::Kennwort("ein ganzer Satz".to_owned());
    a.mit_datensatz(&Schluessel::Offen, "Seit Jahren gepflegt");

    let codes = Database::umstellen_mit_ausweg(&a.pfad(), &Schluessel::Offen, &kennwort).unwrap();
    assert_eq!(codes.len(), 10, "es sollten zehn Codes zum Ausdrucken sein");

    // Das Kennwort ist weg. Ein Code muss reichen.
    let geoeffnet = Database::mit_wiederherstellungscode(&a.pfad(), &codes[3]).unwrap();
    let namen: Vec<String> = SearchService::new(&geoeffnet)
        .find(&SearchQuery::in_collection(1))
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.fields.name)
        .collect();
    geoeffnet.close();

    assert_eq!(namen, vec!["Seit Jahren gepflegt".to_owned()]);
}

#[test]
fn ein_erfundener_code_oeffnet_nichts() {
    let a = aufbau("erfunden");
    a.mit_datensatz(&Schluessel::Offen, "BR 01");
    let _ = Database::umstellen_mit_ausweg(
        &a.pfad(),
        &Schluessel::Offen,
        &Schluessel::Kennwort("kennwort".to_owned()),
    )
    .unwrap();

    let fehler = Database::mit_wiederherstellungscode(&a.pfad(), "abcd-efgh-ijkl")
        .err()
        .unwrap_or_else(|| panic!("ein erfundener Code darf nichts öffnen"));
    assert_eq!(fehler.code(), "EBV-DB-0005");
}

#[test]
fn zwei_sammlungen_mit_demselben_kennwort_sehen_verschieden_aus() {
    // Salz je Sammlung. Zwei gleiche Dateien verrieten, dass dasselbe Kennwort
    // dahintersteckt — und machten eine vorberechnete Tabelle lohnend.
    let eine = aufbau("salz-eins");
    let andere = aufbau("salz-zwei");
    let kennwort = Schluessel::Kennwort("dasselbe".to_owned());

    eine.mit_datensatz(&kennwort, "Gleicher Inhalt");
    andere.mit_datensatz(&kennwort, "Gleicher Inhalt");

    assert_ne!(
        std::fs::read(eine.pfad()).unwrap(),
        std::fs::read(andere.pfad()).unwrap()
    );
}

/// Belegt jeden Namen, den `paths::reserve_sidecar` für eine Nebendatei
/// probieren würde — mit einem **Ordner** (#423).
///
/// Ein Ordner ist der Hebel und nicht eine Datei: `File::create_new` scheitert
/// an beidem, aber eine Datei ließe sich vom Aufräumen mit einer echten
/// halbfertigen Nebendatei verwechseln.
///
/// Das Suffix steht hier ausgeschrieben, weil es im Kern privat ist. Ändert es
/// sich, greift diese Sperre nicht mehr — und der Test, der sie benutzt,
/// meldet das sofort, statt still nichts mehr zu prüfen.
fn versperre_die_nebendateien(ziel: &std::path::Path) -> Vec<std::path::PathBuf> {
    (0..100_u32)
        .map(|versuch| {
            let mut name = ziel.as_os_str().to_owned();
            if versuch == 0 {
                name.push(".imbau");
            } else {
                name.push(format!(".imbau{versuch}"));
            }
            std::path::PathBuf::from(name)
        })
        .inspect(|pfad| std::fs::create_dir_all(pfad).unwrap())
        .collect()
}

// ---------------------------------------------------------------------------
// Der Weg zurück gilt auch verschlossen (#471)
// ---------------------------------------------------------------------------

/// Die Annahme, auf der die Formprüfung aus #471 steht.
///
/// `sieht_aus_wie_verschlossene_sammlung` erkennt eine verschlossene Sammlung
/// daran, dass die Datei aus ganzen Seiten zu 4096 Byte besteht — mehr gibt
/// eine SQLCipher-Datei nicht her, sie ist ab dem Salz vollständig Zufall.
///
/// Diese Annahme ist nicht selbstverständlich, sondern die Voreinstellung von
/// SQLite und SQLCipher, die diese Anwendung nirgends ändert. Ändert sie sie
/// eines Tages doch, oder ändert eine Abhängigkeit ihre Voreinstellung, dann
/// fällt jede verschlossene Sicherung wieder durch — und zwar mit genau der
/// Meldung, deretwegen #471 aufgemacht wurde. Deshalb steht die Annahme hier
/// und nicht nur im Kommentar.
#[test]
fn eine_verschlossene_sammlung_besteht_aus_ganzen_seiten_zu_viertausend() {
    let a = aufbau("seitengroesse");
    let kennwort = Schluessel::Kennwort("ein gutes Kennwort".to_owned());
    a.mit_datensatz(&kennwort, "BR 01");

    let db = Database::open_mit(&a.pfad(), &kennwort).unwrap();
    // Als Text und nicht als Zahl: bei verschlossener Sammlung antwortet
    // SQLCipher auf `page_size` mit seiner eigenen Spalte `cipher_page_size`,
    // und die kommt als Zeichenkette.
    let seite: String = db
        .with_connection(|conn| conn.query_row("PRAGMA page_size", [], |zeile| zeile.get(0)))
        .unwrap();
    db.close();

    assert_eq!(seite, "4096", "Die Formprüfung aus #471 rechnet mit 4096");

    let groesse = std::fs::metadata(a.pfad()).unwrap().len();
    assert_eq!(
        groesse % 4096,
        0,
        "Eine verschlossene Sammlung ist ein Vielfaches der Seitengröße, groesse={groesse}"
    );
    assert!(
        groesse >= 2 * 4096,
        "Und mindestens zwei Seiten groß — die Untergrenze der Prüfung, groesse={groesse}"
    );
}

/// Die Sicherung vor einer Migration lässt sich auch dann zurückspielen, wenn
/// die Sammlung verschlossen ist.
///
/// Bis 1.5.0 nicht. Die Sicherung kopiert die Datei, und bei verschlossener
/// Sammlung ist das eine SQLCipher-Datei — sie beginnt mit dem Salz und nicht
/// mit `SQLite format 3\0`. Die Wiederherstellung prüfte genau diesen Kopf und
/// meldete:
///
/// > Diese Datei ist keine Sammlung der Eisenbahnverwaltung.
///
/// Das ist falsch, und es trifft ausgerechnet die, die den stärksten Schutz
/// gewählt haben — an der Stelle, an der ein Netz gebraucht wird.
///
/// Aufgefallen ist es nie, weil seit dem Schloss (1.4.5) keine Fassung eine
/// Migration brachte. 1.5.0 bringt zwei.
#[test]
fn eine_verschlossene_migrationssicherung_ist_zurueckzuspielen() {
    use eisenbahn_core::services::BackupService;

    let a = aufbau("sicherung-verschlossen");
    let kennwort = Schluessel::Kennwort("ein gutes Kennwort".to_owned());
    let sicherungen = a.dir.join("backups");

    // Ein Stand von 1.4.6: Schema 9, verschlossen, mit einem Datensatz.
    let neun = eisenbahn_core::db::migrations::all()
        .iter()
        .position(|m| m.version == 9)
        .expect("Schema 9 ist der Stand von 1.4.6")
        + 1;
    {
        let db = Database::open_with_key(
            &a.pfad(),
            &eisenbahn_core::db::migrations::all()[..neun],
            Some(&sicherungen),
            &kennwort,
        )
        .unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        // Von Hand: `ItemService` schreibt das **heutige** Schema, und dieser
        // Stand ist absichtlich ein alter — die Gleiskennzahlen aus #441 gibt
        // es hier noch nicht (derselbe Grund wie in `services_backup_migration`).
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', ?2)",
                rusqlite::params![sammlung, "Vor der Migration"],
            )
        })
        .unwrap();
        db.close();
    }
    assert!(
        Database::ist_verschluesselt(&a.pfad()),
        "Der Aufbau taugt nur, wenn die Datei wirklich verschlossen ist"
    );

    // Der erste Start mit 1.5.0: er migriert und sichert davor.
    {
        let db = Database::open_mit(&a.pfad(), &kennwort).unwrap();
        assert_eq!(
            db.schema_version(),
            eisenbahn_core::db::migrations::latest_version()
        );
        db.close();
    }

    let dienst = BackupService::new(&a.dir);
    let liste = dienst.list().unwrap();
    let eintrag = liste
        .iter()
        .find(|eintrag| eintrag.filename.ends_with(".db"))
        .unwrap_or_else(|| panic!("Vor der Migration wird gesichert, liste={liste:?}"));
    let sicherung = dienst.backup_dir().join(&eintrag.filename);
    assert!(
        !eintrag.verschluesselt,
        "Verschlossene Sammlung ≠ kennwortgeschütztes Archiv: nach einem Kennwort \
         zu fragen, das es hier nicht gibt, wäre die schlechtere Meldung"
    );

    // **Die Zusage**: die Anwendung erkennt sie als Sammlung — nicht als Müll.
    let inhalt = dienst.inspect(&sicherung).unwrap();
    assert!(
        inhalt.is_restorable(),
        "Eine verschlossene Sammlung ist eine Sammlung: {inhalt:?}"
    );
    assert!(
        inhalt.verschlossene_sammlung,
        "Und sie steht als verschlossen da, damit der Dialog es sagen kann"
    );
    assert_eq!(
        (inhalt.items, inhalt.collections),
        (None, None),
        "Zählen geht nicht ohne Kennwort — und geraten wird nicht"
    );

    // Und sie lässt sich zurückspielen.
    dienst.restore(&sicherung, None).unwrap();

    // Danach steht der Stand von vorher da — Schema 9, ein Datensatz, und
    // weiterhin verschlossen.
    assert!(Database::ist_verschluesselt(&a.pfad()));
    assert_eq!(a.namen(&kennwort), vec!["Vor der Migration".to_owned()]);
}

/// Dieselbe Zusage für die **gewöhnliche** Sicherung — die aus dem Dialog.
///
/// #471 hat den `.db`-Weg geheilt, also die Sicherung vor einer Migration.
/// Der ZIP-Weg blieb, wie er war, und der ist der häufigere: Wer sein Schloss
/// benutzt und danach über „Sicherungen …" sichert, bekam eine Datei, die die
/// Anwendung später „Diese Datei enthält keine Sammlung." nannte.
///
/// Der Grund liegt eine Ebene tiefer als bei #471: Das Archiv wird nicht am
/// Kopf der Datei erkannt, sondern am Zählen. `count_inside` entpackt die
/// Sammlung und öffnet sie **ohne Schlüssel**; `PRAGMA integrity_check`
/// scheitert an den verschlüsselten Seiten, und aus „nicht zu zählen" wurde
/// „nicht vorhanden".
///
/// Die Bytes waren dabei die ganze Zeit unversehrt.
#[test]
fn eine_verschlossene_sicherung_aus_dem_dialog_ist_zurueckzuspielen() {
    use eisenbahn_core::services::{BackupKind, BackupService};

    let a = aufbau("zip-verschlossen");
    let kennwort = Schluessel::Kennwort("ein gutes Kennwort".to_owned());
    a.mit_datensatz(&kennwort, "Hinter dem Schloss");
    assert!(
        Database::ist_verschluesselt(&a.pfad()),
        "Der Aufbau taugt nur, wenn die Datei wirklich verschlossen ist"
    );

    let dienst = BackupService::new(&a.dir);
    let sicherung = {
        let db = Database::open_mit(&a.pfad(), &kennwort).unwrap();
        let name = dienst.create(&db, BackupKind::Manual).unwrap();
        db.close();
        dienst.backup_dir().join(name.filename)
    };
    assert!(
        sicherung.extension().is_some_and(|e| e == "zip"),
        "Der Dialog legt ein Archiv an, keine blanke Datei: {sicherung:?}"
    );

    // **Die Zusage**: dieselbe wie beim `.db`-Weg, Wort für Wort.
    let inhalt = dienst.inspect(&sicherung).unwrap();
    assert!(
        inhalt.is_restorable(),
        "Eine verschlossene Sammlung ist eine Sammlung: {inhalt:?}"
    );
    assert!(
        inhalt.verschlossene_sammlung,
        "Und sie steht als verschlossen da, damit der Dialog es sagen kann: {inhalt:?}"
    );
    assert_eq!(
        (inhalt.items, inhalt.collections),
        (None, None),
        "Zählen geht nicht ohne Kennwort — und geraten wird nicht"
    );

    // Und sie lässt sich zurückspielen — über einen neueren Stand unter
    // demselben Schloss. Wo es das Schloss nicht gibt, siehe
    // `restore_schloss.rs`.
    a.mit_datensatz(&kennwort, "Nach der Sicherung");
    dienst.restore(&sicherung, None).unwrap();

    assert!(Database::ist_verschluesselt(&a.pfad()));
    assert_eq!(a.namen(&kennwort), vec!["Hinter dem Schloss".to_owned()]);
}

/// Die automatische Sicherung läuft auch für eine verschlossene Sammlung.
///
/// Der Kern konnte das immer — verdrahtet war es nicht (#475). Die Anwendung
/// löste die Fälligkeitsprüfung nur beim Start aus, und beim Start wird eine
/// verschlossene Sammlung gerade **nicht** geöffnet. Wer den stärksten Schutz
/// wählte, bekam die Sicherung aus Z-7 nie.
///
/// Was der Wächter in `eisenbahn-app` nicht prüfen kann, steht hier: dass die
/// Prüfung selbst das Richtige tut, wenn sie denn gerufen wird.
#[test]
fn eine_verschlossene_sammlung_wird_automatisch_gesichert() {
    use eisenbahn_core::services::BackupService;

    let a = aufbau("automatisch-verschlossen");
    let kennwort = Schluessel::Kennwort("ein gutes Kennwort".to_owned());
    a.mit_datensatz(&kennwort, "Vor der Sicherung");

    let dienst = BackupService::new(&a.dir);
    // Genau so, wie der Befehl es tut: der Stand **vor** dem Öffnen (#330).
    let stand = dienst.database_modified();

    let db = Database::open_mit(&a.pfad(), &kennwort).unwrap();
    let erste = dienst
        .create_if_due(&db, stand)
        .unwrap()
        .expect("Seit der letzten Sicherung — es gab keine — hat sich etwas geändert");
    assert!(erste.bytes > 0);

    // Und kein zweites Mal, solange sich nichts geändert hat: ein
    // Aufschließen, das jedes Mal sichert, füllt den Ordner mit Abschriften
    // desselben Standes.
    let zweite = dienst
        .create_if_due(&db, dienst.database_modified())
        .unwrap();
    assert!(
        zweite.is_none(),
        "Ohne Änderung ist nichts fällig, sonst: {zweite:?}"
    );
    db.close();
}

/// Scheitert die Schlüsselablage, bleibt die Sammlung offen.
///
/// Der schwerste Fall von allen: `umstellen_mit_ausweg` verschloss die Sammlung mit einem
/// **Zufallsschlüssel** und legte den Schlüsselbund erst **danach** ab.
///
/// Scheiterte das Ablegen — volle Platte, entzogenes Recht, ein Ordner an der
/// Stelle der Datei —, war die Sammlung mit einem Schlüssel zu, den niemand
/// mehr hatte. Weder das Kennwort noch einer der zehn Wiederherstellungscodes
/// öffnet sie: beide führen über den Bund, und den gibt es nicht.
///
/// Und die Rettung war verstellt: `collection_lock` legt unmittelbar davor eine
/// Sicherung an, aber das Zurückspielen weist eine **verschlossene** Sammlung
/// seit #477 ausdrücklich ab — sonst wäre das Schloss über den
/// Sicherungsdialog aufhebelbar. Der Nutzer hatte also eine gute Sicherung und
/// kam nicht an sie heran.
///
/// Die Reihenfolge heißt jetzt: Ablage **daneben** schreiben, umstellen,
/// Ablage einhängen. Geht das Einhängen schief, wird zurückgestellt — der
/// Schlüssel liegt dafür noch vor.
#[test]
fn ohne_schluesselablage_bleibt_die_sammlung_offen() {
    let a = aufbau("ablage-scheitert");
    a.mit_datensatz(&Schluessel::Offen, "Soll lesbar bleiben");

    // Ein **Ordner** an der Stelle der Ablage: Das Umbenennen kann ihn nicht
    // ersetzen, und das ist der Fehlschlag, um den es geht.
    let ablage = a
        .pfad()
        .with_file_name(eisenbahn_core::services::schluesselbund::ABLAGE);
    std::fs::create_dir_all(&ablage).unwrap();

    let fehler = Database::umstellen_mit_ausweg(
        &a.pfad(),
        &Schluessel::Offen,
        &Schluessel::Kennwort("ein gutes Kennwort".to_owned()),
    )
    .expect_err("Ohne Schlüsselablage darf nicht verschlossen werden");
    assert!(
        !fehler.to_user_error().code.is_empty(),
        "und der Fehler ist ein typisierter"
    );

    // **Die Zusage**: Die Sammlung ist, was sie war — offen und lesbar.
    assert!(
        !Database::ist_verschluesselt(&a.pfad()),
        "Die Sammlung wurde verschlossen, obwohl der Schlüssel nirgends liegt"
    );
    assert_eq!(a.namen(&Schluessel::Offen), vec!["Soll lesbar bleiben"]);
}
