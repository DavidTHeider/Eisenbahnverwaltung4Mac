//! Wo die Anwendung ihre Sachen ablegt (#122).
//!
//! Diese Pfade stehen in `README.md`, in `docs/Wo-Ihre-Daten-liegen.md` und in
//! der Hilfe. Verschieben sie sich, findet ein Nutzer seine Sammlung nicht
//! mehr — und eine Anleitung, die ins Leere zeigt, ist schlimmer als keine.
//!
//! Geprüft wird das jeweilige System, auf dem der Test läuft; die anderen
//! stehen als Erinnerung daneben, damit niemand sie beim Umbauen übersieht.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use eisenbahn_core::paths;

/// Ohne die Überschreibung, die die Teststrecken setzen.
fn ohne_ueberschreibung<T>(arbeit: impl FnOnce() -> T) -> T {
    let vorher = std::env::var_os(paths::DATA_DIR_ENV);
    std::env::remove_var(paths::DATA_DIR_ENV);
    let ergebnis = arbeit();
    if let Some(wert) = vorher {
        std::env::set_var(paths::DATA_DIR_ENV, wert);
    }
    ergebnis
}

#[test]
fn the_documented_locations_are_the_real_ones() {
    let (daten, protokolle) =
        ohne_ueberschreibung(|| (paths::data_dir().unwrap(), paths::log_dir().unwrap()));

    let daten = daten.to_string_lossy().into_owned();
    let protokolle = protokolle.to_string_lossy().into_owned();

    {
        assert!(
            daten.ends_with("Library/Application Support/Eisenbahnverwaltung"),
            "Daten liegen in {daten}, dokumentiert ist „Library/Application Support/Eisenbahnverwaltung“"
        );
        assert!(
            protokolle.ends_with("Library/Logs/Eisenbahnverwaltung"),
            "Protokolle liegen in {protokolle}"
        );
    }
}

#[test]
fn media_documents_and_backups_sit_below_the_data_directory() {
    // Die Anleitung sagt „ein Ordner, darin alles“. Das muss stimmen, sonst
    // sichert jemand den falschen.
    let (daten, medien, dokumente, sicherungen) = ohne_ueberschreibung(|| {
        (
            paths::data_dir().unwrap(),
            paths::media_dir().unwrap(),
            paths::documents_dir().unwrap(),
            paths::backups_dir().unwrap(),
        )
    });

    for (name, pfad) in [
        ("media", medien),
        ("documents", dokumente),
        ("backups", sicherungen),
    ] {
        assert!(
            pfad.starts_with(&daten),
            "„{name}“ liegt außerhalb des Datenordners: {}",
            pfad.display()
        );
    }
}
