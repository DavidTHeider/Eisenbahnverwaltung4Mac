//! Die Einstellungen: Wertelisten und Feldbeschriftungen (#349).
//!
//! Bis 1.4.4 lagen die Prüfungen dafür verstreut — in `services_collection.rs`,
//! in den Katalogtests, in den Migrationstests. Wer die Einstellungen änderte,
//! wusste nicht, was er laufen lassen muss.
//!
//! Derselbe Befund traf den Altimport: seine Tests lagen in
//! `services_backup.rs`, und beim Aufräumen für #329 fiel fast auf, dass es sie
//! gar nicht gäbe. Eine Datei, die es nicht gibt, wird auch nicht vermisst.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{CatalogService, CatalogTarget};
use eisenbahn_core::services::item::ItemFields;
use eisenbahn_core::services::settings::{
    default_label, default_label_en, SettingsService, SYSTEM_LIST_FIELDS, SYSTEM_VALUE_LISTS,
};
use eisenbahn_core::services::{Area, CollectionService, ItemService};

struct Aufbau {
    db: Database,
    dir: PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-einst-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    CollectionService::new(&db).ensure_default().unwrap();
    Aufbau { db, dir }
}

// ---------------------------------------------------------------------------
// Wertelisten
// ---------------------------------------------------------------------------

#[test]
fn eine_frische_sammlung_bringt_die_systemwerte_mit() {
    // Ohne sie bietet das Formular leere Auswahlfelder an, und der Nutzer
    // tippt „Epoche III" beim ersten Mal anders als beim zweiten.
    let a = aufbau("systemwerte");
    let dienst = SettingsService::new(&a.db);
    dienst.seed_system_values().unwrap();

    let bereiche = dienst.values("areas").unwrap();
    assert!(!bereiche.is_empty(), "keine Bereiche vorgegeben");
}

#[test]
fn ein_zweiter_lauf_legt_die_systemwerte_nicht_doppelt_an() {
    // `seed_system_values` läuft bei **jedem** Start über `workspace`. Ohne
    // Idempotenz stünde nach zehn Starts jeder Wert zehnmal im Auswahlfeld.
    let a = aufbau("systemwerte-zweimal");
    let dienst = SettingsService::new(&a.db);
    dienst.seed_system_values().unwrap();
    let nach_einmal = dienst.values("areas").unwrap().len();

    dienst.seed_system_values().unwrap();

    assert_eq!(dienst.values("areas").unwrap().len(), nach_einmal);
}

#[test]
fn ein_eigener_wert_kommt_dazu_und_bleibt() {
    let a = aufbau("eigener-wert");
    let dienst = SettingsService::new(&a.db);
    dienst.add_value("manufacturers", "Liliput").unwrap();

    let werte: Vec<String> = dienst
        .values("manufacturers")
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.value)
        .collect();
    assert!(werte.contains(&"Liliput".to_owned()));
}

#[test]
fn derselbe_wert_zweimal_ergibt_einen() {
    // Sonst steht er zweimal im Auswahlfeld, und welchen der Nutzer trifft,
    // entscheidet der Zufall.
    let a = aufbau("wert-doppelt");
    let dienst = SettingsService::new(&a.db);
    dienst.add_value("manufacturers", "Liliput").unwrap();
    let _ = dienst.add_value("manufacturers", "Liliput");

    let wie_oft = dienst
        .values("manufacturers")
        .unwrap()
        .into_iter()
        .filter(|eintrag| eintrag.value == "Liliput")
        .count();
    assert_eq!(wie_oft, 1);
}

#[test]
fn ein_entfernter_wert_ist_weg() {
    let a = aufbau("wert-weg");
    let dienst = SettingsService::new(&a.db);
    dienst.add_value("manufacturers", "Liliput").unwrap();
    dienst.remove_value("manufacturers", "Liliput").unwrap();

    let werte: Vec<String> = dienst
        .values("manufacturers")
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.value)
        .collect();
    assert!(!werte.contains(&"Liliput".to_owned()));
}

#[test]
fn die_reihenfolge_laesst_sich_umstellen_und_haelt() {
    // Der Nutzer sortiert seine häufigsten Hersteller nach oben. Eine
    // Reihenfolge, die den Neustart nicht übersteht, ist keine.
    let a = aufbau("reihenfolge");
    let dienst = SettingsService::new(&a.db);
    for name in ["Roco", "Märklin", "Piko"] {
        dienst.add_value("manufacturers", name).unwrap();
    }

    dienst
        .reorder("manufacturers", &["Piko", "Roco", "Märklin"])
        .unwrap();

    let werte: Vec<String> = dienst
        .values("manufacturers")
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.value)
        .collect();
    assert_eq!(werte, vec!["Piko", "Roco", "Märklin"]);
}

// ---------------------------------------------------------------------------
// Feldbeschriftungen
// ---------------------------------------------------------------------------

#[test]
fn ohne_eigene_beschriftung_gilt_die_vorgabe() {
    let a = aufbau("beschriftung-vorgabe");
    let dienst = SettingsService::new(&a.db);

    assert_eq!(
        dienst.label("manufacturer").unwrap(),
        default_label("manufacturer")
    );
}

#[test]
fn eine_eigene_beschriftung_gilt_statt_der_vorgabe() {
    // Der Zweck der Sache: wer „Gattung" lieber „Bauart" nennt, nennt sie so.
    let a = aufbau("beschriftung-eigen");
    let dienst = SettingsService::new(&a.db);
    dienst.set_label("gattung", "Bauart").unwrap();

    assert_eq!(dienst.label("gattung").unwrap(), "Bauart");
}

#[test]
fn eine_geleerte_beschriftung_faellt_auf_die_vorgabe_zurueck() {
    // Sonst stünde dort ein leeres Feld, und niemand sähe mehr, worum es geht.
    let a = aufbau("beschriftung-leer");
    let dienst = SettingsService::new(&a.db);
    dienst.set_label("gattung", "Bauart").unwrap();
    dienst.reset_label("gattung").unwrap();

    assert_eq!(dienst.label("gattung").unwrap(), default_label("gattung"));
}

#[test]
fn jedes_feld_hat_eine_vorgabe_in_beiden_sprachen() {
    // Ein Feld ohne englische Vorgabe zeigt auf Englisch seinen technischen
    // Namen — `railway_administration` statt „Railway administration" (#215).
    let a = aufbau("beschriftung-zweisprachig");
    let dienst = SettingsService::new(&a.db);

    for eintrag in dienst.all_labels().unwrap() {
        assert!(
            !eintrag.label.trim().is_empty(),
            "„{}“ hat keine deutsche Beschriftung",
            eintrag.field
        );
        let englisch = default_label_en(&eintrag.field);
        assert!(
            !englisch.trim().is_empty() && englisch != eintrag.field,
            "„{}“ hat keine englische Beschriftung, sondern den technischen Namen",
            eintrag.field
        );
    }
}

#[test]
fn alle_beschriftungen_kommen_zurueck_und_nicht_nur_die_geaenderten() {
    // Die Oberfläche zeichnet das Formular daraus. Kämen nur die geänderten
    // zurück, hätten die übrigen Felder keine Überschrift.
    let a = aufbau("beschriftung-alle");
    let dienst = SettingsService::new(&a.db);
    let vorher = dienst.all_labels().unwrap().len();

    dienst.set_label("gattung", "Bauart").unwrap();

    assert_eq!(dienst.all_labels().unwrap().len(), vorher);
}

// ---------------------------------------------------------------------------
// Werkskataloge (#488)
// ---------------------------------------------------------------------------
//
// Die Saat läuft bei **jedem** Start, und seit 1.5.1 füllt sie auch Felder, in
// denen der Nutzer längst eigene Einträge hat. Damit wird aus einer bisher
// harmlosen Ergänzung ein Eingriff in seinen Bestand: seine Reihenfolge, seine
// Schreibweise, sein Eigentum an einem Eintrag. Jeder Test hier fragt dasselbe
// wie die Pflegetests — **was passiert mit dem, was schon da war?**

fn standard(db: &Database) -> i64 {
    CollectionService::new(db).ensure_default().unwrap().id
}

fn werte(db: &Database, feld: &str, sammlung: i64) -> Vec<String> {
    CatalogService::new(db)
        .all_entries(feld, sammlung)
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.value)
        .collect()
}

/// Die Werte, die diese Fassung für ein Feld mitliefert.
fn mitgeliefert(feld: &str) -> Vec<&'static str> {
    let liste = SYSTEM_LIST_FIELDS
        .iter()
        .find(|(_, name)| *name == feld)
        .map(|(liste, _)| *liste)
        .unwrap_or_else(|| panic!("Für „{feld}“ gibt es keine mitgelieferte Liste"));
    SYSTEM_VALUE_LISTS
        .iter()
        .find(|(name, _)| *name == liste)
        .map(|(_, werte)| werte.to_vec())
        .unwrap_or_else(|| panic!("Die Liste „{liste}“ fehlt"))
}

/// Ein Werkseintrag, wie ihn eine **frühere** Fassung mitgeliefert hätte.
///
/// Von Hand geschrieben und nicht über den Dienst: `CatalogService::add` legt
/// nur eigene Einträge an, und genau der Unterschied wird hier geprüft.
fn werkseintrag_von_frueher(db: &Database, feld: &str, wert: &str) -> i64 {
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO catalog_entries \
             (field_name, collection_id, value, normalized, sort_order, is_system) \
             VALUES (?1, NULL, ?2, ebv_fold(trim(?2)), 900, 1)",
            rusqlite::params![feld, wert],
        )?;
        Ok(conn.last_insert_rowid())
    })
    .unwrap()
}

fn datensatz_mit_hersteller(db: &Database, sammlung: i64, hersteller: &str) -> i64 {
    ItemService::new(db)
        .create(
            sammlung,
            Area::Sammlung,
            &ItemFields {
                name: "Prüfstück".to_owned(),
                manufacturer: Some(hersteller.to_owned()),
                ..ItemFields::default()
            },
        )
        .unwrap()
        .id
}

#[test]
fn die_saat_setzt_ihre_werte_hinter_das_was_der_nutzer_schon_hat() {
    // Der Fehler, den das verhindert: die Saat vergab `position` 0…n je Liste,
    // `CatalogService::add` dagegen `max(sort_order) + 1` über das ganze Feld.
    // Bei einem Feld, das der Nutzer schon gefüllt hatte, standen beide auf
    // denselben Zahlen — und die Werkseinträge mischten sich nach
    // `value COLLATE NOCASE` zwischen seine.
    let a = aufbau("saat-hinten");
    let s = standard(&a.db);
    let katalog = CatalogService::new(&a.db);
    for name in ["Wunder", "Zwerg", "Anfang"] {
        katalog
            .add("manufacturer", CatalogTarget::Global, name)
            .unwrap();
    }

    SettingsService::new(&a.db).seed_system_values().unwrap();

    let liste = werte(&a.db, "manufacturer", s);
    assert_eq!(
        &liste[..3],
        &["Wunder".to_owned(), "Zwerg".to_owned(), "Anfang".to_owned()],
        "Die Werkseinträge haben sich zwischen die des Nutzers geschoben: {liste:?}"
    );
    for wert in mitgeliefert("manufacturer") {
        assert!(
            liste[3..].iter().any(|vorhanden| vorhanden == wert),
            "„{wert}“ steht nicht hinter dem Bestand: {liste:?}"
        );
    }
}

#[test]
fn ein_eintrag_des_nutzers_wird_durch_die_saat_nicht_mitgeliefert() {
    // Enteignung ohne Vorwarnung: wer „Märklin" selbst angelegt hatte, konnte
    // ihn nach dem nächsten Start weder umbenennen noch löschen — weil eine
    // spätere Fassung denselben Namen mitliefert.
    let a = aufbau("saat-enteignet");
    let s = standard(&a.db);
    let katalog = CatalogService::new(&a.db);
    let eigener = katalog
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();

    SettingsService::new(&a.db).seed_system_values().unwrap();

    let nachher = katalog
        .all_entries("manufacturer", s)
        .unwrap()
        .into_iter()
        .find(|eintrag| eintrag.id == eigener.id)
        .expect("Der eigene Eintrag ist verschwunden");
    assert!(
        !nachher.is_system,
        "Die Saat hat den Eintrag des Nutzers zu einem mitgelieferten gemacht"
    );
    katalog.rename(eigener.id, "Märklin (Insider)").unwrap();
    katalog.delete(eigener.id, None).unwrap();
}

#[test]
fn eine_abweichende_schreibweise_wird_weder_geaendert_noch_verdoppelt() {
    // „MÄRKLIN" und „Märklin" fallen nach der Faltung zusammen. Die Saat darf
    // daraus weder zwei Einträge machen noch die Schreibweise des Nutzers
    // überschreiben — es ist sein Text.
    let a = aufbau("saat-schreibweise");
    let s = standard(&a.db);
    let katalog = CatalogService::new(&a.db);
    katalog
        .add("manufacturer", CatalogTarget::Global, "MÄRKLIN")
        .unwrap();

    SettingsService::new(&a.db).seed_system_values().unwrap();

    let treffer: Vec<_> = katalog
        .all_entries("manufacturer", s)
        .unwrap()
        .into_iter()
        .filter(|eintrag| eintrag.value.to_lowercase().contains("rklin"))
        .collect();
    assert_eq!(
        treffer.iter().map(|e| e.value.clone()).collect::<Vec<_>>(),
        vec!["MÄRKLIN".to_owned()],
        "Die Schreibweise des Nutzers wurde geändert oder verdoppelt"
    );
    assert!(
        treffer.iter().all(|eintrag| !eintrag.is_system),
        "Die Saat hat den anders geschriebenen Eintrag des Nutzers vereinnahmt"
    );
}

#[test]
fn ein_werkseintrag_der_entfaellt_wird_zurueckgenommen() {
    // Eine Werksliste, die sich nie zurücknehmen lässt, ist eine Einbahnstraße:
    // wer in 1.5.1 einen Hersteller mitliefert, säße in 1.5.2 darauf fest.
    let a = aufbau("saat-ruecknahme");
    let s = standard(&a.db);
    let dienst = SettingsService::new(&a.db);
    dienst.seed_system_values().unwrap();
    werkseintrag_von_frueher(&a.db, "manufacturer", "Aus einer früheren Fassung");

    dienst.seed_system_values().unwrap();

    assert!(
        !werte(&a.db, "manufacturer", s).contains(&"Aus einer früheren Fassung".to_owned()),
        "Der entfallene Werkseintrag steht immer noch da"
    );
}

#[test]
fn ein_entfallener_werkseintrag_bleibt_wenn_ein_datensatz_ihn_benutzt() {
    // Sonst trüge ein Datensatz nach dem Start einen Wert, den der Katalog
    // nicht mehr kennt — genau der stille Schaden, gegen den es die Kataloge
    // gibt.
    let a = aufbau("saat-ruecknahme-benutzt");
    let s = standard(&a.db);
    let dienst = SettingsService::new(&a.db);
    dienst.seed_system_values().unwrap();
    werkseintrag_von_frueher(&a.db, "manufacturer", "Noch im Einsatz");
    datensatz_mit_hersteller(&a.db, s, "Noch im Einsatz");

    dienst.seed_system_values().unwrap();

    assert!(
        werte(&a.db, "manufacturer", s).contains(&"Noch im Einsatz".to_owned()),
        "Ein benutzter Eintrag wurde weggenommen"
    );
}

#[test]
fn ein_entfallener_werkseintrag_bleibt_wenn_der_nutzer_ihn_angefasst_hat() {
    // Abschalten ist der Weg, einen mitgelieferten Eintrag loszuwerden, ohne
    // die Datensätze anzurühren. Wer ihn benutzt hat, hat entschieden — und
    // eine neue Fassung entscheidet das nicht für ihn um.
    let a = aufbau("saat-ruecknahme-angefasst");
    let s = standard(&a.db);
    let dienst = SettingsService::new(&a.db);
    dienst.seed_system_values().unwrap();
    let id = werkseintrag_von_frueher(&a.db, "manufacturer", "Abgeschaltet");
    CatalogService::new(&a.db).set_active(id, false).unwrap();

    dienst.seed_system_values().unwrap();

    assert!(
        werte(&a.db, "manufacturer", s).contains(&"Abgeschaltet".to_owned()),
        "Ein Eintrag, den der Nutzer abgeschaltet hat, wurde weggenommen"
    );
}

#[test]
fn die_bauformen_des_kerns_stehen_im_katalog() {
    // Bei `track_kind` sind die Werte nicht bequem, sondern richtig oder
    // falsch: `enum Bauform` in `services/gleis.rs` sagt „Sieben Bauformen und
    // keine achte", und der Gleisplan liest sie aus diesem Feld.
    //
    // Eine achte Bauform im Kern macht diesen Test zweimal rot: die Zuordnung
    // unten ist erschöpfend, und die Zahl daneben steht im Doc-Kommentar des
    // Kerns.
    use eisenbahn_core::services::gleis::Bauform;

    fn katalogwerte(bauform: &Bauform) -> &'static [&'static str] {
        match bauform {
            Bauform::Gerade { .. } => &["Gerade"],
            Bauform::Bogen { .. } => &["Bogen"],
            // Die einzige Bauform mit zwei Wörtern: das Vorzeichen des Winkels
            // unterscheidet links von rechts, und im Regal liegen sie getrennt.
            Bauform::Weiche { .. } => &["Weiche links", "Weiche rechts"],
            Bauform::Bogenweiche { .. } => &["Bogenweiche links", "Bogenweiche rechts"],
            Bauform::Dreiwegweiche { .. } => &["Dreiwegweiche"],
            Bauform::Kreuzung { .. } => &["Kreuzung"],
            Bauform::Kreuzungsweiche { .. } => &["Doppelkreuzungsweiche"],
            Bauform::Prellbock => &["Prellbock"],
            Bauform::Flex { .. } => &["Flexgleis"],
        }
    }

    let alle = [
        Bauform::Gerade { laenge_mm: 0.0 },
        Bauform::Bogen {
            radius_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Weiche {
            laenge_mm: 0.0,
            radius_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Bogenweiche {
            laenge_mm: 0.0,
            radius_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Dreiwegweiche {
            laenge_mm: 0.0,
            radius_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Kreuzung {
            laenge_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Kreuzungsweiche {
            laenge_mm: 0.0,
            winkel_grad: 0.0,
        },
        Bauform::Prellbock,
        Bauform::Flex {
            laenge_mm: 0.0,
            radius_mm: 0.0,
        },
    ];
    let erwartet: Vec<&str> = alle
        .iter()
        .flat_map(|bauform| katalogwerte(bauform).iter().copied())
        .collect();
    assert_eq!(
        erwartet.len(),
        11,
        "Der Kern kennt eine Bauform, die hier nicht aufgeführt ist"
    );

    let a = aufbau("bauformen");
    let s = standard(&a.db);
    SettingsService::new(&a.db).seed_system_values().unwrap();

    assert_eq!(
        werte(&a.db, "track_kind", s),
        erwartet,
        "Der Werkskatalog der Bauformen deckt sich nicht mit dem Kern"
    );
}

#[test]
fn die_saat_schaltet_keinen_katalog_ein() {
    // Ein vorkatalogisiertes Feld bleibt ein Textfeld. Die Werte stehen als
    // Vorschlag da, bis der Nutzer den Schalter umlegt — alles andere wäre
    // keine Erleichterung, sondern eine Bevormundung.
    let a = aufbau("saat-ohne-schalter");
    let s = standard(&a.db);
    SettingsService::new(&a.db).seed_system_values().unwrap();

    let dienst = CatalogService::new(&a.db);
    for feld in eisenbahn_core::services::catalog::CATALOGABLE_FIELDS {
        assert!(
            !dienst.setting(feld, s).unwrap().enabled,
            "Die Saat hat „{feld}“ auf eine geschlossene Auswahl umgestellt"
        );
    }
}

#[test]
fn ein_altbestand_bekommt_die_werkskataloge_ohne_verlust() {
    // Der Stand einer 1.5.0-Datenbank: vier gefüllte Kataloge, alles Weitere
    // von Hand. Beim ersten Start unter 1.5.1 kommen die übrigen dazu — und
    // nichts von dem, was der Nutzer angelegt hat, verschwindet oder wechselt
    // den Besitzer.
    let a = aufbau("altbestand");
    let s = standard(&a.db);
    let katalog = CatalogService::new(&a.db);

    // So sah 1.5.0 aus: die vier Feldlisten mitgeliefert …
    for (feld, werte_der_liste) in [
        ("category", &["Dampfloks", "Dieselloks"][..]),
        ("condition", &["neu", "gut"][..]),
        ("epoch", &["I", "II"][..]),
        ("scale", &["H0", "N"][..]),
    ] {
        for (position, wert) in werte_der_liste.iter().enumerate() {
            a.db.with_connection(|conn| {
                conn.execute(
                    "INSERT INTO catalog_entries \
                     (field_name, collection_id, value, normalized, sort_order, is_system) \
                     VALUES (?1, NULL, ?2, ebv_fold(trim(?2)), ?3, 1)",
                    rusqlite::params![feld, wert, position as i64],
                )
            })
            .unwrap();
        }
    }
    // … und alles Weitere von Hand.
    let eigener = katalog
        .add("manufacturer", CatalogTarget::Global, "Märklin")
        .unwrap();
    katalog
        .add("track_kind", CatalogTarget::Global, "Doppelkreuzungsweiche")
        .unwrap();

    SettingsService::new(&a.db).seed_system_values().unwrap();

    let hersteller = werte(&a.db, "manufacturer", s);
    assert_eq!(
        hersteller.first().map(String::as_str),
        Some("Märklin"),
        "Der Eintrag des Nutzers hat seinen Platz verloren: {hersteller:?}"
    );
    assert!(
        !katalog
            .all_entries("manufacturer", s)
            .unwrap()
            .into_iter()
            .find(|eintrag| eintrag.id == eigener.id)
            .expect("Der eigene Eintrag ist verschwunden")
            .is_system,
        "Der Eintrag des Nutzers ist mitgeliefert geworden"
    );
    assert!(
        werte(&a.db, "track_kind", s).contains(&"Doppelkreuzungsweiche".to_owned()),
        "Ein eigener Wert in einem neu bestückten Feld ist verschwunden"
    );
    assert!(
        werte(&a.db, "category", s).contains(&"Dampfloks".to_owned()),
        "Ein Werkswert aus 1.5.0 ist verschwunden"
    );
}

#[test]
fn jede_mitgelieferte_liste_gehoert_zu_einem_feld_mit_katalog() {
    // Eine Liste ohne Feldzuordnung landete stillschweigend in `value_lists` —
    // der Tabelle, aus der die Anwendung seit #157 nichts mehr liest. Sie wäre
    // ausgeliefert und unsichtbar zugleich.
    for (liste, _) in SYSTEM_VALUE_LISTS {
        if *liste == "areas" {
            continue;
        }
        let feld = SYSTEM_LIST_FIELDS
            .iter()
            .find(|(name, _)| name == liste)
            .map(|(_, feld)| *feld)
            .unwrap_or_else(|| panic!("Die Liste „{liste}“ hat kein Feld"));
        assert!(
            eisenbahn_core::services::catalog::is_catalogable(feld),
            "„{feld}“ kann keinen Katalog tragen"
        );
    }
}

#[test]
fn die_gesaeten_werte_tragen_die_faltung_des_katalogs() {
    // Eine zweite Faltung neben `catalog::normalize` wäre eine zweite Wahrheit
    // darüber, wann zwei Werte derselbe sind.
    let a = aufbau("saat-faltung");
    SettingsService::new(&a.db).seed_system_values().unwrap();

    let paare: Vec<(String, String)> =
        a.db.with_connection(|conn| {
            let mut stmt = conn.prepare("SELECT value, normalized FROM catalog_entries")?;
            let zeilen = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            zeilen.collect::<Result<Vec<_>, _>>()
        })
        .unwrap();

    assert!(!paare.is_empty(), "Die Saat hat nichts angelegt");
    for (wert, gefaltet) in paare {
        assert_eq!(
            gefaltet,
            eisenbahn_core::services::catalog::normalize(&wert),
            "„{wert}“ ist anders gefaltet als der Katalog es täte"
        );
    }
}
