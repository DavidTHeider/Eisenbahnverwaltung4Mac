//! Trains: assembling them, keeping their order, and what a train does when one
//! of its records disappears.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::{
    Area, CollectionService, Item, ItemFields, ItemService, MediaService, TrainService,
};

struct Fixture {
    db: Database,
    path: PathBuf,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "ebv-train-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("test.db");
    let db = Database::open(&path).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Fixture {
        db,
        path,
        collection_id,
    }
}

impl Fixture {
    /// Der Mediendienst auf demselben Datenordner.
    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, self.path.parent().unwrap_or(&self.path))
    }

    fn trains(&self) -> TrainService<'_> {
        TrainService::new(&self.db)
    }

    fn items(&self) -> ItemService<'_> {
        ItemService::new(&self.db)
    }

    fn create_item(&self, name: &str) -> Item {
        self.items()
            .create(self.collection_id, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
    }

    fn wagon(&self, name: &str, length_mm: f64, value: f64) -> Item {
        self.items()
            .create(
                self.collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: name.to_owned(),
                    length_mm: Some(length_mm),
                    collector_value: Some(value),
                    ..ItemFields::default()
                },
            )
            .unwrap()
    }

    /// Raw assignment count — the only way to tell "hidden from the view" from
    /// "really gone".
    fn assignment_rows(&self) -> i64 {
        self.db
            .with_connection(|conn| {
                conn.query_row("SELECT count(*) FROM train_items", [], |r| r.get(0))
            })
            .unwrap()
    }

    fn names_in(&self, train_id: i64) -> Vec<String> {
        self.trains()
            .items(train_id)
            .unwrap()
            .into_iter()
            .map(|item| item.fields.name)
            .collect()
    }
}

// --- Lifecycle --------------------------------------------------------------

#[test]
fn a_train_keeps_its_name_and_description() {
    let f = fixture("create");

    let train = f
        .trains()
        .create(f.collection_id, "  Rheingold 1962  ", Some("  F-Zug  "))
        .unwrap();

    assert_eq!(train.name, "Rheingold 1962");
    assert_eq!(train.description.as_deref(), Some("F-Zug"));
    assert_eq!(train.collection_id, f.collection_id);
    assert_eq!(f.trains().get(train.id).unwrap(), train);
}

#[test]
fn a_blank_description_is_stored_as_nothing_not_as_spaces() {
    let f = fixture("blank-description");

    let train = f
        .trains()
        .create(f.collection_id, "Güterzug", Some("   "))
        .unwrap();

    assert_eq!(train.description, None);
}

#[test]
fn a_train_without_a_name_is_refused_with_an_example() {
    let f = fixture("noname");

    let shown = f
        .trains()
        .create(f.collection_id, "   ", None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0002");
    assert!(
        shown.remedy.contains("Rheingold"),
        "Die Empfehlung sollte ein Beispiel nennen: {:?}",
        shown.remedy
    );
}

#[test]
fn a_train_can_be_renamed_and_described_without_losing_its_identity() {
    let f = fixture("rename");
    let train = f
        .trains()
        .create(f.collection_id, "Alter Name", None)
        .unwrap();

    let renamed = f.trains().rename(train.id, " Neuer Name ").unwrap();
    let described = f
        .trains()
        .set_description(train.id, Some("Sommerfahrplan"))
        .unwrap();

    assert_eq!(renamed.id, train.id);
    assert_eq!(renamed.name, "Neuer Name");
    assert_eq!(described.description.as_deref(), Some("Sommerfahrplan"));
    assert_eq!(described.name, "Neuer Name", "Der Name ging verloren");
}

#[test]
fn acting_on_a_train_that_is_gone_explains_itself() {
    let f = fixture("missing");

    let shown = f.trains().rename(4711, "Egal").unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0001");
    assert!(shown.remedy.contains("Zugliste"));
}

#[test]
fn trains_are_listed_alphabetically_and_only_for_their_collection() {
    let f = fixture("list");
    let other = CollectionService::new(&f.db)
        .create("Spur N", None)
        .unwrap();
    f.trains()
        .create(f.collection_id, "Zackenbahn", None)
        .unwrap();
    f.trains()
        .create(f.collection_id, "Alpenexpress", None)
        .unwrap();
    f.trains().create(other.id, "Fremder Zug", None).unwrap();

    let names: Vec<String> = f
        .trains()
        .list(f.collection_id)
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();

    assert_eq!(names, vec!["Alpenexpress", "Zackenbahn"]);
    assert_eq!(f.trains().list(other.id).unwrap().len(), 1);
}

// --- Assigning records ------------------------------------------------------

#[test]
fn records_join_a_train_in_the_order_they_were_added() {
    let f = fixture("attach-order");
    let train = f
        .trains()
        .create(f.collection_id, "Nahverkehr", None)
        .unwrap();
    for name in ["Lok", "Wagen 1", "Wagen 2"] {
        let item = f.create_item(name);
        f.trains().attach_item(train.id, item.id).unwrap();
    }

    assert_eq!(f.names_in(train.id), vec!["Lok", "Wagen 1", "Wagen 2"]);
}

#[test]
fn a_record_cannot_join_the_same_train_twice() {
    // The database has a UNIQUE constraint; the service must not turn that into
    // a technical complaint, and must not move the record either.
    let f = fixture("attach-twice");
    let train = f.trains().create(f.collection_id, "Doppelt", None).unwrap();
    let lok = f.create_item("Lok");
    let wagen = f.create_item("Wagen");
    f.trains().attach_item(train.id, lok.id).unwrap();
    f.trains().attach_item(train.id, wagen.id).unwrap();

    f.trains().attach_item(train.id, lok.id).unwrap();

    assert_eq!(f.names_in(train.id), vec!["Lok", "Wagen"]);
    assert_eq!(f.assignment_rows(), 2, "Es entstand eine zweite Zuordnung");
}

#[test]
fn one_record_may_belong_to_several_trains() {
    let f = fixture("shared-item");
    let a = f.trains().create(f.collection_id, "Zug A", None).unwrap();
    let b = f.trains().create(f.collection_id, "Zug B", None).unwrap();
    let lok = f.create_item("Mehrzwecklok");

    f.trains().attach_item(a.id, lok.id).unwrap();
    f.trains().attach_item(b.id, lok.id).unwrap();

    assert_eq!(f.names_in(a.id), vec!["Mehrzwecklok"]);
    assert_eq!(f.names_in(b.id), vec!["Mehrzwecklok"]);
    let trains: Vec<String> = f
        .trains()
        .trains_of_item(lok.id)
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(trains, vec!["Zug A", "Zug B"]);
}

#[test]
fn detaching_removes_the_assignment_and_keeps_the_record() {
    let f = fixture("detach");
    let train = f.trains().create(f.collection_id, "Kurzzug", None).unwrap();
    let lok = f.create_item("Lok");
    let wagen = f.create_item("Wagen");
    f.trains().attach_item(train.id, lok.id).unwrap();
    f.trains().attach_item(train.id, wagen.id).unwrap();

    f.trains().detach_item(train.id, wagen.id).unwrap();

    assert_eq!(f.names_in(train.id), vec!["Lok"]);
    assert!(
        f.items().get_active(wagen.id).is_ok(),
        "Der Datensatz wurde beim Entfernen aus dem Zug gelöscht"
    );
}

#[test]
fn detaching_something_that_is_not_in_the_train_says_so() {
    let f = fixture("detach-foreign");
    let train = f.trains().create(f.collection_id, "Leer", None).unwrap();
    let item = f.create_item("Nie zugeordnet");

    let shown = f
        .trains()
        .detach_item(train.id, item.id)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0003");
}

#[test]
fn a_record_from_another_collection_cannot_join_the_train() {
    // A train whose parts live in another collection would break the moment that
    // collection is deleted, and it would show records the active collection
    // does not contain.
    let f = fixture("foreign-collection");
    let other = CollectionService::new(&f.db)
        .create("Spur N", None)
        .unwrap();
    let train = f.trains().create(f.collection_id, "H0-Zug", None).unwrap();
    let foreign = f
        .items()
        .create(other.id, Area::Sammlung, &ItemFields::named("N-Wagen"))
        .unwrap();

    let shown = f
        .trains()
        .attach_item(train.id, foreign.id)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0004");
}

#[test]
fn a_record_that_does_not_exist_cannot_join_a_train() {
    let f = fixture("attach-missing");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();

    let shown = f
        .trains()
        .attach_item(train.id, 4711)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0001");
}

#[test]
fn a_record_in_the_trash_cannot_join_a_train() {
    let f = fixture("attach-deleted");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();
    let item = f.create_item("Gelöscht");
    f.items().delete(item.id).unwrap();

    let shown = f
        .trains()
        .attach_item(train.id, item.id)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0005");
}

// --- Order ------------------------------------------------------------------

#[test]
fn the_order_of_the_components_survives_a_reload() {
    // Order is the whole point of a train: the interface must be able to show it
    // the way it was left, not the way the rows happen to come out.
    let f = fixture("reorder-reload");
    let train = f
        .trains()
        .create(f.collection_id, "Rheingold", None)
        .unwrap();
    let lok = f.create_item("Lok");
    let speisewagen = f.create_item("Speisewagen");
    let aussichtswagen = f.create_item("Aussichtswagen");
    for id in [lok.id, speisewagen.id, aussichtswagen.id] {
        f.trains().attach_item(train.id, id).unwrap();
    }

    f.trains()
        .reorder(train.id, &[aussichtswagen.id, lok.id, speisewagen.id])
        .unwrap();

    assert_eq!(
        f.names_in(train.id),
        vec!["Aussichtswagen", "Lok", "Speisewagen"]
    );

    // Close the database and open it again — nothing may depend on in-memory
    // state.
    drop(f.db);
    let reopened = Database::open(&f.path).unwrap();
    let names: Vec<String> = TrainService::new(&reopened)
        .items(train.id)
        .unwrap()
        .into_iter()
        .map(|item| item.fields.name)
        .collect();

    assert_eq!(names, vec!["Aussichtswagen", "Lok", "Speisewagen"]);
}

#[test]
fn reordering_only_part_of_a_train_leaves_the_rest_behind_it() {
    let f = fixture("reorder-partial");
    let train = f
        .trains()
        .create(f.collection_id, "Güterzug", None)
        .unwrap();
    let a = f.create_item("A");
    let b = f.create_item("B");
    let c = f.create_item("C");
    for id in [a.id, b.id, c.id] {
        f.trains().attach_item(train.id, id).unwrap();
    }

    f.trains().reorder(train.id, &[c.id]).unwrap();

    assert_eq!(f.names_in(train.id), vec!["C", "A", "B"]);
}

#[test]
fn reordering_with_a_record_that_is_not_in_the_train_is_refused() {
    let f = fixture("reorder-foreign");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();
    let inside = f.create_item("Drin");
    let outside = f.create_item("Draußen");
    f.trains().attach_item(train.id, inside.id).unwrap();

    let shown = f
        .trains()
        .reorder(train.id, &[outside.id, inside.id])
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-TRAIN-0003");
    assert_eq!(
        f.names_in(train.id),
        vec!["Drin"],
        "Eine abgelehnte Umsortierung darf nichts verändert haben"
    );
}

#[test]
fn a_detached_record_rejoins_at_the_end() {
    let f = fixture("detach-reattach");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();
    let a = f.create_item("A");
    let b = f.create_item("B");
    f.trains().attach_item(train.id, a.id).unwrap();
    f.trains().attach_item(train.id, b.id).unwrap();

    f.trains().detach_item(train.id, a.id).unwrap();
    f.trains().attach_item(train.id, a.id).unwrap();

    assert_eq!(f.names_in(train.id), vec!["B", "A"]);
}

// --- Deleting ---------------------------------------------------------------

#[test]
fn deleting_a_train_keeps_its_records_and_drops_only_the_assignments() {
    let f = fixture("delete-train");
    let train = f
        .trains()
        .create(f.collection_id, "Aufgelöst", None)
        .unwrap();
    let lok = f.create_item("Lok");
    let wagen = f.create_item("Wagen");
    f.trains().attach_item(train.id, lok.id).unwrap();
    f.trains().attach_item(train.id, wagen.id).unwrap();

    f.trains().delete(train.id).unwrap();

    assert!(f.trains().get(train.id).is_err());
    assert_eq!(f.assignment_rows(), 0, "Zuordnungen blieben zurück");
    assert!(
        f.items().get_active(lok.id).is_ok() && f.items().get_active(wagen.id).is_ok(),
        "Das Löschen eines Zuges hat Datensätze mitgenommen"
    );
    assert_eq!(f.items().counts_by_area(f.collection_id).unwrap()[0].1, 2);
}

#[test]
fn a_deleted_record_leaves_no_orphaned_assignment_behind() {
    // Two stages, because deleting is reversible for 30 days (Z-4): while the
    // record sits in the trash it must be out of the train but its place kept;
    // once it is gone for good the assignment must be gone with it.
    let f = fixture("deleted-item");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();
    let lok = f.create_item("Lok");
    let wagen = f.create_item("Wagen");
    f.trains().attach_item(train.id, lok.id).unwrap();
    f.trains().attach_item(train.id, wagen.id).unwrap();

    f.items().delete(wagen.id).unwrap();

    assert_eq!(f.names_in(train.id), vec!["Lok"]);
    assert_eq!(f.trains().overview(train.id).unwrap().item_count, 1);

    f.items().purge(wagen.id, &f.media()).unwrap();

    assert_eq!(
        f.assignment_rows(),
        1,
        "Nach dem endgültigen Entfernen blieb eine verwaiste Zuordnung übrig"
    );
    assert_eq!(f.names_in(train.id), vec!["Lok"]);
}

#[test]
fn a_restored_record_returns_to_its_place_in_the_train() {
    let f = fixture("restored-item");
    let train = f.trains().create(f.collection_id, "Zug", None).unwrap();
    let a = f.create_item("A");
    let b = f.create_item("B");
    let c = f.create_item("C");
    for id in [a.id, b.id, c.id] {
        f.trains().attach_item(train.id, id).unwrap();
    }

    f.items().delete(b.id).unwrap();
    assert_eq!(f.names_in(train.id), vec!["A", "C"]);
    f.items().restore(b.id).unwrap();

    assert_eq!(f.names_in(train.id), vec!["A", "B", "C"]);
}

// --- Overview ---------------------------------------------------------------

#[test]
fn the_overview_reports_count_length_and_value() {
    let f = fixture("overview");
    let train = f
        .trains()
        .create(f.collection_id, "Rheingold", None)
        .unwrap();
    let lok = f.wagon("Lok", 220.0, 320.0);
    let wagen = f.wagon("Wagen", 264.0, 45.5);
    f.trains().attach_item(train.id, lok.id).unwrap();
    f.trains().attach_item(train.id, wagen.id).unwrap();

    let overview = f.trains().overview(train.id).unwrap();

    assert_eq!(overview.train.name, "Rheingold");
    assert_eq!(overview.item_count, 2);
    assert_eq!(overview.total_length_mm, 484.0);
    assert_eq!(overview.total_value, 365.5);
}

#[test]
fn the_overview_counts_records_without_a_length_or_a_value() {
    // Most records start with neither. Treating a missing length as "unknown"
    // rather than as zero would be more correct and less useful: the user wants
    // the length of what is measured, and still wants to see the record counted.
    let f = fixture("overview-gaps");
    let train = f
        .trains()
        .create(f.collection_id, "Unvollständig", None)
        .unwrap();
    let known = f.wagon("Gemessen", 120.0, 10.0);
    let unknown = f.create_item("Ungemessen");
    f.trains().attach_item(train.id, known.id).unwrap();
    f.trains().attach_item(train.id, unknown.id).unwrap();

    let overview = f.trains().overview(train.id).unwrap();

    assert_eq!(overview.item_count, 2);
    assert_eq!(overview.total_length_mm, 120.0);
    assert_eq!(overview.total_value, 10.0);
}

#[test]
fn an_empty_train_reports_zeroes_rather_than_failing() {
    let f = fixture("overview-empty");
    let train = f
        .trains()
        .create(f.collection_id, "Noch leer", None)
        .unwrap();

    let overview = f.trains().overview(train.id).unwrap();

    assert_eq!(overview.item_count, 0);
    assert_eq!(overview.total_length_mm, 0.0);
    assert_eq!(overview.total_value, 0.0);
}

#[test]
fn the_collection_overview_lists_every_train_once() {
    let f = fixture("overviews");
    let a = f
        .trains()
        .create(f.collection_id, "Abendzug", None)
        .unwrap();
    f.trains().create(f.collection_id, "Bergzug", None).unwrap();
    let item = f.wagon("Wagen", 100.0, 5.0);
    f.trains().attach_item(a.id, item.id).unwrap();

    let overviews = f.trains().overviews(f.collection_id).unwrap();

    assert_eq!(overviews.len(), 2);
    assert_eq!(overviews[0].train.name, "Abendzug");
    assert_eq!(overviews[0].item_count, 1);
    assert_eq!(overviews[0].total_length_mm, 100.0);
    assert_eq!(overviews[1].item_count, 0);
}

// --- Hostile input ----------------------------------------------------------

#[test]
fn quotes_and_semicolons_in_a_train_name_are_stored_verbatim() {
    let f = fixture("odd-input");
    let name = "Zug „Öchsle“ '); DROP TABLE trains; --";

    let train = f.trains().create(f.collection_id, name, None).unwrap();

    assert_eq!(f.trains().get(train.id).unwrap().name, name);
    let still_there: i64 = f
        .db
        .with_connection(|conn| conn.query_row("SELECT count(*) FROM trains", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(still_there, 1);
}

#[test]
fn ein_sammlungswechsel_loest_die_zugzuordnung() {
    // `attach` prüft, dass Zug und Datensatz zur selben Sammlung gehören —
    // richtig, denn ein Zug ist Teil einer Sammlung. `change_collection`
    // änderte nur `items.collection_id`; die Zeilen in `train_items` blieben
    // stehen. Die Zugliste der einen Sammlung zeigte danach ein Modell, das
    // dort nicht mehr ist (#258).
    let f = fixture("zug-sammlungswechsel");
    let zweite = CollectionService::new(&f.db)
        .create("Spur N", None)
        .unwrap()
        .id;
    let lok = f.create_item("BR 01");
    let zug = f
        .trains()
        .create(f.collection_id, "Rheingold", None)
        .unwrap()
        .id;
    f.trains().attach_item(zug, lok.id).unwrap();
    assert_eq!(f.trains().items(zug).unwrap().len(), 1);

    let bericht = f.items().change_collection(lok.id, zweite).unwrap();

    assert_eq!(
        bericht.detached_from_trains, 1,
        "Der Nutzer erfährt nicht, dass eine Zuordnung gelöst wurde"
    );
    assert!(
        f.trains().items(zug).unwrap().is_empty(),
        "Der Datensatz steht noch in einem Zug einer fremden Sammlung"
    );
    assert!(f.trains().trains_of_item(lok.id).unwrap().is_empty());
}

#[test]
fn ein_datensatz_ohne_zug_wechselt_ohne_meldung() {
    let f = fixture("zug-sammlungswechsel-ohne");
    let zweite = CollectionService::new(&f.db)
        .create("Spur Z", None)
        .unwrap()
        .id;
    let lok = f.create_item("BR 44");

    let bericht = f.items().change_collection(lok.id, zweite).unwrap();

    assert_eq!(bericht.detached_from_trains, 0);
    assert_eq!(bericht.item.collection_id, zweite);
}

/// Eine leere Summe ist null — und zwar ohne Vorzeichen (#418).
///
/// Das neutrale Element für eine Fließkommasumme ist in Rusts
/// Standardbibliothek `-0.0` und nicht `0.0`; nur so bleibt
/// `-0.0 + -0.0 == -0.0`. Über eine leere Folge kommt damit negative Null
/// heraus. Serde schreibt sie als `-0.0`, `Intl.NumberFormat` zeigt „-0", und
/// im Zugfenster stand „Gesamtlänge -0 mm" — bei fehlenden Preisen sogar
/// „-0,00 €", ein Preis mit Minuszeichen.
///
/// Geprüft wird auf dem Weg, den die Zahl wirklich nimmt: durch Serde. Ein
/// `assert_eq!(wert, 0.0)` ginge durch, denn `-0.0 == 0.0` ist wahr — genau
/// deshalb ist dieser Fehler so lange unbemerkt geblieben.
#[test]
fn ein_zug_ohne_massangaben_zeigt_keine_negative_null() {
    let f = fixture("nullsumme");
    let zug = f
        .trains()
        .create(f.collection_id, "Ohne Maße", None)
        .unwrap();
    let stueck = f.create_item("Wagen ohne Angaben");
    f.trains().attach_item(zug.id, stueck.id).unwrap();

    let uebersicht = f.trains().overview(zug.id).unwrap();
    let json = serde_json::to_string(&uebersicht).unwrap();

    assert!(
        !json.contains("-0.0") && !json.contains(":-0"),
        "Die Übersicht trägt eine negative Null nach außen — die Oberfläche \
         zeigt daraus „-0 mm“ beziehungsweise „-0,00 €“, und die lokale \
         Schnittstelle liefert sie ebenso weiter:\n{json}"
    );
}
