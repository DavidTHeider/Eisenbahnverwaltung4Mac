//! Der zweite Faktor für ein Profil (#362).
//!
//! Zeitbasierte Einmalkennwörter nach RFC 6238, wie sie die gängigen
//! Authenticator-Apps sprechen: sechs Stellen, dreißig Sekunden, HMAC-SHA1.
//!
//! **Was ein zweiter Faktor hier leistet — und was nicht.** Er steht vor einer
//! Datei auf derselben Platte. Wer sie im Finder öffnet, hat die Sammlung,
//! ganz gleich, was dieser Dienst sagt. Sein Nutzen ist der Fall dazwischen:
//! ein Rechner, an dem mehrere Menschen sitzen und der nicht abgemeldet ist.
//! Für alles darüber braucht es Verschlüsselung (#374) — und dieser Dienst ist
//! so gebaut, dass das Geheimnis später in die Schlüsselableitung eingehen kann.
//!
//! **Wiederherstellungscodes sind Pflicht, nicht Kür.** Der Zielnutzer ist ein
//! nichttechnischer Anwender. Ein verlorenes Telefon darf nicht heißen, dass
//! eine über Jahre gepflegte Sammlung verloren ist.

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::error::{catalog, AppError};

/// Wie lang ein Zeitfenster ist. Dreißig Sekunden, wie in RFC 6238 empfohlen.
const FENSTER: u64 = 30;

/// Wie viele Stellen ein Code hat.
const STELLEN: u32 = 6;

/// Wie viele Fenster vor und nach dem aktuellen noch gelten.
///
/// Eines in jede Richtung. Die Uhr des Telefons und die des Rechners gehen
/// selten gleich; weiter zu verzeihen hieße, einen abgelesenen Code minutenlang
/// gültig zu lassen.
const TOLERANZ: i64 = 1;

/// Wie viele Wiederherstellungscodes es gibt.
const WIEDERHERSTELLUNGSCODES: usize = 10;

/// Das Alphabet der Wiederherstellungscodes.
///
/// Ohne `0`, `o`, `1`, `l` und `i`: sie werden ausgedruckt und von Papier
/// abgetippt, und was sich verwechseln lässt, kostet einen Fehlversuch.
const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

/// Ein Geheimnis samt allem, was daraus folgt.
#[derive(Clone)]
pub struct Totp {
    geheimnis: Vec<u8>,
}

impl std::fmt::Debug for Totp {
    /// Ohne das Geheimnis.
    ///
    /// `Debug` landet im Log, und docs/Architektur.md verbietet Nutzerdaten dort. Ein
    /// TOTP-Geheimnis ist schlimmer als Nutzerdaten: wer es hat, erzeugt jeden
    /// künftigen Code selbst.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Totp").field("geheimnis", &"…").finish()
    }
}

impl Totp {
    /// Ein frisches Geheimnis vom Zufallsgeber des Betriebssystems.
    ///
    /// Zwanzig Bytes — das ist, was RFC 4226 für HMAC-SHA1 empfiehlt, und was
    /// die Authenticator-Apps erwarten.
    pub fn neu() -> Result<Self, AppError> {
        let mut geheimnis = vec![0_u8; 20];
        // Ein Fehlschlag des Zufallsgebers ist kein Fall, den man abfangen und
        // durch etwas Schwächeres ersetzen darf. `getrandom` scheitert nur,
        // wenn das Betriebssystem keinen Zufall liefert — dann ist die
        // Anwendung nicht das Problem.
        // **Abbrechen statt schwächer werden** (#362). Der erste
        // Anlauf mischte bei einem Fehlschlag Uhrzeit, Prozesskennung und eine
        // Zeigeradresse — Werte, die ein Beobachter auf demselben Rechner
        // größtenteils kennt. Dann meldete die Anwendung einen eingerichteten
        // Schutz mit einem Geheimnis, das sich nachrechnen lässt. Für eine
        // Identität ist der Abbruch sicherer als eine unbemerkt schwache.
        fuelle_zufaellig(&mut geheimnis)?;
        Ok(Self { geheimnis })
    }

    /// Ein Geheimnis, das schon besteht — als **Rohbytes**.
    pub fn aus_geheimnis(geheimnis: Vec<u8>) -> Self {
        Self { geheimnis }
    }

    /// Ein Geheimnis aus seiner Base32-Darstellung.
    ///
    /// Der Weg, den jeder Aufrufer außerhalb dieses Moduls nimmt. `aus_geheimnis`
    /// mit einer Base32-**Zeichenkette** zu füttern ergibt einen Erzeuger, der
    /// gültige Codes liefert — nur die falschen. Ein zweiter Faktor, der still
    /// nicht funktioniert, ist schlimmer als keiner, und diese Verwechslung ist
    /// mir beim Bauen selbst unterlaufen.
    pub fn aus_base32(text: &str) -> Option<Self> {
        entbase32(text).map(Self::aus_geheimnis)
    }

    /// Das Geheimnis in Base32, wie `otpauth://` es verlangt.
    ///
    /// **Ohne Füllzeichen.** Ein `=` in der Adresse bricht manche
    /// Authenticator-Apps, und bei zwanzig Bytes entsteht ohnehin keines.
    pub fn base32(&self) -> String {
        base32(&self.geheimnis)
    }

    /// Die Adresse für den QR-Code der Authenticator-App.
    ///
    /// Der Profilname steht darin, weil in der App drei Konten nebeneinander
    /// stehen können und „Konto" dem Nutzer nichts sagt. Der Anbietername steht
    /// als `issuer` daneben; die Apps zeigen dann „Eisenbahnverwaltung (Vater)".
    ///
    /// **So kurz wie möglich.** `algorithm=SHA1`, `digits=6` und `period=30`
    /// sind genau die Vorgabewerte der Norm und stehen deshalb nicht darin —
    /// mit ihnen wäre die Adresse 143 Zeichen lang und passte in keinen
    /// QR-Code, den dieses Programm zeichnen kann (#362). Ohne sie sind es
    /// rund neunzig, und Fassung 5 fasst 106.
    pub fn otpauth(&self, profil: &str) -> String {
        format!(
            "otpauth://totp/{}?secret={}&issuer=Eisenbahnverwaltung",
            prozent(profil),
            self.base32()
        )
    }

    /// Der Code, der zu diesem Zeitpunkt gehört.
    pub fn code_zum_zeitpunkt(&self, sekunden: u64) -> String {
        self.code_im_fenster(sekunden / FENSTER)
    }

    /// Ob ein eingegebener Code stimmt — und zu welchem Fenster er gehörte.
    ///
    /// Das Fenster kommt mit zurück, damit der Aufrufer es sich merken kann:
    /// derselbe Code darf kein zweites Mal gelten. Ein abgelesener Code wäre
    /// sonst dreißig Sekunden lang ein Nachschlüssel.
    pub fn stimmt(&self, eingabe: &str, jetzt: u64) -> Option<u64> {
        let getippt: String = eingabe.chars().filter(|c| c.is_ascii_digit()).collect();
        if getippt.len() != STELLEN as usize {
            return None;
        }

        let aktuell = jetzt / FENSTER;
        for versatz in -TOLERANZ..=TOLERANZ {
            let fenster = aktuell.checked_add_signed(versatz)?;
            // Zeichenweise gleich lang und ohne frühen Ausstieg: eine
            // Zeitschranke im Vergleich verrät sonst Stelle für Stelle, wie
            // weit man richtig lag.
            if gleich_ohne_zeitverrat(self.code_im_fenster(fenster).as_bytes(), getippt.as_bytes())
            {
                return Some(fenster);
            }
        }
        None
    }

    /// HOTP über die Fensternummer — das ist TOTP (RFC 6238 § 4).
    fn code_im_fenster(&self, fenster: u64) -> String {
        type HmacSha1 = Hmac<Sha1>;
        // `new_from_slice` scheitert nur bei einer Schlüssellänge, die HMAC
        // nicht annimmt — und HMAC nimmt jede an.
        let Ok(mut mac) = HmacSha1::new_from_slice(&self.geheimnis) else {
            return "000000".to_owned();
        };
        mac.update(&fenster.to_be_bytes());
        let summe = mac.finalize().into_bytes();

        // Dynamische Kürzung nach RFC 4226 § 5.3. Ohne Indizierung: HMAC-SHA1
        // liefert immer zwanzig Bytes, aber „immer" ist eine Zusage über den
        // heutigen Code, keine des Typs (docs/Architektur.md verbietet `unwrap` hier).
        let Some(letztes) = summe.last() else {
            return "000000".to_owned();
        };
        let versatz = usize::from(letztes & 0x0f);
        let Some(vier) = summe.get(versatz..versatz + 4) else {
            return "000000".to_owned();
        };
        let wert = vier
            .iter()
            .fold(0_u32, |wert, byte| (wert << 8) | u32::from(*byte))
            & 0x7fff_ffff;

        let modul = 10_u32.pow(STELLEN);
        format!("{:0width$}", wert % modul, width = STELLEN as usize)
    }
}

/// Zehn frische Wiederherstellungscodes.
///
/// In der Gestalt `abcd-efgh`: zwei Silben mit Bindestrich lassen sich vom
/// Papier abtippen, ohne die Stelle zu verlieren.
pub fn neue_wiederherstellungscodes() -> Result<Vec<String>, AppError> {
    (0..WIEDERHERSTELLUNGSCODES).map(|_| ein_code()).collect()
}

/// Füllt einen Puffer mit Zufall des Betriebssystems — oder bricht ab.
///
/// Öffentlich, weil die Schnittstelle (#375) ihr Kennwort aus derselben Quelle
/// zieht und nach derselben Regel: **abbrechen statt schwächer werden**.
pub fn fuelle_zufaellig(ziel: &mut [u8]) -> Result<(), AppError> {
    getrandom::fill(ziel).map_err(|_| kein_zufall())
}

/// Der Fehler, wenn das Betriebssystem keinen Zufall liefert.
///
/// Ein seltener Fall — und einer, in dem Weitermachen schlimmer ist als
/// Aufhören: ein vorhersagbares Geheimnis sieht aus wie Schutz und ist keiner.
pub fn kein_zufall() -> AppError {
    AppError::new(&catalog::APP_UNEXPECTED)
        .with_reason_en(
            "Der Zufallsgeber Ihres Systems hat nicht geantwortet. Der zweite Faktor wurde nicht eingerichtet.",
            "Your system's random generator did not answer. The second factor was not set up.",
        )
        .with_detail("mfa_no_randomness")
}

fn ein_code() -> Result<String, AppError> {
    /// Wie viele Zeichen ein Code hat, ohne den Bindestrich.
    const LAENGE: usize = 8;

    let mut zeichen = String::with_capacity(LAENGE + 1);
    while zeichen.len() < LAENGE {
        // Ein Vorrat auf einmal statt Byte für Byte: der Zufallsgeber wird so
        // einmal gefragt und nicht acht- bis zwölfmal.
        let mut vorrat = [0_u8; 16];
        // Wie bei `Totp::neu`: abbrechen statt schwächer werden.
        fuelle_zufaellig(&mut vorrat)?;

        for byte in vorrat {
            if zeichen.len() >= LAENGE {
                break;
            }
            // **Verwerfen statt rechnen.** `byte % 31` bevorzugt die ersten
            // acht Zeichen des Alphabets, weil 256 durch 31 nicht aufgeht —
            // gemessen fünfzehn Prozent zu oft. Ein Alphabet, das nicht
            // gleichmäßig genutzt wird, hat weniger Entropie, als es aussieht,
            // und bei einem Code, der eine Sammlung öffnet, zählt jedes Bit.
            let grenze = 256 - (256 % ALPHABET.len());
            if usize::from(byte) >= grenze {
                continue;
            }
            if let Some(z) = ALPHABET.get(usize::from(byte) % ALPHABET.len()) {
                zeichen.push(char::from(*z));
            }
        }
    }

    let (vorne, hinten) = zeichen.split_at(LAENGE / 2);
    Ok(format!("{vorne}-{hinten}"))
}

/// Die Wiederherstellungscodes eines Profils, wie sie gespeichert werden.
///
/// **Als Streuwerte, nicht im Klartext.** Wer die Datei lesen kann, hat sonst
/// den zweiten Faktor in der Hand — und damit wäre er keiner.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wiederherstellung {
    /// Je ein SHA-256 über den Code, hexadezimal. Eingelöste fallen heraus.
    offen: Vec<String>,
}

impl Wiederherstellung {
    pub fn aus_codes(codes: &[String]) -> Self {
        Self {
            offen: codes.iter().map(|code| streuwert(code)).collect(),
        }
    }

    /// Wie viele noch gelten.
    pub fn offen(&self) -> usize {
        self.offen.len()
    }

    /// Löst einen Code ein. Gibt `false` zurück, wenn er nicht (mehr) gilt.
    ///
    /// Ein eingelöster Code fällt heraus: er ist ein Einmalschlüssel, und ein
    /// Einmalschlüssel, der zweimal geht, ist ein Kennwort.
    pub fn loese_ein(&mut self, eingabe: &str) -> bool {
        let gesucht = streuwert(eingabe);
        // Zeitunabhängig, und **über alle** hinweg: ein Vergleich mit frühem
        // Ausstieg verriete sonst, wie weit ein geratener Code richtig lag, und
        // ein `retain`, das beim ersten Treffer aufhört, wie weit vorn er stand
        // (#362).
        let mut treffer = false;
        for vorhanden in &self.offen {
            treffer |= gleich_ohne_zeitverrat(vorhanden.as_bytes(), gesucht.as_bytes());
        }
        if treffer {
            self.offen.retain(|vorhanden| {
                !gleich_ohne_zeitverrat(vorhanden.as_bytes(), gesucht.as_bytes())
            });
        }
        treffer
    }
}

/// Der Streuwert eines Codes, hexadezimal.
///
/// Ohne Salz, und das ist hier richtig: ein Wiederherstellungscode hat vierzig
/// Bit Zufall aus einem Alphabet von einunddreißig Zeichen. Gegen ein
/// Wörterbuch schützt Salz; gegen Raten schützt Länge, und die ist da.
fn streuwert(code: &str) -> String {
    let sauber: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let summe = Sha256::digest(sauber.as_bytes());
    summe.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Vergleicht zwei Byte-Folgen ohne frühen Ausstieg.
fn gleich_ohne_zeitverrat(links: &[u8], rechts: &[u8]) -> bool {
    if links.len() != rechts.len() {
        return false;
    }
    let mut unterschied = 0_u8;
    for (a, b) in links.iter().zip(rechts) {
        unterschied |= a ^ b;
    }
    unterschied == 0
}

/// Base32 nach RFC 4648, ohne Füllzeichen.
fn base32(bytes: &[u8]) -> String {
    const ZEICHEN: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut raus = String::new();
    let mut puffer = 0_u32;
    let mut bits = 0_u32;

    for byte in bytes {
        puffer = (puffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let stelle = ((puffer >> bits) & 0x1f) as usize;
            if let Some(zeichen) = ZEICHEN.get(stelle) {
                raus.push(char::from(*zeichen));
            }
        }
    }
    if bits > 0 {
        let stelle = ((puffer << (5 - bits)) & 0x1f) as usize;
        if let Some(zeichen) = ZEICHEN.get(stelle) {
            raus.push(char::from(*zeichen));
        }
    }
    raus
}

/// Prozentkodierung für alles, was in einer Adresse nicht unverändert stehen darf.
fn prozent(text: &str) -> String {
    let mut raus = String::new();
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                raus.push(char::from(*byte));
            }
            _ => raus.push_str(&format!("%{byte:02X}")),
        }
    }
    raus
}

/// Der Fehler, wenn ein Code nicht stimmt.
pub fn code_falsch() -> AppError {
    AppError::new(&catalog::MFA_CODE_WRONG).with_detail("mfa_code_wrong")
}

/// Der Fehler, wenn zu oft hintereinander danebengetippt wurde.
pub fn zu_viele_versuche() -> AppError {
    AppError::new(&catalog::MFA_TOO_MANY_TRIES).with_detail("mfa_too_many_tries")
}

/// Die aktuelle Zeit in Sekunden seit 1970.
///
/// Als eigene Funktion, damit Tests denselben Weg gehen wie der Produktivcode
/// und nicht ihre eigene Uhr bauen.
pub fn jetzt() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dauer| dauer.as_secs())
        .unwrap_or_default()
}

/// Was ein Profil über seinen zweiten Faktor speichert.
///
/// **Im Ordner des Profils**, nicht in der Profilliste: die Liste steht im
/// Wurzelordner, den jedes Profil liest. Ein Geheimnis, das dort läge, wäre für
/// jedes andere Profil sichtbar — und damit keins.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MfaAblage {
    /// Das Geheimnis in Base32, wie es auch in der Authenticator-App steht.
    pub geheimnis: String,
    /// Die Wiederherstellungscodes als Streuwerte.
    pub wiederherstellung: Wiederherstellung,
    /// Das zuletzt angenommene Zeitfenster.
    ///
    /// Verhindert, dass derselbe Code ein zweites Mal gilt: ein abgelesener
    /// Code wäre sonst dreißig Sekunden lang ein Nachschlüssel.
    #[serde(default)]
    pub letztes_fenster: u64,
    /// Fehlversuche seit dem letzten Erfolg.
    #[serde(default)]
    pub fehlversuche: u32,
    /// Bis wann nicht weiter probiert werden darf (Sekunden seit 1970).
    #[serde(default)]
    pub gesperrt_bis: u64,
}

/// Wie viele Fehlversuche hintereinander die Bremse auslösen.
///
/// Sechs Stellen sind eine Million Möglichkeiten. Ohne Bremse probiert ein
/// Skript sie in Minuten durch.
pub const FEHLVERSUCHE_BIS_SPERRE: u32 = 5;

/// Wie lange die Bremse hält.
pub const SPERRE_SEKUNDEN: u64 = 60;

/// Das Geheimnis aus der Ablage.
pub fn totp_aus(ablage: &MfaAblage) -> Option<Totp> {
    Totp::aus_base32(&ablage.geheimnis)
}

/// Base32 zurück in Bytes. `None`, wenn etwas darin nicht dazugehört.
fn entbase32(text: &str) -> Option<Vec<u8>> {
    const ZEICHEN: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let sauber = text.trim().trim_end_matches('=');
    if sauber.is_empty() {
        return None;
    }

    let mut raus = Vec::new();
    let mut puffer = 0_u32;
    let mut bits = 0_u32;

    for zeichen in sauber.chars() {
        let gross = zeichen.to_ascii_uppercase() as u8;
        let stelle = ZEICHEN.iter().position(|z| *z == gross)? as u32;
        puffer = (puffer << 5) | stelle;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            raus.push(((puffer >> bits) & 0xff) as u8);
        }
    }

    // **Kanonisch, nicht nur lesbar** (#362). Ohne diese beiden
    // Prüfungen ergäben `"AA"` und `"AB"` dasselbe Byte, und `"A"` wäre ein
    // gültiges leeres Geheimnis. RFC 4648 § 3.5 nennt genau das: mehrere Texte
    // für dieselben Bytes. Bei einem Geheimnis heißt das, dass zwei Eingaben
    // denselben zweiten Faktor ergeben — und eine davon hat der Nutzer nie
    // gesehen.
    if bits >= 5 {
        return None; // eine ganze Gruppe übrig: keine gültige Länge
    }
    if bits > 0 && (puffer & ((1 << bits) - 1)) != 0 {
        return None; // Füllbits, die nicht null sind
    }
    Some(raus)
}
