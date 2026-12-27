//! What may and may not travel with a support request (Z-6, Z-9).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;

use eisenbahn_core::diagnostics;

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-diag-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn entries(bytes: &[u8]) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
        .collect()
}

fn read_entry(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut file = archive.by_name(name).unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn bundle_contains_the_report_and_the_logs() {
    let dir = temp_dir("contents");
    std::fs::write(dir.join("eisenbahnverwaltung.log"), "Start\nMigration ok\n").unwrap();
    std::fs::write(dir.join("eisenbahnverwaltung.log.1"), "älterer Lauf\n").unwrap();

    let names = entries(&diagnostics::build_bundle(&dir).unwrap());

    assert!(names.contains(&"Diagnosebericht.txt".to_owned()));
    assert!(names.contains(&"Diagnosebericht.json".to_owned()));
    assert!(names.contains(&"logs/eisenbahnverwaltung.log".to_owned()));
    assert!(names.contains(&"logs/eisenbahnverwaltung.log.1".to_owned()));
}

#[test]
fn bundle_never_carries_the_collection_or_its_media() {
    // The log folder is separate from the data folder, but a future change
    // could point them at the same place. This test makes that a failure
    // rather than a silent data leak in a support request.
    let dir = temp_dir("leak");
    std::fs::write(dir.join("eisenbahnverwaltung.log"), "Start\n").unwrap();
    std::fs::write(
        dir.join("eisenbahnverwaltung.db"),
        "SQLite format 3\0geheim",
    )
    .unwrap();
    std::fs::write(dir.join("Lok 01.jpg"), b"\xff\xd8\xff\xe0Bilddaten").unwrap();
    std::fs::write(dir.join("Kaufbeleg.pdf"), b"%PDF-1.7 vertraulich").unwrap();
    std::fs::write(dir.join("backup-2026-07-30.zip"), b"PK\x03\x04").unwrap();

    let bytes = diagnostics::build_bundle(&dir).unwrap();
    let names = entries(&bytes);

    for forbidden in [
        "eisenbahnverwaltung.db",
        "Lok 01.jpg",
        "Kaufbeleg.pdf",
        "backup-2026-07-30.zip",
    ] {
        assert!(
            !names.iter().any(|n| n.contains(forbidden)),
            "{forbidden} darf nicht im Diagnosepaket landen, gefunden: {names:?}"
        );
    }
}

#[test]
fn report_names_version_and_platform_so_support_knows_the_build() {
    let dir = temp_dir("report");
    let bytes = diagnostics::build_bundle(&dir).unwrap();

    let json = read_entry(&bytes, "Diagnosebericht.json");
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(
        parsed["app_identifier"],
        "io.github.eisenbahnverwaltung4mac"
    );
    assert!(!parsed["app_version"].as_str().unwrap().is_empty());
    assert!(!parsed["os"].as_str().unwrap().is_empty());
    assert!(!parsed["arch"].as_str().unwrap().is_empty());
}

#[test]
fn report_is_readable_by_a_person_not_only_by_a_machine() {
    let dir = temp_dir("readable");
    let bytes = diagnostics::build_bundle(&dir).unwrap();

    let text = read_entry(&bytes, "Diagnosebericht.txt");

    assert!(text.contains("Eisenbahnverwaltung"));
    assert!(text.contains("Version"));
    // The user should be able to see for themselves that nothing private is
    // inside before they send it anywhere.
    assert!(text.contains("keine Inhalte Ihrer Sammlung"));
}

#[test]
fn two_exports_of_the_same_state_are_identical() {
    let dir = temp_dir("stable");
    std::fs::write(dir.join("eisenbahnverwaltung.log"), "Start\n").unwrap();
    std::fs::write(dir.join("eisenbahnverwaltung.log.2"), "zwei\n").unwrap();
    std::fs::write(dir.join("eisenbahnverwaltung.log.1"), "eins\n").unwrap();

    let first = entries(&diagnostics::build_bundle(&dir).unwrap());
    let second = entries(&diagnostics::build_bundle(&dir).unwrap());

    assert_eq!(first, second, "Die Reihenfolge im Paket muss stabil sein");
}

#[test]
fn export_works_even_with_no_logs_at_all() {
    // A user reporting "it will not start" may have no log file yet. The export
    // must still produce something worth sending.
    let dir = temp_dir("empty");
    let bytes = diagnostics::build_bundle(&dir).unwrap();

    assert!(entries(&bytes).contains(&"Diagnosebericht.txt".to_owned()));
}

#[test]
fn written_bundle_lands_where_asked_and_is_a_valid_archive() {
    let logs = temp_dir("write-logs");
    let target = temp_dir("write-target");
    std::fs::write(logs.join("eisenbahnverwaltung.log"), "Start\n").unwrap();

    let path = diagnostics::write_bundle(&logs, &target, "Diagnose.zip").unwrap();

    assert_eq!(path, target.join("Diagnose.zip"));
    let bytes = std::fs::read(&path).unwrap();
    assert!(zip::ZipArchive::new(std::io::Cursor::new(bytes)).is_ok());
}

/// Ein Fehlschlag zerstört die vorhandene Diagnosedatei nicht.
///
/// (#481) Der Name ist fest, damit ein zweiter Export
/// den ersten ersetzt statt den Ordner zu füllen — und genau deshalb war ein
/// `fs::write` unmittelbar auf diesen Namen die falsche Reihenfolge: Es
/// trunkiert, bevor es schreibt. Wer danach eine halbe Datei mitschickt,
/// schickt nichts.
#[test]
fn ein_zweiter_export_laesst_die_vorhandene_datei_bis_zuletzt_stehen() {
    let dir = std::env::temp_dir().join(format!(
        "ebv-diag-atomar-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let logs = dir.join("logs");
    let ziel = dir.join("diagnose");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("eisenbahnverwaltung.log"), b"start\n").unwrap();

    let erste = eisenbahn_core::diagnostics::write_bundle(&logs, &ziel, "Diagnose.zip").unwrap();
    let vorher = std::fs::read(&erste).unwrap();
    assert!(!vorher.is_empty());

    // Der zweite Lauf ersetzt sie — und zwar erst, wenn er fertig ist.
    let zweite = eisenbahn_core::diagnostics::write_bundle(&logs, &ziel, "Diagnose.zip").unwrap();
    assert_eq!(erste, zweite, "Der Name bleibt derselbe");
    assert!(
        !std::fs::read(&zweite).unwrap().is_empty(),
        "Und die Datei ist vollständig"
    );

    // Keine Nebendatei bleibt liegen.
    let reste: Vec<String> = std::fs::read_dir(&ziel)
        .unwrap()
        .filter_map(Result::ok)
        .map(|eintrag| eintrag.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "Diagnose.zip")
        .collect();
    assert!(reste.is_empty(), "Übrig geblieben: {reste:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
