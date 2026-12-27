//! Only one process may work on a data folder (#501).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_core::instance::InstanceLock;

fn ordner(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ebv-instanz-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn ein_zweiter_start_auf_demselben_ordner_wird_abgewiesen() {
    let dir = ordner("zweiter");
    let erster = InstanceLock::acquire(&dir).expect("Der erste Start muss gehen");

    let fehler = InstanceLock::acquire(&dir).expect_err("Der zweite darf nicht");
    assert_eq!(fehler.code(), "EBV-APP-0004");

    // Und nach dem Beenden ist der Weg wieder frei — ein Schloss, das einen
    // Absturz überlebt, sperrte den Nutzer aus seiner eigenen Sammlung.
    drop(erster);
    InstanceLock::acquire(&dir).expect("Nach dem Beenden muss es wieder gehen");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn zwei_verschiedene_ordner_stoeren_einander_nicht() {
    let (a, b) = (ordner("a"), ordner("b"));
    let _eins = InstanceLock::acquire(&a).unwrap();
    let _zwei = InstanceLock::acquire(&b).unwrap();
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}
