//! The documentation stays true.
//!
//! What a document says about the code ages faster than anything else: it is
//! written while building one feature and forgotten while building the next.
//! So everything countable in `docs/` is counted here.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// Everything that is published: the README, the changelog, `docs/*.md`.
/// `docs/intern/` stays in the development repository.
fn public_documents() -> Vec<String> {
    let mut found = vec!["README.md".to_owned(), "CHANGELOG.md".to_owned()];
    for entry in std::fs::read_dir(root().join("docs")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if Path::new(&name).extension().is_some_and(|it| it == "md") {
            found.push(format!("docs/{name}"));
        }
    }
    assert!(
        found.len() > 12,
        "the search found almost nothing: {found:?}"
    );
    found
}

fn swift_sources() -> Vec<(PathBuf, String)> {
    fn collect(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(&path, found);
            } else if path.extension().is_some_and(|it| it == "swift") {
                let text = std::fs::read_to_string(&path).unwrap();
                found.push((path, text));
            }
        }
    }
    let mut found = Vec::new();
    collect(&root().join("macos/Sources"), &mut found);
    assert!(found.len() > 50, "the search found almost nothing");
    found
}

/// The arms of the bridge itself. Everything else is in `BEFEHLE`.
fn bridge_commands() -> BTreeSet<String> {
    let found: BTreeSet<String> = read("crates/eisenbahn-bridge/src/commands.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("        \"")?.split_once("\" =>"))
        .map(|(name, _)| name.to_owned())
        .collect();
    assert!(found.contains("app_ready"), "{found:?}");
    found
}

fn commands() -> BTreeSet<String> {
    let mut all = bridge_commands();
    all.extend(eisenbahn_api::BEFEHLE.iter().map(|it| (*it).to_owned()));
    all
}

/// Every `word_with_underscores` in backticks.
fn named_in(text: &str) -> BTreeSet<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|word| {
            word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_list_of_features_names_every_command_and_no_other() {
    let text = read("docs/Funktionen.md");
    let (named, known) = (named_in(&text), commands());
    let missing: Vec<_> = known
        .iter()
        .filter(|name| !text.contains(&format!("`{name}`")))
        .collect();
    let invented: Vec<_> = named.difference(&known).collect();
    assert!(missing.is_empty(), "not in docs/Funktionen.md: {missing:?}");
    assert!(invented.is_empty(), "no such command: {invented:?}");
}

/// A command the window never calls is only good for other programs. That is
/// allowed, but it is a decision and stands here.
#[test]
fn every_command_is_called_by_the_window() {
    const FOR_OTHER_PROGRAMS: &[&str] = &[
        "plan_append",
        "plan_chain",
        "plan_history",
        "plan_move",
        "plan_remove",
        "plan_segments",
        "plan_stock",
        "plan_summary",
        "plan_update_shape",
    ];
    let sources: String = swift_sources().into_iter().map(|(_, text)| text).collect();
    let unused: BTreeSet<_> = commands()
        .into_iter()
        .filter(|name| !sources.contains(&format!("\"{name}\"")))
        .collect();
    let expected: BTreeSet<_> = FOR_OTHER_PROGRAMS
        .iter()
        .map(|it| (*it).to_owned())
        .collect();
    assert_eq!(unused, expected);
}

/// `62 Felder`, `Stammdaten (13)`, `37 der 62 Felder`.
#[test]
fn the_numbers_of_fields_are_the_real_ones() {
    let source = read("macos/Sources/Eisenbahnverwaltung/Model/Fields.swift");
    let mut groups: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = 0;
    for part in source.split("FieldGroup(title: \"").skip(1) {
        let title = part.split('"').next().unwrap().to_owned();
        let count = part.matches("FieldSpec(name:").count();
        total += count;
        groups.insert(title, count);
    }
    assert!(groups.len() > 4, "{groups:?}");

    let features = read("docs/Funktionen.md").replace('\n', " ");
    assert!(features.contains(&format!("**{total} Felder**")), "{total}");
    for (title, count) in &groups {
        assert!(
            features.contains(&format!("{title} ({count})")),
            "{title} ({count})"
        );
    }
    let catalogable = eisenbahn_core::services::catalog::CATALOGABLE_FIELDS.len();
    let catalogs = read("docs/Feldkataloge.md");
    assert!(
        catalogs.contains(&format!("{catalogable} der {total} Felder")),
        "{catalogable} der {total}"
    );
}

/// Whoever helps with an old file knows the version, not the schema number.
#[test]
fn the_last_line_of_the_schema_table_is_this_version() {
    let text = read("docs/Architektur.md");
    let last = text
        .lines()
        .filter_map(|line| {
            let mut cells = line.split('|').map(str::trim).skip(1);
            let (version, schema) = (cells.next()?, cells.next()?);
            let schema: u32 = schema.parse().ok()?;
            Some((version.rsplit(" – ").next()?.to_owned(), schema))
        })
        .next_back()
        .unwrap();
    let expected = (
        env!("CARGO_PKG_VERSION").to_owned(),
        eisenbahn_core::db::migrations::latest_version(),
    );
    assert_eq!(last, expected);
}

#[test]
fn the_changelog_begins_with_this_version() {
    let text = read("CHANGELOG.md");
    let first = text.lines().find(|line| line.starts_with("## [")).unwrap();
    assert!(
        first.starts_with(&format!("## [{}]", env!("CARGO_PKG_VERSION"))),
        "{first}"
    );
}

/// GitHub's rule for the address of a heading.
fn anchor(heading: &str) -> String {
    heading
        .trim_start_matches('#')
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn every_link_leads_somewhere() {
    let mut broken = Vec::new();
    for document in public_documents() {
        let text = read(&document);
        let folder = root().join(&document).parent().unwrap().to_path_buf();
        for link in text.split("](").skip(1) {
            let target = link.split(')').next().unwrap();
            if target.starts_with("http") {
                continue;
            }
            let (file, part) = target.split_once('#').unwrap_or((target, ""));
            let path = if file.is_empty() {
                root().join(&document)
            } else {
                folder.join(file)
            };
            let found = path.exists()
                && !target.contains("intern/")
                && (part.is_empty()
                    || std::fs::read_to_string(&path)
                        .unwrap()
                        .lines()
                        .any(|line| line.starts_with('#') && anchor(line) == part));
            if !found {
                broken.push(format!("{document}: {target}"));
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

/// The files the documents name in backticks: `crates/…`, `services_backup.rs`.
#[test]
fn every_source_file_named_exists() {
    fn names(dir: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with(".build") {
                    names(&path, found);
                }
            } else {
                found.insert(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut known = BTreeSet::new();
    for dir in ["crates", "macos", "tools", ".github"] {
        names(&root().join(dir), &mut known);
    }
    let mut missing = Vec::new();
    for document in public_documents() {
        for word in read(&document).split('`').skip(1).step_by(2) {
            let name = word.rsplit('/').next().unwrap();
            let is_source = [".rs", ".swift", ".yml"]
                .iter()
                .any(|it| name.ends_with(it));
            if is_source && !name.contains('*') && !known.contains(name) {
                missing.push(format!("{document}: {word}"));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// What ended with 1.6.0 must not come back in through an old paragraph.
#[test]
fn no_document_speaks_of_what_is_gone() {
    const GONE: &[&str] = &[
        "%APPDATA%",
        "Debian",
        "journald",
        "Playwright",
        "Strg",
        "Svelte",
        "Tauri",
        "eisenbahn-app",
        "npm",
        "Daten und Hilfe",
    ];
    let mut found = Vec::new();
    for document in public_documents() {
        let text = read(&document);
        for word in GONE.iter().filter(|word| text.contains(**word)) {
            found.push(format!("{document}: {word}"));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// „Genau eine Datei spricht mit dem Netz“ (`docs/Sicherheit.md`).
#[test]
fn one_swift_file_talks_to_the_network() {
    const TOOLS: &[&str] = &[
        "URLSession",
        "URLRequest",
        "NWConnection",
        "NWListener",
        "CFSocket",
        "WKWebView",
        "AsyncImage",
        "contentsOf: URL(string",
    ];
    let speaking: Vec<_> = swift_sources()
        .into_iter()
        .filter(|(_, text)| TOOLS.iter().any(|tool| text.contains(tool)))
        .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(speaking, ["Updates.swift"]);

    let updates = read("macos/Sources/Eisenbahnverwaltung/App/Updates.swift");
    let hosts: BTreeSet<_> = updates
        .split("https://")
        .skip(1)
        .map(|rest| rest.split('/').next().unwrap())
        .collect();
    assert_eq!(
        hosts.into_iter().collect::<Vec<_>>(),
        ["api.github.com", "github.com"]
    );
}
