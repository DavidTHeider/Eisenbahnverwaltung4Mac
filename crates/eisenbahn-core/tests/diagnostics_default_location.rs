//! The diagnostics export as the application actually performs it.
//!
//! The other diagnostics tests hand in an explicit directory. This one walks
//! the production path — `paths::log_dir()`, the real rotating writer, the real
//! file name — with the data directory redirected so it cannot touch the user's
//! own collection.
//!
//! Runs in its own test binary because it sets a process-wide environment
//! variable, and Rust runs tests inside one binary in parallel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;

use eisenbahn_core::{diagnostics, logging, paths};

#[test]
fn export_walks_the_same_path_the_application_uses() {
    let root = std::env::temp_dir().join(format!("ebv-default-loc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::env::set_var(paths::DATA_DIR_ENV, &root);

    // Write through the real logger, at the real location, under the real name.
    let mut writer = logging::RotatingFileWriter::at_default_location().unwrap();
    writeln!(writer, "EBV-DB-0001 database_unreachable").unwrap();
    writer.flush().unwrap();
    drop(writer);

    let log_dir = paths::log_dir().unwrap();
    let target = paths::data_dir().unwrap().join("diagnose");
    let path =
        diagnostics::write_bundle(&log_dir, &target, "Eisenbahnverwaltung-Diagnose.zip").unwrap();

    assert!(path.exists(), "Das Diagnosepaket wurde nicht geschrieben");

    let bytes = std::fs::read(&path).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
        .collect();

    assert!(
        names.contains(&format!("logs/{}", logging::LOG_FILE_NAME)),
        "Das echte Protokoll fehlt im Paket: {names:?}"
    );
    assert!(names.contains(&"Diagnosebericht.txt".to_owned()));

    // The bundle lands beside the user's data, not inside the log folder, so a
    // second export cannot end up inside the next one.
    assert!(!path.starts_with(&log_dir));

    std::env::remove_var(paths::DATA_DIR_ENV);
    let _ = std::fs::remove_dir_all(&root);
}
