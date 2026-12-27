//! Was in den Datensätzen wirklich steht (#153).
//!
//! Zwei Fragen, beide vor derselben Klippe:
//!
//! * **Beim Einschalten:** was hat der Nutzer bisher eingetippt, und was davon
//!   ist dasselbe in anderer Schreibweise? Vorgeschlagen wird, entschieden
//!   wird von ihm — still zusammenzulegen hieße, über seinen Text zu verfügen.
//! * **Danach:** welche Werte stehen in Datensätzen, die der Katalog nicht
//!   kennt? Sie bleiben erhalten (Entscheidung F3); sichtbar müssen sie
//!   trotzdem sein, sonst findet er sie nie wieder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{CatalogScope, CatalogService, CatalogTarget};
use eisenbahn_core::services::item::ItemFields;
use eisenbahn_core::services::{Area, CollectionService, ItemService};

struct Aufbau {
    db: Database,
    dir: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-bestand-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("test.db")).unwrap();
    Aufbau { db, dir }
}

fn standard(db: &Database) -> i64 {
    CollectionService::new(db).ensure_default().unwrap().id
}

fn sammlung(db: &Database, name: &str) -> i64 {
    CollectionService::new(db).create(name, None).unwrap().id
}

fn datensatz(db: &Database, sammlung: i64, name: &str, hersteller: Option<&str>) -> i64 {
    ItemService::new(db)
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields {
                name: name.to_owned(),
                manufacturer: hersteller.map(str::to_owned),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id
}

fn hersteller_von(db: &Database, id: i64) -> Option<String> {
    ItemService::new(db).get(id).unwrap().fields.manufacturer
}

// --- Bestandswerte erheben ---------------------------------------------------

#[test]
fn existing_values_come_with_their_frequency_most_common_first() {
    let a = aufbau("haeufigkeit");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    for i in 0..3 {
        datensatz(&a.db, s, &format!("Roco {i}"), Some("Roco"));
    }
    datensatz(&a.db, s, "Märklin 1", Some("Märklin"));
    datensatz(&a.db, s, "Piko 1", Some("Piko"));
    datensatz(&a.db, s, "Piko 2", Some("Piko"));

    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();

    assert_eq!(
        vorschlaege
            .iter()
            .map(|v| (v.value.as_str(), v.count))
            .collect::<Vec<_>>(),
        vec![("Roco", 3), ("Piko", 2), ("Märklin", 1)],
    );
}

#[test]
fn spellings_of_one_value_are_grouped_and_the_most_common_one_is_proposed() {
    // Zusammengelegt wird **vorgeschlagen**, nicht getan: die Schreibweisen
    // stehen daneben, damit der Nutzer sieht, worüber er entscheidet.
    let a = aufbau("schreibweisen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, s, "A", Some("Märklin"));
    datensatz(&a.db, s, "B", Some("MÄRKLIN"));
    datensatz(&a.db, s, "C", Some("MÄRKLIN"));
    datensatz(&a.db, s, "D", Some("  marklin  "));

    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();

    assert_eq!(vorschlaege.len(), 1, "Eine Gruppe, nicht drei Einträge");
    let gruppe = &vorschlaege[0];
    assert_eq!(gruppe.value, "MÄRKLIN", "Die häufigste Schreibweise");
    assert_eq!(gruppe.count, 4);
    // Die häufigste zuerst. Bei Gleichstand entscheidet die Sortierung der
    // Datenbank — welche der beiden einmaligen Schreibweisen vorn steht, ist
    // keine Zusage, die diese Anwendung machen müsste.
    assert_eq!(gruppe.spellings[0], "MÄRKLIN");
    let mut uebrige = gruppe.spellings[1..].to_vec();
    uebrige.sort();
    assert_eq!(uebrige, vec!["Märklin", "marklin"]);
}

#[test]
fn empty_values_and_the_trash_are_left_out() {
    let a = aufbau("leer-und-papierkorb");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, s, "Ohne", None);
    datensatz(&a.db, s, "Leer", Some("   "));
    let weg = datensatz(&a.db, s, "Weggeworfen", Some("Roco"));
    ItemService::new(&a.db).delete(weg).unwrap();
    datensatz(&a.db, s, "Da", Some("Märklin"));

    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();

    assert_eq!(
        vorschlaege
            .iter()
            .map(|v| v.value.as_str())
            .collect::<Vec<_>>(),
        vec!["Märklin"],
    );
}

#[test]
fn only_the_asked_collection_is_looked_at() {
    let a = aufbau("sammlung");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, eine, "A", Some("Märklin"));
    datensatz(&a.db, andere, "B", Some("Roco"));

    assert_eq!(
        dienst
            .existing_values("manufacturer", eine)
            .unwrap()
            .iter()
            .map(|v| v.value.as_str())
            .collect::<Vec<_>>(),
        vec!["Märklin"],
    );
}

// --- Übernehmen --------------------------------------------------------------

#[test]
fn adopting_a_selection_creates_the_entries_in_the_given_order() {
    let a = aufbau("uebernehmen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, s, "A", Some("Märklin"));
    datensatz(&a.db, s, "B", Some("Roco"));
    datensatz(&a.db, s, "C", Some("Piko"));

    let angelegt = dienst
        .adopt(
            "manufacturer",
            CatalogTarget::Global,
            &["Piko", "Märklin", "Roco"],
        )
        .unwrap();

    assert_eq!(angelegt, 3);
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();
    assert_eq!(
        dienst
            .entries("manufacturer", s)
            .unwrap()
            .iter()
            .map(|e| e.value.as_str())
            .collect::<Vec<_>>(),
        vec!["Piko", "Märklin", "Roco"],
    );
}

#[test]
fn adopting_the_same_value_twice_is_not_an_error_and_creates_it_once() {
    // Der Nutzer wählt aus einer Vorschlagsliste. Dass er dabei versehentlich
    // zweimal dasselbe erwischt — oder einen Wert, den er vorhin schon
    // angelegt hat —, darf ihn nicht mit einem Fehler aufhalten.
    let a = aufbau("uebernehmen-doppelt");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    let angelegt = dienst
        .adopt(
            "manufacturer",
            CatalogTarget::Global,
            &["Märklin", "MARKLIN", "Roco"],
        )
        .unwrap();

    assert_eq!(angelegt, 1, "Nur „Roco“ ist neu");
    assert_eq!(dienst.all_entries("manufacturer", s).unwrap().len(), 2);
}

#[test]
fn adopting_changes_no_record() {
    let a = aufbau("uebernehmen-datensaetze");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let id = datensatz(&a.db, s, "A", Some("märklin"));
    let vorher = hersteller_von(&a.db, id);
    dienst
        .adopt("manufacturer", CatalogTarget::Global, &["Märklin"])
        .unwrap();

    assert_eq!(
        hersteller_von(&a.db, id),
        vorher,
        "Das Übernehmen legt Einträge an — es fasst keinen Datensatz an"
    );
    assert_eq!(vorher.as_deref(), Some("märklin"));
}

// --- Katalogfremde Werte -----------------------------------------------------

#[test]
fn foreign_values_are_the_ones_the_catalogue_does_not_know() {
    let a = aufbau("fremd");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();

    datensatz(&a.db, s, "A", Some("Märklin"));
    datensatz(&a.db, s, "B", Some("MARKLIN"));
    datensatz(&a.db, s, "C", Some("Roco"));
    datensatz(&a.db, s, "D", Some("Roco"));
    datensatz(&a.db, s, "E", Some("Piko"));

    let fremd = dienst.foreign_values("manufacturer", s).unwrap();

    assert_eq!(
        fremd
            .iter()
            .map(|v| (v.value.as_str(), v.count))
            .collect::<Vec<_>>(),
        vec![("Roco", 2), ("Piko", 1)],
        "„MARKLIN“ ist dieselbe Faltung wie „Märklin“ und damit bekannt"
    );
}

#[test]
fn a_deactivated_entry_makes_its_value_foreign_again() {
    // Es verschwindet aus der Auswahl, bleibt aber in Datensätzen — genau der
    // Fall, für den es den Bericht gibt.
    let a = aufbau("fremd-deaktiviert");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();
    datensatz(&a.db, s, "A", Some("Märklin"));

    assert!(dienst.foreign_values("manufacturer", s).unwrap().is_empty());

    dienst.set_active(eintrag.id, false).unwrap();
    assert_eq!(
        dienst.foreign_values("manufacturer", s).unwrap()[0].value,
        "Märklin"
    );
}

#[test]
fn a_field_without_a_catalogue_reports_nothing_as_foreign() {
    // Ohne eingeschalteten Katalog ist jeder Wert richtig. Eine Liste voller
    // „unbekannter" Werte wäre schlicht die Liste aller Werte.
    let a = aufbau("fremd-ohne-katalog");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, s, "A", Some("Märklin"));

    assert!(dienst.foreign_values("manufacturer", s).unwrap().is_empty());
}

// --- Abbilden ----------------------------------------------------------------

#[test]
fn mapping_moves_every_spelling_of_the_value_onto_the_target() {
    let a = aufbau("abbilden");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();

    let eins = datensatz(&a.db, s, "A", Some("Maerklin"));
    let zwei = datensatz(&a.db, s, "B", Some("MAERKLIN"));
    let fremd = datensatz(&a.db, s, "C", Some("Roco"));

    assert_eq!(
        dienst
            .map_value("manufacturer", s, "Maerklin", "Märklin")
            .unwrap(),
        2
    );

    assert_eq!(hersteller_von(&a.db, eins).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, zwei).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, fremd).as_deref(), Some("Roco"));
    assert!(dienst
        .foreign_values("manufacturer", s)
        .unwrap()
        .iter()
        .all(|v| v.value != "Maerklin"));
}

#[test]
fn mapping_stays_inside_the_collection_it_was_asked_for() {
    let a = aufbau("abbilden-sammlung");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let hier = datensatz(&a.db, eine, "A", Some("Maerklin"));
    let dort = datensatz(&a.db, andere, "B", Some("Maerklin"));

    assert_eq!(
        dienst
            .map_value("manufacturer", eine, "Maerklin", "Märklin")
            .unwrap(),
        1
    );
    assert_eq!(hersteller_von(&a.db, hier).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, dort).as_deref(), Some("Maerklin"));
}

#[test]
fn mapping_onto_nothing_is_refused() {
    let a = aufbau("abbilden-leer");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);
    datensatz(&a.db, s, "A", Some("Maerklin"));

    assert!(dienst
        .map_value("manufacturer", s, "Maerklin", "  ")
        .is_err());
    assert!(dienst
        .map_value("manufacturer", s, "  ", "Märklin")
        .is_err());
}

// --- Nichts geht verloren ----------------------------------------------------

#[test]
fn switching_a_catalogue_on_leaves_every_record_untouched() {
    // Das harte Kriterium von Entscheidung F3, hier auf Dienstebene: das
    // Erheben, das Übernehmen und das Einschalten fassen keinen Datensatz an.
    let a = aufbau("nichts-verloren");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let werte = ["Märklin", "  märklin ", "Roco", "", "Fleischmann"];
    let ids: Vec<i64> = werte
        .iter()
        .enumerate()
        .map(|(i, wert)| datensatz(&a.db, s, &format!("Modell {i}"), Some(wert)))
        .collect();
    let vorher: Vec<Option<String>> = ids.iter().map(|id| hersteller_von(&a.db, *id)).collect();

    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();
    let auswahl: Vec<&str> = vorschlaege.iter().map(|v| v.value.as_str()).collect();
    dienst
        .adopt("manufacturer", CatalogTarget::Global, &auswahl)
        .unwrap();
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();

    let nachher: Vec<Option<String>> = ids.iter().map(|id| hersteller_von(&a.db, *id)).collect();
    assert_eq!(vorher, nachher, "Ein Datensatz hat sich verändert");
}

// --- Tempo -------------------------------------------------------------------

#[test]
fn gathering_over_ten_thousand_records_stays_brisk() {
    // Z-2 gibt für die Schnellsuche 80 ms vor; dies ist derselbe Zugriff. Die
    // Schranke hier ist bewusst weiter — der Test läuft, während der Rechner
    // übersetzt. Gemessen wird mit `just bench`.
    let a = aufbau("tempo");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    a.db.with_connection(|conn| {
        let tx = conn.unchecked_transaction()?;
        for i in 0..10_000 {
            tx.execute(
                "INSERT INTO items (collection_id, area, name, manufacturer) \
                 VALUES (?1, 'Sammlung', ?2, ?3)",
                rusqlite::params![s, format!("Modell {i}"), format!("Hersteller {}", i % 250)],
            )?;
        }
        tx.commit()
    })
    .unwrap();

    let begonnen = std::time::Instant::now();
    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();
    let gedauert = begonnen.elapsed();

    assert_eq!(vorschlaege.len(), 250);
    assert!(
        gedauert < std::time::Duration::from_millis(500),
        "Das Erheben über 10 000 Datensätze dauerte {gedauert:?}"
    );
}

#[test]
fn a_group_that_overtakes_another_after_merging_moves_up() {
    // Die Datenbank sortiert nach der Häufigkeit **einer** Schreibweise. Erst
    // beim Zusammenlegen entsteht die Summe — und die kann die Reihenfolge
    // umkehren. Ohne ein Nachsortieren stünde der seltenere Wert oben, und der
    // Nutzer hakte beim Einschalten die falschen zuerst ab.
    let a = aufbau("ueberholt");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    datensatz(&a.db, s, "A", Some("Roco"));
    datensatz(&a.db, s, "B", Some("Roco"));
    // Dreimal derselbe Wert, aber in drei Schreibweisen — jede für sich
    // seltener als „Roco".
    datensatz(&a.db, s, "C", Some("Märklin"));
    datensatz(&a.db, s, "D", Some("MÄRKLIN"));
    datensatz(&a.db, s, "E", Some("marklin"));

    let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();

    // Geprüft wird die Gruppe, nicht die Schreibweise: welche der drei
    // gleich häufigen vorn steht, entscheidet die Sortierung der Datenbank.
    assert_eq!(
        (vorschlaege[0].normalized.as_str(), vorschlaege[0].count),
        ("marklin", 3),
        "Drei zusammen schlagen zwei"
    );
    assert_eq!(vorschlaege[1].value, "Roco");
}

// --- Der Round-Trip (#157) ---------------------------------------------------

#[test]
fn on_off_on_leaves_every_single_field_value_untouched() {
    // Das harte Kriterium des ganzen Vorhabens. Geprüft wird nicht „ungefähr
    // dasselbe", sondern jeder Feldwert zeichengleich — mit Umlauten, mit
    // Leerzeichen am Rand, mit leeren Feldern und mit einem Wert, den der
    // Katalog nie kennengelernt hat.
    let a = aufbau("round-trip");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let werte = [
        Some("Märklin"),
        Some("MÄRKLIN"),
        Some("  marklin  "),
        Some("Fleischmann"),
        Some(""),
        None,
    ];
    let ids: Vec<i64> = werte
        .iter()
        .enumerate()
        .map(|(i, wert)| datensatz(&a.db, s, &format!("Modell {i}"), *wert))
        .collect();
    let vorher: Vec<Option<String>> = ids.iter().map(|id| hersteller_von(&a.db, *id)).collect();

    for durchgang in 1..=3 {
        // Einschalten: Bestandswerte erheben, übernehmen, Katalog scharf.
        let vorschlaege = dienst.existing_values("manufacturer", s).unwrap();
        let auswahl: Vec<&str> = vorschlaege.iter().map(|v| v.value.as_str()).collect();
        dienst
            .adopt("manufacturer", CatalogTarget::Global, &auswahl)
            .unwrap();
        dienst
            .set_setting("manufacturer", None, true, CatalogScope::Combined)
            .unwrap();

        assert!(
            dienst.setting("manufacturer", s).unwrap().enabled,
            "Durchgang {durchgang}: eingeschaltet"
        );

        // Ausschalten: zurück auf Freitext, Katalog bleibt.
        let eintraege = dienst.all_entries("manufacturer", s).unwrap();
        dienst
            .set_setting("manufacturer", None, false, CatalogScope::Combined)
            .unwrap();

        assert!(!dienst.setting("manufacturer", s).unwrap().enabled);
        assert_eq!(
            dienst.all_entries("manufacturer", s).unwrap(),
            eintraege,
            "Durchgang {durchgang}: das Ausschalten hat den Katalog angetastet"
        );

        let nachher: Vec<Option<String>> =
            ids.iter().map(|id| hersteller_von(&a.db, *id)).collect();
        assert_eq!(
            vorher, nachher,
            "Durchgang {durchgang}: ein Datensatz hat sich verändert"
        );
    }
}

#[test]
fn switching_back_on_restores_the_configuration_that_was_there() {
    // Einträge, Reihenfolge, Geltungsbereich **und** Ausblendungen. Wäre eines
    // davon fort, wäre das erneute Einschalten kein Wiederherstellen, sondern
    // ein Neuanfang.
    let a = aufbau("wiederherstellen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let m = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let r = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Collection(s), "Piko")
        .unwrap();
    dienst.reorder("manufacturer", s, &[r.id, m.id]).unwrap();
    dienst.set_hidden(m.id, s, true).unwrap();
    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Collection)
        .unwrap();

    let stand = dienst.setting("manufacturer", s).unwrap();
    let alle = dienst.all_entries("manufacturer", s).unwrap();
    let angeboten = dienst.entries("manufacturer", s).unwrap();

    dienst
        .set_setting("manufacturer", None, false, stand.scope)
        .unwrap();
    dienst
        .set_setting("manufacturer", None, true, stand.scope)
        .unwrap();

    assert_eq!(dienst.setting("manufacturer", s).unwrap(), stand);
    assert_eq!(dienst.all_entries("manufacturer", s).unwrap(), alle);
    assert_eq!(
        dienst.entries("manufacturer", s).unwrap(),
        angeboten,
        "Auch die Ausblendung muss überlebt haben"
    );
}
