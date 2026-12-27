//! `unsafe` stays where it can be read in one sitting: in the C boundary.
#![allow(clippy::unwrap_used)]

use std::path::Path;

fn sources(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn unsafe_code_lives_in_the_c_boundary_only() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for name in ["eisenbahn-core", "eisenbahn-api", "eisenbahn-bridge"] {
        sources(&crates.join(name).join("src"), &mut found);
    }
    assert!(found.len() > 20, "the search found almost nothing");

    let offenders: Vec<_> = found
        .iter()
        .filter(|path| !path.ends_with("eisenbahn-bridge/src/ffi.rs"))
        .filter(|path| {
            std::fs::read_to_string(path).unwrap().lines().any(|line| {
                let code = line.split("//").next().unwrap_or_default();
                code.contains("unsafe {")
                    || code.contains("unsafe fn")
                    || code.contains("unsafe impl")
            })
        })
        .collect();
    assert!(offenders.is_empty(), "{offenders:?}");
}
