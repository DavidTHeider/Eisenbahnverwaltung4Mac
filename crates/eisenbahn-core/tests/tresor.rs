//! Der Tresor — die Verwendung von AES-256-GCM und Argon2id (#502).
//!
//! # Warum diese Datei nötig war
//!
//! `services/tresor.rs` wurde bis 1.5.0 ausschließlich mittelbar geprüft: über
//! die verschlüsselte Sicherung (`services_backup_verschluesselt.rs`) und über
//! die verschlossene Sammlung (`db_verschluesselt.rs`). Beide legen etwas an
//! und machen es wieder auf — und genau das ist bei einer Kryptokiste die
//! Prüfung, die am wenigsten sagt.
//!
//! Der Grund steht schon im Repository, als Begründung dafür, die Bibliotheken
//! **nicht** selbst zu schreiben (`tests/architecture.rs:139-141`): eine Nonce,
//! die sich wiederholt, bricht AES-GCM vollständig, und der Rundlauf läuft
//! trotzdem durch. Dasselbe Argument gilt für die eigene Verwendung, und
//! deshalb steht hier ein Test, den kein Rundlauf ersetzt:
//! [`zwei_verschluesselungen_desselben_texts_sehen_verschieden_aus`].
//!
//! # Was hier **nicht** geprüft wird
//!
//! AES und Argon2 selbst. Die Testvektoren dieser Verfahren gehören in die
//! Bibliotheken, die sie umsetzen. Geprüft wird, was diese Datei daraus baut:
//! die Gestalt der Datei, die Beglaubigung des Kopfes, die Erkennung und die
//! Abweisung eines Kennworts, das keines ist.
//! Der Tresor hängt an RustCrypto und **nicht** an SQLCipher.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::services::tresor;

/// Die Gestalt der Datei, wie `verschliessen` sie beschreibt:
/// `EBVSAFE1 | Salz (16) | Nonce (12) | Geheimtext samt Beglaubigung`.
const KENNUNG_LAENGE: usize = 8;
const SALZ_BEGINN: usize = KENNUNG_LAENGE;
const NONCE_BEGINN: usize = KENNUNG_LAENGE + 16;
const KOPF_LAENGE: usize = KENNUNG_LAENGE + 16 + 12;

const KENNWORT: &str = "ein ganzer Satz, den ich mir merken kann";
const KLARTEXT: &[u8] = b"Baureihe 01 1102, Marklin 39004, gekauft 1998 in Goppingen";

/// Der Rundlauf: was hineingeht, kommt heraus.
#[test]
fn was_verschlossen_wurde_kommt_unveraendert_zurueck() {
    let verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();

    assert!(
        verschlossen.starts_with(tresor::KENNUNG),
        "Ohne die Kennung weiß die Anwendung vor dem Fragen nicht, ob sie \
         fragen muss — der Nutzer bekäme „keine gültige Sicherung“ für eine \
         Datei, die vollkommen in Ordnung ist"
    );
    assert!(
        verschlossen.len() > KOPF_LAENGE,
        "Kopf und Geheimtext, nicht nur der Kopf: {} Byte",
        verschlossen.len()
    );
    assert!(
        !verschlossen
            .windows(KLARTEXT.len())
            .any(|fenster| fenster == KLARTEXT),
        "Der Klartext steht wörtlich in der verschlossenen Datei"
    );

    assert_eq!(tresor::oeffnen(&verschlossen, KENNWORT).unwrap(), KLARTEXT);
}

/// **Der Test, den kein Rundlauf ersetzt.**
///
/// Eine Nonce, die sich wiederholt, bricht AES-GCM vollständig: aus zwei
/// Geheimtexten unter derselben Nonce lässt sich der Schlüsselstrom
/// herausrechnen, und die Beglaubigung ist damit fälschbar. Ein Rundlauftest
/// merkt davon nichts — beide Dateien gehen auf, beide liefern den richtigen
/// Klartext.
///
/// Geprüft wird deshalb dreierlei: dass die Dateien insgesamt verschieden
/// sind, dass Salz **und** Nonce sich unterscheiden (nicht nur eines von
/// beidem, was ein `[0u8; 12]` schon erfüllte), und dass beide trotzdem
/// aufgehen.
#[test]
fn zwei_verschluesselungen_desselben_texts_sehen_verschieden_aus() {
    let erste = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();
    let zweite = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();

    assert_ne!(
        erste, zweite,
        "Zweimal derselbe Klartext mit demselben Kennwort ergibt dieselbe \
         Datei — dann ist etwas fest, was zufällig sein muss"
    );

    let salz = |datei: &[u8]| datei[SALZ_BEGINN..NONCE_BEGINN].to_vec();
    let nonce = |datei: &[u8]| datei[NONCE_BEGINN..KOPF_LAENGE].to_vec();

    assert_ne!(
        nonce(&erste),
        nonce(&zweite),
        "Dieselbe Nonce zweimal. Das bricht AES-GCM vollständig, und kein \
         Rundlauftest fällt darüber"
    );
    assert_ne!(
        salz(&erste),
        salz(&zweite),
        "Dasselbe Salz zweimal — dann trifft eine vorberechnete Tabelle beide \
         Dateien auf einmal"
    );
    assert_ne!(
        salz(&erste),
        nonce(&erste),
        "Salz und Nonce stammen aus demselben Aufruf — dann füllt sie \
         derselbe Puffer, und der Zufall ist die Hälfte wert"
    );

    // Und beide gehen auf: der Zufall darf nicht auf Kosten des Rundlaufs gehen.
    assert_eq!(tresor::oeffnen(&erste, KENNWORT).unwrap(), KLARTEXT);
    assert_eq!(tresor::oeffnen(&zweite, KENNWORT).unwrap(), KLARTEXT);
}

/// Ein falsches Kennwort öffnet nichts — und sagt nur das.
#[test]
fn ein_falsches_kennwort_oeffnet_nichts() {
    let verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();

    let fehler = tresor::oeffnen(&verschlossen, "ein ganzer satz, den ich mir merken kann")
        .expect_err("Groß- und Kleinschreibung unterscheiden sich — das darf nicht aufgehen");

    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

/// Wer am Salz dreht, bekommt keinen Fehler beim Entschlüsseln, sondern beim
/// Prüfen.
///
/// Das Salz steht im Klaren da — es muss, sonst ließe sich der Schlüssel nicht
/// ableiten. Es geht aber als **zugehörige Daten** in die Beglaubigung ein.
/// Ohne das ließe sich es gegen eines tauschen, zu dem eine vorberechnete
/// Tabelle vorliegt.
#[test]
fn ein_verbogenes_salz_faellt_auf() {
    let mut verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();
    verschlossen[SALZ_BEGINN] ^= 0x01;

    let fehler = tresor::oeffnen(&verschlossen, KENNWORT)
        .expect_err("Ein verbogenes Salz muss auffallen, nicht durchgehen");
    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

/// Dasselbe für die Nonce.
///
/// Sie steckt zwar ohnehin in der Entschlüsselung — eine falsche Nonce liefert
/// Unsinn und die Beglaubigung schlägt fehl. Dass sie **zusätzlich** in den
/// zugehörigen Daten steht, ist die Zusage, die dieser Test hält.
#[test]
fn eine_verbogene_nonce_faellt_auf() {
    let mut verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();
    verschlossen[NONCE_BEGINN] ^= 0x01;

    let fehler = tresor::oeffnen(&verschlossen, KENNWORT)
        .expect_err("Eine verbogene Nonce muss auffallen, nicht durchgehen");
    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

/// Auch am Geheimtext selbst lässt sich nichts drehen.
///
/// Das ist der Grund, warum AES-**GCM** dasteht und nicht AES-CTR: was aus
/// einer Sicherung zurückkommt, ersetzt die ganze Sammlung. Ohne Beglaubigung
/// ließe sich gezielt ein Byte ändern, ohne dass es auffällt.
#[test]
fn ein_verbogener_geheimtext_faellt_auf() {
    let mut verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();
    verschlossen[KOPF_LAENGE] ^= 0x01;

    let fehler = tresor::oeffnen(&verschlossen, KENNWORT)
        .expect_err("Ein verbogener Geheimtext muss auffallen, nicht durchgehen");
    assert_eq!(fehler.code(), "EBV-BACK-0007");
}

/// Eine abgeschnittene Datei — an drei Stellen.
///
/// Der halb übertragene Stick, die abgebrochene Wolke. Alle drei müssen einen
/// Fehler geben und keinen Absturz: `oeffnen` greift mit festen Grenzen in die
/// Datei, und eine zu kurze Datei ist genau der Fall, in dem eine Indizierung
/// ohne Prüfung das Programm beendet.
#[test]
fn eine_abgeschnittene_datei_faellt_auf() {
    let verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();

    for laenge in [
        0,
        KENNUNG_LAENGE,
        // Mitten im Kopf.
        NONCE_BEGINN,
        // Genau der Kopf, kein Geheimtext.
        KOPF_LAENGE,
        // Kopf plus ein Byte — zu wenig für die Beglaubigung.
        KOPF_LAENGE + 1,
        // Alles bis auf das letzte Byte der Beglaubigung.
        verschlossen.len() - 1,
    ] {
        let Err(fehler) = tresor::oeffnen(&verschlossen[..laenge], KENNWORT) else {
            panic!("Eine abgeschnittene Datei darf nicht aufgehen: {laenge} Byte");
        };
        assert_eq!(
            fehler.code(),
            "EBV-BACK-0007",
            "Bei {laenge} Byte kam ein anderer Fehler"
        );
    }
}

/// Die Erkennung, für alle drei Fälle.
///
/// Sie ist der Grund, warum die Anwendung **vor** dem Fragen weiß, ob sie
/// fragen muss. Die drei Fälle sind: eine verschlossene Sicherung, eine
/// gewöhnliche SQLite-Datei — und etwas, das weder das eine noch das andere
/// ist.
#[test]
fn ist_verschluesselt_unterscheidet_die_drei_faelle() {
    let verschlossen = tresor::verschliessen(KLARTEXT, KENNWORT).unwrap();
    assert!(
        tresor::ist_verschluesselt(&verschlossen),
        "Eine verschlossene Sicherung wird nicht als solche erkannt"
    );

    // Eine gewöhnliche Sammlung: der Kopf, mit dem jede SQLite-Datei beginnt.
    let sqlite = b"SQLite format 3\0".to_vec();
    assert!(
        !tresor::ist_verschluesselt(&sqlite),
        "Eine gewöhnliche Sammlung gilt als verschlossen — dann fragt die \
         Anwendung nach einem Kennwort, das es nicht gibt"
    );

    // Und weder noch: ein ZIP, ein leeres Blatt, ein Anfang, der wie die
    // Kennung aussieht und es nicht ist.
    for weder_noch in [
        &b"PK\x03\x04"[..],
        &b""[..],
        &b"EBVSAFE"[..],
        &b"EBVSAFE0"[..],
        &b"ebvsafe1"[..],
    ] {
        assert!(
            !tresor::ist_verschluesselt(weder_noch),
            "{weder_noch:?} gilt als verschlossene Sicherung"
        );
    }
}

/// Ein Kennwort, das keines ist, wird abgewiesen.
///
/// Sonst entstünde eine Datei, die aussieht wie geschützt und es nicht ist.
/// Eine **Mindestlänge** steht dort mit Absicht nicht — deshalb prüft der
/// zweite Teil, dass ein kurzes Kennwort durchgeht.
#[test]
fn ein_kennwort_aus_lauter_leerzeichen_wird_abgewiesen() {
    for keines in ["", " ", "\t", "\n", "   \t \n "] {
        let Err(fehler) = tresor::verschliessen(KLARTEXT, keines) else {
            panic!("Ein Kennwort aus Leerzeichen ist keines: {keines:?}");
        };
        assert_eq!(
            fehler.code(),
            "EBV-BACK-0008",
            "Für {keines:?} kam ein anderer Fehler"
        );
    }

    // Kurz ist erlaubt: eine Regel, die „zu kurz“ sagt, erzieht zu
    // „Passwort1!“ statt zu einem langen Satz.
    let kurz = tresor::verschliessen(KLARTEXT, "x").unwrap();
    assert_eq!(tresor::oeffnen(&kurz, "x").unwrap(), KLARTEXT);

    // Und ein Kennwort mit Leerzeichen an den Rändern bleibt, wie es ist:
    // `pruefe_kennwort` prüft mit `trim`, gibt aber das Original zurück.
    let mit_raendern = tresor::verschliessen(KLARTEXT, " Rand ").unwrap();
    assert_eq!(tresor::oeffnen(&mit_raendern, " Rand ").unwrap(), KLARTEXT);
    assert!(
        tresor::oeffnen(&mit_raendern, "Rand").is_err(),
        "Das Kennwort wurde beim Verschließen beschnitten — dann öffnet auch \
         die beschnittene Fassung, und der Nutzer hat weniger, als er dachte"
    );
}

/// Ein leerer Klartext ist zulässig und kommt als leerer Klartext zurück.
///
/// Der Randfall, an dem eine Längenrechnung sich verrät: `oeffnen` weist alles
/// ab, was nicht **länger** als der Kopf ist. Eine leere Nutzlast ergibt
/// Kopf plus Beglaubigung — also länger, und damit gültig.
#[test]
fn auch_ein_leerer_klartext_laeuft_rund() {
    let verschlossen = tresor::verschliessen(b"", KENNWORT).unwrap();
    assert!(tresor::oeffnen(&verschlossen, KENNWORT).unwrap().is_empty());
}
