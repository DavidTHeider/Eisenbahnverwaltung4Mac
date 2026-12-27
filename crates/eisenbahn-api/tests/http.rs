//! Was über die Leitung geht — und was nicht (#375).
//!
//! `schnittstelle.rs` prüft die Zugangsregel für sich, ohne Steckdose. Hier
//! läuft der Server wirklich, und die Strecken klopfen mit einem echten Socket
//! an. Der Unterschied ist keine Förmlichkeit: eine Regel, die in der Funktion
//! stimmt, aber vor der Kopfzeilenauswertung nicht greift, sähe dort grün aus.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::TcpStream;

use eisenbahn_api::server::{Dienst, Umfang, Zugang};

/// Startet einen Server auf einem freien Port und gibt ihn samt Kennwort zurück.
///
/// Port 0 heißt „such dir einen": zwei Tests, die sich auf 4711 träfen, wären
/// wechselseitig flatterhaft, und ein flatterhafter Sicherheitstest wird
/// abgeschaltet statt repariert.
fn gestartet(umfang: Umfang) -> (Dienst, String, u16) {
    mit_sammlung(umfang, true)
}

/// Wie oben, aber die Sammlung lässt sich verweigern — so, wie ein noch
/// verschlossenes Profil sie verweigert.
fn mit_sammlung(umfang: Umfang, offen: bool) -> (Dienst, String, u16) {
    let verzeichnis = std::env::temp_dir().join(format!(
        "ebv-api-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&verzeichnis).unwrap();

    let mut zugang = Zugang::einschalten().unwrap();
    zugang.umfang = umfang;
    zugang.port = 0;
    let kennwort = zugang.token.clone();

    let ordner = verzeichnis.clone();
    let umgebung: eisenbahn_api::server::Umgebung = std::sync::Arc::new(move || {
        if !offen {
            return Err(eisenbahn_core::error::AppError::new(
                &eisenbahn_core::error::catalog::PROFILE_LOCKED,
            ));
        }
        let db = eisenbahn_core::db::Database::open(&ordner.join("eisenbahn.db"))
            .map(std::sync::Arc::new)?;
        Ok(eisenbahn_api::Kontext {
            db,
            data_dir: ordner.clone(),
        })
    });

    let dienst = Dienst::starten(zugang, umgebung).expect("der Dienst muss starten");
    let port = dienst.port();
    (dienst, kennwort, port)
}

/// Schickt eine rohe Anfrage und gibt die rohe Antwort zurück.
///
/// Von Hand und nicht über eine Klientenkiste: die Strecken müssen auch das
/// schicken können, was keine anständige Kiste schickte.
fn roh(port: u16, anfrage: &str) -> String {
    let mut draht = TcpStream::connect(("127.0.0.1", port)).expect("verbinden");
    draht
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    draht.write_all(anfrage.as_bytes()).unwrap();
    draht.flush().unwrap();

    let mut antwort = Vec::new();
    let _ = draht.read_to_end(&mut antwort);
    String::from_utf8_lossy(&antwort).into_owned()
}

fn aufruf(port: u16, kennwort: Option<&str>, rumpf: &str) -> String {
    let kopf = kennwort.map_or(String::new(), |k| format!("Authorization: Bearer {k}\r\n"));
    roh(
        port,
        &format!(
            "POST /aufruf HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
             {kopf}Content-Length: {}\r\nConnection: close\r\n\r\n{rumpf}",
            rumpf.len()
        ),
    )
}

fn status(antwort: &str) -> u16 {
    antwort
        .split_whitespace()
        .nth(1)
        .and_then(|z| z.parse().ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Wo er lauscht
// ---------------------------------------------------------------------------

#[test]
fn er_lauscht_nur_auf_dem_eigenen_rechner() {
    let (dienst, _kennwort, port) = gestartet(Umfang::NurLesen);

    // Über die Rückkopplung erreichbar.
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());

    // Und die Adresse, an die gebunden wurde, ist auch die. Der Test darauf
    // steht hier und nicht nur als Zeichenkettenvergleich im Quelltext: eine
    // Konstante sagt, was gemeint war, ein gebundener Socket, was geschah.
    assert_eq!(dienst.adresse().ip().to_string(), "127.0.0.1");
    assert!(!dienst.adresse().ip().is_unspecified());
}

// ---------------------------------------------------------------------------
// Das Kennwort
// ---------------------------------------------------------------------------

#[test]
fn ohne_kennwort_kommt_nichts_zurueck() {
    let (_dienst, _kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = aufruf(port, None, r#"{"befehl":"app_info","argumente":{}}"#);
    assert_eq!(status(&antwort), 401);
}

#[test]
fn ein_falsches_kennwort_reicht_nicht() {
    let (_dienst, _kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = aufruf(
        port,
        Some("hoffentlichnichtdasrichtigekennwort00"),
        r#"{"befehl":"app_info","argumente":{}}"#,
    );
    assert_eq!(status(&antwort), 401);
}

#[test]
fn das_kennwort_steht_nicht_in_der_adresse() {
    // Eine Adresse landet im Verlauf, im Protokoll des Gegenübers und in jeder
    // Fehlermeldung. Ein Kennwort, das man dorthin schreiben kann, wird
    // dorthin geschrieben.
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = roh(
        port,
        &format!(
            "POST /aufruf?token={kennwort} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Content-Length: 36\r\nConnection: close\r\n\r\n{{\"befehl\":\"app_info\",\"argumente\":{{}}}}"
        ),
    );
    assert_eq!(
        status(&antwort),
        401,
        "ein Kennwort in der Adresse darf nicht gelten"
    );
}

// ---------------------------------------------------------------------------
// Der Browser
// ---------------------------------------------------------------------------

#[test]
fn eine_anfrage_aus_einem_browser_wird_abgewiesen() {
    // Eine beliebige Seite im Browser des Nutzers kann auf 127.0.0.1 schicken.
    // Lesen kann sie die Antwort ohne CORS zwar nicht, aber schreiben schon —
    // wenn das Kennwort je in ihre Hände geriete. Wer ein `Origin` mitschickt,
    // ist ein Browser; ein Fremdprogramm schickt keines.
    let (_dienst, kennwort, port) = gestartet(Umfang::LesenUndSchreiben);
    let rumpf = r#"{"befehl":"app_info","argumente":{}}"#;
    let antwort = roh(
        port,
        &format!(
            "POST /aufruf HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://irgendwo.example\r\n\
             Authorization: Bearer {kennwort}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rumpf}",
            rumpf.len()
        ),
    );
    assert_eq!(status(&antwort), 403);
}

#[test]
fn es_gibt_keine_erlaubnis_fuer_fremde_herkunft() {
    // Kein `Access-Control-Allow-Origin` in irgendeiner Antwort. Ein Stern
    // dort machte aus der Schnittstelle eine, die jede Seite im Netz ansprechen
    // kann.
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = aufruf(
        port,
        Some(&kennwort),
        r#"{"befehl":"app_info","argumente":{}}"#,
    );
    assert!(
        !antwort
            .to_ascii_lowercase()
            .contains("access-control-allow"),
        "die Antwort erlaubt fremde Herkunft:\n{antwort}"
    );
}

// ---------------------------------------------------------------------------
// Was ein Fremder schicken kann
// ---------------------------------------------------------------------------

#[test]
fn ein_riesiger_rumpf_wird_nicht_eingelesen() {
    // Ohne Schranke reicht ein `Content-Length` von einem Gigabyte, um den
    // Arbeitsspeicher zu füllen — von einem Programm, das nicht einmal das
    // Kennwort kennt.
    let (_dienst, _kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = roh(
        port,
        "POST /aufruf HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 1073741824\r\n\
         Connection: close\r\n\r\n{",
    );
    assert!(
        matches!(status(&antwort), 401 | 413),
        "erwartet 413 oder 401, bekam {}:\n{antwort}",
        status(&antwort)
    );
}

#[test]
fn ein_anderer_weg_gibt_es_nicht() {
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    for weg in ["/", "/aufruf/../etc", "/beliebig"] {
        let antwort = roh(
            port,
            &format!(
                "POST {weg} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {kennwort}\r\n\
                 Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
            ),
        );
        assert_eq!(status(&antwort), 404, "„{weg}“ hat geantwortet:\n{antwort}");
    }
}

#[test]
fn nur_gesendet_wird_angenommen() {
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = roh(
        port,
        &format!(
            "GET /aufruf HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {kennwort}\r\n\
             Connection: close\r\n\r\n"
        ),
    );
    assert_eq!(status(&antwort), 405);
}

// ---------------------------------------------------------------------------
// Die Regel greift auch über die Leitung
// ---------------------------------------------------------------------------

#[test]
fn nur_lesen_gilt_auch_hier() {
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let antwort = aufruf(
        port,
        Some(&kennwort),
        r#"{"befehl":"item_create","argumente":{}}"#,
    );
    assert_eq!(status(&antwort), 403);
}

#[test]
fn was_nie_geht_geht_auch_hier_nicht() {
    let (_dienst, kennwort, port) = gestartet(Umfang::LesenUndSchreiben);
    for verboten in ["backup_restore", "profile_mfa_disable", "import_preview"] {
        let antwort = aufruf(
            port,
            Some(&kennwort),
            &format!(r#"{{"befehl":"{verboten}","argumente":{{}}}}"#),
        );
        assert_eq!(
            status(&antwort),
            403,
            "„{verboten}“ ging über die Leitung durch:\n{antwort}"
        );
    }
}

// ---------------------------------------------------------------------------
// Aufhören
// ---------------------------------------------------------------------------

#[test]
fn abschalten_gibt_den_port_wieder_frei() {
    // Ein Server, der nach dem Abschalten weiterlauscht, ist die schlimmste
    // Sorte: die Oberfläche sagt „aus", und die Steckdose sagt etwas anderes.
    let (dienst, _kennwort, port) = gestartet(Umfang::NurLesen);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());

    dienst.abschalten();

    // Ein neuer Server darf denselben Port wieder bekommen — das beweist, dass
    // der alte den Socket wirklich losgelassen hat.
    let mut zugang = Zugang::einschalten().unwrap();
    zugang.port = port;
    let zweiter = Dienst::starten(
        zugang,
        std::sync::Arc::new(|| {
            Err(eisenbahn_core::error::AppError::new(
                &eisenbahn_core::error::catalog::PROFILE_LOCKED,
            ))
        }),
    );
    assert!(
        zweiter.is_ok(),
        "der Port war nach dem Abschalten noch belegt"
    );
}

#[test]
fn ein_verschlossenes_profil_ist_auch_hier_verschlossen() {
    // Die Schnittstelle darf kein zweiter Weg an dem Code vorbei sein, den das
    // Fenster verlangt. Wäre sie es, wäre der zweite Faktor eine Zierde: wer
    // das Kennwort der Schnittstelle hat, läse die Sammlung, für die im
    // Fenster ein Code nötig ist.
    let (_dienst, kennwort, port) = mit_sammlung(Umfang::NurLesen, false);
    let antwort = aufruf(
        port,
        Some(&kennwort),
        r#"{"befehl":"app_info","argumente":{}}"#,
    );
    assert_eq!(status(&antwort), 409, "{antwort}");
    assert!(
        antwort.contains("EBV-"),
        "die Antwort nennt keine Fehlerkennung:\n{antwort}"
    );
}

#[test]
fn die_schnittstelle_arbeitet_im_ordner_des_profils() {
    // Der Dienst bekam den Ordner zuerst beim Einschalten mitgegeben — den
    // Wurzelordner, während jeder Befehl aus dem Fenster mit dem **Profil**ordner
    // arbeitet. Über die Schnittstelle hätte `backup_list` damit in einen
    // Ordner gesehen, in dem keine Sicherungen liegen: eine leere Liste als
    // Antwort auf eine Frage nach vorhandenen Sicherungen.
    //
    // Jetzt kommt der Ordner aus derselben Funktion wie die Sammlung, und der
    // Test hält fest, dass der Dienst nimmt, was sie sagt.
    let verzeichnis = std::env::temp_dir().join(format!("ebv-api-ordner-{}", std::process::id()));
    let profil = verzeichnis.join("Profile").join("zweiter");
    std::fs::create_dir_all(&profil).unwrap();

    let mut zugang = Zugang::einschalten().unwrap();
    zugang.port = 0;
    let kennwort = zugang.token.clone();

    let gemeldet = std::sync::Arc::new(std::sync::Mutex::new(std::path::PathBuf::new()));
    let notiz = std::sync::Arc::clone(&gemeldet);
    let ziel = profil.clone();

    let dienst = Dienst::starten(
        zugang,
        std::sync::Arc::new(move || {
            if let Ok(mut abgelegt) = notiz.lock() {
                abgelegt.clone_from(&ziel);
            }
            let db = eisenbahn_core::db::Database::open(&ziel.join("eisenbahn.db"))
                .map(std::sync::Arc::new)?;
            Ok(eisenbahn_api::Kontext {
                db,
                data_dir: ziel.clone(),
            })
        }),
    )
    .expect("der Dienst muss starten");

    let antwort = aufruf(
        dienst.port(),
        Some(&kennwort),
        r#"{"befehl":"backup_list","argumente":{}}"#,
    );
    assert_eq!(status(&antwort), 200, "{antwort}");
    assert_eq!(
        *gemeldet.lock().unwrap(),
        profil,
        "der Dienst hat nicht den Ordner genommen, den die Umgebung nennt"
    );
}

// ---------------------------------------------------------------------------
// Trödelnde Klienten
// ---------------------------------------------------------------------------

#[test]
fn ein_troedler_haelt_die_schnittstelle_nicht_auf() {
    // Ein Faden bedient alles. Ein Klient, der die Verbindung aufmacht und dann
    // schweigt, hielte ihn ohne Frist beliebig lange — und ein zweiter Klient,
    // der etwas Vernünftiges will, wartete mit.
    //
    // Der Test ist damit auch der Beweis für das Abschalten: es wartet auf
    // denselben Faden.
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);

    // Aufmachen und nichts sagen.
    let troedler = TcpStream::connect(("127.0.0.1", port)).expect("verbinden");

    let begonnen = std::time::Instant::now();
    let antwort = aufruf(
        port,
        Some(&kennwort),
        r#"{"befehl":"app_info","argumente":{}}"#,
    );
    let gedauert = begonnen.elapsed();

    drop(troedler);

    assert_eq!(status(&antwort), 200, "{antwort}");
    assert!(
        gedauert < std::time::Duration::from_secs(8),
        "der Trödler hat die Schnittstelle {gedauert:?} lang aufgehalten"
    );
}

#[test]
fn zwei_widerspruechliche_laengen_werden_abgewiesen() {
    // Zwei `Content-Length` in einer Anfrage heißen: zwei Auffassungen davon,
    // wo der Rumpf endet. Hier steht kein Vermittler davor, der die andere
    // hätte — aber eine Anfrage, über deren Ende sich streiten lässt, wird
    // nicht beantwortet, sondern abgewiesen.
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let rumpf = r#"{"befehl":"app_info","argumente":{}}"#;
    let antwort = roh(
        port,
        &format!(
            "POST /aufruf HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {kennwort}\r\n\
             Content-Length: {}\r\nContent-Length: 4\r\nConnection: close\r\n\r\n{rumpf}",
            rumpf.len()
        ),
    );
    assert_eq!(status(&antwort), 400, "{antwort}");
}

// ---------------------------------------------------------------------------
// Der MCP-Weg auf demselben Socket (#376)
// ---------------------------------------------------------------------------

fn mcp(port: u16, kennwort: Option<&str>, rumpf: &str) -> String {
    let kopf = kennwort.map_or(String::new(), |k| format!("Authorization: Bearer {k}\r\n"));
    roh(
        port,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
             {kopf}Content-Length: {}\r\nConnection: close\r\n\r\n{rumpf}",
            rumpf.len()
        ),
    )
}

#[test]
fn der_mcp_weg_haengt_am_selben_schloss() {
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);

    // Ohne Kennwort: nichts.
    let ohne = mcp(
        port,
        None,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    );
    assert!(
        !ohne.contains("\"tools\""),
        "die Werkzeuge standen ohne Kennwort da:\n{ohne}"
    );

    // Mit Kennwort: die Werkzeuge, und keines, das ändert.
    let mit = mcp(
        port,
        Some(&kennwort),
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    );
    assert_eq!(status(&mit), 200, "{mit}");
    assert!(mit.contains("modelle_suchen"), "{mit}");
    assert!(
        !mit.contains("neues_modell_anlegen"),
        "ein änderndes Werkzeug stand in der Liste für „nur lesen“:\n{mit}"
    );
}

#[test]
fn auch_der_mcp_weg_ist_aus_einem_browser_nicht_erreichbar() {
    let (_dienst, kennwort, port) = gestartet(Umfang::NurLesen);
    let rumpf = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let antwort = roh(
        port,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://irgendwo.example\r\n\
             Authorization: Bearer {kennwort}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rumpf}",
            rumpf.len()
        ),
    );
    assert_eq!(status(&antwort), 403, "{antwort}");
}
