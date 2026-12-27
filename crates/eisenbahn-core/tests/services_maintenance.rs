//! Spare parts and the service history of a record.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::maintenance::{hours_since_last, MaintenanceEvent};
use eisenbahn_core::services::{
    Area, CollectionService, EventType, Item, ItemFields, ItemService, MaintenanceFields,
    MaintenanceService, MediaService, SparePartFields,
};

struct Fixture {
    db: Database,
    data_dir: std::path::PathBuf,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "ebv-maint-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("test.db")).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    Fixture {
        db,
        data_dir: dir,
        collection_id,
    }
}

impl Fixture {
    /// Der Mediendienst auf demselben Datenordner.
    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, &self.data_dir)
    }

    fn maintenance(&self) -> MaintenanceService<'_> {
        MaintenanceService::new(&self.db)
    }

    fn items(&self) -> ItemService<'_> {
        ItemService::new(&self.db)
    }

    fn create_item(&self, name: &str) -> Item {
        self.items()
            .create(self.collection_id, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
    }
}

fn a_spare_part() -> SparePartFields {
    SparePartFields {
        name: "Haftreifen".to_owned(),
        part_number: Some("7153".to_owned()),
        manufacturer: Some("Märklin".to_owned()),
        quantity: 4,
        notes: Some("Passend für BR 01".to_owned()),
    }
}

fn an_event() -> MaintenanceFields {
    MaintenanceFields {
        event_type: EventType::Wartung,
        title: "Getriebe gefettet".to_owned(),
        event_date: Some("2026-03-14".to_owned()),
        cost: Some(12.50),
        notes: Some("Mit Spezialfett".to_owned()),
        operating_hours: None,
    }
}

// --- Spare parts ------------------------------------------------------------

#[test]
fn a_spare_part_survives_a_save_and_a_reload() {
    let f = fixture("spare-roundtrip");
    let item = f.create_item("BR 01");

    let created = f
        .maintenance()
        .add_spare_part(item.id, &a_spare_part())
        .unwrap();
    let reloaded = f.maintenance().spare_parts(item.id).unwrap();

    assert_eq!(reloaded.len(), 1);
    assert_eq!(reloaded[0], created);
    assert_eq!(reloaded[0].name, "Haftreifen");
    assert_eq!(reloaded[0].part_number.as_deref(), Some("7153"));
    assert_eq!(reloaded[0].manufacturer.as_deref(), Some("Märklin"));
    assert_eq!(reloaded[0].quantity, 4);
    assert_eq!(reloaded[0].notes.as_deref(), Some("Passend für BR 01"));
    assert_eq!(reloaded[0].item_id, item.id);
}

#[test]
fn a_spare_part_without_a_name_is_refused_with_an_example() {
    let f = fixture("spare-noname");
    let item = f.create_item("BR 01");

    let shown = f
        .maintenance()
        .add_spare_part(item.id, &SparePartFields::named("   "))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MAINT-0001");
    assert!(
        shown.remedy.contains("Haftreifen"),
        "Die Empfehlung sollte ein Beispiel nennen: {:?}",
        shown.remedy
    );
}

#[test]
fn a_spare_part_defaults_to_one_piece_and_trims_blank_fields() {
    let f = fixture("spare-defaults");
    let item = f.create_item("BR 01");

    let part = f
        .maintenance()
        .add_spare_part(
            item.id,
            &SparePartFields {
                part_number: Some("   ".to_owned()),
                notes: Some("\n\t ".to_owned()),
                ..SparePartFields::named("  Kupplung  ")
            },
        )
        .unwrap();

    assert_eq!(part.name, "Kupplung");
    assert_eq!(part.quantity, 1);
    assert_eq!(part.part_number, None);
    assert_eq!(part.notes, None);
}

#[test]
fn a_quantity_below_one_is_refused() {
    let f = fixture("spare-quantity");
    let item = f.create_item("BR 01");

    let shown = f
        .maintenance()
        .add_spare_part(
            item.id,
            &SparePartFields {
                quantity: 0,
                ..SparePartFields::named("Schleifer")
            },
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MAINT-0003");
}

#[test]
fn changing_a_spare_part_keeps_its_identity() {
    let f = fixture("spare-update");
    let item = f.create_item("BR 01");
    let part = f
        .maintenance()
        .add_spare_part(item.id, &a_spare_part())
        .unwrap();

    let changed = f
        .maintenance()
        .update_spare_part(
            item.id,
            part.id,
            &SparePartFields {
                quantity: 8,
                ..a_spare_part()
            },
        )
        .unwrap();

    assert_eq!(changed.id, part.id);
    assert_eq!(changed.quantity, 8);
    assert_eq!(f.maintenance().spare_parts(item.id).unwrap().len(), 1);
}

#[test]
fn a_spare_part_of_another_record_cannot_be_changed_or_deleted() {
    // The old application guarded this and it matters: two records open in two
    // views must not be able to edit each other's parts.
    let f = fixture("spare-owner");
    let mine = f.create_item("Meine Lok");
    let yours = f.create_item("Andere Lok");
    let part = f
        .maintenance()
        .add_spare_part(yours.id, &a_spare_part())
        .unwrap();

    let changed = f
        .maintenance()
        .update_spare_part(mine.id, part.id, &a_spare_part())
        .unwrap_err()
        .to_user_error();
    let deleted = f
        .maintenance()
        .delete_spare_part(mine.id, part.id)
        .unwrap_err()
        .to_user_error();

    assert_eq!(changed.code, "EBV-MAINT-0002");
    assert_eq!(deleted.code, "EBV-MAINT-0002");
    assert_eq!(
        f.maintenance().spare_parts(yours.id).unwrap().len(),
        1,
        "Das fremde Ersatzteil wurde trotzdem angefasst"
    );
}

#[test]
fn deleting_a_spare_part_removes_only_that_one() {
    let f = fixture("spare-delete");
    let item = f.create_item("BR 01");
    let first = f
        .maintenance()
        .add_spare_part(item.id, &a_spare_part())
        .unwrap();
    f.maintenance()
        .add_spare_part(item.id, &SparePartFields::named("Kohlebürste"))
        .unwrap();

    f.maintenance()
        .delete_spare_part(item.id, first.id)
        .unwrap();

    let remaining = f.maintenance().spare_parts(item.id).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "Kohlebürste");
}

#[test]
fn spare_parts_belong_to_exactly_one_record() {
    let f = fixture("spare-scope");
    let a = f.create_item("Lok A");
    let b = f.create_item("Lok B");
    f.maintenance()
        .add_spare_part(a.id, &a_spare_part())
        .unwrap();

    assert_eq!(f.maintenance().spare_parts(a.id).unwrap().len(), 1);
    assert!(f.maintenance().spare_parts(b.id).unwrap().is_empty());
}

// --- Maintenance events -----------------------------------------------------

#[test]
fn an_event_survives_a_save_and_a_reload() {
    let f = fixture("event-roundtrip");
    let item = f.create_item("BR 01");

    let created = f.maintenance().add_event(item.id, &an_event()).unwrap();
    let reloaded = f.maintenance().events(item.id).unwrap();

    assert_eq!(reloaded.len(), 1);
    assert_eq!(reloaded[0], created);
    assert_eq!(reloaded[0].event_type, EventType::Wartung);
    assert_eq!(reloaded[0].title, "Getriebe gefettet");
    assert_eq!(reloaded[0].event_date.as_deref(), Some("2026-03-14"));
    assert_eq!(reloaded[0].cost, Some(12.50));
    assert_eq!(reloaded[0].notes.as_deref(), Some("Mit Spezialfett"));
}

#[test]
fn the_four_offered_kinds_of_entry_round_trip() {
    let f = fixture("event-types");
    let item = f.create_item("BR 01");

    for kind in EventType::offered() {
        let stored = f
            .maintenance()
            .add_event(item.id, &MaintenanceFields::new(kind.clone(), "Erledigt"))
            .unwrap();
        assert_eq!(stored.event_type, kind);
    }

    let kinds: Vec<String> = EventType::offered()
        .into_iter()
        .map(|kind| kind.as_str().to_owned())
        .collect();
    assert_eq!(kinds, vec!["Wartung", "Umbau", "Reparatur", "Reinigung"]);
}

#[test]
fn an_own_kind_of_entry_is_kept_verbatim() {
    // The four offered kinds are a convenience, not a fence: a collector who
    // writes „Lackierung" must get that word back, not a fallback.
    let f = fixture("event-freetext");
    let item = f.create_item("BR 01");

    let stored = f
        .maintenance()
        .add_event(
            item.id,
            &MaintenanceFields::new(
                EventType::Sonstiges("  Lackierung  ".to_owned()),
                "Neu lackiert",
            ),
        )
        .unwrap();

    assert_eq!(stored.event_type.as_str(), "Lackierung");
    assert_eq!(
        f.maintenance().events(item.id).unwrap()[0].event_type,
        EventType::Sonstiges("Lackierung".to_owned())
    );
}

#[test]
fn an_own_kind_that_matches_an_offered_one_becomes_that_one() {
    let f = fixture("event-freetext-known");
    let item = f.create_item("BR 01");

    let stored = f
        .maintenance()
        .add_event(
            item.id,
            &MaintenanceFields::new(EventType::Sonstiges("Umbau".to_owned()), "Digitalisiert"),
        )
        .unwrap();

    assert_eq!(stored.event_type, EventType::Umbau);
}

#[test]
fn an_entry_without_a_kind_is_refused() {
    let f = fixture("event-notype");
    let item = f.create_item("BR 01");

    let shown = f
        .maintenance()
        .add_event(
            item.id,
            &MaintenanceFields::new(EventType::Sonstiges("   ".to_owned()), "Irgendwas"),
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MAINT-0004");
    assert!(shown.remedy.contains("Reparatur"));
}

#[test]
fn an_entry_without_a_title_is_refused_with_an_example() {
    let f = fixture("event-notitle");
    let item = f.create_item("BR 01");

    let shown = f
        .maintenance()
        .add_event(item.id, &MaintenanceFields::new(EventType::Umbau, "  "))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MAINT-0005");
    assert!(
        shown.remedy.contains("Getriebe"),
        "Die Empfehlung sollte ein Beispiel nennen: {:?}",
        shown.remedy
    );
}

#[test]
fn negative_costs_are_refused() {
    let f = fixture("event-cost");
    let item = f.create_item("BR 01");

    let shown = f
        .maintenance()
        .add_event(
            item.id,
            &MaintenanceFields {
                cost: Some(-1.0),
                ..an_event()
            },
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-MAINT-0007");
}

#[test]
fn entries_are_listed_newest_first_and_undated_ones_last() {
    let f = fixture("event-order");
    let item = f.create_item("BR 01");
    for (date, title) in [
        (Some("2024-01-05"), "Ältester"),
        (None, "Ohne Datum"),
        (Some("2026-06-30"), "Neuester"),
        (Some("2025-02-11"), "Mittlerer"),
    ] {
        f.maintenance()
            .add_event(
                item.id,
                &MaintenanceFields {
                    event_date: date.map(str::to_owned),
                    ..MaintenanceFields::new(EventType::Wartung, title)
                },
            )
            .unwrap();
    }

    let titles: Vec<String> = f
        .maintenance()
        .events(item.id)
        .unwrap()
        .into_iter()
        .map(|event| event.title)
        .collect();

    assert_eq!(
        titles,
        vec!["Neuester", "Mittlerer", "Ältester", "Ohne Datum"]
    );
}

#[test]
fn changing_an_entry_keeps_its_identity() {
    let f = fixture("event-update");
    let item = f.create_item("BR 01");
    let event = f.maintenance().add_event(item.id, &an_event()).unwrap();

    let changed = f
        .maintenance()
        .update_event(
            item.id,
            event.id,
            &MaintenanceFields {
                event_type: EventType::Reparatur,
                cost: Some(80.0),
                ..an_event()
            },
        )
        .unwrap();

    assert_eq!(changed.id, event.id);
    assert_eq!(changed.event_type, EventType::Reparatur);
    assert_eq!(changed.cost, Some(80.0));
    assert_eq!(f.maintenance().events(item.id).unwrap().len(), 1);
}

#[test]
fn an_entry_of_another_record_cannot_be_changed_or_deleted() {
    let f = fixture("event-owner");
    let mine = f.create_item("Meine Lok");
    let yours = f.create_item("Andere Lok");
    let event = f.maintenance().add_event(yours.id, &an_event()).unwrap();

    let changed = f
        .maintenance()
        .update_event(mine.id, event.id, &an_event())
        .unwrap_err()
        .to_user_error();
    let deleted = f
        .maintenance()
        .delete_event(mine.id, event.id)
        .unwrap_err()
        .to_user_error();

    assert_eq!(changed.code, "EBV-MAINT-0006");
    assert_eq!(deleted.code, "EBV-MAINT-0006");
    assert_eq!(f.maintenance().events(yours.id).unwrap().len(), 1);
}

#[test]
fn deleting_an_entry_removes_only_that_one() {
    let f = fixture("event-delete");
    let item = f.create_item("BR 01");
    let first = f.maintenance().add_event(item.id, &an_event()).unwrap();
    f.maintenance()
        .add_event(
            item.id,
            &MaintenanceFields::new(EventType::Reinigung, "Entstaubt"),
        )
        .unwrap();

    f.maintenance().delete_event(item.id, first.id).unwrap();

    let remaining = f.maintenance().events(item.id).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].title, "Entstaubt");
}

// --- Costs ------------------------------------------------------------------

#[test]
fn costs_add_up_even_when_some_entries_have_none() {
    // Most entries are recorded without a price. Those must count as nothing,
    // not turn the whole sum into nothing.
    let f = fixture("cost-sum");
    let item = f.create_item("BR 01");
    for cost in [Some(12.50), None, Some(7.25)] {
        f.maintenance()
            .add_event(
                item.id,
                &MaintenanceFields {
                    cost,
                    ..MaintenanceFields::new(EventType::Wartung, "Erledigt")
                },
            )
            .unwrap();
    }

    assert_eq!(f.maintenance().total_cost(item.id).unwrap(), 19.75);
}

#[test]
fn a_record_without_any_entry_has_no_costs() {
    let f = fixture("cost-empty");
    let item = f.create_item("BR 01");

    assert_eq!(f.maintenance().total_cost(item.id).unwrap(), 0.0);
}

#[test]
fn costs_are_counted_per_record() {
    let f = fixture("cost-scope");
    let a = f.create_item("Lok A");
    let b = f.create_item("Lok B");
    f.maintenance().add_event(a.id, &an_event()).unwrap();

    assert_eq!(f.maintenance().total_cost(a.id).unwrap(), 12.50);
    assert_eq!(f.maintenance().total_cost(b.id).unwrap(), 0.0);
}

// --- Lifetime of the record -------------------------------------------------

#[test]
fn spare_parts_and_entries_disappear_when_their_record_is_removed_for_good() {
    let f = fixture("purge");
    let item = f.create_item("Endgültig weg");
    f.maintenance()
        .add_spare_part(item.id, &a_spare_part())
        .unwrap();
    f.maintenance().add_event(item.id, &an_event()).unwrap();

    f.items().delete(item.id).unwrap();
    f.items().purge(item.id, &f.media()).unwrap();

    let (parts, events): (i64, i64) =
        f.db.with_connection(|conn| {
            Ok((
                conn.query_row("SELECT count(*) FROM spare_parts", [], |r| r.get(0))?,
                conn.query_row("SELECT count(*) FROM maintenance_events", [], |r| r.get(0))?,
            ))
        })
        .unwrap();

    assert_eq!(parts, 0, "Ersatzteile blieben verwaist zurück");
    assert_eq!(events, 0, "Wartungseinträge blieben verwaist zurück");
}

#[test]
fn a_record_in_the_trash_takes_no_new_entries() {
    let f = fixture("trashed-item");
    let item = f.create_item("Im Papierkorb");
    f.items().delete(item.id).unwrap();

    let part = f
        .maintenance()
        .add_spare_part(item.id, &a_spare_part())
        .unwrap_err()
        .to_user_error();
    let event = f
        .maintenance()
        .add_event(item.id, &an_event())
        .unwrap_err()
        .to_user_error();

    assert_eq!(part.code, "EBV-ITEM-0001");
    assert_eq!(event.code, "EBV-ITEM-0001");
    assert_eq!(
        part.reason.as_deref(),
        Some("Der Datensatz liegt im Papierkorb.")
    );
}

#[test]
fn adding_to_a_record_that_is_gone_explains_itself() {
    let f = fixture("missing-item");

    let shown = f
        .maintenance()
        .add_spare_part(4711, &a_spare_part())
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0001");
    assert!(shown.remedy.contains("Trefferliste"));
}

// --- Hostile input ----------------------------------------------------------

#[test]
fn quotes_and_semicolons_in_a_part_name_are_stored_verbatim() {
    let f = fixture("odd-input");
    let item = f.create_item("BR 01");
    let name = "Kupplung „Kurz“ '); DROP TABLE spare_parts; --";

    f.maintenance()
        .add_spare_part(item.id, &SparePartFields::named(name))
        .unwrap();

    let stored = f.maintenance().spare_parts(item.id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].name, name);
}

// --- Betriebsstunden (#273) --------------------------------------------------

/// Wie lange die Wartung her ist — in Stunden, nicht in Kalenderwochen.
#[test]
fn the_workshop_says_how_many_hours_ran_since_the_last_service_of_that_kind() {
    // Ein Getriebe verschleißt nach Stunden. Die Werkstatt führte Wartungen mit
    // Datum und wusste nicht, ob die Lok seither zehn Stunden oder zehn Minuten
    // gelaufen ist.
    let stand = Some(120.0);
    let eintraege = vec![
        ereignis(EventType::Wartung, "2026-01-10", Some(40.0)),
        ereignis(EventType::Wartung, "2026-05-02", Some(95.0)),
        ereignis(EventType::Reinigung, "2026-04-01", Some(80.0)),
    ];

    let seither = hours_since_last(stand, &eintraege);

    let wartung = seither
        .iter()
        .find(|abstand| abstand.event_type == EventType::Wartung)
        .expect("Wartung fehlt");
    // Die **jüngste** Wartung zählt, nicht die erste.
    assert!((wartung.hours - 25.0).abs() < f64::EPSILON);
    assert_eq!(wartung.since, "2026-05-02");

    let reinigung = seither
        .iter()
        .find(|abstand| abstand.event_type == EventType::Reinigung)
        .expect("Reinigung fehlt");
    assert!((reinigung.hours - 40.0).abs() < f64::EPSILON);
}

#[test]
fn without_a_reading_there_is_nothing_to_say() {
    // Kein Stand am Modell, keine Rechnung — und schon gar keine Null. „0
    // Stunden seit der Wartung" wäre eine Aussage, und zwar die falsche.
    let eintraege = vec![ereignis(EventType::Wartung, "2026-01-10", Some(40.0))];
    assert!(hours_since_last(None, &eintraege).is_empty());

    let ohne = vec![ereignis(EventType::Wartung, "2026-01-10", None)];
    assert!(
        hours_since_last(Some(120.0), &ohne).is_empty(),
        "Eine Wartung ohne Stand kann keinen Abstand ergeben"
    );
}

#[test]
fn a_reading_that_went_backwards_is_left_out_rather_than_shown_as_negative() {
    // Wer den Stand zurücksetzt — neuer Motor, vertippt —, bekäme sonst „−20
    // Stunden seit der Wartung" zu lesen.
    let eintraege = vec![ereignis(EventType::Wartung, "2026-01-10", Some(140.0))];
    assert!(hours_since_last(Some(120.0), &eintraege).is_empty());
}

#[test]
fn negative_operating_hours_are_refused() {
    let f = fixture("stunden-negativ");
    let item = f.create_item("BR 01").id;
    let fehler = f
        .maintenance()
        .add_event(
            item,
            &MaintenanceFields {
                operating_hours: Some(-5.0),
                ..an_event()
            },
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(fehler.code, "EBV-MAINT-0008");
}

fn ereignis(art: EventType, datum: &str, stunden: Option<f64>) -> MaintenanceEvent {
    MaintenanceEvent {
        id: 1,
        item_id: 1,
        event_type: art,
        title: "Egal".to_owned(),
        event_date: Some(datum.to_owned()),
        cost: None,
        notes: None,
        operating_hours: stunden,
        created_at: "2026-01-01".to_owned(),
    }
}

// --- Ersatzteile über die ganze Sammlung (#272) ------------------------------

#[test]
fn the_same_part_on_three_models_is_one_line_with_the_total() {
    // „Habe ich noch Haftreifen 7154?" ist die Frage vor der Bestellung. Wer
    // vier Loks derselben Bauart hat, trägt dasselbe Teil viermal ein und
    // weiß trotzdem nicht, wie viele in der Schublade liegen.
    let f = fixture("bestand");
    let dienst = f.maintenance();

    for (modell, menge) in [("BR 01", 4), ("BR 44", 2), ("BR 78", 1)] {
        let item = f.create_item(modell).id;
        dienst
            .add_spare_part(
                item,
                &SparePartFields {
                    name: "Haftreifen".to_owned(),
                    part_number: Some("7153".to_owned()),
                    manufacturer: Some("Märklin".to_owned()),
                    quantity: menge,
                    notes: None,
                },
            )
            .unwrap();
    }

    let bestand = dienst.stock(f.collection_id).unwrap();

    assert_eq!(bestand.len(), 1, "Ein Teil, eine Zeile");
    let zeile = &bestand[0];
    assert_eq!(zeile.part_number.as_deref(), Some("7153"));
    assert_eq!(zeile.quantity, 7);
    assert_eq!(zeile.items.len(), 3, "Und die drei Modelle dazu");
    assert!(zeile.items.iter().any(|modell| modell.name == "BR 44"));
}

#[test]
fn parts_without_a_number_are_grouped_by_their_name() {
    let f = fixture("bestand-ohne-nummer");
    let dienst = f.maintenance();

    for modell in ["BR 01", "BR 44"] {
        let item = f.create_item(modell).id;
        dienst
            .add_spare_part(
                item,
                &SparePartFields {
                    name: "Kurzkupplung".to_owned(),
                    part_number: None,
                    manufacturer: None,
                    quantity: 2,
                    notes: None,
                },
            )
            .unwrap();
    }

    let bestand = dienst.stock(f.collection_id).unwrap();

    assert_eq!(bestand.len(), 1);
    assert_eq!(bestand[0].quantity, 4);
    assert_eq!(bestand[0].name, "Kurzkupplung");
}

#[test]
fn the_stock_ends_at_the_edge_of_the_collection_and_leaves_the_wastebasket_out() {
    // Ein Teil an einem gelöschten Modell liegt nicht mehr in der Schublade —
    // es ist mit dem Modell im Papierkorb.
    let f = fixture("bestand-grenzen");
    let andere = CollectionService::new(&f.db)
        .create("Zweite", None)
        .unwrap()
        .id;
    let dienst = f.maintenance();

    let hier = f.create_item("BR 01").id;
    let weg = f.create_item("BR 44").id;
    let fremd = f
        .items()
        .create(andere, Area::Sammlung, &ItemFields::named("Spur Z"))
        .unwrap()
        .id;

    for item in [hier, weg, fremd] {
        dienst
            .add_spare_part(
                item,
                &SparePartFields {
                    name: "Haftreifen".to_owned(),
                    part_number: Some("7153".to_owned()),
                    manufacturer: None,
                    quantity: 1,
                    notes: None,
                },
            )
            .unwrap();
    }
    f.items().delete(weg).unwrap();

    let bestand = dienst.stock(f.collection_id).unwrap();

    assert_eq!(bestand.len(), 1);
    assert_eq!(
        bestand[0].quantity, 1,
        "Nur das eine Modell dieser Sammlung"
    );
}
