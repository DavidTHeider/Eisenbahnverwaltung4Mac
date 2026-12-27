//! Kataloge pflegen (#152).
//!
//! Alles hier hat eine Folge für Datensätze, die es schon gibt. Deshalb steht
//! über jedem Test dieselbe Frage: **was passiert mit dem, was der Nutzer schon
//! eingetragen hat?** Ein Umbenennen, das die Datensätze stehen lässt, macht
//! aus jedem von ihnen einen katalogfremden Wert; ein Löschen ohne Ersatz
//! hinterlässt leere Felder. Beides wäre stiller Schaden.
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
        "ebv-pflege-{label}-{}-{:?}",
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

/// Ein Datensatz mit gesetztem Hersteller.
fn datensatz(db: &Database, sammlung: i64, name: &str, hersteller: &str) -> i64 {
    ItemService::new(db)
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields {
                name: name.to_owned(),
                manufacturer: Some(hersteller.to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id
}

fn hersteller_von(db: &Database, id: i64) -> Option<String> {
    ItemService::new(db).get(id).unwrap().fields.manufacturer
}

fn werte(db: &Database, feld: &str, sammlung: i64) -> Vec<String> {
    CatalogService::new(db)
        .all_entries(feld, sammlung)
        .unwrap()
        .into_iter()
        .map(|e| e.value)
        .collect()
}

// --- Anlegen -----------------------------------------------------------------

#[test]
fn a_new_entry_lands_at_the_end_of_its_scope() {
    let a = aufbau("anlegen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Collection(s), "Piko")
        .unwrap();

    assert_eq!(
        werte(&a.db, "manufacturer", s),
        vec!["Märklin", "Roco", "Piko"]
    );
}

#[test]
fn a_value_that_already_exists_after_folding_is_reported_not_duplicated() {
    let a = aufbau("dublette");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let fehler = dienst
        .add("manufacturer", CatalogTarget::Global, "  MARKLIN ")
        .unwrap_err()
        .to_user_error();

    assert_eq!(fehler.code, "EBV-CAT-0002");
    assert_eq!(werte(&a.db, "manufacturer", s).len(), 1);
}

#[test]
fn an_empty_entry_is_refused() {
    let a = aufbau("leer");
    standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    assert!(dienst
        .add("manufacturer", CatalogTarget::Global, "   ")
        .is_err());
}

// --- Umbenennen zieht die Datensätze nach ------------------------------------

#[test]
fn renaming_carries_every_record_along() {
    // Der teuerste Fehler dieses Issues wäre, die Datensätze stehen zu lassen:
    // aus jedem würde ein katalogfremder Wert, und der Nutzer sähe nach einer
    // Korrektur der Schreibweise plötzlich überall eine Warnung.
    let a = aufbau("umbenennen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    let eins = datensatz(&a.db, s, "BR 01", "Maerklin");
    let zwei = datensatz(&a.db, s, "BR 03", "maerklin");
    let fremd = datensatz(&a.db, s, "V 200", "Roco");

    let betroffen = dienst.rename(eintrag.id, "Märklin").unwrap();

    assert_eq!(betroffen, 2, "Beide Schreibweisen zählen als derselbe Wert");
    assert_eq!(hersteller_von(&a.db, eins).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, zwei).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, fremd).as_deref(), Some("Roco"));
    assert_eq!(werte(&a.db, "manufacturer", s), vec!["Märklin"]);
}

#[test]
fn renaming_a_collection_entry_leaves_other_collections_alone() {
    let a = aufbau("umbenennen-sammlung");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Collection(eine), "Maerklin")
        .unwrap();
    let hier = datensatz(&a.db, eine, "BR 01", "Maerklin");
    let dort = datensatz(&a.db, andere, "BR 03", "Maerklin");

    assert_eq!(dienst.rename(eintrag.id, "Märklin").unwrap(), 1);
    assert_eq!(hersteller_von(&a.db, hier).as_deref(), Some("Märklin"));
    assert_eq!(
        hersteller_von(&a.db, dort).as_deref(),
        Some("Maerklin"),
        "Ein Eintrag der einen Sammlung darf die andere nicht anfassen"
    );
}

#[test]
fn renaming_onto_an_existing_value_is_refused_rather_than_merged() {
    // Stilles Verschmelzen wäre eine Entscheidung über fremde Daten. Der Nutzer
    // soll sie treffen — über Löschen mit Ersatzwert.
    let a = aufbau("verschmelzen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let zweiter = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    let datensatz = datensatz(&a.db, s, "V 200", "Roco");

    let fehler = dienst
        .rename(zweiter.id, "MÄRKLIN")
        .unwrap_err()
        .to_user_error();

    assert_eq!(fehler.code, "EBV-CAT-0002");
    assert_eq!(
        werte(&a.db, "manufacturer", s).len(),
        2,
        "Nichts verschmolzen"
    );
    assert_eq!(hersteller_von(&a.db, datensatz).as_deref(), Some("Roco"));
}

#[test]
fn a_failure_halfway_through_a_rename_leaves_nothing_half_changed() {
    let a = aufbau("transaktion");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    let ids: Vec<i64> = (0..50)
        .map(|i| datensatz(&a.db, s, &format!("Modell {i}"), "Maerklin"))
        .collect();

    // Ein Wert, den die Datenbank nicht annimmt: der eindeutige Teilindex
    // schlägt zu, nachdem die Datensätze bereits geschrieben wären.
    dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    assert!(dienst.rename(eintrag.id, "roco").is_err());

    for id in ids {
        assert_eq!(
            hersteller_von(&a.db, id).as_deref(),
            Some("Maerklin"),
            "Ein gescheitertes Umbenennen hat Datensätze verändert"
        );
    }
}

// --- Sortieren ---------------------------------------------------------------

#[test]
fn a_new_order_applies_in_exactly_that_sequence() {
    let a = aufbau("sortieren");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let m = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let r = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    let p = dienst
        .add("manufacturer", CatalogTarget::Global, "Piko")
        .unwrap();

    dienst
        .reorder("manufacturer", s, &[p.id, m.id, r.id])
        .unwrap();

    assert_eq!(
        werte(&a.db, "manufacturer", s),
        vec!["Piko", "Märklin", "Roco"]
    );
}

#[test]
fn entries_left_out_of_a_reorder_keep_their_place_behind_the_named_ones() {
    let a = aufbau("sortieren-teil");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let m = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let r = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Global, "Piko")
        .unwrap();

    dienst.reorder("manufacturer", s, &[r.id, m.id]).unwrap();

    assert_eq!(
        werte(&a.db, "manufacturer", s),
        vec!["Roco", "Märklin", "Piko"]
    );
}

// --- Verwendung --------------------------------------------------------------

#[test]
fn usage_counts_every_record_that_carries_the_value() {
    let a = aufbau("verwendung");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    datensatz(&a.db, eine, "BR 01", "Märklin");
    datensatz(&a.db, eine, "BR 03", "MÄRKLIN");
    datensatz(&a.db, andere, "BR 05", "Märklin");
    datensatz(&a.db, andere, "V 200", "Roco");

    let verwendung = dienst.usage(eintrag.id).unwrap();

    assert_eq!(verwendung.total, 3);
    assert_eq!(
        verwendung.per_collection,
        vec![(eine, 2), (andere, 1)],
        "Je Sammlung, damit der Nutzer sieht, wo es ihn trifft"
    );
}

#[test]
fn a_record_in_the_trash_does_not_count_as_a_use() {
    let a = aufbau("papierkorb");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let id = datensatz(&a.db, s, "BR 01", "Märklin");
    ItemService::new(&a.db).delete(id).unwrap();

    assert_eq!(dienst.usage(eintrag.id).unwrap().total, 0);
}

// --- Löschen -----------------------------------------------------------------

#[test]
fn an_unused_entry_goes_without_a_question() {
    let a = aufbau("loeschen-frei");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    assert_eq!(dienst.delete(eintrag.id, None).unwrap(), 0);
    assert!(werte(&a.db, "manufacturer", s).is_empty());
}

#[test]
fn deleting_a_used_entry_without_a_replacement_is_refused_and_says_how_many() {
    let a = aufbau("loeschen-benutzt");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let id = datensatz(&a.db, s, "BR 01", "Märklin");

    let fehler = dienst.delete(eintrag.id, None).unwrap_err().to_user_error();

    assert_eq!(fehler.code, "EBV-CAT-0003");
    assert!(
        fehler.reason.as_deref().is_some_and(|r| r.contains('1')),
        "Die Anzahl muss in der Meldung stehen: {:?}",
        fehler.reason
    );
    assert_eq!(hersteller_von(&a.db, id).as_deref(), Some("Märklin"));
    assert_eq!(werte(&a.db, "manufacturer", s).len(), 1);
}

#[test]
fn deleting_with_a_replacement_moves_the_records_over() {
    let a = aufbau("loeschen-ersatz");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let alt = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let eins = datensatz(&a.db, s, "BR 01", "Maerklin");
    let zwei = datensatz(&a.db, s, "BR 03", "Roco");

    assert_eq!(dienst.delete(alt.id, Some("Märklin")).unwrap(), 1);

    assert_eq!(hersteller_von(&a.db, eins).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, zwei).as_deref(), Some("Roco"));
    assert_eq!(werte(&a.db, "manufacturer", s), vec!["Märklin"]);
}

#[test]
fn a_shipped_entry_cannot_be_deleted_but_can_be_deactivated() {
    let a = aufbau("mitgeliefert");
    let s = standard(&a.db);
    eisenbahn_core::services::SettingsService::new(&a.db)
        .seed_system_values()
        .unwrap();
    let dienst = CatalogService::new(&a.db);

    let kategorie = dienst.all_entries("category", s).unwrap().remove(0);
    assert!(kategorie.is_system);

    assert!(dienst.delete(kategorie.id, None).is_err());

    dienst.set_active(kategorie.id, false).unwrap();
    assert!(dienst
        .entries("category", s)
        .unwrap()
        .iter()
        .all(|e| e.id != kategorie.id));
    assert!(dienst
        .all_entries("category", s)
        .unwrap()
        .iter()
        .any(|e| e.id == kategorie.id));
}

// --- Ausblenden --------------------------------------------------------------

#[test]
fn hiding_a_global_entry_is_reversible_and_local() {
    let a = aufbau("ausblenden");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    dienst.set_hidden(eintrag.id, eine, true).unwrap();
    assert!(dienst.entries("manufacturer", eine).unwrap().is_empty());
    assert_eq!(dienst.entries("manufacturer", andere).unwrap().len(), 1);

    dienst.set_hidden(eintrag.id, eine, false).unwrap();
    assert_eq!(dienst.entries("manufacturer", eine).unwrap().len(), 1);
}

#[test]
fn a_hidden_entry_stays_visible_in_the_maintenance_view() {
    // Sonst ist Ausblenden eine Falle: der Eintrag verschwindet auch aus der
    // Pflege, und niemand kann ihn je wieder hervorholen (#261).
    let a = aufbau("ausblenden-pflege");
    let eine = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    dienst.set_hidden(eintrag.id, eine, true).unwrap();

    let alle = dienst.all_entries("manufacturer", eine).unwrap();
    let gefunden = alle
        .iter()
        .find(|e| e.id == eintrag.id)
        .expect("Die Pflege zeigt auch Ausgeblendetes");
    assert!(gefunden.hidden, "und sagt dazu, dass es ausgeblendet ist");

    // Das Formular sieht ihn weiterhin nicht.
    assert!(dienst.entries("manufacturer", eine).unwrap().is_empty());

    dienst.set_hidden(eintrag.id, eine, false).unwrap();
    assert!(!dienst
        .all_entries("manufacturer", eine)
        .unwrap()
        .iter()
        .any(|e| e.hidden));
}

#[test]
fn only_a_global_entry_can_be_hidden_in_a_collection() {
    // Ein Eintrag, der ohnehin nur zu einer Sammlung gehört, wird dort gelöscht
    // oder deaktiviert. Ihn zusätzlich ausblenden zu können wären zwei Wege für
    // dieselbe Sache — und zwei Wege, die auseinanderlaufen.
    let a = aufbau("ausblenden-eigen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Collection(s), "Piko")
        .unwrap();

    assert!(dienst.set_hidden(eintrag.id, s, true).is_err());
}

// --- Einstellen --------------------------------------------------------------

#[test]
fn switching_a_catalogue_on_and_off_keeps_its_scope() {
    let a = aufbau("einstellen");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Collection)
        .unwrap();
    let stand = dienst.setting("manufacturer", s).unwrap();
    assert!(stand.enabled);
    assert_eq!(stand.scope, CatalogScope::Collection);

    dienst
        .set_setting("manufacturer", None, false, CatalogScope::Collection)
        .unwrap();
    let aus = dienst.setting("manufacturer", s).unwrap();
    assert!(!aus.enabled);
    assert_eq!(
        aus.scope,
        CatalogScope::Collection,
        "Der Geltungsbereich überlebt das Ausschalten — sonst wäre das erneute \
         Einschalten kein Wiederherstellen"
    );
}

#[test]
fn a_setting_can_be_made_for_one_collection_and_taken_back_again() {
    let a = aufbau("einstellen-sammlung");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .set_setting("manufacturer", None, true, CatalogScope::Combined)
        .unwrap();
    dienst
        .set_setting("manufacturer", Some(s), false, CatalogScope::Global)
        .unwrap();
    assert!(!dienst.setting("manufacturer", s).unwrap().enabled);

    dienst.clear_setting("manufacturer", s).unwrap();
    let zurueck = dienst.setting("manufacturer", s).unwrap();
    assert!(
        zurueck.enabled,
        "Ohne eigene Zeile gilt wieder die allgemeine"
    );
    assert!(!zurueck.collection_specific);
}

// --- Randfälle --------------------------------------------

#[test]
fn a_global_rename_does_not_reach_a_collection_that_holds_the_value_itself() {
    // Die einzige Klausel, die das verhindert, war von keinem Test ausgelöst:
    // man konnte sie ersatzlos streichen, und alles blieb grün. Für einen
    // Nutzer heißt der Fehler: er korrigiert eine Schreibweise sammlungs-
    // übergreifend, und in einer Sammlung, die den Wert eigens führt, ändern
    // sich Datensätze, die niemand gemeint hat.
    let a = aufbau("global-vs-eigen");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let global = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    // Dieselbe Faltung, eigener Eintrag der zweiten Sammlung.
    dienst
        .add(
            "manufacturer",
            CatalogTarget::Collection(andere),
            "MAERKLIN",
        )
        .unwrap();

    let hier = datensatz(&a.db, eine, "BR 01", "Maerklin");
    let dort = datensatz(&a.db, andere, "BR 03", "Maerklin");

    let verwendung = dienst.usage(global.id).unwrap();
    assert_eq!(verwendung.total, 1, "Nur der Datensatz der ersten Sammlung");
    assert_eq!(verwendung.per_collection, vec![(eine, 1)]);

    assert_eq!(dienst.rename(global.id, "Märklin").unwrap(), 1);
    assert_eq!(hersteller_von(&a.db, hier).as_deref(), Some("Märklin"));
    assert_eq!(
        hersteller_von(&a.db, dort).as_deref(),
        Some("Maerklin"),
        "Dort gehört der Wert dem eigenen Eintrag"
    );
}

#[test]
fn a_global_deletion_with_a_replacement_stops_at_the_same_border() {
    let a = aufbau("global-loeschen");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let global = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    dienst
        .add(
            "manufacturer",
            CatalogTarget::Collection(andere),
            "MAERKLIN",
        )
        .unwrap();
    let hier = datensatz(&a.db, eine, "BR 01", "Maerklin");
    let dort = datensatz(&a.db, andere, "BR 03", "Maerklin");
    // Seit #228 muss ein Ersatzwert im Katalog stehen.
    let _ = CatalogService::new(&a.db).add("manufacturer", CatalogTarget::Global, "Roco");

    assert_eq!(dienst.delete(global.id, Some("Roco")).unwrap(), 1);
    assert_eq!(hersteller_von(&a.db, hier).as_deref(), Some("Roco"));
    assert_eq!(hersteller_von(&a.db, dort).as_deref(), Some("Maerklin"));
}

#[test]
fn a_record_in_the_trash_is_carried_along_even_though_it_did_not_count() {
    // Bewusst ungleich: gezählt wird ohne Papierkorb — was weggeworfen wurde,
    // ist nicht „in Verwendung", und einen Ersatzwert dafür zu verlangen wäre
    // absurd. Geschrieben wird **mit**: Gelöschtes kommt 30 Tage lang zurück
    // (Z-4), und es soll nicht mit einem Wert zurückkommen, den der Katalog
    // nicht mehr kennt.
    let a = aufbau("papierkorb-mit");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Maerklin")
        .unwrap();
    let sichtbar = datensatz(&a.db, s, "BR 01", "Maerklin");
    let weggeworfen = datensatz(&a.db, s, "BR 03", "Maerklin");
    ItemService::new(&a.db).delete(weggeworfen).unwrap();

    assert_eq!(
        dienst.usage(eintrag.id).unwrap().total,
        1,
        "Ohne Papierkorb"
    );
    assert_eq!(
        dienst.rename(eintrag.id, "Märklin").unwrap(),
        2,
        "Mit Papierkorb"
    );

    assert_eq!(hersteller_von(&a.db, sichtbar).as_deref(), Some("Märklin"));
    assert_eq!(
        hersteller_von(&a.db, weggeworfen).as_deref(),
        Some("Märklin"),
        "Wiederhergestellt trüge er sonst einen Wert, den es nicht mehr gibt"
    );
}

#[test]
fn a_shipped_entry_cannot_be_renamed_either() {
    // Sonst käme es beim nächsten Start doppelt zurück: die Saat legt anhand
    // der Faltung an, die umbenannte Fassung hat eine andere, und der Nutzer
    // sähe „Dampfloks" und „Dampflokomotiven" nebeneinander — das eine
    // unlöschbar, das andere in seinen Datensätzen.
    let a = aufbau("mitgeliefert-umbenennen");
    let s = standard(&a.db);
    let settings = eisenbahn_core::services::SettingsService::new(&a.db);
    settings.seed_system_values().unwrap();
    let dienst = CatalogService::new(&a.db);

    let kategorie = dienst.all_entries("category", s).unwrap().remove(0);
    assert!(kategorie.is_system);

    let fehler = dienst
        .rename(kategorie.id, "Dampflokomotiven")
        .unwrap_err()
        .to_user_error();
    assert_eq!(fehler.code, "EBV-CAT-0006");

    // Und die Gegenprobe: die Saat legt nach einem Neustart nichts doppelt an.
    let vorher = werte(&a.db, "category", s);
    settings.seed_system_values().unwrap();
    assert_eq!(werte(&a.db, "category", s), vorher);
}

#[test]
fn reordering_one_field_leaves_another_field_alone() {
    let a = aufbau("sortieren-fremd");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let m = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let r = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();
    let neu = dienst
        .add("condition", CatalogTarget::Global, "neu")
        .unwrap();
    dienst
        .add("condition", CatalogTarget::Global, "gebraucht")
        .unwrap();

    // Die id aus dem anderen Feld ist bewusst dabei: ein veralteter Bildschirm
    // reicht dafür, und sie darf drüben nichts verrücken.
    dienst
        .reorder("manufacturer", s, &[r.id, m.id, neu.id])
        .unwrap();

    assert_eq!(werte(&a.db, "manufacturer", s), vec!["Roco", "Märklin"]);
    assert_eq!(
        werte(&a.db, "condition", s),
        vec!["neu", "gebraucht"],
        "Ein fremdes Feld darf sich nicht umsortieren"
    );
}

#[test]
fn a_new_entry_reports_the_position_it_actually_got() {
    let a = aufbau("position");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let zweiter = dienst
        .add("manufacturer", CatalogTarget::Global, "Roco")
        .unwrap();

    let aus_der_datenbank = dienst
        .all_entries("manufacturer", s)
        .unwrap()
        .into_iter()
        .find(|e| e.id == zweiter.id)
        .unwrap();

    assert_eq!(
        zweiter.sort_order, aus_der_datenbank.sort_order,
        "Wer den Rückgabewert einsortiert, setzte den Eintrag sonst an den Anfang"
    );
    assert!(zweiter.sort_order > 0);
}

#[test]
fn a_record_with_an_empty_field_is_never_touched() {
    let a = aufbau("leerfeld");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let ohne = ItemService::new(&a.db)
        .create(
            s,
            Area::Sammlung,
            &ItemFields {
                name: "Ohne Hersteller".to_owned(),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id;

    // Seit #228 muss ein Ersatzwert im Katalog stehen.
    let _ = CatalogService::new(&a.db).add("manufacturer", CatalogTarget::Global, "Roco");

    assert_eq!(dienst.usage(eintrag.id).unwrap().total, 0);
    assert_eq!(dienst.delete(eintrag.id, Some("Roco")).unwrap(), 0);
    assert_eq!(hersteller_von(&a.db, ohne), None);
}

#[test]
fn deleting_a_collection_entry_stays_inside_that_collection() {
    let a = aufbau("loeschen-eigen");
    let eine = standard(&a.db);
    let andere = sammlung(&a.db, "Zweite");
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("manufacturer", CatalogTarget::Collection(eine), "Maerklin")
        .unwrap();
    let hier = datensatz(&a.db, eine, "BR 01", "Maerklin");
    let dort = datensatz(&a.db, andere, "BR 03", "Maerklin");
    // Seit #228 muss ein Ersatzwert im Katalog stehen.
    let _ = CatalogService::new(&a.db).add("manufacturer", CatalogTarget::Global, "Märklin");

    assert_eq!(dienst.delete(eintrag.id, Some("Märklin")).unwrap(), 1);
    assert_eq!(hersteller_von(&a.db, hier).as_deref(), Some("Märklin"));
    assert_eq!(hersteller_von(&a.db, dort).as_deref(), Some("Maerklin"));
}

#[test]
fn a_collections_own_setting_can_be_changed_after_it_was_made() {
    // Der UPDATE-Zweig mit einer Sammlungsnummer war ungeprüft: beide Tests
    // fuhren ihn nur mit `None` oder trafen nur den INSERT.
    let a = aufbau("einstellen-aendern");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    dienst
        .set_setting("manufacturer", Some(s), true, CatalogScope::Global)
        .unwrap();
    dienst
        .set_setting("manufacturer", Some(s), false, CatalogScope::Collection)
        .unwrap();

    let stand = dienst.setting("manufacturer", s).unwrap();
    assert!(!stand.enabled);
    assert_eq!(stand.scope, CatalogScope::Collection);
    assert!(stand.collection_specific);
}

#[test]
fn adding_to_a_collection_that_is_gone_says_so_instead_of_crying_duplicate() {
    // Ein offen gebliebenes Katalogfenster, während die Sammlung woanders
    // gelöscht wurde. Der Fremdschlüssel schlägt zu — und das ist ebenfalls
    // eine Constraint-Verletzung, aber eben keine Dublette. Wer hier läse
    // „steht bereits in der Liste", suchte einen Eintrag, den es nicht gibt.
    let a = aufbau("sammlung-weg");
    standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let fehler = dienst
        .add("manufacturer", CatalogTarget::Collection(9999), "Piko")
        .unwrap_err()
        .to_user_error();

    assert_ne!(fehler.code, "EBV-CAT-0002", "Das ist keine Dublette");
}

#[test]
fn the_rules_hold_for_another_field_than_the_manufacturer() {
    // Der Feldname wird an einer Stelle in den Anweisungstext gesetzt. Alle
    // übrigen Tests fahren `manufacturer`; hier ein zweites Feld.
    let a = aufbau("anderes-feld");
    let s = standard(&a.db);
    let dienst = CatalogService::new(&a.db);

    let eintrag = dienst
        .add("storage_location", CatalogTarget::Global, "Vitrine 2")
        .unwrap();
    let id = ItemService::new(&a.db)
        .create(
            s,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                storage_location: Some("vitrine 2".to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id;

    assert_eq!(dienst.usage(eintrag.id).unwrap().total, 1);
    assert_eq!(dienst.rename(eintrag.id, "Vitrine II").unwrap(), 1);
    assert_eq!(
        ItemService::new(&a.db)
            .get(id)
            .unwrap()
            .fields
            .storage_location
            .as_deref(),
        Some("Vitrine II")
    );
}

#[test]
fn ein_wert_nur_im_papierkorb_gilt_nicht_als_unbenutzt() {
    // `usage()` zählte nur aktive Datensätze. Ein Wert, den nur
    // Papierkorbdatensätze tragen, galt damit als unbenutzt und ließ sich ohne
    // Ersatz löschen. Wird der Datensatz später wiederhergestellt — dafür ist
    // der Papierkorb da —, trägt er einen Wert, den der Katalog nicht mehr
    // kennt (#228).
    let a = aufbau("katalog-papierkorb");
    let sammlung = standard(&a.db);
    let eintrag = CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Liliput")
        .unwrap();
    let item = datensatz(&a.db, sammlung, "BR 01", "Liliput");
    ItemService::new(&a.db).delete(item).unwrap();

    let verwendung = CatalogService::new(&a.db).usage(eintrag.id).unwrap();

    assert_eq!(
        verwendung.total, 0,
        "Der Papierkorb gehört nicht in diese Zahl"
    );
    assert_eq!(verwendung.in_trash, 1, "Der Papierkorb wird verschwiegen");

    // Und das Löschen ohne Ersatz wird abgelehnt.
    assert!(CatalogService::new(&a.db).delete(eintrag.id, None).is_err());
}

#[test]
fn ein_ersatzwert_muss_im_katalog_stehen() {
    // Wer beim Löschen „Marklin" statt „Märklin" eintippt, schrieb den
    // Tippfehler in alle betroffenen Datensätze — in einem geschlossenen
    // Katalog, dessen ganzer Zweck es ist, das zu verhindern (#228).
    let a = aufbau("katalog-ersatz");
    let sammlung = standard(&a.db);
    let eintrag = CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Liliput")
        .unwrap();
    CatalogService::new(&a.db)
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    let item = datensatz(&a.db, sammlung, "BR 01", "Liliput");

    let shown = CatalogService::new(&a.db)
        .delete(eintrag.id, Some("Fleischmann"))
        .expect_err("Ein Ersatzwert außerhalb des Katalogs wurde angenommen")
        .to_user_error();
    assert_eq!(shown.code, "EBV-CAT-0008");

    // Ein Wert, den der Katalog kennt, geht — und zwar in **seiner**
    // Schreibweise: „Marklin" und „Märklin" fallen nach der Faltung zusammen,
    // und in den Datensätzen soll stehen, was der Katalog führt.
    assert!(CatalogService::new(&a.db)
        .delete(eintrag.id, Some("Marklin"))
        .is_ok());
    let datensaetze = werte(&a.db, "manufacturer", sammlung);
    assert!(
        hersteller_von(&a.db, item) == Some("Märklin".to_owned()),
        "In den Datensätzen steht die getippte statt der katalogisierten Schreibweise: {datensaetze:?}"
    );
}
