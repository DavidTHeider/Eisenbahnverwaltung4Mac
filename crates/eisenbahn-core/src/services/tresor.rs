//! Verschlüsseln, was das Haus verlässt (#374).
//!
//! # Warum die Sicherung und nicht die Datenbank
//!
//! #374 nennt drei Stufen. Diese ist die erste, und zwar aus einem Grund, den
//! man sich klarmachen sollte, bevor man die zweite verlangt: **die Sicherung
//! ist das Einzige, was den Rechner verlässt.** Sie liegt auf einem Stick, in
//! einer Wolke, auf der Platte eines Bekannten. Datenbank und Bilder bleiben im
//! Datenordner, den das Betriebssystem für andere Konten sperrt (#104).
//!
//! Der kleinste Eingriff mit dem größten Gewinn.
//!
//! # Warum nicht SQLCipher
//!
//! Für die zweite Stufe — die verschlüsselte Datenbank — wäre
//! `rusqlite/bundled-sqlcipher` der naheliegende Griff. Er geht nicht:
//! SQLCipher rechnet mit OpenSSL, und `openssl-sys` steht auf der Verbotsliste
//! in `eisenbahn-app/tests/network.rs`.
//!
//! Diese Liste ist kein Geschmack. Sie sagt: nichts, was ausgeliefert wird,
//! darf hinausgreifen können, und eine TLS-Kiste im Abhängigkeitsbaum heißt,
//! dass etwas darin eine Verbindung aufbauen kann (Z-9). Zwei verbindliche
//! Regeln stoßen hier aufeinander, und das ist eine Entscheidung für den
//! Auftraggeber, keine, die man in einer Cargo-Zeile trifft. Sie ist als
//! eigenes Issue festgehalten.
//!
//! Für das, was hier geschieht, braucht es OpenSSL ohnehin nicht.
//!
//! # Wie
//!
//! **Das ganze Archiv, nicht die einzelnen Einträge.** Ein ZIP mit
//! verschlüsselten Einträgen verrät in seinem Verzeichnis weiterhin, wie die
//! Dateien heißen und wie groß sie sind. Bei einer Sammlung wäre allein das
//! schon eine Auskunft: wie viele Bilder jemand hat, wie viele Unterlagen, wie
//! groß seine Datenbank ist. Der Auftrag sagt ausdrücklich „auch keine
//! Dateinamen".
//!
//! **Argon2id** für die Schlüsselableitung, weil ein Mensch das Kennwort
//! ausdenkt und Menschen kurze Kennwörter ausdenken. Eine schnelle Ableitung
//! macht aus einem mittelmäßigen Kennwort ein durchprobierbares.
//!
//! **AES-256-GCM** für den Inhalt, weil es nicht nur verschlüsselt, sondern
//! **beglaubigt**. Ohne das ließe sich der Inhalt gezielt verändern, ohne dass
//! es auffällt — und was aus einer Sicherung zurückkommt, ersetzt die ganze
//! Sammlung.
//!
//! # Was das nicht kann
//!
//! Ein vergessenes Kennwort ist eine verlorene Sicherung. Es gibt keine
//! Hintertür, und es soll auch keine geben: eine, die dem Hersteller offensteht,
//! steht auch dem offen, der die Datei findet. Deshalb sagt der Dialog vor dem
//! Einschalten, was auf dem Spiel steht — und deshalb bleibt die
//! unverschlüsselte Sicherung die Voreinstellung.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;

use crate::error::{catalog, AppError};

/// Die Kennung am Anfang jeder verschlüsselten Sicherung.
///
/// Damit die Anwendung **vor** dem Fragen weiß, ob sie fragen muss. Ohne sie
/// bekäme der Nutzer „das ist keine gültige Sicherung" für eine Datei, die
/// vollkommen in Ordnung ist — nur eben verschlossen.
pub const KENNUNG: &[u8; 8] = b"EBVSAFE1";

const SALZ_LAENGE: usize = 16;
const NONCE_LAENGE: usize = 12;
const SCHLUESSEL_LAENGE: usize = 32;

/// Wie teuer die Ableitung ist.
///
/// Die Werte sind bewusst kräftig: das Ableiten geschieht **einmal** je
/// Sicherung, und eine halbe Sekunde beim Anlegen fällt niemandem auf, während
/// sie das Durchprobieren um denselben Faktor verteuert.
///
/// 64 MiB Speicher sind die eigentliche Schranke. Sie machen den Angriff mit
/// Grafikkarten teuer, wo bloße Rechenzeit billig ist.
const SPEICHER_KIB: u32 = 64 * 1024;
const DURCHGAENGE: u32 = 3;
const PARALLEL: u32 = 1;

/// Verschließt einen Klartext mit einem Kennwort.
///
/// Die Gestalt der Datei:
///
/// ```text
/// EBVSAFE1 | Salz (16) | Nonce (12) | Geheimtext samt Beglaubigung
/// ```
///
/// Kennung, Salz und Nonce stehen im Klaren da — sie müssen es, denn ohne sie
/// lässt sich nicht entschlüsseln, und sie verraten nichts. Sie gehen aber als
/// **zugehörige Daten** in die Beglaubigung ein: wer am Salz dreht, um eine
/// vorberechnete Tabelle zu treffen, bekommt keinen Fehler beim Entschlüsseln,
/// sondern beim Prüfen.
pub fn verschliessen(klartext: &[u8], kennwort: &str) -> Result<Vec<u8>, AppError> {
    let kennwort = pruefe_kennwort(kennwort)?;

    let mut salz = [0_u8; SALZ_LAENGE];
    let mut nonce = [0_u8; NONCE_LAENGE];
    crate::services::mfa::fuelle_zufaellig(&mut salz)?;
    crate::services::mfa::fuelle_zufaellig(&mut nonce)?;

    let schluessel = ableiten(kennwort.as_bytes(), &salz)?;
    let werkzeug = Aes256Gcm::new_from_slice(&schluessel).map_err(|_| krypto_fehlschlag())?;

    let mut kopf = Vec::with_capacity(KENNUNG.len() + SALZ_LAENGE + NONCE_LAENGE);
    kopf.extend_from_slice(KENNUNG);
    kopf.extend_from_slice(&salz);
    kopf.extend_from_slice(&nonce);

    let geheim = werkzeug
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: klartext,
                aad: &kopf,
            },
        )
        .map_err(|_| krypto_fehlschlag())?;

    let mut raus = kopf;
    raus.extend_from_slice(&geheim);
    Ok(raus)
}

/// Öffnet, was [`verschliessen`] geschrieben hat.
///
/// **Ein Fehler für alles**, was schiefgehen kann: falsches Kennwort,
/// verbogener Inhalt, abgeschnittene Datei. Von außen sieht das gleich aus, und
/// das ist Absicht — wer aus der Meldung ablesen könnte, dass das Kennwort
/// stimmte und nur ein Byte fehlt, wüsste mehr, als ihm zusteht. Für den
/// rechtmäßigen Besitzer ist der Rat derselbe: Kennwort prüfen, sonst eine
/// andere Sicherung nehmen.
pub fn oeffnen(datei: &[u8], kennwort: &str) -> Result<Vec<u8>, AppError> {
    let kopf_laenge = KENNUNG.len() + SALZ_LAENGE + NONCE_LAENGE;
    if datei.len() <= kopf_laenge || !ist_verschluesselt(datei) {
        return Err(nicht_zu_oeffnen());
    }

    let kopf = datei.get(..kopf_laenge).ok_or_else(nicht_zu_oeffnen)?;
    let salz = datei
        .get(KENNUNG.len()..KENNUNG.len() + SALZ_LAENGE)
        .ok_or_else(nicht_zu_oeffnen)?;
    let nonce: [u8; NONCE_LAENGE] = datei
        .get(KENNUNG.len() + SALZ_LAENGE..kopf_laenge)
        .and_then(|teil| teil.try_into().ok())
        .ok_or_else(nicht_zu_oeffnen)?;
    let geheim = datei.get(kopf_laenge..).ok_or_else(nicht_zu_oeffnen)?;

    let schluessel = ableiten(kennwort.as_bytes(), salz)?;
    let werkzeug = Aes256Gcm::new_from_slice(&schluessel).map_err(|_| nicht_zu_oeffnen())?;

    werkzeug
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: geheim,
                aad: kopf,
            },
        )
        .map_err(|_| nicht_zu_oeffnen())
}

/// Ob diese Datei verschlossen ist.
#[must_use]
pub fn ist_verschluesselt(datei: &[u8]) -> bool {
    datei.starts_with(KENNUNG)
}

/// Leitet den Schlüssel aus dem Kennwort ab.
fn ableiten(kennwort: &[u8], salz: &[u8]) -> Result<[u8; SCHLUESSEL_LAENGE], AppError> {
    let regeln = argon2::Params::new(SPEICHER_KIB, DURCHGAENGE, PARALLEL, Some(SCHLUESSEL_LAENGE))
        .map_err(|_| krypto_fehlschlag())?;
    let argon = Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, regeln);

    let mut schluessel = [0_u8; SCHLUESSEL_LAENGE];
    argon
        .hash_password_into(kennwort, salz, &mut schluessel)
        .map_err(|_| krypto_fehlschlag())?;
    Ok(schluessel)
}

/// Weist ein Kennwort ab, das keines ist.
///
/// Nur Leerzeichen — dabei entstünde eine Datei, die aussieht wie geschützt und
/// es nicht ist. Eine Mindestlänge steht hier **nicht**: eine Regel, die dem
/// Nutzer sagt, sein Kennwort sei zu kurz, erzieht ihn zu „Passwort1!" statt zu
/// einem langen Satz. Was ein gutes Kennwort ist, sagt der Dialog; was
/// unmöglich ist, sagt diese Zeile.
fn pruefe_kennwort(kennwort: &str) -> Result<&str, AppError> {
    if kennwort.trim().is_empty() {
        return Err(
            AppError::new(&catalog::BACKUP_PASSWORD_EMPTY).with_detail("backup_password_empty")
        );
    }
    Ok(kennwort)
}

fn nicht_zu_oeffnen() -> AppError {
    AppError::new(&catalog::BACKUP_PASSWORD_WRONG).with_detail("backup_open_failed")
}

fn krypto_fehlschlag() -> AppError {
    AppError::new(&catalog::BACKUP_PASSWORD_WRONG).with_detail("backup_crypto_failed")
}
