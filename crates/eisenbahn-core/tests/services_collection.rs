//! Collections and settings, from the user's point of view.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{CatalogService, CatalogTarget};
use eisenbahn_core::services::collection::DEFAULT_COLLECTION_NAME;
use eisenbahn_core::services::settings::{default_label, DEFAULT_FIELD_LABELS, SYSTEM_VALUE_LISTS};
use eisenbahn_core::services::{CollectionService, DeleteMode, SettingsService};

fn database(label: &str) -> Database {
    let dir = std::env::temp_dir().join(format!(
        "ebv-svc-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    Database::open(&dir.join("test.db")).unwrap()
}

// --- Collections ------------------------------------------------------------

#[test]
fn first_start_lands_the_user_in_a_usable_collection() {
    // Z-7: a new user must be able to add a record straight away. An empty
    // list with "create a collection first" is a wall, not a start.
    let db = database("first-start");
    let service = CollectionService::new(&db);

    let collection = service.ensure_default().unwrap();

    assert_eq!(collection.name, DEFAULT_COLLECTION_NAME);
    assert!(collection.is_default);
    assert_eq!(service.list().unwrap().len(), 1);
}

#[test]
fn ensure_default_is_idempotent() {
    let db = database("idempotent");
    let service = CollectionService::new(&db);

    let first = service.ensure_default().unwrap();
    let second = service.ensure_default().unwrap();

    assert_eq!(first.id, second.id);
    assert_eq!(service.list().unwrap().len(), 1);
}

#[test]
fn a_database_without_a_default_gets_one_promoted_not_added() {
    // Can happen after an import. Adding a second empty drawer next to the
    // user's real collection would be confusing.
    let db = database("promote");
    let service = CollectionService::new(&db);
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO collections (name, is_default) VALUES ('Import', 0)",
            [],
        )
    })
    .unwrap();

    let collection = service.ensure_default().unwrap();

    assert_eq!(collection.name, "Import");
    assert_eq!(service.list().unwrap().len(), 1);
}

#[test]
fn a_name_that_is_only_spaces_is_refused_with_advice() {
    let db = database("blank");
    let error = CollectionService::new(&db).create("   ", None).unwrap_err();

    assert_eq!(error.to_user_error().code, "EBV-COLL-0002");
    assert!(error.to_user_error().remedy.contains("Namen"));
}

#[test]
fn names_are_trimmed_so_two_collections_cannot_look_identical() {
    let db = database("trim");
    let service = CollectionService::new(&db);

    let created = service.create("  Spur H0  ", None).unwrap();
    assert_eq!(created.name, "Spur H0");

    let error = service.create("Spur H0", None).unwrap_err();
    assert_eq!(error.to_user_error().code, "EBV-COLL-0003");
}

#[test]
fn a_duplicate_name_says_so_instead_of_showing_a_database_error() {
    let db = database("duplicate");
    let service = CollectionService::new(&db);
    service.create("Spur N", None).unwrap();

    let shown = service.create("Spur N", None).unwrap_err().to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0003");
    assert!(!shown.message.contains("UNIQUE"));
    assert!(!shown.message.contains("constraint"));
}

#[test]
fn a_blank_description_is_stored_as_nothing_not_as_spaces() {
    let db = database("desc");
    let service = CollectionService::new(&db);

    let collection = service.create("Test", Some("   ")).unwrap();

    assert_eq!(collection.description, None);
}

#[test]
fn renaming_keeps_the_records_where_they_are() {
    let db = database("rename");
    let service = CollectionService::new(&db);
    let collection = service.create("Alter Name", None).unwrap();
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', 'BR 01')",
            [collection.id],
        )
    })
    .unwrap();

    let renamed = service.rename(collection.id, "Neuer Name").unwrap();

    assert_eq!(renamed.name, "Neuer Name");
    assert_eq!(service.contents(collection.id).unwrap().items, 1);
}

#[test]
fn renaming_a_collection_that_is_gone_explains_itself() {
    let db = database("rename-missing");
    let shown = CollectionService::new(&db)
        .rename(4711, "Egal")
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0001");
    assert!(shown.remedy.contains("andere Sammlung"));
}

#[test]
fn contents_report_exactly_what_would_be_lost() {
    let db = database("contents");
    let service = CollectionService::new(&db);
    let collection = service.create("Voll", None).unwrap();

    db.with_connection(|conn| {
        for name in ["BR 01", "BR 44", "Donnerbüchse"] {
            conn.execute(
                "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', ?2)",
                rusqlite::params![collection.id, name],
            )?;
        }
        conn.execute(
            "INSERT INTO trains (collection_id, name) VALUES (?1, 'Eilzug')",
            [collection.id],
        )
    })
    .unwrap();

    let contents = service.contents(collection.id).unwrap();

    assert_eq!(contents.items, 3);
    assert_eq!(contents.trains, 1);
    assert!(!contents.is_empty());
}

#[test]
fn eine_anlage_zaehlt_mit_und_haelt_die_sammlung_am_leben() {
    // Dieselbe Lehre wie beim Papierkorb (#217), eine Fassung später nicht
    // gezogen: die Zählung kannte Modelle, Züge und Papierkorb — und die
    // Anlagen aus #405 nicht. Eine Sammlung mit einer entworfenen, aber noch
    // leeren Anlage meldete sich leer, `OnlyIfEmpty` ließ sie durch, und die
    // Kaskade aus Migration 9 nahm die Anlage **endgültig** mit. Einen
    // Papierkorb für Anlagen gibt es nicht (#431).
    let db = database("contents-anlage");
    let service = CollectionService::new(&db);
    let collection = service.create("Nur eine Anlage", None).unwrap();

    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO layouts (collection_id, name, description) \
             VALUES (?1, 'Kellerbahn', 'Zwei Jahre Planung')",
            [collection.id],
        )
    })
    .unwrap();

    let contents = service.contents(collection.id).unwrap();

    assert_eq!(contents.layouts, 1);
    assert!(
        !contents.is_empty(),
        "Eine Sammlung mit einer Anlage ist nicht leer"
    );
}

#[test]
fn eine_sammlung_mit_anlage_wird_nicht_stillschweigend_geloescht() {
    // Der Weg dorthin ist der naheliegende: eine Anlage entwerfen, ihr noch
    // nichts zuordnen, die Sammlung später wegräumen. Bis #431 war die Anlage
    // damit weg, ohne dass irgendetwas gefragt hätte.
    let db = database("delete-anlage-only");
    let service = CollectionService::new(&db);
    service.ensure_default().unwrap();
    let collection = service.create("Mit Anlage", None).unwrap();
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO layouts (collection_id, name) VALUES (?1, 'Kellerbahn')",
            [collection.id],
        )
    })
    .unwrap();

    let shown = service
        .delete(collection.id, DeleteMode::OnlyIfEmpty)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0004");
    assert!(
        shown
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("Anlage"),
        "Die Meldung muss die Anlage nennen, sonst weiß der Nutzer nicht, was ihn aufhält: {:?}",
        shown.reason
    );
    assert!(
        service.get(collection.id).is_ok(),
        "Die Sammlung wurde trotz Weigerung gelöscht"
    );

    // Ausdrücklich geht es weiterhin.
    assert!(service
        .delete(collection.id, DeleteMode::IncludingContents)
        .is_ok());
}

#[test]
fn the_trash_is_counted_apart_but_is_counted() {
    // „3 Datensätze" heißt drei, die man sieht — der Papierkorb gehört nicht in
    // diese Zahl. Aber er gehört gezählt: eine Sammlung, deren Datensätze
    // sämtlich im Papierkorb liegen, galt als leer, und das Löschen nahm sie
    // mit, obwohl die Anwendung 30 Tage Frist zugesagt hatte (#217).
    let db = database("contents-trash");
    let service = CollectionService::new(&db);
    let collection = service.create("Mit Papierkorb", None).unwrap();

    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name, deleted_at) \
             VALUES (?1, 'Sammlung', 'Schon weg', '2026-07-01T00:00:00Z')",
            [collection.id],
        )
    })
    .unwrap();

    let contents = service.contents(collection.id).unwrap();
    assert_eq!(
        contents.items, 0,
        "Der Papierkorb gehört nicht in diese Zahl"
    );
    assert_eq!(contents.trashed, 1);
    assert!(
        !contents.is_empty(),
        "Eine Sammlung mit Papierkorb ist nicht leer"
    );
}

#[test]
fn a_collection_whose_records_are_all_in_the_trash_is_not_deleted_silently() {
    // Der Weg dorthin ist der naheliegende: eine Sammlung aufräumen heißt, ihre
    // Datensätze zu löschen. Wer danach die leere Hülle wegräumt, tut nichts
    // Ungewöhnliches — und verlor bisher alles, was noch Frist hatte (#217).
    let db = database("delete-trash-only");
    let service = CollectionService::new(&db);
    service.ensure_default().unwrap();
    let collection = service.create("Aufgeräumt", None).unwrap();
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name, deleted_at) \
             VALUES (?1, 'Sammlung', 'Noch 28 Tage', '2026-07-30T00:00:00Z')",
            [collection.id],
        )
    })
    .unwrap();

    let shown = service
        .delete(collection.id, DeleteMode::OnlyIfEmpty)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0004");
    assert!(
        service.get(collection.id).is_ok(),
        "Die Sammlung wurde trotz Weigerung gelöscht"
    );

    // Ausdrücklich geht es weiterhin.
    assert!(service
        .delete(collection.id, DeleteMode::IncludingContents)
        .is_ok());
}

#[test]
fn a_full_collection_is_not_deleted_by_accident() {
    let db = database("delete-full");
    let service = CollectionService::new(&db);
    service.ensure_default().unwrap();
    let collection = service.create("Voll", None).unwrap();
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', 'BR 03')",
            [collection.id],
        )
    })
    .unwrap();

    let error = service
        .delete(collection.id, DeleteMode::OnlyIfEmpty)
        .unwrap_err();
    let shown = error.to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0004");
    // The user should learn what is inside, not just that something is.
    assert!(shown.reason.as_deref().unwrap_or_default().contains('1'));
    assert!(
        service.get(collection.id).is_ok(),
        "Sammlung wurde doch gelöscht"
    );
}

#[test]
fn a_confirmed_deletion_takes_the_contents_with_it() {
    let db = database("delete-confirmed");
    let service = CollectionService::new(&db);
    service.ensure_default().unwrap();
    let collection = service.create("Weg damit", None).unwrap();
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO items (collection_id, area, name) VALUES (?1, 'Sammlung', 'BR 03')",
            [collection.id],
        )
    })
    .unwrap();

    service
        .delete(collection.id, DeleteMode::IncludingContents)
        .unwrap();

    assert!(service.get(collection.id).is_err());
    let orphans: i64 = db
        .with_connection(|conn| conn.query_row("SELECT count(*) FROM items", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(orphans, 0, "Verwaiste Datensätze zurückgelassen");
}

#[test]
fn the_last_collection_cannot_be_deleted() {
    // Otherwise the next record the user creates has nowhere to go.
    let db = database("delete-last");
    let service = CollectionService::new(&db);
    let only = service.ensure_default().unwrap();

    let shown = service
        .delete(only.id, DeleteMode::IncludingContents)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-COLL-0005");
    assert!(service.get(only.id).is_ok());
}

#[test]
fn deleting_the_default_leaves_another_one_marked_as_default() {
    let db = database("delete-default");
    let service = CollectionService::new(&db);
    let default = service.ensure_default().unwrap();
    service.create("Zweite", None).unwrap();

    service.delete(default.id, DeleteMode::OnlyIfEmpty).unwrap();

    let remaining = service.list().unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(
        remaining[0].is_default,
        "Nach dem Löschen gibt es keine Standardsammlung mehr"
    );
}

#[test]
fn the_user_order_is_kept() {
    let db = database("reorder");
    let service = CollectionService::new(&db);
    let a = service.create("Anna", None).unwrap();
    let b = service.create("Berta", None).unwrap();
    let c = service.create("Cäsar", None).unwrap();

    service.reorder(&[c.id, a.id, b.id]).unwrap();

    let names: Vec<String> = service
        .list()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, vec!["Cäsar", "Anna", "Berta"]);
}

// --- Settings ---------------------------------------------------------------

#[test]
fn the_shipped_pick_lists_match_the_old_application() {
    let db = database("seed");
    let service = SettingsService::new(&db);
    service.seed_system_values().unwrap();

    // Seit #157 wohnen die Feldlisten im Katalog, nicht mehr in `value_lists`.
    // Der Test bleibt, was er war: die acht Kategorien der Altanwendung müssen
    // da sein, sonst lässt sich ein importierter Datensatz nicht einordnen.
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let categories: Vec<String> = CatalogService::new(&db)
        .all_entries("category", sammlung)
        .unwrap()
        .into_iter()
        .map(|entry| entry.value)
        .collect();

    // The eight categories the old application offered. Losing one would make
    // records from the old database unclassifiable.
    for expected in [
        "Dampfloks",
        "Dieselloks",
        "Eloks",
        "Triebwagen",
        "Personenwagen",
        "Güterwagen",
        "Zubehör",
        "Zugsets",
    ] {
        assert!(
            categories.contains(&expected.to_owned()),
            "Kategorie `{expected}` fehlt: {categories:?}"
        );
    }
}

#[test]
fn seeding_twice_changes_nothing() {
    let db = database("seed-twice");
    let service = SettingsService::new(&db);

    service.seed_system_values().unwrap();
    let first = service.values("scales").unwrap();
    service.seed_system_values().unwrap();
    let second = service.values("scales").unwrap();

    assert_eq!(first, second);
}

#[test]
fn seeding_does_not_undo_the_users_own_order() {
    // Dieselbe Zusage wie vor #157, an ihrem neuen Ort: die Saat läuft bei
    // jedem Start, und wer seine Nenngrößen einmal geordnet hat, findet sie
    // beim nächsten Öffnen genauso vor.
    let db = database("seed-order");
    let service = SettingsService::new(&db);
    service.seed_system_values().unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let katalog = CatalogService::new(&db);

    let ids: Vec<i64> = ["H0", "N", "Z", "TT", "0", "1"]
        .iter()
        .map(|wert| {
            katalog
                .all_entries("scale", sammlung)
                .unwrap()
                .into_iter()
                .find(|e| e.value == *wert)
                .unwrap_or_else(|| panic!("„{wert}“ fehlt im Katalog"))
                .id
        })
        .collect();
    katalog.reorder("scale", sammlung, &ids).unwrap();

    service.seed_system_values().unwrap();

    let order: Vec<String> = katalog
        .all_entries("scale", sammlung)
        .unwrap()
        .into_iter()
        .map(|e| e.value)
        .collect();
    assert_eq!(
        order[0], "H0",
        "Die Reihenfolge des Nutzers wurde überschrieben"
    );
}

#[test]
fn a_new_value_joins_the_list_and_stays_there() {
    let db = database("add-value");
    let service = SettingsService::new(&db);
    service.seed_system_values().unwrap();

    service.add_value("manufacturers", "Märklin").unwrap();
    service.add_value("manufacturers", "Fleischmann").unwrap();

    let values: Vec<String> = service
        .values("manufacturers")
        .unwrap()
        .into_iter()
        .map(|e| e.value)
        .collect();
    assert_eq!(values, vec!["Märklin", "Fleischmann"]);
}

#[test]
fn adding_the_same_value_twice_is_harmless() {
    // Called silently whenever the user types into a field, so it happens a lot.
    let db = database("add-twice");
    let service = SettingsService::new(&db);

    service.add_value("manufacturers", "Roco").unwrap();
    service.add_value("manufacturers", "Roco").unwrap();

    assert_eq!(service.values("manufacturers").unwrap().len(), 1);
}

#[test]
fn an_empty_value_is_refused() {
    let db = database("add-empty");
    let shown = SettingsService::new(&db)
        .add_value("manufacturers", "  ")
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-SET-0002");
}

#[test]
fn the_user_can_remove_their_own_values_but_not_the_shipped_ones() {
    // Auch das ist mit #157 in den Katalog umgezogen. Der Code ist ein anderer
    // (EBV-CAT-0006 statt EBV-SET-0001), die Zusage dieselbe.
    let db = database("remove");
    SettingsService::new(&db).seed_system_values().unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let katalog = CatalogService::new(&db);

    let eigener = katalog
        .add("category", CatalogTarget::Global, "Feldbahn")
        .unwrap();
    katalog.delete(eigener.id, None).unwrap();

    let mitgeliefert = katalog
        .all_entries("category", sammlung)
        .unwrap()
        .into_iter()
        .find(|e| e.value == "Dampfloks")
        .expect("Dampfloks muss mitgeliefert sein");
    let shown = katalog
        .delete(mitgeliefert.id, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-CAT-0006");
    assert!(
        katalog
            .all_entries("category", sammlung)
            .unwrap()
            .iter()
            .any(|e| e.value == "Dampfloks"),
        "Der mitgelieferte Wert muss stehen bleiben"
    );
}

#[test]
fn removing_something_that_is_not_there_is_not_an_error() {
    let db = database("remove-missing");
    assert!(SettingsService::new(&db)
        .remove_value("categories", "Gibt es nicht")
        .is_ok());
}

#[test]
fn every_field_has_a_caption_in_both_languages() {
    // Otherwise a form shows a raw database column to a non-technical user —
    // und auf Englisch bekäme er sie auf Deutsch (#162).
    for (field, deutsch, englisch) in DEFAULT_FIELD_LABELS {
        for (sprache, label) in [("deutsch", deutsch), ("englisch", englisch)] {
            assert!(
                !label.is_empty(),
                "Feld `{field}` hat keine {sprache}e Beschriftung"
            );
            assert!(
                label.chars().next().is_some_and(char::is_uppercase),
                "Beschriftung ({sprache}) von `{field}` sollte großgeschrieben sein: {label}"
            );
            assert!(
                !label.contains('_'),
                "Beschriftung ({sprache}) von `{field}` sieht nach einem Datenbankfeld aus: {label}"
            );
        }
    }
}

#[test]
fn a_renamed_field_changes_the_caption_and_nothing_else() {
    // docs/Architektur.md § 3: custom captions affect display only. If a rename touched
    // the key, import mappings and search would break with it.
    let db = database("label");
    let service = SettingsService::new(&db);

    service.set_label("manufacturer", "Produzent").unwrap();

    assert_eq!(service.label("manufacturer").unwrap(), "Produzent");
    // The key is untouched: the shipped default is still reachable.
    assert_eq!(default_label("manufacturer"), "Hersteller");

    let all = service.all_labels().unwrap();
    let eigene = all
        .iter()
        .find(|eintrag| eintrag.field == "manufacturer")
        .expect("Der interne Schlüssel wurde mit umbenannt");
    // Eine eigene Beschriftung steht in beiden Sprachen: sie ist der Text des
    // Nutzers, und ihn zu übersetzen wäre anmaßend.
    assert_eq!(eigene.label, "Produzent");
    assert_eq!(eigene.label_en, "Produzent");
}

#[test]
fn a_caption_says_whether_it_is_the_users_own() {
    // Ohne dieses Merkmal kann die Oberfläche „eigen" und „Vorgabe" nicht
    // unterscheiden — und wer einmal umbenannt hat, kommt nie zurück (#263).
    // Der Vergleich mit dem Wortlaut reicht dafür nicht: eine eigene
    // Beschriftung darf zufällig genauso heißen wie die Vorgabe und bleibt
    // trotzdem eine eigene, denn sie wird nicht übersetzt.
    let db = database("label-eigen");
    let service = SettingsService::new(&db);
    service.set_label("manufacturer", "Hersteller").unwrap();

    let alle = service.all_labels().unwrap();
    let eigen = |feld: &str| {
        alle.iter()
            .find(|eintrag| eintrag.field == feld)
            .expect("Feld fehlt")
            .is_custom
    };

    assert!(eigen("manufacturer"), "Wortgleich, aber eigen");
    assert!(!eigen("category"), "Nie angefasst, also Vorgabe");

    let hersteller = alle
        .iter()
        .find(|eintrag| eintrag.field == "manufacturer")
        .expect("Feld fehlt");
    assert_eq!(
        hersteller.label_en, "Hersteller",
        "Eine eigene Beschriftung wird nicht übersetzt — auch die wortgleiche nicht"
    );
}

#[test]
fn clearing_a_caption_restores_the_shipped_one() {
    let db = database("label-reset");
    let service = SettingsService::new(&db);
    service.set_label("manufacturer", "Produzent").unwrap();

    service.set_label("manufacturer", "   ").unwrap();

    assert_eq!(service.label("manufacturer").unwrap(), "Hersteller");
}

#[test]
fn an_unknown_field_still_shows_something_readable() {
    let db = database("label-unknown");
    assert_eq!(
        SettingsService::new(&db).label("gibt_es_nicht").unwrap(),
        "gibt_es_nicht"
    );
}

#[test]
fn the_shipped_lists_cover_the_fields_that_offer_a_choice() {
    let names: Vec<&str> = SYSTEM_VALUE_LISTS.iter().map(|(name, _)| *name).collect();
    for expected in ["areas", "categories", "conditions", "epochs", "scales"] {
        assert!(names.contains(&expected), "Auswahlliste `{expected}` fehlt");
    }
}
