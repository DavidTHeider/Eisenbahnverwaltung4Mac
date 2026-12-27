//! Rules for the rotating log file (Z-6) and the platform directories (Z-7).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Write;

use eisenbahn_core::logging::{RotatingFileWriter, MAX_LOG_BYTES, MAX_LOG_FILES};
use eisenbahn_core::paths;

/// Isolated directory for one test. No global state, so tests stay parallel.
fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-test-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn writes_to_the_expected_file_name() {
    let dir = temp_dir("write");
    let mut writer = RotatingFileWriter::new(&dir, "test.log", 1024, 3).unwrap();

    writer.write_all(b"Start der Anwendung\n").unwrap();
    writer.flush().unwrap();

    let content = std::fs::read_to_string(dir.join("test.log")).unwrap();
    assert!(content.contains("Start der Anwendung"));
}

#[test]
fn rotates_once_the_size_limit_is_reached() {
    let dir = temp_dir("rotate");
    let mut writer = RotatingFileWriter::new(&dir, "test.log", 100, 3).unwrap();

    for i in 0..20 {
        writeln!(
            writer,
            "Zeile {i} mit etwas Fülltext damit die Grenze fällt"
        )
        .unwrap();
    }
    writer.flush().unwrap();

    assert!(
        dir.join("test.log").exists(),
        "Die aktive Datei muss existieren"
    );
    assert!(
        dir.join("test.log.1").exists(),
        "Nach Überschreiten der Grenze muss rotiert worden sein"
    );
}

#[test]
fn keeps_at_most_the_configured_number_of_files() {
    let dir = temp_dir("retain");
    let max_files = 3;
    let mut writer = RotatingFileWriter::new(&dir, "test.log", 60, max_files).unwrap();

    for i in 0..200 {
        writeln!(
            writer,
            "Zeile {i} mit reichlich Fülltext für schnelle Rotation"
        )
        .unwrap();
    }
    writer.flush().unwrap();

    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        files.len(),
        max_files,
        "Es dürfen höchstens {max_files} Dateien übrig bleiben, gefunden: {files:?}"
    );
    assert!(
        !files.contains(&"test.log.3".to_owned()),
        "Zu alte Datei nicht entfernt"
    );
}

#[test]
fn no_single_file_exceeds_the_limit_by_more_than_one_write() {
    let dir = temp_dir("limit");
    let limit = 200;
    let mut writer = RotatingFileWriter::new(&dir, "test.log", limit, 5).unwrap();

    for i in 0..100 {
        writeln!(writer, "Zeile {i}").unwrap();
    }
    writer.flush().unwrap();

    for entry in std::fs::read_dir(&dir).unwrap().filter_map(Result::ok) {
        let size = entry.metadata().unwrap().len();
        assert!(
            size <= limit,
            "{:?} ist {size} Bytes groß, erlaubt sind {limit}",
            entry.file_name()
        );
    }
}

#[test]
fn continues_an_existing_file_after_a_restart() {
    let dir = temp_dir("restart");

    let mut first = RotatingFileWriter::new(&dir, "test.log", 10_000, 3).unwrap();
    writeln!(first, "erster Start").unwrap();
    first.flush().unwrap();
    drop(first);

    let mut second = RotatingFileWriter::new(&dir, "test.log", 10_000, 3).unwrap();
    writeln!(second, "zweiter Start").unwrap();
    second.flush().unwrap();

    let content = std::fs::read_to_string(dir.join("test.log")).unwrap();
    assert!(
        content.contains("erster Start") && content.contains("zweiter Start"),
        "Ein Neustart darf das Log nicht verwerfen: {content}"
    );
}

#[test]
fn creates_the_directory_if_it_is_missing() {
    let dir = temp_dir("mkdir").join("tiefer").join("verschachtelt");

    let mut writer = RotatingFileWriter::new(&dir, "test.log", 1024, 3).unwrap();
    writeln!(writer, "angelegt").unwrap();
    writer.flush().unwrap();

    assert!(dir.join("test.log").exists());
}

#[test]
fn documented_budget_matches_the_goal() {
    // Z-6 promises "max. 5 × 2 MB". These constants are what the application
    // actually uses, so the promise is checkable rather than aspirational.
    assert_eq!(MAX_LOG_FILES, 5);
    assert_eq!(MAX_LOG_BYTES, 2 * 1024 * 1024);
}

/// Keeps the tests that touch `EISENBAHN_DATA_DIR` away from each other.
///
/// Cargo runs the tests of one binary as threads of a single process, and an
/// environment variable belongs to the process. Without this lock the override
/// test redirects the directories while a neighbouring test is reading them —
/// which is exactly how this suite failed once in three runs.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn data_and_log_directories_are_separate_and_named_after_the_app() {
    let _guard = env_lock();
    let data = paths::data_dir().unwrap();
    let logs = paths::log_dir().unwrap();

    assert_ne!(
        data, logs,
        "Nutzerdaten und Logs gehören nicht in denselben Ordner"
    );
    for dir in [&data, &logs] {
        assert!(
            dir.to_string_lossy().contains("Eisenbahnverwaltung"),
            "Verzeichnis {dir:?} sollte den Anwendungsnamen tragen"
        );
    }
}

#[test]
fn data_directory_is_not_inside_the_application_bundle() {
    // Z-7: user data must survive every update, so it may never live next to
    // the executable.
    let _guard = env_lock();
    let data = paths::data_dir().unwrap();
    let path = data.to_string_lossy();

    assert!(
        !path.contains(".app/"),
        "Nutzerdaten dürfen nicht im Bundle liegen: {path}"
    );
    assert!(
        !path.contains("target/"),
        "Nutzerdaten dürfen nicht im Build-Verzeichnis liegen: {path}"
    );
}

#[test]
fn an_override_redirects_every_directory_for_tests_and_e2e() {
    // The end-to-end suite needs a throwaway profile. Without an override it
    // would write into the real user's collection.
    let dir = temp_dir("override");
    let _guard = env_lock();
    let previous = std::env::var_os(paths::DATA_DIR_ENV);

    std::env::set_var(paths::DATA_DIR_ENV, &dir);
    let data = paths::data_dir().unwrap();
    let logs = paths::log_dir().unwrap();

    match previous {
        Some(value) => std::env::set_var(paths::DATA_DIR_ENV, value),
        None => std::env::remove_var(paths::DATA_DIR_ENV),
    }

    assert!(
        data.starts_with(&dir),
        "{data:?} sollte unter {dir:?} liegen"
    );
    assert!(
        logs.starts_with(&dir),
        "{logs:?} sollte unter {dir:?} liegen"
    );
    assert_ne!(data, logs);
}
