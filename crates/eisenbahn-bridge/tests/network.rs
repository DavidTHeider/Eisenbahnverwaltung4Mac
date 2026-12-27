//! No connection without a deliberate user action (Z-9).
//!
//! Nothing that can reach out to a network may reach the shipped binary, no
//! matter which transitive dependency brings it along: an HTTP client arriving
//! three levels down in a dependency tree is invisible in every diff.
//!
//! # The amendment of #375
//!
//! This test used to say something wider: *nothing that can open a socket*.
//! That sentence stopped being true when the local interface arrived, and it is
//! worth being precise about what changed rather than quietly filing an
//! exception.
//!
//! Two capabilities were conflated under one word. **Reaching out** is what Z-9
//! forbids: an application that calls home, checks for updates on its own,
//! sends a measurement. Nothing has to authorise it and nobody sees it happen.
//! **Being reachable** is the opposite shape: it does nothing until someone
//! else knocks, it is off until the user switches it on, and it carries no data
//! anywhere by itself.
//!
//! So the crate list below now guards the first, and
//! [`only_one_place_listens`] guards the second — by naming the single line in
//! the shipped source that may bind a socket, and the address it may bind to.
//! That is stricter than the old sentence in the place that matters: before,
//! any file could have called `TcpListener::bind` and no test would have said a
//! word, because `std` is not a dependency anybody reviews.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};

/// The one platform that is built and handed to the user.
const SHIPPED_TARGETS: &[&str] = &["aarch64-apple-darwin"];

/// Crates that exist to reach out to a network, or to secure a connection to one.
///
/// # Die Lockerung von #400
///
/// `openssl` und `openssl-sys` standen hier bis 1.4.4 und stehen es nicht mehr.
/// Das ist eine Entscheidung des Auftraggebers, und sie gehört erklärt statt
/// stillschweigend vollzogen.
///
/// SQLCipher — der Weg zur verschlüsselten Datenbank — rechnet mit OpenSSL.
/// Zwei verbindliche Regeln stießen aufeinander: Z-9 („nichts baut von sich aus
/// eine Verbindung auf") und der Auftrag, die ruhenden Daten zu schützen.
///
/// **Gelockert wurde eng, nicht durch Streichen.** Zwei Zeilen zu entfernen
/// hieße in einem Jahr: `reqwest` ist auch erlaubt, es stand ja nichts dagegen.
/// Stattdessen prüft [`openssl_kommt_nur_ueber_sqlcipher`], **auf welchem Weg**
/// OpenSSL in den Baum kommt. Ein Kryptobaustein unter der Datenbank ist etwas
/// anderes als eine TLS-Kiste unter einem HTTP-Klienten — und der Unterschied
/// ist prüfbar, statt eine Frage des Vertrauens zu sein.
///
/// Alles, was wirklich hinausgreift, bleibt hier stehen. Diese Liste ist nicht
/// kürzer geworden, sie ist genauer geworden.
///
/// Naming the TLS stacks as well is deliberate: nothing in this application
/// encrypts anything, so a TLS crate in the tree means something is preparing
/// to speak to a server.
const FORBIDDEN: &[&str] = &[
    "reqwest",
    "hyper",
    "hyper-util",
    "ureq",
    "attohttpc",
    "isahc",
    "curl",
    "curl-sys",
    "surf",
    "tungstenite",
    "tokio-tungstenite",
    "rustls",
    "native-tls",
    "hickory-resolver",
];

/// Everything that ends up in the binary for one platform, tests aside.
fn shipped_dependencies(target: &str) -> HashSet<String> {
    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .other_options(vec!["--filter-platform".to_owned(), target.to_owned()])
        .exec()
        .expect("cargo metadata muss lesbar sein");

    let resolve = metadata
        .resolve
        .as_ref()
        .expect("cargo metadata liefert einen aufgelösten Abhängigkeitsgraphen");

    let by_id: HashMap<_, _> = resolve.nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let names: HashMap<_, _> = metadata
        .packages
        .iter()
        .map(|p| (p.id.clone(), p.name.to_string()))
        .collect();

    let root = metadata
        .packages
        .iter()
        .find(|p| p.name.as_str() == "eisenbahn-bridge")
        .map(|p| p.id.clone())
        .expect("eisenbahn-bridge muss im Workspace liegen");

    // Breadth-first over the resolved graph, skipping dev-only edges: a test
    // helper that speaks HTTP never reaches the user.
    let mut seen = HashSet::new();
    let mut queue = vec![root];
    while let Some(id) = queue.pop() {
        let Some(node) = by_id.get(&id) else { continue };
        for dep in &node.deps {
            let ships = dep.dep_kinds.iter().any(|kind| {
                matches!(
                    kind.kind,
                    cargo_metadata::DependencyKind::Normal | cargo_metadata::DependencyKind::Build
                )
            });
            if !ships {
                continue;
            }
            let name = names.get(&dep.pkg).cloned().unwrap_or_default();
            if seen.insert(name) {
                queue.push(dep.pkg.clone());
            }
        }
    }
    seen
}

#[test]
fn nothing_that_ships_can_open_a_connection() {
    for target in SHIPPED_TARGETS {
        let deps = shipped_dependencies(target);

        let leaked: Vec<&str> = FORBIDDEN
            .iter()
            .copied()
            .filter(|forbidden| deps.contains(*forbidden))
            .collect();

        assert!(
            leaked.is_empty(),
            "Die Anwendung bringt für {target} Netzwerkfähigkeit mit, die Z-9 ausschließt: \
             {leaked:?}. Recherche-Links öffnet der Browser des Nutzers, nicht die Anwendung."
        );
    }
}

/// The shipped Rust source, file by file.
///
/// Tests are left out on purpose: `http.rs` connects to the interface it is
/// testing, and must.
fn shipped_sources() -> Vec<(String, String)> {
    let workspace = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut raus = Vec::new();

    for kiste in ["eisenbahn-core", "eisenbahn-api", "eisenbahn-bridge"] {
        let wurzel = workspace.join("crates").join(kiste).join("src");
        let mut stapel = vec![wurzel];
        while let Some(ordner) = stapel.pop() {
            let Ok(eintraege) = std::fs::read_dir(&ordner) else {
                continue;
            };
            for eintrag in eintraege.flatten() {
                let pfad = eintrag.path();
                if pfad.is_dir() {
                    stapel.push(pfad);
                } else if pfad.extension().is_some_and(|e| e == "rs") {
                    if let Ok(inhalt) = std::fs::read_to_string(&pfad) {
                        raus.push((pfad.display().to_string(), inhalt));
                    }
                }
            }
        }
    }
    assert!(!raus.is_empty(), "keine Quelldatei gefunden — Pfad falsch?");
    raus
}

#[test]
fn only_one_place_listens() {
    // Exactly one file in everything that ships may bind a socket, and it is
    // the interface the user switches on. A second one — a debug helper, a
    // hot-reload hook, a plugin's convenience server — would be invisible in a
    // diff and would answer on a port nobody knew was open.
    let erlaubt = "eisenbahn-api/src/server.rs";
    let mut lauschen: Vec<String> = Vec::new();

    for (pfad, inhalt) in shipped_sources() {
        let normiert = pfad.replace('\\', "/");
        if ["TcpListener", "UdpSocket", "UnixListener"]
            .iter()
            .any(|art| inhalt.contains(art))
            && !normiert.ends_with(erlaubt)
        {
            lauschen.push(normiert);
        }
    }

    assert!(
        lauschen.is_empty(),
        "Diese Dateien öffnen einen lauschenden Socket, obwohl nur „{erlaubt}“ das darf: \
         {lauschen:?}.\n\
         Z-9 erlaubt eine Schnittstelle, die der Nutzer einschaltet — nicht einen zweiten \
         Server, von dem niemand weiß."
    );
}

#[test]
fn the_one_place_binds_to_loopback_only() {
    // And the one file that may listen, listens on the loopback. A constant
    // that reads `0.0.0.0` turns a local interface into one on the network,
    // and the change is one character wide.
    let quelle = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../eisenbahn-api/src/server.rs"
    ))
    .expect("die Schnittstelle muss lesbar sein");

    assert!(
        quelle.contains(r#"pub const ADRESSE: &str = "127.0.0.1";"#),
        "die Adresse der Schnittstelle ist nicht mehr die Rückkopplung"
    );

    // Ohne die Prosa: der Modulkommentar erklärt gerade, warum dort kein
    // `0.0.0.0` stehen darf, und das ist kein Befund.
    let ohne_kommentare: String = quelle
        .lines()
        .filter(|zeile| !zeile.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");

    for weit in ["0.0.0.0", "[::]", "0:0:0:0"] {
        assert!(
            !ohne_kommentare.contains(weit),
            "„{weit}“ steht im Code der Schnittstelle — das wäre eine Adresse im Netz"
        );
    }

    // And it binds to that constant, not to something read from a setting.
    // A port may come from the user; an address may not.
    assert!(
        quelle.contains("TcpListener::bind((ADRESSE,"),
        "die Bindung nimmt die Adresse nicht aus der Konstante"
    );
}

#[test]
fn the_interface_is_off_until_it_is_switched_on() {
    // The whole of Z-9 rests on this one default. `Zugang` derives `Default`,
    // and `bool` defaults to `false` — but a `#[serde(default)]` on a field
    // that later gains an explicit default would flip it silently, so the test
    // asserts the value rather than the derivation.
    let ab_werk = eisenbahn_api::server::Zugang::default();
    assert!(!ab_werk.eingeschaltet, "die Schnittstelle ist ab Werk an");
    assert!(
        ab_werk.token.is_empty(),
        "ab Werk liegt schon ein Kennwort da"
    );
    assert_eq!(
        ab_werk.umfang,
        eisenbahn_api::server::Umfang::NurLesen,
        "ab Werk darf die Schnittstelle schreiben"
    );
    // Und der Anschluss ist der genannte und nicht die Null. Die Null heißt
    // beim Binden „such dir einen aus", und ein Anschluss, der sich bei jedem
    // Start ändert, ist für ein Fremdprogramm nicht zu finden.
    assert_eq!(
        ab_werk.port,
        eisenbahn_api::server::PORT,
        "ab Werk steht ein anderer Anschluss als der genannte"
    );

    // Und was aus einer leeren Datei gelesen wird, ist genauso aus. Eine
    // beschädigte oder von Hand geleerte `schnittstelle.json` darf nicht in
    // „eingeschaltet, Kennwort leer“ münden — das wäre offen ohne Kennwort.
    let aus_leer: eisenbahn_api::server::Zugang =
        serde_json::from_str("{}").expect("ein leeres Objekt muss lesbar sein");
    assert!(!aus_leer.eingeschaltet);
    assert!(aus_leer.token.is_empty());
}

/// `docs/Schnittstelle.md` nennt den Anschluss fünfmal, in kopierfertigen
/// Beispielen (#506).
///
/// Der Test oben hält nur `Zugang::default().port == server::PORT` fest —
/// das beweist, dass die Vorgabe sich selbst gleich ist, nicht, dass sie
/// `4711` ist. Wer die Zahl im Code ändert, ändert damit jedes Beispiel im
/// Dokument stillschweigend mit — außer, dieser Test hält dagegen.
#[test]
fn der_anschluss_in_der_dokumentation_ist_der_echte() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/Schnittstelle.md"
    ))
    .expect("docs/Schnittstelle.md muss lesbar sein");

    let anschluss = eisenbahn_api::server::PORT.to_string();

    // Jedes „127.0.0.1:<Ziffern>" im Dokument, nicht nur die Vorgabe — sonst
    // fiele ein Beispiel mit einem falschen Anschluss daneben nicht auf.
    let muster = "127.0.0.1:";
    let mut gefunden: Vec<String> = Vec::new();
    let mut ab = 0;
    while let Some(treffer) = text[ab..].find(muster) {
        let start = ab + treffer + muster.len();
        let ziffern: String = text[start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if !ziffern.is_empty() {
            gefunden.push(ziffern);
        }
        ab = start;
    }

    assert!(
        gefunden.len() >= 4,
        "docs/Schnittstelle.md nennt „127.0.0.1:<Anschluss>“ seltener als \
         erwartet ({} Fundstellen) — vermutlich hat sich die Schreibweise \
         geändert und dieser Auszug greift ins Leere.",
        gefunden.len()
    );

    let falsch: Vec<&String> = gefunden.iter().filter(|p| **p != anschluss).collect();
    assert!(
        falsch.is_empty(),
        "docs/Schnittstelle.md nennt einen anderen Anschluss als {anschluss}: {falsch:?}"
    );
}

#[test]
fn die_geprueften_ziele_sind_die_ausgelieferten() {
    // Und die Prüfliste von `cargo deny` sagt dasselbe.
    let deny = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../deny.toml"))
        .expect("deny.toml muss lesbar sein");
    let targets = deny
        .split_once("targets = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .expect("deny.toml muss Ziele nennen");
    let named: Vec<&str> = targets.split('"').skip(1).step_by(2).collect();
    assert_eq!(named, SHIPPED_TARGETS);
}

/// OpenSSL darf nur als Kryptobaustein von SQLCipher dasein (#400).
///
/// Der Kern der Lockerung. Ohne diese Prüfung hieße „OpenSSL ist erlaubt" nach
/// dem nächsten Umbau: irgendetwas im Baum kann TLS sprechen, und niemand weiß
/// mehr, was.
#[test]
fn openssl_kommt_nur_ueber_sqlcipher() {
    for target in SHIPPED_TARGETS {
        let metadata = cargo_metadata::MetadataCommand::new()
            .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .other_options(vec!["--filter-platform".to_owned(), (*target).to_owned()])
            .exec()
            .expect("cargo metadata muss lesbar sein");

        let resolve = metadata
            .resolve
            .as_ref()
            .expect("cargo metadata liefert einen aufgelösten Graphen");
        let names: HashMap<_, _> = metadata
            .packages
            .iter()
            .map(|p| (p.id.clone(), p.name.to_string()))
            .collect();

        // Wer hängt an `openssl-sys`? Genau eine Antwort ist erlaubt.
        let mut eltern: Vec<String> = Vec::new();
        for node in &resolve.nodes {
            let eigener = names.get(&node.id).cloned().unwrap_or_default();
            for dep in &node.deps {
                let ships = dep.dep_kinds.iter().any(|kind| {
                    matches!(
                        kind.kind,
                        cargo_metadata::DependencyKind::Normal
                            | cargo_metadata::DependencyKind::Build
                    )
                });
                if !ships {
                    continue;
                }
                if names.get(&dep.pkg).is_some_and(|n| n == "openssl-sys") {
                    eltern.push(eigener.clone());
                }
            }
        }

        eltern.sort_unstable();
        eltern.dedup();
        eltern.retain(|name| name != "openssl-sys");

        for elternteil in &eltern {
            assert!(
                elternteil == "libsqlite3-sys" || elternteil == "openssl",
                "Für {target} hängt „{elternteil}“ an OpenSSL.\n\
                 Erlaubt ist es ausschließlich als Kryptobaustein von SQLCipher \
                 (über libsqlite3-sys) — siehe #400. Alles andere heißt: etwas hier \
                 kann eine Verbindung sichern, und Z-9 schließt das aus."
            );
        }
    }
}

#[test]
fn kein_klient_ist_dazugekommen() {
    // Die Gegenprobe zur Lockerung. Sie steht hier eigens, damit niemand
    // „OpenSSL ist jetzt erlaubt" als „TLS ist jetzt erlaubt" liest.
    for target in SHIPPED_TARGETS {
        let deps = shipped_dependencies(target);
        for klient in [
            "reqwest",
            "hyper",
            "ureq",
            "curl",
            "isahc",
            "surf",
            "tungstenite",
        ] {
            assert!(
                !deps.contains(klient),
                "„{klient}“ ist für {target} im Baum. OpenSSL ist seit #400 als \
                 Kryptobaustein erlaubt — ein HTTP-Klient ist es nicht."
            );
        }
    }
}
