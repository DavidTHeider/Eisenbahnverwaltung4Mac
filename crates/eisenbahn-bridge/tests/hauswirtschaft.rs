//! The work after opening stays in the folder it was given (#475, #480).
//!
//! No race is run here on purpose. Two threads that hopefully meet in the wrong
//! order test luck, not the cause. The task is created while profile A applies,
//! then the process-wide profile moves to B, then the work runs: whatever now
//! reaches into B's folder did not carry its paths along.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use eisenbahn_core::db::Database;
use eisenbahn_core::paths;

/// Das kleinste gültige PNG: ein Bildpunkt.
const EIN_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// Räumt Prozesszustand und Ordner wieder ab — auch wenn der Test fehlschlägt.
///
/// `DATA_DIR_ENV` und das aktive Profil sind Zustand des **Prozesses**. Bliebe
/// eines davon stehen, liefe der nächste Test dieser Datei im falschen Ordner.
struct Aufbau {
    wurzel: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        paths::set_active_profile(None);
        std::env::remove_var(paths::DATA_DIR_ENV);
        let _ = std::fs::remove_dir_all(&self.wurzel);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let wurzel = std::env::temp_dir().join(format!("ebv-hauswirt-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&wurzel);
    std::fs::create_dir_all(&wurzel).unwrap();
    std::env::set_var(paths::DATA_DIR_ENV, &wurzel);
    Aufbau { wurzel }
}

/// Legt ein Profil an und gibt seinen Datenordner zurück.
fn profil(slug: &str) -> std::path::PathBuf {
    paths::set_active_profile(Some(slug));
    let ordner = paths::data_dir().unwrap();
    paths::ensure_dir(&ordner).unwrap();
    ordner
}

/// Die Hauswirtschaft arbeitet im Ordner, den sie mitbekommen hat.
#[test]
fn die_hauswirtschaft_bleibt_im_profil_das_sie_beauftragt_hat() {
    let _a = aufbau("profil");

    // --- Profil A: eine Sammlung mit einem abgelaufenen Papierkorbeintrag ---
    let ordner_a = profil("a");
    let db = Arc::new(Database::open(&paths::database_file().unwrap()).unwrap());
    let medien = eisenbahn_core::services::media::MediaService::new(db.as_ref(), &ordner_a);
    let dienste = eisenbahn_core::services::ItemService::new(db.as_ref());

    let sammlung = eisenbahn_core::services::CollectionService::new(db.as_ref())
        .create("Prüfstand", None)
        .unwrap()
        .id;
    let satz = dienste
        .create(
            sammlung,
            eisenbahn_core::services::item::Area::Sammlung,
            &eisenbahn_core::services::item::ItemFields {
                name: "BR 01".to_owned(),
                ..Default::default()
            },
        )
        .unwrap();

    let quelldatei = ordner_a.join("vorlage.png");
    std::fs::write(&quelldatei, EIN_PIXEL_PNG).unwrap();
    let anhang = medien.attach(satz.id, &quelldatei).unwrap();
    let relativ = anhang.path.clone();

    dienste.delete(satz.id).unwrap();
    // Über die Frist hinaus altern lassen — sonst ist nichts fällig.
    db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', '-400 days') WHERE id = ?1",
            [satz.id],
        )
    })
    .unwrap();

    // --- Der Auftrag entsteht, während A gilt ---
    let auftrag =
        eisenbahn_bridge::housekeeping::Housekeeping::new(Arc::clone(&db), ordner_a.clone(), None);

    // --- …und jetzt schließt jemand Profil B auf (#362: ohne Neustart) ---
    let ordner_b = profil("b");
    // B hat denselben Bestand — etwa nach einer Wiederherstellung oder einer
    // Kopie. Damit trägt B **dieselben relativen Pfade** wie A, und genau daran
    // hängt der Schaden.
    std::fs::copy(
        ordner_a.join("eisenbahnverwaltung.db"),
        ordner_b.join("eisenbahnverwaltung.db"),
    )
    .unwrap();
    let bild_von_b = ordner_b.join(&relativ);
    std::fs::create_dir_all(bild_von_b.parent().unwrap()).unwrap();
    std::fs::write(&bild_von_b, EIN_PIXEL_PNG).unwrap();

    auftrag.run();

    // Die Datei von B ist die von B. Sie geht niemanden etwas an, der die
    // Sammlung von A aufräumt.
    assert!(
        bild_von_b.exists(),
        "Die Hauswirtschaft von Profil A hat eine Datei aus Profil B gelöscht: {bild_von_b:?}"
    );
    // Und die Sicherung von A liegt bei A, nicht bei B.
    assert!(
        !ordner_b.join("backups").exists(),
        "Die Sicherung von Profil A ist im Sicherungsordner von Profil B gelandet — \
         dort schiebt die Rotation eine brauchbare B-Sicherung hinaus."
    );
    assert!(
        sicherungen(&ordner_a) > 0,
        "Profil A hat gar keine Sicherung bekommen"
    );
    // Zur Gegenprobe: In A ist wirklich aufgeräumt worden. Sonst wäre der Test
    // auch dann grün, wenn die Hauswirtschaft überhaupt nichts täte.
    assert!(
        !ordner_a.join(&relativ).exists(),
        "In Profil A wurde nicht aufgeräumt — dann prüft dieser Test nichts."
    );
}

fn sicherungen(ordner: &std::path::Path) -> usize {
    std::fs::read_dir(ordner.join("backups"))
        .map(|eintraege| eintraege.flatten().count())
        .unwrap_or(0)
}
