//! Guards the layer boundary from `docs/Architektur.md` § 2.
//!
//! `eisenbahn-core` must stay free of any UI stack. The moment a window or
//! webview crate leaks into its dependency tree, the domain can no longer be
//! tested with a plain `cargo test` — and the whole test pyramid gets expensive.
//! This test fails loudly before that happens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};

/// Crates that must never appear in the transitive dependencies of the core.
const FORBIDDEN: &[&str] = &[
    "tauri",
    "tauri-build",
    "tauri-runtime",
    "tauri-runtime-wry",
    "wry",
    "tao",
    "webkit2gtk",
    "objc2-web-kit",
    "objc2-app-kit",
    "cocoa",
];

fn transitive_dependencies_of_core() -> HashSet<String> {
    dependencies_with(None)
}

/// Same walk, but with every optional feature switched on.
///
/// The default resolution never even looks at an optional dependency that no
/// feature enables — so `tauri = { optional = true }` behind an unused feature
/// would sail past the plain check. This closes that door.
fn transitive_dependencies_with_all_features() -> HashSet<String> {
    dependencies_with(Some(cargo_metadata::CargoOpt::AllFeatures))
}

fn dependencies_with(features: Option<cargo_metadata::CargoOpt>) -> HashSet<String> {
    let mut command = cargo_metadata::MetadataCommand::new();
    command.manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    if let Some(features) = features {
        command.features(features);
    }

    let metadata = command.exec().expect("cargo metadata muss lesbar sein");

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
        .find(|p| p.name.as_str() == "eisenbahn-core")
        .map(|p| p.id.clone())
        .expect("eisenbahn-core muss im Workspace liegen");

    // Breadth-first walk over the resolved graph, skipping dev-only edges: the
    // architecture rule is about what ships, not about what tests pull in.
    let mut seen = HashSet::new();
    let mut queue = vec![root];
    while let Some(id) = queue.pop() {
        let Some(node) = by_id.get(&id) else { continue };
        for dep in &node.deps {
            let ships = dep.dep_kinds.iter().any(|k| {
                matches!(
                    k.kind,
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
fn core_does_not_depend_on_the_ui_stack() {
    let deps = transitive_dependencies_of_core();

    let leaked: Vec<&str> = FORBIDDEN
        .iter()
        .copied()
        .filter(|forbidden| deps.contains(*forbidden))
        .collect();

    assert!(
        leaked.is_empty(),
        "eisenbahn-core darf die Oberflächenschicht nicht kennen (docs/Architektur.md § 2). \
         Durchgesickert: {leaked:?}. \
         Fachlogik gehört in den Kern, die Anbindung in crates/eisenbahn-bridge."
    );
}

#[test]
fn core_does_not_hide_the_ui_stack_behind_an_optional_feature() {
    let deps = transitive_dependencies_with_all_features();

    let leaked: Vec<&str> = FORBIDDEN
        .iter()
        .copied()
        .filter(|forbidden| deps.contains(*forbidden))
        .collect();

    assert!(
        leaked.is_empty(),
        "Die Oberflächenschicht ist über ein optionales Feature im Kern erreichbar \
         (docs/Architektur.md § 2). Durchgesickert: {leaked:?}."
    );
}

/// Coarse tripwire for Z-1.
///
/// This counts the **union across all target platforms**, not what ships in one
/// binary — `cargo metadata` without a platform filter is what makes the
/// forbidden-crate check above trustworthy, and the two share a walk. Expect
/// this number to be noticeably higher than `cargo tree` on your machine.
///
/// The real budget is the bundle size, measured in the release build. This is
/// only here to catch the case where a dependency quietly drags in a hundred
/// others between two reviews.
///
/// | Datum | Wert | Anlass |
/// |---|---|---|
/// | 2026-07-30 | 62 | rusqlite (gebündeltes SQLite) und zip kamen hinzu; `.app` wuchs von 3,0 MB auf 4,9 MB — Budget Z-1 ist 30 MB |
/// | 2026-07-30 | 88 | csv, calamine und rust_xlsxwriter für Import/Export; `.app` wuchs von 4,9 MB auf **5,0 MB**. calamine allein bringt 34 Pakete mit, kostet im Bundle aber kaum etwas — die Paketzahl ist hier ein schlechter Stellvertreter für die Größe. |
/// | 2026-08-03 | 110 | hmac, sha1, sha2 und getrandom für den zweiten Faktor (#362). Dreizehn Pakete, **gemessen** am fertigen Bündel: `.app` 7096 KiB statt 7092 KiB, `.dmg` 3 670 007 Bytes statt 3 627 332 — vier Kilobyte im Bündel, zweiundvierzig im Abbild. Selbst zu schreiben wäre die schlechtere Wahl: eine Zeitschranke im Vergleich oder ein Randfall in der Blockauffüllung fällt in keinem Test auf und macht den zweiten Faktor still wertlos. |
/// | 2026-08-03 | 118 | aes-gcm und argon2 für verschlüsselte Sicherungen (#374). Acht Pakete, **gemessen** am fertigen Bündel: `.app` 7704 KiB statt 7096, `.dmg` 3 826 413 Bytes statt 3 670 007. Davon gehen rund 348 KiB auf die zweite Stückliste zurück (#359, je Ziel eine Datei) — für die Kryptographie bleiben etwa 260 KiB im Bündel und 150 KB im Abbild. Z-1 erlaubt 30 MB; wir sind bei 7,7. Selbst zu schreiben käme nicht in Frage: eine Nonce, die sich wiederholt, bricht AES-GCM vollständig, und das fällt in keinem Test auf. |
/// | 2026-08-04 | 120 | SQLCipher für die verschlüsselte Sammlung (#400). Nur zwei Pakete — aber die teuersten bisher: `.app` 11 012 KiB statt 7704, `.dmg` 5 604 279 Bytes statt 3 826 413. **3,3 MB im Bündel**, und die stecken fast vollständig in OpenSSL, das SQLCipher als Kryptobaustein verlangt. Z-1 erlaubt 30 MB für das Bündel und 15 für das Abbild; wir sind bei 11 und 5,6. Der Preis ist bekannt und bezahlt — die Alternative wäre eine Sammlung, die im Klartext auf der Platte liegt. Dass OpenSSL nur über `libsqlite3-sys` in den Baum kommt und kein Klient dazu, hält `eisenbahn-bridge/tests/network.rs` fest. |
const DEPENDENCY_BUDGET: usize = 120;

#[test]
fn core_dependency_tree_stays_small() {
    let count = transitive_dependencies_of_core().len();
    assert!(
        count <= DEPENDENCY_BUDGET,
        "Der Kern hat {count} transitive Abhängigkeiten über alle Plattformen. \
         Budget: {DEPENDENCY_BUDGET} (Z-1). Eine neue Abhängigkeit braucht eine \
         Begründung im Pull Request — und wenn das Budget steigen soll, eine \
         gemessene Bundle-Größe dazu."
    );
}
