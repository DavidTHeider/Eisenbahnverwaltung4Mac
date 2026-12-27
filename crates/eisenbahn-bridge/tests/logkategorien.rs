//! Die vier Kategorien aus Z-6.
//!
//! Z-6 nennt `app`, `db`, `io` und `ui`. Bis zuletzt registrierte die Anwendung
//! genau eine — jede Zeile landete unter `app`, und die dokumentierte
//! Filterung mit `log stream --predicate` fand nichts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_bridge::logging::{
    category_for, CATEGORY_APP, CATEGORY_DB, CATEGORY_IO, CATEGORY_UI,
};

#[test]
fn z6_nennt_genau_diese_vier() {
    // Wortlaut, nicht Sinn: die Dokumentation nennt die Kategorien in einem
    // Befehl, den ein Nutzer sich aufgeschrieben haben kann.
    assert_eq!(
        [CATEGORY_APP, CATEGORY_DB, CATEGORY_IO, CATEGORY_UI],
        ["app", "db", "io", "ui"]
    );
}

#[test]
fn die_sammlung_meldet_sich_unter_db() {
    assert_eq!(category_for("eisenbahn_core::db"), CATEGORY_DB);
    assert_eq!(category_for("eisenbahn_core::db::migrations"), CATEGORY_DB);
}

#[test]
fn alles_was_dateien_anfasst_meldet_sich_unter_io() {
    for target in [
        "eisenbahn_core::services::media",
        "eisenbahn_core::services::import_export",
        "eisenbahn_core::services::backup",
        "eisenbahn_core::services::legacy",
        "eisenbahn_core::diagnostics",
        "eisenbahn_core::paths",
    ] {
        assert_eq!(category_for(target), CATEGORY_IO, "{target} gehört zu io");
    }
}

#[test]
fn was_das_fenster_veranlasst_meldet_sich_unter_ui() {
    // Befehle sind das Einzige, was die Oberfläche erreichen kann — genau die
    // Grenze, die ein Nutzer mit „was hat das Programm getan, als ich das
    // geklickt habe" meint.
    assert_eq!(category_for("eisenbahn_bridge::commands"), CATEGORY_UI);
}

#[test]
fn alles_uebrige_faellt_auf_app_zurueck() {
    // Ein neues Modul soll irgendwo Sinnvolles landen, statt zu verschwinden.
    for target in [
        "eisenbahn_bridge",
        "eisenbahn_core::services::item",
        "eisenbahn_core::services::search",
        "something_else",
        "",
    ] {
        assert_eq!(category_for(target), CATEGORY_APP, "{target} gehört zu app");
    }
}

#[test]
fn jede_kategorie_wird_von_mindestens_einem_ziel_erreicht() {
    // Eine Kategorie, die kein Modul jemals trifft, ist eine Zeile in der
    // Dokumentation und sonst nichts.
    let ziele = [
        "eisenbahn_bridge",
        "eisenbahn_core::db",
        "eisenbahn_core::services::media",
        "eisenbahn_bridge::commands",
    ];
    let getroffen: Vec<&str> = ziele.iter().map(|target| category_for(target)).collect();

    for kategorie in [CATEGORY_APP, CATEGORY_DB, CATEGORY_IO, CATEGORY_UI] {
        assert!(
            getroffen.contains(&kategorie),
            "Kategorie `{kategorie}` wird von keinem Ziel erreicht"
        );
    }
}
