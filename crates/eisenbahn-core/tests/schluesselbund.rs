//! Der Schlüsselbund — der Weg zurück, wenn das Kennwort weg ist (#502).
//!
//! # Warum diese Datei nötig war
//!
//! `services/schluesselbund.rs` hatte bis 1.5.0 keinen einzigen Test, der ihn
//! beim Namen nennt. Erreicht wurde er nur mittelbar, über
//! `db_verschluesselt.rs`.
//!
//! Der Bund ist reines RustCrypto plus
//! `serde_json`; was er verschließt, ist eine Zeichenkette. Ob daraus hinterher
//! eine SQLCipher-Datei wird, geht ihn nichts an.
//!
//! # Was hier geprüft wird
//!
//! Die Zusage aus dem Modulkopf: **wer eines von elf Geheimnissen hat, kommt an
//! den Rohschlüssel; wer keines hat, kommt an nichts.** Dazu die Ablage neben
//! der Sammlung — schreiben, lesen, feststellen, ob es sie gibt — und das
//! Verhalten, wenn sie beschädigt ist.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use eisenbahn_core::services::schluesselbund::{Schluesselbund, ABLAGE};

/// Ein Rohschlüssel, wie `umstellen_mit_ausweg` ihn erzeugt: 32 Byte, hex.
const ROH: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const KENNWORT: &str = "ein ganzer Satz, den ich mir merken kann";

/// **Drei** statt zehn Codes, wo die Zahl nichts zur Sache tut.
///
/// Jeder Eintrag kostet eine Argon2id-Ableitung mit 64 MiB, und ein
/// abgewiesener Code kostet drei je Eintrag — die Ablage weiß nicht, welcher
/// Eintrag zu welchem Code gehört, und probiert alle. Mit zehn Codes dauerte
/// jeder Fehlversuch dieser Datei eine halbe Minute. Dass es in der Anwendung
/// zehn sind, hält [`der_bund_traegt_die_zehn_codes_der_anwendung`] fest.
fn drei_codes() -> Vec<String> {
    vec![
        "abcd-efgh".to_owned(),
        "ijkl-mnop".to_owned(),
        "qrst-uvwx".to_owned(),
    ]
}

struct Ordner(PathBuf);

impl Ordner {
    fn neu(label: &str) -> Self {
        let pfad = std::env::temp_dir().join(format!(
            "ebv-bund-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&pfad);
        std::fs::create_dir_all(&pfad).unwrap();
        Self(pfad)
    }

    /// Der Pfad, den der Bund als „die Sammlung" bekommt. Die Datei selbst muss
    /// es nicht geben — der Bund legt sich nur **daneben**.
    fn sammlung(&self) -> PathBuf {
        self.0.join("eisenbahnverwaltung.db")
    }

    fn ablage(&self) -> PathBuf {
        self.0.join(ABLAGE)
    }
}

impl Drop for Ordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// --- Der Bund selbst --------------------------------------------------------

/// Das Kennwort holt den Rohschlüssel zurück — unverändert.
#[test]
fn das_kennwort_oeffnet_den_bund() {
    let bund = Schluesselbund::neu(ROH, KENNWORT, &drei_codes()).unwrap();

    assert_eq!(bund.mit_kennwort(KENNWORT).unwrap(), ROH);
}

/// Ein falsches Kennwort nicht.
#[test]
fn ein_falsches_kennwort_oeffnet_den_bund_nicht() {
    let bund = Schluesselbund::neu(ROH, KENNWORT, &drei_codes()).unwrap();

    let fehler = bund
        .mit_kennwort("ein ganzer satz, den ich mir merken kann")
        .expect_err("Groß- und Kleinschreibung unterscheiden sich");

    // **Ein** Fehler für alles: falsches Kennwort, falscher Code, fehlende
    // Datei, beschädigter Inhalt. Wer ablesen könnte, dass das Kennwort stimmte
    // und nur die Datei fehlt, wüsste mehr, als ihm zusteht.
    assert_eq!(fehler.code(), "EBV-DB-0005");
}

/// Jeder der Codes öffnet den Bund — und zwar jeder, nicht nur der erste.
///
/// Welcher Eintrag zu welchem Code gehört, steht nirgends. Ein Test, der nur
/// den ersten probiert, ginge auch dann durch, wenn die Schleife nach dem
/// ersten Eintrag abbräche.
#[test]
fn jeder_gueltige_code_oeffnet_den_bund() {
    let codes = drei_codes();
    let bund = Schluesselbund::neu(ROH, KENNWORT, &codes).unwrap();

    for code in &codes {
        assert_eq!(
            bund.mit_code(code).unwrap(),
            ROH,
            "Der Code {code} öffnet den Bund nicht"
        );
    }
}

/// Ein erfundener Code öffnet nichts.
#[test]
fn ein_erfundener_code_oeffnet_den_bund_nicht() {
    let bund = Schluesselbund::neu(ROH, KENNWORT, &drei_codes()).unwrap();

    for erfunden in ["", "zzzz-zzzz", "abcd-efgi", "abcdefg"] {
        let Err(fehler) = bund.mit_code(erfunden) else {
            panic!("Der erfundene Code {erfunden:?} hat den Bund geöffnet");
        };
        assert_eq!(fehler.code(), "EBV-DB-0005");
    }
}

/// Ein Code, wie ein Mensch ihn abtippt.
///
/// Vom Papier kommen Großbuchstaben, vergessene Bindestriche, ein Leerzeichen
/// aus der Zwischenablage. Das ist der Weg, den jemand geht, der sein Kennwort
/// **vergessen** hat — er darf nicht an der Schreibweise scheitern.
#[test]
fn ein_abgetippter_code_wird_aufgeraeumt() {
    let bund = Schluesselbund::neu(ROH, KENNWORT, &drei_codes()).unwrap();

    for schreibweise in [
        "ABCD-EFGH",
        "abcdefgh",
        "ABCDEFGH",
        " abcd-efgh ",
        "abcd efgh",
    ] {
        assert_eq!(
            bund.mit_code(schreibweise).unwrap(),
            ROH,
            "So abgetippt geht der Code nicht: {schreibweise:?}"
        );
    }
}

/// Der Bund trägt so viele Codes, wie er bekommt — in der Anwendung zehn.
///
/// Der eine Test, der die volle Zahl bezahlt: elf Ableitungen zu 64 MiB. Er
/// hält fest, dass `neu` nichts abschneidet und `mit_code` bis zum letzten
/// Eintrag sucht — der zehnte Code ist der teuerste Fall.
#[test]
fn der_bund_traegt_die_zehn_codes_der_anwendung() {
    let codes = eisenbahn_core::services::mfa::neue_wiederherstellungscodes().unwrap();
    assert_eq!(codes.len(), 10, "Zehn Codes verspricht der Dialog");

    let bund = Schluesselbund::neu(ROH, KENNWORT, &codes).unwrap();

    assert_eq!(bund.mit_code(&codes[9]).unwrap(), ROH);
    assert_eq!(bund.mit_kennwort(KENNWORT).unwrap(), ROH);
}

/// Kein Geheimtext im Bund gleicht einem anderen.
///
/// Der Bund entsteht aus elf Aufrufen desselben `verschliessen` mit **demselben
/// Klartext** — er ist damit die Stelle, an der eine wiederholte Nonce am
/// ehesten sichtbar würde. Sie stünde hier elfmal nebeneinander in einer Datei.
///
/// Und zwei Bünde über denselben Schlüssel unterscheiden sich ebenfalls: sonst
/// sähe, wer zwei Sammlungen desselben Nutzers nebeneinanderlegt, sofort, ob
/// dasselbe Kennwort dahintersteht.
#[test]
fn kein_geheimtext_im_bund_wiederholt_sich() {
    let codes = drei_codes();
    let bund = Schluesselbund::neu(ROH, KENNWORT, &codes).unwrap();

    let wert = serde_json::to_value(&bund).unwrap();
    let mut geheimtexte = vec![wert["mit_kennwort"].clone()];
    for eintrag in wert["mit_codes"].as_array().unwrap() {
        geheimtexte.push(eintrag.clone());
    }
    assert_eq!(geheimtexte.len(), codes.len() + 1);

    for (stelle, erster) in geheimtexte.iter().enumerate() {
        for zweiter in geheimtexte.iter().skip(stelle + 1) {
            assert_ne!(
                erster, zweiter,
                "Zwei Einträge desselben Bundes sind gleich — dann ist etwas \
                 fest, was zufällig sein muss"
            );
        }
    }

    let zweiter_bund =
        serde_json::to_value(Schluesselbund::neu(ROH, KENNWORT, &codes).unwrap()).unwrap();
    assert_ne!(
        wert, zweiter_bund,
        "Zweimal derselbe Bund aus denselben Angaben"
    );
}

// --- Die Ablage neben der Sammlung ------------------------------------------

/// Schreiben, feststellen, lesen — und danach steht derselbe Schlüssel da.
#[test]
fn sichern_und_laden_laufen_rund() {
    let ordner = Ordner::neu("rundlauf");
    let bund = Schluesselbund::neu(ROH, KENNWORT, &drei_codes()).unwrap();

    assert!(
        !Schluesselbund::vorhanden(&ordner.sammlung()),
        "Vor dem Sichern gibt es keinen Bund"
    );

    bund.sichern(&ordner.sammlung()).unwrap();

    assert!(
        Schluesselbund::vorhanden(&ordner.sammlung()),
        "Nach dem Sichern muss der Bund neben der Sammlung liegen"
    );
    assert!(
        ordner.ablage().is_file(),
        "Er liegt unter dem festen Namen {ABLAGE} — die Sicherung nimmt ihn \
         daran mit"
    );

    let geladen = Schluesselbund::laden(&ordner.sammlung()).unwrap();
    assert_eq!(geladen.mit_kennwort(KENNWORT).unwrap(), ROH);
    assert_eq!(geladen.mit_code("abcd-efgh").unwrap(), ROH);
}

/// In der Datei steht kein Schlüssel, sondern lauter Geheimtexte.
///
/// Die Zusage aus dem Modulkopf, wörtlich geprüft: weder der Rohschlüssel noch
/// das Kennwort noch ein Code dürfen dort ablesbar sein. Sonst wäre die Ablage
/// die Anleitung zum Aufschließen, die sie ausdrücklich nicht sein soll.
#[test]
fn in_der_ablage_steht_nichts_im_klaren() {
    let ordner = Ordner::neu("klartext");
    Schluesselbund::neu(ROH, KENNWORT, &drei_codes())
        .unwrap()
        .sichern(&ordner.sammlung())
        .unwrap();

    let inhalt = std::fs::read_to_string(ordner.ablage()).unwrap();

    for geheim in [ROH, KENNWORT, "abcd-efgh", "abcdefgh"] {
        assert!(
            !inhalt.contains(geheim),
            "„{geheim}“ steht im Klaren in der Ablage"
        );
    }
}

/// Nur der Besitzer darf hineinsehen.
///
/// Dieselbe Regel wie für die Sammlung selbst (#104): eine Festplatte ist im
/// angemeldeten Zustand entschlüsselt, und ein zweites Konto auf demselben
/// Rechner sähe sonst die elf Geheimtexte. Das ist kein Schlüssel — aber es ist
/// alles, was ein Angreifer zum Durchprobieren braucht.
#[cfg(unix)]
#[test]
fn die_ablage_gehoert_nur_dem_besitzer() {
    use std::os::unix::fs::PermissionsExt as _;

    let ordner = Ordner::neu("rechte");
    Schluesselbund::neu(ROH, KENNWORT, &drei_codes())
        .unwrap()
        .sichern(&ordner.sammlung())
        .unwrap();

    let rechte = std::fs::metadata(ordner.ablage()).unwrap().permissions();
    assert_eq!(
        rechte.mode() & 0o077,
        0,
        "Gruppe oder Welt dürfen die Ablage lesen: {:o}",
        rechte.mode()
    );
}

/// Ein zweites Sichern ersetzt das erste, statt danebenzuliegen.
///
/// `sichern` schreibt daneben und benennt dann um. Bliebe die Nebendatei
/// liegen, hätte der Nutzer im Ordner seiner Sammlung eine zweite Datei mit
/// elf Geheimtexten — zu einem Stand, den es nicht mehr gibt.
#[test]
fn ein_zweites_sichern_laesst_nichts_liegen() {
    let ordner = Ordner::neu("zweimal");
    let sammlung = ordner.sammlung();

    Schluesselbund::neu(ROH, KENNWORT, &drei_codes())
        .unwrap()
        .sichern(&sammlung)
        .unwrap();
    Schluesselbund::neu(ROH, "ein anderes Kennwort", &drei_codes())
        .unwrap()
        .sichern(&sammlung)
        .unwrap();

    let dateien: Vec<String> = std::fs::read_dir(&ordner.0)
        .unwrap()
        .map(|eintrag| eintrag.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        dateien,
        vec![ABLAGE.to_owned()],
        "Neben der Ablage liegt noch etwas"
    );

    // Und es ist der zweite Bund, nicht der erste.
    let geladen = Schluesselbund::laden(&sammlung).unwrap();
    assert!(geladen.mit_kennwort(KENNWORT).is_err());
    assert_eq!(geladen.mit_kennwort("ein anderes Kennwort").unwrap(), ROH);
}

/// Ohne Ablage: ein Fehler, kein Absturz.
///
/// Der Fall des Nutzers, der neben seiner Sammlung aufgeräumt hat. `laden`
/// meldet dasselbe wie ein falsches Kennwort — mehr zu sagen, hieße zu
/// verraten, ob es die Datei gibt.
#[test]
fn eine_fehlende_ablage_gibt_einen_fehler() {
    let ordner = Ordner::neu("fehlt");

    assert!(!Schluesselbund::vorhanden(&ordner.sammlung()));

    let fehler =
        Schluesselbund::laden(&ordner.sammlung()).expect_err("Ohne Ablage gibt es nichts zu laden");
    assert_eq!(fehler.code(), "EBV-DB-0005");
}

/// Und eine beschädigte Ablage ebenso — in drei Ausprägungen.
///
/// Kein JSON, gültiges JSON mit falschen Feldern, und gültiges JSON mit den
/// richtigen Feldern und Unsinn darin. Der dritte ist der gemeinste: er kommt
/// durch `serde` und scheitert erst am Tresor.
#[test]
fn eine_beschaedigte_ablage_gibt_einen_fehler() {
    let ordner = Ordner::neu("kaputt");
    let sammlung = ordner.sammlung();

    for (was, inhalt) in [
        ("leer", String::new()),
        ("kein JSON", "das hier ist kein JSON".to_owned()),
        ("halbes JSON", r#"{"mit_kennwort":[1,2,3]"#.to_owned()),
        ("falsche Felder", r#"{"schluessel":"geheim"}"#.to_owned()),
    ] {
        std::fs::write(ordner.ablage(), &inhalt).unwrap();

        assert!(
            Schluesselbund::vorhanden(&sammlung),
            "Die Datei liegt da — `vorhanden` prüft nicht ihren Inhalt"
        );
        let Err(fehler) = Schluesselbund::laden(&sammlung) else {
            panic!("Eine beschädigte Ablage ({was}) wurde geladen");
        };
        assert_eq!(fehler.code(), "EBV-DB-0005", "Bei „{was}“");
    }

    // Der gemeine Fall: die Form stimmt, der Inhalt ist Unsinn. Er kommt durch
    // `serde` und muss am Tresor scheitern — mit demselben Fehler.
    std::fs::write(
        ordner.ablage(),
        r#"{"mit_kennwort":[1,2,3],"mit_codes":[[4,5,6]]}"#,
    )
    .unwrap();

    let bund =
        Schluesselbund::laden(&sammlung).expect("Die Form stimmt — das Laden darf hier durchgehen");
    assert_eq!(
        bund.mit_kennwort(KENNWORT).unwrap_err().code(),
        "EBV-DB-0005"
    );
    assert_eq!(
        bund.mit_code("abcd-efgh").unwrap_err().code(),
        "EBV-DB-0005"
    );
}

/// Ein verbogenes Byte in der Ablage öffnet nichts mehr.
///
/// Die Beglaubigung des Tresors, an der Stelle gemessen, an der sie zählt: wer
/// die Ablage bearbeitet, um einen eigenen Schlüssel unterzuschieben, bekommt
/// keinen Zugang, sondern eine Abweisung.
#[test]
fn eine_verbogene_ablage_oeffnet_nichts() {
    let ordner = Ordner::neu("verbogen");
    let sammlung = ordner.sammlung();
    Schluesselbund::neu(ROH, KENNWORT, &drei_codes())
        .unwrap()
        .sichern(&sammlung)
        .unwrap();

    // Ein Byte im ersten Geheimtext umlegen, ohne die Form anzutasten.
    let text = std::fs::read_to_string(ordner.ablage()).unwrap();
    let mut wert: serde_json::Value = serde_json::from_str(&text).unwrap();
    let erstes = wert["mit_kennwort"][40].as_u64().unwrap();
    wert["mit_kennwort"][40] = serde_json::json!(erstes ^ 1);
    std::fs::write(ordner.ablage(), serde_json::to_string(&wert).unwrap()).unwrap();

    let bund = Schluesselbund::laden(&sammlung).unwrap();
    assert_eq!(
        bund.mit_kennwort(KENNWORT).unwrap_err().code(),
        "EBV-DB-0005"
    );
    // Die Codes sind davon unberührt — der Weg zurück bleibt offen.
    assert_eq!(bund.mit_code("abcd-efgh").unwrap(), ROH);
}

/// `vorhanden` fragt nach dem festen Namen, nicht nach der Sammlung.
///
/// Der Bund liegt **neben** der Sammlung und heißt immer gleich. Ein
/// `vorhanden`, das auf den Namen der Sammlung hörte, meldete für
/// `andere.db` im selben Ordner „kein Ausweg" — und der Aufschließen-Dialog
/// böte den Wiederherstellungscode nicht an, den es sehr wohl gibt.
#[test]
fn vorhanden_haengt_am_ordner_und_nicht_am_dateinamen() {
    let ordner = Ordner::neu("nachbar");
    Schluesselbund::neu(ROH, KENNWORT, &drei_codes())
        .unwrap()
        .sichern(&ordner.sammlung())
        .unwrap();

    let nachbar: &Path = &ordner.0.join("eine-andere.db");
    assert!(Schluesselbund::vorhanden(nachbar));
    assert_eq!(
        Schluesselbund::laden(nachbar)
            .unwrap()
            .mit_kennwort(KENNWORT)
            .unwrap(),
        ROH
    );
}
