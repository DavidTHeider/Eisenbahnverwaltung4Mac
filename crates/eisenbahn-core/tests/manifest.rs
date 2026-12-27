//! Das Manifest des Kerns sagt einmal, was es sagt (#507).
//!
//! `serde_json` und `zip` standen bis 1.5.0 in `[dependencies]` **und** in
//! `[dev-dependencies]`. Eine doppelte Deklaration fällt niemandem auf: `cargo`
//! nimmt sie widerspruchslos, vereinigt die Merkmale und baut. Deshalb steht
//! sie hier als Prüfung.
//!
//! Die zweite `zip`-Zeile trug ein Merkmal mehr — `deflate`, das
//! `deflate-zopfli` und `deflate-flate2-zlib-rs` nach sich zieht — und sah
//! damit aus, als schaltete sie im Testlauf zwei zusätzliche
//! Kompressionswege ein. Nachgemessen tut sie das nicht: `calamine` und
//! `rust_xlsxwriter` verlangen `zip` beide mit demselben `deflate`, und zwar
//! als gewöhnliche Abhängigkeit. Zopfli und zlib-rs liegen ohnehin im
//! ausgelieferten Baum, und das Streichen ändert weder die aufgelösten
//! Merkmale noch die Paketzahl.
//!
//! Diese Feststellung steht nicht als Prüfung hier, sondern als Begründung:
//! wer sie prüfen wollte, müsste `cargo` zweimal auflösen lassen. Geprüft wird
//! das, was daraus folgt — dass keine Zeile doppelt steht.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

fn manifest() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("das eigene Manifest muss lesbar sein")
}

/// Die Zeilen eines Abschnitts — `[dependencies]` bis zum nächsten `[`.
fn abschnitt(manifest: &str, name: &str) -> Vec<String> {
    manifest
        .lines()
        .skip_while(|zeile| zeile.trim() != name)
        .skip(1)
        .take_while(|zeile| !zeile.trim_start().starts_with('['))
        .map(|zeile| zeile.trim().to_owned())
        .filter(|zeile| !zeile.is_empty() && !zeile.starts_with('#'))
        .collect()
}

/// Der Name links vom `=` oder vom `.` — `zip` aus `zip = { … }`,
/// `serde_json` aus `serde_json.workspace = true`.
fn paketname(zeile: &str) -> String {
    zeile
        .split('=')
        .next()
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

#[test]
fn kein_paket_steht_zweimal_im_manifest() {
    let manifest = manifest();
    let gebaut: Vec<String> = abschnitt(&manifest, "[dependencies]")
        .iter()
        .map(|zeile| paketname(zeile))
        .collect();

    // Ohne diese Schranke wäre der Test grün, sobald sich die Schreibweise des
    // Manifests ändert und der Auszug ins Leere greift.
    assert!(
        gebaut.contains(&"zip".to_owned()) && gebaut.contains(&"serde_json".to_owned()),
        "Aus [dependencies] kamen {gebaut:?} — weder `zip` noch `serde_json` \
         darunter. Vermutlich greift dieser Auszug ins Leere."
    );

    let doppelt: Vec<String> = abschnitt(&manifest, "[dev-dependencies]")
        .iter()
        .map(|zeile| paketname(zeile))
        .filter(|name| gebaut.contains(name))
        .collect();

    assert!(
        doppelt.is_empty(),
        "Diese Pakete stehen in [dependencies] **und** in [dev-dependencies]: {doppelt:?}.\n\
         Was ausgeliefert wird, steht Tests und Benchmarks ohnehin zur Verfügung. \
         Eine zweite Zeile wiederholt entweder nur — oder sie schaltet still \
         Merkmale hinzu, die nur im Testlauf gelten. Beides gehört weg."
    );
}
