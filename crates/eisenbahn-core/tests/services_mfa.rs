//! Der zweite Faktor für ein Profil (#362).
//!
//! **Gegen die Norm geprüft, nicht gegen sich selbst.** RFC 6238 nennt in
//! Anhang B eine Tabelle von Zeitpunkten und den Codes, die dazu gehören. Ein
//! Erzeuger, der nur gegen seinen eigenen Prüfer läuft, beweist, dass er zu
//! sich passt — nicht, dass eine Authenticator-App ihn lesen kann.
//!
//! Die Herkunft jedes Vektors steht am Test. Ein Vektor ohne nachprüfbare
//! Quelle ist eine zweite Behauptung, keine Prüfung (#332).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::services::mfa::{self, Totp};

/// Das Geheimnis aus RFC 6238, Anhang B: die ASCII-Zeichen „12345678901234567890“.
///
/// <https://www.rfc-editor.org/rfc/rfc6238#appendix-B>
const RFC_GEHEIMNIS: &[u8] = b"12345678901234567890";

// --- Die Testvektoren der Norm ----------------------------------------------

#[test]
fn erzeugt_die_codes_aus_anhang_b_der_norm() {
    // RFC 6238, Anhang B. Die Tabelle dort nennt achtstellige Codes; diese
    // Anwendung zeigt sechs, also die letzten sechs Stellen — so rechnet die
    // Norm, und so zeigen es die Authenticator-Apps.
    //
    // Zeitpunkt (Sekunden seit 1970) → achtstellig laut Norm → daraus sechs
    let vektoren: &[(u64, &str)] = &[
        (59, "94287082"),
        (1_111_111_109, "07081804"),
        (1_111_111_111, "14050471"),
        (1_234_567_890, "89005924"),
        (2_000_000_000, "69279037"),
        (20_000_000_000, "65353130"),
    ];

    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    for (zeitpunkt, achtstellig) in vektoren {
        let erwartet = &achtstellig[achtstellig.len() - 6..];
        assert_eq!(
            totp.code_zum_zeitpunkt(*zeitpunkt),
            erwartet,
            "RFC 6238 Anhang B, Zeitpunkt {zeitpunkt}"
        );
    }
}

// --- Wie ein Code angenommen wird -------------------------------------------

#[test]
fn nimmt_den_code_des_aktuellen_zeitfensters_an() {
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    let jetzt = 1_111_111_111;

    assert!(totp
        .stimmt(&totp.code_zum_zeitpunkt(jetzt), jetzt)
        .is_some());
}

#[test]
fn verzeiht_eine_halbe_minute_in_beide_richtungen() {
    // Die Uhr des Telefons und die des Rechners gehen selten gleich. Ein
    // Fenster vor und eines nach dem aktuellen ist das, was die Norm empfiehlt
    // und was jede Authenticator-App voraussetzt.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    let jetzt = 1_111_111_111;

    for versatz in [-30_i64, 0, 30] {
        let damals = (jetzt as i64 + versatz) as u64;
        assert!(
            totp.stimmt(&totp.code_zum_zeitpunkt(damals), jetzt)
                .is_some(),
            "Versatz {versatz} Sekunden wurde abgelehnt"
        );
    }
}

#[test]
fn lehnt_einen_code_von_vor_zwei_minuten_ab() {
    // Weiter als ein Fenster zu verzeihen hieße, einen abgelesenen Code
    // minutenlang gültig zu lassen.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    let jetzt = 1_111_111_111;

    assert!(totp
        .stimmt(&totp.code_zum_zeitpunkt(jetzt - 120), jetzt)
        .is_none());
}

#[test]
fn lehnt_unsinn_ab_ohne_zu_stolpern() {
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    let jetzt = 1_111_111_111;

    for unsinn in ["", "abcdef", "12345", "1234567", "  ", "٣٤٥٦٧٨"] {
        assert!(
            totp.stimmt(unsinn, jetzt).is_none(),
            "„{unsinn}“ wurde angenommen"
        );
    }
}

#[test]
fn nimmt_einen_code_mit_leerzeichen_an() {
    // Authenticator-Apps zeigen „140 504". Wer das abtippt, tippt es mit Lücke.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());
    let jetzt = 1_111_111_111;
    let code = totp.code_zum_zeitpunkt(jetzt);

    let mit_luecke = format!("{} {}", &code[..3], &code[3..]);
    assert!(totp.stimmt(&mit_luecke, jetzt).is_some());
}

// --- Was in die Authenticator-App wandert -----------------------------------

#[test]
fn das_geheimnis_steht_in_base32_ohne_fuellzeichen() {
    // So verlangt es `otpauth://`, und so lesen es die Apps. Ein Füllzeichen
    // `=` in der Adresse bricht manche von ihnen.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());

    let base32 = totp.base32();

    assert_eq!(base32, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    assert!(!base32.contains('='));
}

#[test]
fn die_adresse_nennt_anwendung_und_profil() {
    // Was in der App steht, wenn der Nutzer drei Konten darin hat. „Konto"
    // allein sagt ihm nichts.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());

    let adresse = totp.otpauth("Vater");

    assert!(adresse.starts_with("otpauth://totp/"), "{adresse}");
    assert!(adresse.contains("Eisenbahnverwaltung"), "{adresse}");
    assert!(adresse.contains("Vater"), "{adresse}");
    assert!(
        adresse.contains("secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"),
        "{adresse}"
    );
    // `algorithm`, `digits` und `period` stehen **nicht** darin: es sind genau
    // die Vorgabewerte der Norm, und mit ihnen passt die Adresse in keinen
    // QR-Code, den dieses Programm zeichnen kann.
    assert!(!adresse.contains("digits="), "{adresse}");
    assert!(!adresse.contains("period="), "{adresse}");
    assert!(
        adresse.len() <= 106,
        "Die Adresse ist {} Zeichen lang und passt damit in keinen QR-Code",
        adresse.len()
    );
}

#[test]
fn ein_profilname_mit_sonderzeichen_bricht_die_adresse_nicht() {
    // Ein `&` oder `?` im Namen dürfte die Adresse nicht zerteilen — sonst
    // läse die App einen halben Namen und ein erfundenes Feld.
    let totp = Totp::aus_geheimnis(RFC_GEHEIMNIS.to_vec());

    let adresse = totp.otpauth("Müllers Anlage & Co");

    let (pfad, abfrage) = adresse
        .split_once('?')
        .expect("Die Adresse hat keinen Abfrageteil");
    assert!(
        !pfad.contains(' ') && !pfad.contains('&') && !pfad.contains('?'),
        "Der Name ist nicht kodiert: {pfad}"
    );
    assert!(
        pfad.contains("M%C3%BCllers"),
        "Umlaut nicht als UTF-8 kodiert: {pfad}"
    );

    // Genau die fünf vorgesehenen Felder, nicht mehr: ein `&` aus dem Namen
    // hätte ein sechstes erfunden.
    let felder: Vec<&str> = abfrage
        .split('&')
        .map(|feld| feld.split('=').next().unwrap_or(""))
        .collect();
    assert_eq!(
        felder,
        vec!["secret", "issuer"],
        "Die Abfrage hat andere Felder als vorgesehen: {abfrage}"
    );
}

// --- Ein neues Geheimnis ----------------------------------------------------

#[test]
fn ein_frisches_geheimnis_ist_lang_genug_und_jedes_mal_ein_anderes() {
    // Zwanzig Bytes sind das, was RFC 4226 für HMAC-SHA1 empfiehlt.
    let eins = Totp::neu().unwrap();
    let zwei = Totp::neu().unwrap();

    assert_eq!(eins.base32().len(), 32, "160 Bit ergeben 32 Base32-Zeichen");
    assert_ne!(
        eins.base32(),
        zwei.base32(),
        "Zwei Geheimnisse sind gleich — der Zufall taugt nicht"
    );
}

// --- Wiederherstellungscodes ------------------------------------------------

#[test]
fn es_gibt_wiederherstellungscodes_und_jeder_gilt_genau_einmal() {
    // Der Zielnutzer ist ein nichttechnischer Anwender. Ein verlorenes Telefon
    // darf nicht heißen, dass eine über Jahre gepflegte Sammlung verloren ist.
    let codes = mfa::neue_wiederherstellungscodes().unwrap();
    assert_eq!(codes.len(), 10);

    let mut vorrat = mfa::Wiederherstellung::aus_codes(&codes);
    let einer = codes[3].clone();

    assert!(vorrat.loese_ein(&einer), "Der Code wurde nicht angenommen");
    assert!(
        !vorrat.loese_ein(&einer),
        "Derselbe Code galt ein zweites Mal"
    );
    assert_eq!(vorrat.offen(), 9);
}

#[test]
fn ein_wiederherstellungscode_steht_nirgends_im_klartext() {
    // Wer die Datei lesen kann, hat sonst den zweiten Faktor in der Hand.
    let codes = mfa::neue_wiederherstellungscodes().unwrap();
    let vorrat = mfa::Wiederherstellung::aus_codes(&codes);

    let gespeichert = serde_json::to_string(&vorrat).unwrap();

    for code in &codes {
        assert!(
            !gespeichert.contains(code.as_str()),
            "Der Code „{code}“ steht im Klartext in der Datei"
        );
    }
}

#[test]
fn wiederherstellungscodes_sind_lesbar_abzutippen() {
    // Sie werden ausgedruckt und von Papier abgetippt. Was sich mit `0`, `O`,
    // `1`, `l` verwechseln lässt, kostet den Nutzer einen Fehlversuch.
    for code in mfa::neue_wiederherstellungscodes().unwrap() {
        assert!(
            code.chars()
                .all(|c| "abcdefghjkmnpqrstuvwxyz23456789-".contains(c)),
            "„{code}“ enthält Zeichen, die sich verwechseln lassen"
        );
    }
}

// --- Eigenschaften, nicht Beispiele -----------------------------------------

#[test]
fn base32_geht_in_beide_richtungen_fuer_jede_laenge() {
    // Eine Kodierung, die bei einer bestimmten Länge Bits verliert, fällt an
    // einem einzelnen Beispiel nicht auf — und macht genau dann einen zweiten
    // Faktor still wertlos, wenn jemand ein kürzeres Geheimnis mitbringt.
    for laenge in 1..=64_usize {
        let bytes: Vec<u8> = (0..laenge).map(|i| (i * 37 + 11) as u8).collect();
        let totp = Totp::aus_geheimnis(bytes.clone());
        let zurueck = Totp::aus_base32(&totp.base32())
            .unwrap_or_else(|| panic!("Länge {laenge} ließ sich nicht zurücklesen"));

        assert_eq!(
            zurueck.base32(),
            totp.base32(),
            "Länge {laenge} überlebt den Rundlauf nicht"
        );
    }
}

#[test]
fn base32_weist_zurueck_was_nicht_dazugehoert() {
    // Dazu die nicht kanonischen: `"A"` wäre ein leeres Geheimnis, `"AB"` und
    // `"AA"` ergäben dasselbe Byte (#362).
    for unsinn in [
        "ABC1",
        "abc0",
        "!!!",
        "GEZDGNBV8",
        "",
        "A",
        "AB",
        "ABCDEFGHI",
    ] {
        assert!(
            Totp::aus_base32(unsinn).is_none(),
            "„{unsinn}“ wurde angenommen"
        );
    }
}

#[test]
fn die_wiederherstellungscodes_nutzen_das_alphabet_gleichmaessig() {
    // `byte % 31` bevorzugt die ersten acht Zeichen: 256 geteilt durch 31 geht
    // nicht auf. Bei genug Codes fällt das auf — und ein Alphabet, das nicht
    // gleichmäßig genutzt wird, hat weniger Entropie als es aussieht.
    // Viertausend statt vierhundert. Der Grund steht in der Schranke darunter:
    // die Schwankung des Zufalls schrumpft mit der Wurzel der Probenzahl, die
    // Verzerrung durch Modulo nicht. Erst wenn genug Proben da sind, liegen
    // beide weit genug auseinander, dass eine Schranke die eine trifft, ohne
    // die andere zu streifen.
    let mut zaehler = std::collections::BTreeMap::new();
    for _ in 0..4_000 {
        for code in mfa::neue_wiederherstellungscodes().unwrap() {
            for zeichen in code.chars().filter(|c| *c != '-') {
                *zaehler.entry(zeichen).or_insert(0_u32) += 1;
            }
        }
    }

    let gesamt: u32 = zaehler.values().sum();
    let erwartet = f64::from(gesamt) / 31.0;
    let (haeufigstes, meiste) = zaehler
        .iter()
        .max_by_key(|(_, anzahl)| **anzahl)
        .map(|(z, a)| (*z, *a))
        .expect("kein Zeichen gezählt");

    // Die Schranke wird gerechnet, nicht geraten.
    //
    // Zuerst standen hier feste zehn Prozent. Das war bei vierhundert Runden
    // rund drei Standardabweichungen — und bei einunddreißig geprüften Zeichen
    // schlug der Test damit etwa jeden vierzigsten Lauf grundlos fehl. Ein
    // Sicherheitstest, der grundlos fehlschlägt, wird abgeschaltet statt
    // gelesen; das ist der eigentliche Schaden.
    //
    // Die Häufigkeit eines Zeichens ist binomialverteilt, ihre
    // Standardabweichung also `sqrt(n · p · (1 − p))`. Fünf davon lässt der
    // Test zu: bei dieser Probenzahl sind das etwa fünf Prozent, während die
    // Verzerrung durch Modulo bei rund zwölf läge. Der Abstand ist der Punkt.
    let anteil = 1.0 / 31.0;
    let streuung = (f64::from(gesamt) * anteil * (1.0 - anteil)).sqrt();
    let schranke = 5.0 * streuung;

    let abstand = (f64::from(meiste) - erwartet).abs();
    assert!(
        abstand < schranke,
        "„{haeufigstes}“ kommt {meiste}-mal vor, erwartet wären {erwartet:.0} — \
         das sind {:.1} Standardabweichungen, erlaubt sind 5. \
         Das Alphabet wird nicht gleichmäßig genutzt.",
        abstand / streuung
    );
    assert_eq!(zaehler.len(), 31, "Nicht jedes Zeichen kommt vor");
}
