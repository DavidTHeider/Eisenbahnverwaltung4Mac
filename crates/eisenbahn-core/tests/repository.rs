//! Regeln über das Repository selbst, die schon einmal verlorengegangen sind.
//!
//! Einmal gerieten `.build-venv/`, `.venv/` und der Ordner eines Testwerkzeugs
//! nach `main`: 16 549 Dateien, rund 320 MB. Nicht, weil jemand sie einchecken
//! wollte, sondern weil beim Rückbau der Altanwendung (Z-14) die Zeilen aus
//! `.gitignore` mit entfielen — der Python-Code war weg, die Werkzeuge, die
//! solche Ordner anlegen, nicht.
//!
//! Ein Kommentar in `.gitignore` hätte das nicht verhindert; er stand da. Ein
//! Test verhindert es.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

/// Ordner, die niemals in der Versionierung landen dürfen.
///
/// Die ersten beiden haben es tatsächlich hineingeschafft. Die übrigen
/// stehen für den nächsten Fall: ein Werkzeug, das seine
/// Umgebung anders nennt. Wer sie einzeln aufzählt, hat sie beim übernächsten
/// Namen wieder nicht.
const NEVER_VERSIONED: &[&str] = &[
    ".venv",
    ".build-venv",
    "venv",
    "werkzeug-venv",
    "node_modules",
];

fn repository_root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// True when the pattern covers the directory name.
///
/// Deliberately small: `.gitignore` knows far more than this, but the patterns
/// this test is about are either a plain name or one leading `*`. Ein Muster,
/// das mehr kann, als hier geprüft wird, fällt hier durch — und das ist die
/// richtige Richtung für einen Test, der eine Zusage hält.
fn covers(pattern: &str, directory: &str) -> bool {
    let pattern = pattern.trim().trim_end_matches('/');
    match pattern.strip_prefix('*') {
        Some(suffix) => directory.ends_with(suffix),
        None => pattern == directory,
    }
}

#[test]
fn gitignore_covers_virtual_environments() {
    let path = repository_root().join(".gitignore");
    let content = std::fs::read_to_string(&path).expect(".gitignore muss lesbar sein");

    let patterns: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();

    for directory in NEVER_VERSIONED {
        assert!(
            patterns.iter().any(|pattern| covers(pattern, directory)),
            "`.gitignore` deckt „{directory}“ nicht ab. Genau so sind einmal \
             16 549 Dateien und 320 MB nach `main` gelangt (Z-14). Ein Muster \
             wie `*venv/` fängt auch den Namen, an den heute niemand denkt."
        );
    }
}

#[test]
fn the_pattern_check_is_not_vacuous() {
    // Ein Test, der alles durchwinkt, hält nichts. Zwei Gegenproben.
    assert!(covers("*venv/", ".venv"));
    assert!(covers(".venv/", ".venv"));
    assert!(!covers("venv/", ".venv"));
    assert!(!covers("*venv/", "node_modules"));
}
