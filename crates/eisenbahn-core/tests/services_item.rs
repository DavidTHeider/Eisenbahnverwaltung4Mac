//! Records: the lifecycle, the trash, and moving between areas.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::item::TRASH_RETENTION_DAYS;
use eisenbahn_core::services::media::MediaService;
use eisenbahn_core::services::{
    Area, CollectionService, DuplicateKind, ItemFields, ItemService, MoveKind,
};

struct Fixture {
    db: Database,
    data_dir: std::path::PathBuf,
    collection_id: i64,
}

fn fixture(label: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "ebv-item-{label}-{}-{:?}",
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
    fn items(&self) -> ItemService<'_> {
        ItemService::new(&self.db)
    }

    fn media(&self) -> MediaService<'_> {
        MediaService::new(&self.db, &self.data_dir)
    }

    fn create(&self, name: &str) -> eisenbahn_core::services::Item {
        self.items()
            .create(self.collection_id, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
    }
}

/// A record filled in the way a collector actually fills one in.
fn a_locomotive() -> ItemFields {
    ItemFields {
        name: "BR 01 1102".to_owned(),
        manufacturer: Some("Märklin".to_owned()),
        category: Some("Dampfloks".to_owned()),
        article_number: Some("37912".to_owned()),
        railway_administration: Some("DB".to_owned()),
        epoch: Some("III".to_owned()),
        scale: Some("H0".to_owned()),
        year_built: Some(1938),
        purchase_price: Some(249.90),
        collector_value: Some(320.0),
        notes: Some("Vitrinenmodell, nie gefahren".to_owned()),
        ..ItemFields::default()
    }
}

// --- Lifecycle --------------------------------------------------------------

#[test]
fn every_field_survives_a_save_and_a_reload() {
    // 47 columns pass through three hand-written SQL statements. One transposed
    // placeholder and a price would end up in the year field, silently.
    let f = fixture("roundtrip");
    let fields = a_locomotive();

    let created = f
        .items()
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();
    let reloaded = f.items().get(created.id).unwrap();

    assert_eq!(reloaded.fields, fields);
    assert_eq!(reloaded.area, Area::Sammlung);
    assert_eq!(reloaded.collection_id, f.collection_id);
}

#[test]
fn a_record_without_a_name_is_refused_with_an_example() {
    let f = fixture("noname");
    let shown = f
        .items()
        .create(f.collection_id, Area::Sammlung, &ItemFields::named("   "))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0002");
    assert!(
        shown.remedy.contains("BR 01"),
        "Die Empfehlung sollte ein Beispiel nennen"
    );
}

#[test]
fn blank_fields_are_stored_as_nothing_not_as_spaces() {
    let f = fixture("blank");
    let fields = ItemFields {
        name: "  BR 44  ".to_owned(),
        manufacturer: Some("   ".to_owned()),
        notes: Some("\n\t ".to_owned()),
        ..ItemFields::default()
    };

    let created = f
        .items()
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();

    assert_eq!(created.fields.name, "BR 44");
    assert_eq!(created.fields.manufacturer, None);
    assert_eq!(created.fields.notes, None);
}

#[test]
fn an_update_replaces_the_fields_and_keeps_the_identity() {
    let f = fixture("update");
    let item = f.create("BR 01");

    let mut changed = a_locomotive();
    changed.name = "BR 01 überarbeitet".to_owned();
    let updated = f.items().update(item.id, &changed).unwrap();

    assert_eq!(updated.id, item.id);
    assert_eq!(updated.fields.name, "BR 01 überarbeitet");
    assert_eq!(updated.fields.manufacturer.as_deref(), Some("Märklin"));
}

#[test]
fn acting_on_a_record_that_is_gone_explains_itself() {
    let f = fixture("missing");
    let shown = f
        .items()
        .update(4711, &ItemFields::named("Egal"))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0001");
    assert!(shown.remedy.contains("Trefferliste"));
}

// --- Trash (Z-4) ------------------------------------------------------------

#[test]
fn deleting_moves_to_the_trash_instead_of_destroying() {
    let f = fixture("delete");
    let item = f.create("Versehen");

    f.items().delete(item.id).unwrap();

    // Gone from the working views …
    assert!(f.items().get_active(item.id).is_err());
    // … but still there.
    assert!(f.items().get(item.id).unwrap().deleted_at.is_some());
    assert_eq!(f.items().trash(f.collection_id).unwrap().len(), 1);
}

#[test]
fn a_deleted_record_comes_back_complete() {
    let f = fixture("restore");
    let item = f
        .items()
        .create(f.collection_id, Area::Suchliste, &a_locomotive())
        .unwrap();
    f.items().delete(item.id).unwrap();

    let restored = f.items().restore(item.id).unwrap();

    assert_eq!(restored.fields, a_locomotive());
    assert_eq!(restored.area, Area::Suchliste, "Der Bereich ging verloren");
    assert!(restored.deleted_at.is_none());
    assert!(f.items().trash(f.collection_id).unwrap().is_empty());
}

#[test]
fn restoring_something_that_was_never_deleted_says_so() {
    let f = fixture("restore-active");
    let item = f.create("Noch da");

    let shown = f.items().restore(item.id).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0005");
}

#[test]
fn the_trash_empties_itself_only_after_the_retention_period() {
    let f = fixture("purge");
    let fresh = f.create("Gestern gelöscht");
    let old = f.create("Vor langer Zeit gelöscht");
    f.items().delete(fresh.id).unwrap();
    f.items().delete(old.id).unwrap();

    // Age one of them past the promised 30 days.
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', ?1) WHERE id = ?2",
            rusqlite::params![format!("-{} days", TRASH_RETENTION_DAYS + 1), old.id],
        )
    })
    .unwrap();

    let removed = f.items().purge_expired_trash(&f.media()).unwrap();

    assert_eq!(removed, 1);
    assert!(
        f.items().get(old.id).is_err(),
        "Der alte Eintrag ist noch da"
    );
    assert!(
        f.items().get(fresh.id).is_ok(),
        "Ein frisch gelöschter Eintrag wurde zu früh entfernt"
    );
}

#[test]
fn nothing_is_purged_one_day_before_the_deadline() {
    // The boundary matters: a user who notices a mistake on day 29 must still
    // get their record back.
    let f = fixture("purge-boundary");
    let item = f.create("Knapp gerettet");
    f.items().delete(item.id).unwrap();
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', ?1) WHERE id = ?2",
            rusqlite::params![format!("-{} days", TRASH_RETENTION_DAYS - 1), item.id],
        )
    })
    .unwrap();

    assert_eq!(f.items().purge_expired_trash(&f.media()).unwrap(), 0);
    assert!(f.items().restore(item.id).is_ok());
}

#[test]
fn the_trash_does_not_show_records_from_other_collections() {
    let f = fixture("trash-scope");
    let other = CollectionService::new(&f.db)
        .create("Zweite", None)
        .unwrap();
    let mine = f.create("Meiner");
    let theirs = f
        .items()
        .create(other.id, Area::Sammlung, &ItemFields::named("Fremder"))
        .unwrap();
    f.items().delete(mine.id).unwrap();
    f.items().delete(theirs.id).unwrap();

    assert_eq!(f.items().trash(f.collection_id).unwrap().len(), 1);
    assert_eq!(f.items().trash(other.id).unwrap().len(), 1);
}

// --- Duplicating ------------------------------------------------------------

#[test]
fn a_copy_is_marked_as_one_and_drops_the_inventory_number() {
    // An inventory number identifies one physical model. Two records claiming
    // the same one would be worse than none.
    let f = fixture("duplicate");
    let mut fields = a_locomotive();
    fields.inventory_number = Some("INV-0042".to_owned());
    let original = f
        .items()
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();

    let (copy, _) = f.items().duplicate(original.id, &f.media()).unwrap();

    assert_eq!(copy.fields.name, "BR 01 1102 (Kopie)");
    assert_eq!(copy.fields.inventory_number, None);
    assert_eq!(copy.fields.manufacturer.as_deref(), Some("Märklin"));
    assert_ne!(copy.id, original.id);
}

#[test]
fn duplicating_brings_the_spare_parts_and_the_service_history_along() {
    let f = fixture("duplicate-children");
    let original = f.create("BR 50");
    f.db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO spare_parts (item_id, name, quantity) VALUES (?1, 'Haftreifen', 4)",
            [original.id],
        )?;
        conn.execute(
            "INSERT INTO maintenance_events (item_id, event_type, title, cost) \
             VALUES (?1, 'Wartung', 'Getriebe gefettet', 12.5)",
            [original.id],
        )
    })
    .unwrap();

    let (copy, _) = f.items().duplicate(original.id, &f.media()).unwrap();

    let (parts, events): (i64, i64) =
        f.db.with_connection(|conn| {
            Ok((
                conn.query_row(
                    "SELECT count(*) FROM spare_parts WHERE item_id = ?1",
                    [copy.id],
                    |r| r.get(0),
                )?,
                conn.query_row(
                    "SELECT count(*) FROM maintenance_events WHERE item_id = ?1",
                    [copy.id],
                    |r| r.get(0),
                )?,
            ))
        })
        .unwrap();

    assert_eq!(parts, 1, "Ersatzteile wurden nicht mitkopiert");
    assert_eq!(events, 1, "Wartungseinträge wurden nicht mitkopiert");
}

#[test]
fn a_record_in_the_trash_cannot_be_duplicated() {
    let f = fixture("duplicate-deleted");
    let item = f.create("Gelöscht");
    f.items().delete(item.id).unwrap();

    assert!(f.items().duplicate(item.id, &f.media()).is_err());
}

// --- Areas ------------------------------------------------------------------

#[test]
fn a_sold_model_moves_out_of_the_collection() {
    let f = fixture("move");
    let item = f.create("Verkauft");

    let (moved, _) = f
        .items()
        .change_area(item.id, Area::Verkaeufe, MoveKind::Move, &f.media())
        .unwrap();

    assert_eq!(
        moved.id, item.id,
        "Verschieben darf keinen neuen Datensatz erzeugen"
    );
    assert_eq!(moved.area, Area::Verkaeufe);
    let counts = f.items().counts_by_area(f.collection_id).unwrap();
    assert_eq!(counts[0], (Area::Sammlung, 0));
    assert_eq!(counts[2], (Area::Verkaeufe, 1));
}

#[test]
fn a_wish_that_came_true_is_copied_so_the_search_note_survives() {
    // docs/Architektur.md § 3: copying between areas is an everyday action, not an edge
    // case. The wish-list entry stays as the record of what was looked for.
    let f = fixture("copy");
    let wish = f
        .items()
        .create(f.collection_id, Area::Suchliste, &a_locomotive())
        .unwrap();

    let (owned, _) = f
        .items()
        .change_area(wish.id, Area::Sammlung, MoveKind::Copy, &f.media())
        .unwrap();

    assert_ne!(owned.id, wish.id);
    assert_eq!(owned.area, Area::Sammlung);
    assert_eq!(owned.fields, a_locomotive());
    assert_eq!(
        f.items().get(wish.id).unwrap().area,
        Area::Suchliste,
        "Der Suchlisteneintrag wurde beim Kopieren entfernt"
    );
}

#[test]
fn copying_between_areas_brings_everything_the_dialog_promises_along() {
    // Der Bereichsdialog sagt wörtlich: „‚Kopieren‘ lässt ihn stehen und legt
    // eine zweite Fassung an, samt Bildern und Dokumenten." Er sagte es, und
    // `MoveKind::Copy` legte nur die Felder an — eine leere Hülle mit dem Namen
    // des Modells (#216).
    //
    // Der Fall trifft den Arbeitsstil, den docs/Architektur.md § 3 als zentral bezeichnet:
    // erfassen in der Suchliste, fotografieren, Rechnung anhängen — und nach dem
    // Kauf in die Sammlung kopieren.
    let f = fixture("copy-attachments");
    let wish = f
        .items()
        .create(f.collection_id, Area::Suchliste, &a_locomotive())
        .unwrap();

    let bild = f.data_dir.join("Lok.jpg");
    std::fs::create_dir_all(&f.data_dir).unwrap();
    std::fs::write(&bild, b"nicht wirklich ein Bild").unwrap();
    f.media().attach(wish.id, &bild).unwrap();

    f.db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO spare_parts (item_id, name, quantity) VALUES (?1, 'Haftreifen', 4)",
            [wish.id],
        )?;
        conn.execute(
            "INSERT INTO maintenance_events (item_id, event_type, title, cost) \
             VALUES (?1, 'Wartung', 'Getriebe gefettet', 12.5)",
            [wish.id],
        )
    })
    .unwrap();

    let (owned, _) = f
        .items()
        .change_area(wish.id, Area::Sammlung, MoveKind::Copy, &f.media())
        .unwrap();

    let bilder = f.media().images(owned.id).unwrap();
    assert_eq!(bilder.len(), 1, "Das Bild wurde nicht mitkopiert");

    let (parts, events): (i64, i64) =
        f.db.with_connection(|conn| {
            Ok((
                conn.query_row(
                    "SELECT count(*) FROM spare_parts WHERE item_id = ?1",
                    [owned.id],
                    |r| r.get(0),
                )?,
                conn.query_row(
                    "SELECT count(*) FROM maintenance_events WHERE item_id = ?1",
                    [owned.id],
                    |r| r.get(0),
                )?,
            ))
        })
        .unwrap();
    assert_eq!(parts, 1, "Ersatzteile wurden nicht mitkopiert");
    assert_eq!(events, 1, "Wartungseinträge wurden nicht mitkopiert");

    // Und zwar mit eigenen Dateien: teilten sich beide Datensätze eine, nähme
    // das Löschen des einen dem anderen sein Bild.
    let original = f.media().images(wish.id).unwrap();
    assert_ne!(
        bilder[0].path, original[0].path,
        "Beide Datensätze zeigen auf dieselbe Datei"
    );
}

#[test]
fn moving_between_areas_leaves_the_attachments_exactly_where_they_are() {
    // Die Gegenprobe zum Kopieren: Verschieben darf nichts vervielfältigen.
    let f = fixture("move-attachments");
    let item = f.create("BR 50");

    let bild = f.data_dir.join("BR50.jpg");
    std::fs::create_dir_all(&f.data_dir).unwrap();
    std::fs::write(&bild, b"nicht wirklich ein Bild").unwrap();
    let angehaengt = f.media().attach(item.id, &bild).unwrap();

    f.items()
        .change_area(item.id, Area::Verkaeufe, MoveKind::Move, &f.media())
        .unwrap();

    let bilder = f.media().images(item.id).unwrap();
    assert_eq!(bilder.len(), 1);
    assert_eq!(bilder[0].path, angehaengt.path);
}

#[test]
fn every_area_can_be_reached_from_every_other() {
    let f = fixture("all-areas");
    for from in Area::all() {
        for to in Area::all() {
            let item = f
                .items()
                .create(f.collection_id, from, &ItemFields::named("Wanderer"))
                .unwrap();
            let (moved, _) = f
                .items()
                .change_area(item.id, to, MoveKind::Move, &f.media())
                .unwrap();
            assert_eq!(moved.area, to, "Wechsel von {from:?} nach {to:?} misslang");
        }
    }
}

#[test]
fn counts_ignore_the_trash() {
    let f = fixture("counts");
    let keep = f.create("Bleibt");
    let gone = f.create("Weg");
    f.items().delete(gone.id).unwrap();

    let counts = f.items().counts_by_area(f.collection_id).unwrap();

    assert_eq!(counts[0], (Area::Sammlung, 1));
    assert!(f.items().get(keep.id).is_ok());
}

#[test]
fn a_record_can_be_handed_to_another_collection() {
    let f = fixture("change-collection");
    let other = CollectionService::new(&f.db)
        .create("Spur N", None)
        .unwrap();
    let item = f.create("Wandert");

    let moved = f.items().change_collection(item.id, other.id).unwrap();

    assert_eq!(moved.item.collection_id, other.id);
    assert_eq!(f.items().counts_by_area(f.collection_id).unwrap()[0].1, 0);
    assert_eq!(f.items().counts_by_area(other.id).unwrap()[0].1, 1);
}

// --- Hostile and awkward input ----------------------------------------------

#[test]
fn quotes_and_umlauts_in_a_name_are_stored_verbatim() {
    let f = fixture("odd-input");
    let name = "Güterwagen „Öchsle“ – 89½ '); DROP TABLE items; --";

    let item = f.create(name);

    assert_eq!(f.items().get(item.id).unwrap().fields.name, name);
    let still_there: i64 =
        f.db.with_connection(|conn| conn.query_row("SELECT count(*) FROM items", [], |r| r.get(0)))
            .unwrap();
    assert_eq!(still_there, 1);
}

#[test]
fn prices_keep_their_cents() {
    let f = fixture("prices");
    let fields = ItemFields {
        name: "Teuer".to_owned(),
        purchase_price: Some(1249.99),
        sale_price: Some(0.01),
        collector_value: Some(0.0),
        ..ItemFields::default()
    };

    let item = f
        .items()
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();
    let reloaded = f.items().get(item.id).unwrap();

    assert_eq!(reloaded.fields.purchase_price, Some(1249.99));
    assert_eq!(reloaded.fields.sale_price, Some(0.01));
    assert_eq!(reloaded.fields.collector_value, Some(0.0));
}

#[test]
fn endgueltiges_loeschen_nimmt_die_dateien_mit() {
    // `purge` führte ein `DELETE` aus. Über `ON DELETE CASCADE` verschwanden
    // die Zeilen in `item_images`; die Dateien blieben liegen — von nirgendwo
    // mehr erreichbar, und jede Sicherung packte sie erneut ein (#226).
    let f = fixture("purge-dateien");
    let item = f.create("Aussortiert");
    let bild = f.data_dir.join("aussortiert.jpg");
    std::fs::create_dir_all(&f.data_dir).unwrap();
    std::fs::write(&bild, b"nicht wirklich ein Bild").unwrap();
    let angehaengt = f.media().attach(item.id, &bild).unwrap();
    let datei = f.data_dir.join(&angehaengt.path);
    assert!(datei.exists());

    f.items().delete(item.id).unwrap();
    f.items().purge(item.id, &f.media()).unwrap();

    assert!(!datei.exists(), "Die Datei blieb verwaist liegen");
}

#[test]
fn auch_der_ablauf_der_frist_nimmt_die_dateien_mit() {
    let f = fixture("purge-frist-dateien");
    let item = f.create("Abgelaufen");
    let bild = f.data_dir.join("abgelaufen.jpg");
    std::fs::create_dir_all(&f.data_dir).unwrap();
    std::fs::write(&bild, b"nicht wirklich ein Bild").unwrap();
    let angehaengt = f.media().attach(item.id, &bild).unwrap();
    let datei = f.data_dir.join(&angehaengt.path);

    f.items().delete(item.id).unwrap();
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', ?1) WHERE id = ?2",
            rusqlite::params![format!("-{} days", TRASH_RETENTION_DAYS + 1), item.id],
        )
    })
    .unwrap();

    assert_eq!(f.items().purge_expired_trash(&f.media()).unwrap(), 1);
    assert!(!datei.exists(), "Die Datei blieb verwaist liegen");
}

// --- Was eine Zahl sein darf (#259) -----------------------------------------

#[test]
fn ein_negativer_preis_wird_abgelehnt() {
    // `normalised()` prüfte nur die Textfelder; die Zahlen gingen unverändert
    // durch, und das Schema hat dafür keine `CHECK`-Bedingung. Eine Summe in
    // der Preistabelle, die kleiner wird, je mehr man besitzt, ist keine (#259).
    let f = fixture("preis-negativ");
    let shown = f
        .items()
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                purchase_price: Some(-10.0),
                ..ItemFields::default()
            },
        )
        .expect_err("Ein negativer Preis wurde gespeichert")
        .to_user_error();

    assert_eq!(shown.code, "EBV-ITEM-0006");
    assert!(!shown.remedy.is_empty());
}

#[test]
fn eine_negative_laenge_wird_abgelehnt() {
    let f = fixture("laenge-negativ");
    assert!(f
        .items()
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                length_mm: Some(-50.0),
                ..ItemFields::default()
            },
        )
        .is_err());
}

#[test]
fn ein_baujahr_vor_der_eisenbahn_wird_abgelehnt() {
    let f = fixture("baujahr");
    assert!(f
        .items()
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields {
                name: "BR 01".to_owned(),
                year_built: Some(-999),
                ..ItemFields::default()
            },
        )
        .is_err());
}

#[test]
fn ein_vorhandener_datensatz_mit_unmoeglichem_wert_bleibt_bearbeitbar() {
    // Wer eine Sammlung aus einer Fassung ohne diese Prüfung öffnet, darf seine
    // Datensätze nicht plötzlich nicht mehr aufmachen können. Gelesen wird, was
    // dasteht; geprüft wird beim Schreiben.
    let f = fixture("bestand-unmoeglich");
    let item = f.create("Alt und krumm");
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET purchase_price = -10 WHERE id = ?1",
            [item.id],
        )
    })
    .unwrap();

    let gelesen = f.items().get(item.id).unwrap();
    assert_eq!(gelesen.fields.purchase_price, Some(-10.0));

    // Und er lässt sich berichtigen.
    let mut berichtigt = gelesen.fields.clone();
    berichtigt.purchase_price = Some(10.0);
    assert!(f.items().update(item.id, &berichtigt).is_ok());
}

#[test]
fn eine_gescheiterte_kopie_laesst_keinen_halben_datensatz_stehen() {
    // `duplicate` und `change_area(Copy)` gehen in Schritten vor: `create`,
    // Kindzeilen, Anhänge — jeder mit eigener Transaktion. Scheitert der
    // dritte, war der Datensatz aus Schritt 1 schon da, und ein zweiter
    // Versuch legte eine weitere Kopie an (#231).
    let f = fixture("kopie-abbruch");
    let item = f.create("Mit Anhang");
    let bild = f.data_dir.join("bild.jpg");
    std::fs::create_dir_all(&f.data_dir).unwrap();
    std::fs::write(&bild, b"nicht wirklich ein Bild").unwrap();
    let _angehaengt = f.media().attach(item.id, &bild).unwrap();

    // Das **Ziel** lässt sich nicht beschreiben: das Kopieren scheitert.
    //
    // Vorher stand hier ein Anhang, der durch einen Ordner ersetzt wurde. Seit
    // #346 löst `copy_all` den Pfad auf, statt ihn nur anzusehen — und ein
    // Pfad, der kein File ist, gilt seitdem als „fehlt": er wird übersprungen
    // und gezählt, wie jeder andere fehlende Anhang auch. Das ist die
    // freundlichere Behandlung, aber es ist kein Fehlschlag mehr, und dieser
    // Test braucht einen.
    //
    // Also von der anderen Seite: der Anhang ist da und lesbar, aber neben ihn
    // lässt sich nichts legen.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(
            f.data_dir.join("media"),
            std::fs::Permissions::from_mode(0o500),
        )
        .unwrap();
    }

    let vorher = f.items().trash(f.collection_id).unwrap().len();
    let ergebnis = f.items().duplicate(item.id, &f.media());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(
            f.data_dir.join("media"),
            std::fs::Permissions::from_mode(0o700),
        );
    }

    assert!(ergebnis.is_err(), "Die Kopie meldet Erfolg");
    // Kein halber Datensatz in der Sammlung …
    let namen: Vec<String> = eisenbahn_core::services::SearchService::new(&f.db)
        .find(&eisenbahn_core::services::SearchQuery::in_collection(
            f.collection_id,
        ))
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.fields.name)
        .collect();
    assert_eq!(
        namen,
        vec!["Mit Anhang".to_owned()],
        "Eine halbe Kopie blieb stehen"
    );
    // … und auch nicht im Papierkorb.
    assert_eq!(f.items().trash(f.collection_id).unwrap().len(), vorher);
}

// --- Doppelt vergebene Digitaladressen (#271) --------------------------------

#[test]
fn two_records_on_the_same_digital_address_are_both_reported() {
    // Zwei Loks auf derselben Adresse fahren gemeinsam los, und man sucht den
    // Fehler in der Anlage. Die Adresse steht in jedem Datensatz; sie
    // gegeneinander zu halten ist eine Abfrage.
    let f = fixture("adresse");
    let dienst = ItemService::new(&f.db);

    let eine = mit_adresse(&dienst, f.collection_id, "BR 01", Some("03"));
    let andere = mit_adresse(&dienst, f.collection_id, "BR 44", Some("03"));
    let allein = mit_adresse(&dienst, f.collection_id, "V 200", Some("07"));

    let konflikte = dienst.address_conflicts(f.collection_id).unwrap();

    let betroffen: Vec<i64> = konflikte.iter().map(|eintrag| eintrag.item_id).collect();
    assert!(betroffen.contains(&eine), "Beide, nicht nur die zweite");
    assert!(betroffen.contains(&andere));
    assert!(
        !betroffen.contains(&allein),
        "Eine Adresse für sich ist keiner"
    );

    let erste = konflikte
        .iter()
        .find(|eintrag| eintrag.item_id == eine)
        .expect("Eintrag fehlt");
    assert_eq!(erste.address, "03");
    assert_eq!(erste.others, vec!["BR 44".to_owned()]);
}

#[test]
fn a_record_without_an_address_is_never_a_conflict() {
    let f = fixture("adresse-leer");
    let dienst = ItemService::new(&f.db);

    mit_adresse(&dienst, f.collection_id, "Güterwagen", None);
    mit_adresse(&dienst, f.collection_id, "Personenwagen", Some("  "));

    assert!(dienst
        .address_conflicts(f.collection_id)
        .unwrap()
        .is_empty());
}

#[test]
fn the_same_address_in_another_collection_is_no_conflict() {
    // Zwei Anlagen, zwei Zentralen: dieselbe Adresse ist dort kein Problem.
    let f = fixture("adresse-sammlung");
    let andere = CollectionService::new(&f.db)
        .create("Zweite", None)
        .unwrap()
        .id;
    let dienst = ItemService::new(&f.db);

    mit_adresse(&dienst, f.collection_id, "BR 01", Some("03"));
    mit_adresse(&dienst, andere, "BR 44", Some("03"));

    assert!(dienst
        .address_conflicts(f.collection_id)
        .unwrap()
        .is_empty());
}

#[test]
fn a_record_in_the_wastebasket_does_not_block_an_address() {
    // Es fährt nicht mehr. Eine Warnung dafür schickte den Nutzer auf die
    // Suche nach einer Lok, die im Papierkorb liegt.
    let f = fixture("adresse-papierkorb");
    let dienst = ItemService::new(&f.db);

    let weg = mit_adresse(&dienst, f.collection_id, "BR 01", Some("03"));
    mit_adresse(&dienst, f.collection_id, "BR 44", Some("03"));
    dienst.delete(weg).unwrap();

    assert!(dienst
        .address_conflicts(f.collection_id)
        .unwrap()
        .is_empty());
}

/// Legt einen Datensatz mit Digitaladresse an und liefert seine Kennung.
fn mit_adresse(dienst: &ItemService<'_>, sammlung: i64, name: &str, adresse: Option<&str>) -> i64 {
    dienst
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields {
                name: name.to_owned(),
                digital_address: adresse.map(str::to_owned),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id
}

// --- Dubletten finden (#265) -------------------------------------------------

#[test]
fn two_records_with_the_same_inventory_number_are_reported_together() {
    // Die Inventarnummer bezeichnet ein physisches Modell. Zwei Datensätze, die
    // dieselbe beanspruchen, fallen erst in der Preistabelle auf — und dann ist
    // die Summe falsch.
    let f = fixture("dublette-nummer");
    let dienst = ItemService::new(&f.db);

    let eine = mit_nummer(&dienst, f.collection_id, "BR 01", Some("A-100"), None);
    let andere = mit_nummer(
        &dienst,
        f.collection_id,
        "BR 01 (Kopie)",
        Some("a-100 "),
        None,
    );
    let allein = mit_nummer(&dienst, f.collection_id, "V 200", Some("A-200"), None);

    let gefunden = dienst.duplicates(f.collection_id).unwrap();

    assert_eq!(gefunden.len(), 1, "Eine Gruppe, nicht zwei Meldungen");
    let gruppe = &gefunden[0];
    assert_eq!(gruppe.kind, DuplicateKind::InventoryNumber);
    assert_eq!(gruppe.value, "A-100");
    let ids: Vec<i64> = gruppe.items.iter().map(|eintrag| eintrag.id).collect();
    assert!(ids.contains(&eine) && ids.contains(&andere));
    assert!(!ids.contains(&allein));
}

#[test]
fn the_same_article_number_from_the_same_maker_is_a_duplicate_too() {
    // Ohne Inventarnummer bleibt „Märklin 37018" der beste Hinweis darauf,
    // dass dasselbe Modell zweimal erfasst wurde.
    let f = fixture("dublette-artikel");
    let dienst = ItemService::new(&f.db);

    mit_nummer(
        &dienst,
        f.collection_id,
        "BR 01",
        None,
        Some(("Märklin", "37018")),
    );
    mit_nummer(
        &dienst,
        f.collection_id,
        "BR 01",
        None,
        Some(("MÄRKLIN", "37018")),
    );
    mit_nummer(
        &dienst,
        f.collection_id,
        "V 200",
        None,
        Some(("Roco", "37018")),
    );

    let gefunden = dienst.duplicates(f.collection_id).unwrap();

    assert_eq!(gefunden.len(), 1);
    assert_eq!(gefunden[0].kind, DuplicateKind::ArticleNumber);
    assert_eq!(gefunden[0].items.len(), 2, "Roco zählt nicht dazu");
}

#[test]
fn records_without_a_number_are_never_duplicates_of_each_other() {
    // Zwei leere Felder sind nicht dieselbe Nummer. Das war die Falle, an der
    // eine naive Abfrage die halbe Sammlung meldet.
    let f = fixture("dublette-leer");
    let dienst = ItemService::new(&f.db);

    mit_nummer(&dienst, f.collection_id, "BR 01", None, None);
    mit_nummer(&dienst, f.collection_id, "BR 44", Some("  "), None);
    mit_nummer(&dienst, f.collection_id, "V 200", None, None);

    assert!(dienst.duplicates(f.collection_id).unwrap().is_empty());
}

#[test]
fn the_wastebasket_and_other_collections_stay_out_of_it() {
    let f = fixture("dublette-grenzen");
    let andere = CollectionService::new(&f.db)
        .create("Zweite", None)
        .unwrap()
        .id;
    let dienst = ItemService::new(&f.db);

    let weg = mit_nummer(&dienst, f.collection_id, "BR 01", Some("A-100"), None);
    mit_nummer(&dienst, f.collection_id, "BR 44", Some("A-100"), None);
    mit_nummer(&dienst, andere, "Spur Z", Some("A-100"), None);
    dienst.delete(weg).unwrap();

    assert!(dienst.duplicates(f.collection_id).unwrap().is_empty());
}

/// Legt einen Datensatz mit Inventar- oder Artikelnummer an.
fn mit_nummer(
    dienst: &ItemService<'_>,
    sammlung: i64,
    name: &str,
    inventar: Option<&str>,
    artikel: Option<(&str, &str)>,
) -> i64 {
    dienst
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields {
                name: name.to_owned(),
                inventory_number: inventar.map(str::to_owned),
                manufacturer: artikel.map(|(hersteller, _)| hersteller.to_owned()),
                article_number: artikel.map(|(_, nummer)| nummer.to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id
}

// --- Jedes Feld auf seinem Platz (#333) -------------------------------------

use common::jedes_feld_eigen;

#[test]
fn jedes_feld_landet_in_seinem_eigenen_feld() {
    let f = fixture("jedes-feld");
    let fields = jedes_feld_eigen();

    let created = f
        .items()
        .create(f.collection_id, Area::Sammlung, &fields)
        .unwrap();
    let reloaded = f.items().get(created.id).unwrap();

    assert_eq!(reloaded.fields, fields);
}

#[test]
fn jedes_feld_landet_auch_nach_einer_aenderung_in_seinem_eigenen_feld() {
    // `UPDATE_ITEM` ist eine eigene, von Hand geschriebene Anweisung. Sie kann
    // vertauscht sein, während `INSERT_ITEM` stimmt.
    let f = fixture("jedes-feld-update");
    let angelegt = f
        .items()
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields::named("Vorher"),
        )
        .unwrap();

    let fields = jedes_feld_eigen();
    let geaendert = f.items().update(angelegt.id, &fields).unwrap();
    let reloaded = f.items().get(angelegt.id).unwrap();

    assert_eq!(
        geaendert.fields, fields,
        "Die Antwort auf `update` weicht ab"
    );
    assert_eq!(reloaded.fields, fields, "Der gespeicherte Stand weicht ab");
}

#[test]
fn kein_feld_bleibt_beim_rundlauf_ungeprueft() {
    // Die Wache über der Wache: kommt ein Feld dazu und niemand trägt es hier
    // nach, bliebe es in beiden Tests oben `None` — und eine Vertauschung mit
    // seinem Nachbarn fiele wieder nicht auf.
    //
    // Gezählt wird über die Serialisierung, weil sie jedes Feld genau einmal
    // nennt und nichts vergisst.
    let alle = serde_json::to_value(jedes_feld_eigen()).unwrap();
    let leer = serde_json::to_value(ItemFields::default()).unwrap();

    let ohne_wert: Vec<&String> = alle
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, wert)| {
            wert.is_null() || leer.as_object().and_then(|o| o.get(*name)) == Some(*wert)
        })
        .map(|(name, _)| name)
        .collect();

    assert!(
        ohne_wert.is_empty(),
        "Diese Felder tragen keinen eigenen Wert und werden vom Rundlauf nicht geprüft: {ohne_wert:?}"
    );
}

// --- Was zuerst fällt: die Zeile oder die Datei (#337) -----------------------

/// Verhindert jedes `DELETE` auf `items` — der Fehlerfall, um den es geht.
fn sperre_das_loeschen(db: &Database) {
    db.with_connection(|conn| {
        conn.execute_batch(
            "CREATE TRIGGER kein_loeschen BEFORE DELETE ON items \
             BEGIN SELECT RAISE(ABORT, 'gesperrt'); END",
        )
    })
    .unwrap();
}

#[test]
fn ein_gescheitertes_endgueltiges_loeschen_laesst_die_anhaenge_liegen() {
    // Die Dateien fielen vor der Zeile. Schlug das `DELETE` fehl, meldete die
    // Anwendung „Der Datensatz ließ sich nicht endgültig entfernen." — und der
    // Datensatz stand noch im Papierkorb, **ohne seine Bilder**. Wer ihn
    // daraufhin wiederherstellte, bekam einen Datensatz, dessen Anhänge fort
    // waren. Die Meldung sagte, es sei nichts geschehen.
    let f = fixture("purge-fehlschlag");
    let item = f.create("Mit Bild");
    let quelle = f.data_dir.join("Lok.jpg");
    std::fs::write(&quelle, b"Bilddaten").unwrap();
    let anhang = f.media().attach(item.id, &quelle).unwrap();
    let datei = anhang.absolute_path(&f.data_dir);
    assert!(datei.is_file());

    f.items().delete(item.id).unwrap();
    sperre_das_loeschen(&f.db);

    assert!(
        f.items().purge(item.id, &f.media()).is_err(),
        "Der Testaufbau taugt nicht: das Löschen ist durchgegangen"
    );

    assert!(
        f.items().get(item.id).is_ok(),
        "Der Datensatz ist trotz Fehlschlag verschwunden"
    );
    assert!(
        datei.is_file(),
        "Der Anhang wurde entfernt, obwohl der Datensatz geblieben ist"
    );
}

#[test]
fn ein_gescheitertes_leeren_des_papierkorbs_laesst_die_anhaenge_liegen() {
    let f = fixture("purge-abgelaufen-fehlschlag");
    let item = f.create("Lange weg");
    let quelle = f.data_dir.join("Lok.jpg");
    std::fs::write(&quelle, b"Bilddaten").unwrap();
    let anhang = f.media().attach(item.id, &quelle).unwrap();
    let datei = anhang.absolute_path(&f.data_dir);

    f.items().delete(item.id).unwrap();
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', ?1) WHERE id = ?2",
            rusqlite::params![format!("-{} days", TRASH_RETENTION_DAYS + 1), item.id],
        )
    })
    .unwrap();
    sperre_das_loeschen(&f.db);

    assert!(f.items().purge_expired_trash(&f.media()).is_err());
    assert!(datei.is_file(), "Der Anhang wurde entfernt");
}

#[test]
fn ein_gelungenes_endgueltiges_loeschen_nimmt_die_datei_mit() {
    // Die Gegenprobe: sonst bliebe die Datei unerreichbar liegen und käme in
    // jede Sicherung erneut (#226).
    let f = fixture("purge-erfolg");
    let item = f.create("Mit Bild");
    let quelle = f.data_dir.join("Lok.jpg");
    std::fs::write(&quelle, b"Bilddaten").unwrap();
    let anhang = f.media().attach(item.id, &quelle).unwrap();
    let datei = anhang.absolute_path(&f.data_dir);

    f.items().delete(item.id).unwrap();
    f.items().purge(item.id, &f.media()).unwrap();

    assert!(f.items().get(item.id).is_err(), "Der Datensatz ist noch da");
    assert!(!datei.exists(), "Die Datei blieb liegen");
}

/// Anhänge verschwinden nur mit Datensätzen, die wirklich entfernt wurden.
///
/// (#480) Das Leeren lief in drei getrennten
/// Datenbankzugriffen: Kennungen holen, Dateipfade merken, Zeilen löschen. Wird
/// ein Datensatz dazwischen wiederhergestellt, schließt ihn das
/// `DELETE … WHERE deleted_at IS NOT NULL` richtigerweise aus — seine zuvor
/// gemerkten Anhänge wurden trotzdem gelöscht.
///
/// Vorher war das eine Fußnote: Niemand rief die Funktion im Produktivpfad.
/// Seit sie beim Start läuft, während die Oberfläche schon bedienbar ist und
/// davor womöglich sekundenlang gesichert wird, ist das Zusammentreffen
/// plausibel.
///
/// Der Test prüft das Ergebnis, nicht das Rennen: dass die Auswahl **genau**
/// die Datensätze trifft, deren Zeilen fallen. Dass das Rennen nicht mehr
/// stattfinden **kann**, leistet die eine Transaktion — nachzulesen bei
/// `purge_expired_trash`.
#[test]
fn ein_wiederhergestellter_datensatz_behaelt_seine_anhaenge() {
    let f = fixture("purge-wiederhergestellt");
    std::fs::create_dir_all(&f.data_dir).unwrap();

    let anhang = |name: &str, item: i64| {
        let quelle = f.data_dir.join(name);
        std::fs::write(&quelle, b"nicht wirklich ein Bild").unwrap();
        let angehaengt = f.media().attach(item, &quelle).unwrap();
        f.data_dir.join(&angehaengt.path)
    };

    let faellig = f.create("Wirklich abgelaufen");
    let gerettet = f.create("Doch noch gebraucht");
    let datei_faellig = anhang("faellig.jpg", faellig.id);
    let datei_gerettet = anhang("gerettet.jpg", gerettet.id);

    for id in [faellig.id, gerettet.id] {
        f.items().delete(id).unwrap();
    }
    f.db.with_connection(|conn| {
        conn.execute(
            "UPDATE items SET deleted_at = datetime('now', ?1) WHERE deleted_at IS NOT NULL",
            [format!("-{} days", TRASH_RETENTION_DAYS + 1)],
        )
    })
    .unwrap();

    // Der eine kommt zurück, bevor geleert wird.
    f.items().restore(gerettet.id).unwrap();

    assert_eq!(f.items().purge_expired_trash(&f.media()).unwrap(), 1);

    assert!(
        !datei_faellig.exists(),
        "Der abgelaufene nimmt sein Bild mit"
    );
    assert!(
        datei_gerettet.exists(),
        "Wer zurückgeholt wurde, behält seine Anhänge — sonst steht er ohne Bilder da, \
         und niemand hat je gesagt, dass sie weg sind"
    );
}

// --- Die Gleiskennzahlen in der Kurzfassung (#493) ---------------------------

/// Ein Datensatz mit gepflegten Gleiskennzahlen, wie ihn der Gleisplan braucht.
fn ein_bogen() -> ItemFields {
    ItemFields {
        name: "Bogen R2".to_owned(),
        storage_location: Some("Vitrine 2, Fach 3".to_owned()),
        track_kind: Some("Bogen".to_owned()),
        track_length_mm: Some(229.3),
        track_radius_mm: Some(437.5),
        track_angle_deg: Some(30.0),
        ..ItemFields::default()
    }
}

#[test]
fn die_kurzfassung_traegt_die_vier_gleiskennzahlen() {
    // Die Ansetz-Maske des Gleisplans wählt aus der Kurzfassung — sie ist die
    // Liste, die jede Sicht bekommt. Standen die vier Kennzahlen nicht darin,
    // verlangte die Maske Länge, Radius und Winkel per Hand, obwohl sie am
    // gewählten Datensatz stehen (#493).
    let f = fixture("gleiskennzahlen");
    f.items()
        .create(f.collection_id, Area::Sammlung, &ein_bogen())
        .unwrap();

    let kurz = eisenbahn_core::services::SearchService::new(&f.db)
        .summaries(
            &eisenbahn_core::services::SearchQuery::in_collection(f.collection_id),
            0,
            0,
        )
        .unwrap();

    let eintrag = &kurz[0];
    assert_eq!(eintrag.track_kind.as_deref(), Some("Bogen"));
    assert_eq!(eintrag.track_length_mm, Some(229.3));
    assert_eq!(eintrag.track_radius_mm, Some(437.5));
    assert_eq!(eintrag.track_angle_deg, Some(30.0));
}

#[test]
fn wer_keine_gleise_fuehrt_zahlt_nichts_fuer_die_vier_felder() {
    // Der Preis der Zeile darüber: vier Felder je Zeile **jeder** Suche, und
    // eine Sammlung aus 10 000 Loks hätte sie alle leer (#96, Z-2). Deshalb
    // stehen sie nur im JSON, wenn sie gepflegt sind — genau das sagt der
    // Vertrag der Oberfläche schon heute, wo sie `?` tragen.
    let f = fixture("gleiskennzahlen-leer");
    f.items()
        .create(
            f.collection_id,
            Area::Sammlung,
            &ItemFields::named("BR 01 1102"),
        )
        .unwrap();

    let kurz = eisenbahn_core::services::SearchService::new(&f.db)
        .summaries(
            &eisenbahn_core::services::SearchQuery::in_collection(f.collection_id),
            0,
            0,
        )
        .unwrap();
    let json = serde_json::to_string(&kurz).unwrap();

    assert!(
        !json.contains("track_"),
        "Eine Lok trägt vier leere Gleisfelder durch jede Suche: {json}"
    );
}
