//! Der Gleisplan einer Anlage (#443).
//!
//! Die Zeichnung — und vor allem das, wofür sie in **dieser** Anwendung steht
//! und nicht in einer eigenen: der Abgleich gegen den Bestand.
//!
//! Wer zuerst zeichnet und dann den Bestand nachträgt, hat zwei Wahrheiten.
//! Genau deshalb liegt die Zeichnung
//! hier. Der Plan ist das **Soll**, `layout_items` das **Ist**, und die
//! Differenz ist die Einkaufsliste.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::gleis::{Bauform, Lage};
use eisenbahn_core::services::layout::{LayoutFields, LayoutService, Rolle};
use eisenbahn_core::services::plan::{Endkennung, PlanService, Uebernahme};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Aufbau {
    db: Database,
    dir: PathBuf,
    sammlung: i64,
    anlage: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-plan-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let anlage = LayoutService::new(&db)
        .create(
            sammlung,
            &LayoutFields {
                name: "Kellerbahn".to_owned(),
                description: None,
                gauge: Some("H0".to_owned()),
                track_system: None,
            },
        )
        .unwrap()
        .id;
    Aufbau {
        db,
        dir,
        sammlung,
        anlage,
    }
}

impl Aufbau {
    fn plan(&self) -> PlanService<'_> {
        PlanService::new(&self.db)
    }

    fn anlagen(&self) -> LayoutService<'_> {
        LayoutService::new(&self.db)
    }

    /// Ein Gleisstück in der Sammlung, mit Kennzahlen.
    fn gleis(&self, name: &str, bauform: &str, radius: Option<f64>, winkel: Option<f64>) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.article_number = Some(format!("ART-{name}"));
        felder.gattung = Some("Gleis".to_owned());
        felder.track_kind = Some(bauform.to_owned());
        felder.track_radius_mm = radius;
        felder.track_angle_deg = winkel;
        felder.track_length_mm = if bauform == "Gerade" {
            Some(188.0)
        } else {
            None
        };
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }

    fn bogen(&self) -> Bauform {
        Bauform::Bogen {
            radius_mm: 437.5,
            winkel_grad: 30.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Ansetzen
// ---------------------------------------------------------------------------

#[test]
fn ein_leerer_plan_hat_kein_segment() {
    let a = aufbau("leer");
    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());
}

#[test]
fn das_erste_stueck_liegt_im_ursprung() {
    // Der Nutzer sagt „hier fängt es an" nicht — er legt das erste Stück hin,
    // und die Anwendung sucht sich einen Nullpunkt. Alles Weitere hängt daran.
    let a = aufbau("erstes");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));

    let gelegt = a
        .plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
        .unwrap();

    assert!(gelegt.lage.x_mm.abs() < 0.001);
    assert!(gelegt.lage.y_mm.abs() < 0.001);
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);
}

#[test]
fn ein_angesetztes_stueck_liegt_am_ende_des_vorigen() {
    // Der Kern der Bedienung: gesteckt, nicht gezeichnet. Wo das Stück liegt,
    // rechnet der Geometriekern — der Nutzer wählt nur das Ende und die Bauform.
    let a = aufbau("ansetzen");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    let zweites = a
        .plan()
        .ansetzen(
            a.anlage,
            Some(erstes.id),
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    assert!((zweites.lage.x_mm - 100.0).abs() < 0.001, "{zweites:?}");
    assert!(zweites.lage.y_mm.abs() < 0.001);
}

#[test]
fn ansetzen_an_ein_stueck_das_es_nicht_gibt_sagt_das() {
    let a = aufbau("ansetzen-fehlt");
    let shown = a
        .plan()
        .ansetzen(
            a.anlage,
            Some(4711),
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0001");
    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());
}

#[test]
fn ein_datensatz_aus_einer_fremden_sammlung_kommt_nicht_in_den_plan() {
    // Dieselbe Grenze wie bei den Anlagen (#433): sonst zeigt die Zeichnung ein
    // Stück, das die offene Sammlung nicht enthält.
    let a = aufbau("plan-fremd");
    let zweite = CollectionService::new(&a.db)
        .create("Zweite Sammlung", None)
        .unwrap();
    let fremd = ItemService::new(&a.db)
        .create(zweite.id, Area::Sammlung, &ItemFields::named("Fremd"))
        .unwrap()
        .id;

    let shown = a
        .plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(fremd))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0002");
}

#[test]
fn ein_stueck_laesst_sich_wieder_entfernen() {
    let a = aufbau("entfernen");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    a.plan()
        .ansetzen(
            a.anlage,
            Some(erstes.id),
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    a.plan().entfernen(a.anlage, erstes.id).unwrap();

    // Das zweite bleibt liegen, wo es lag. Ein Plan, bei dem das Entfernen
    // eines Stücks alles danach verschiebt, ist beim ersten Versehen verloren.
    let uebrig = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(uebrig.len(), 1);
    assert!((uebrig[0].segment.lage.x_mm - 100.0).abs() < 0.001);
}

// ---------------------------------------------------------------------------
// Die Auskunft über den Plan
// ---------------------------------------------------------------------------

#[test]
fn ein_geschlossener_kreis_meldet_sich_als_geschlossen() {
    let a = aufbau("kreis");
    let mut vorher: Option<i64> = None;
    for _ in 0..12 {
        vorher = Some(
            a.plan()
                .ansetzen(a.anlage, vorher, &a.bogen(), None)
                .unwrap()
                .id,
        );
    }

    let auskunft = a.plan().auskunft(a.anlage).unwrap();

    assert_eq!(auskunft.segmente, 12);
    assert!(auskunft.offene_enden.is_empty(), "{auskunft:?}");
    assert!(auskunft.geschlossen);
    // Zwölf Bögen zu 30° bei R 437,5 sind ein Kreis mit 2·π·437,5 ≈ 2749 mm.
    assert!(
        (auskunft.gesamtlaenge_mm - 2748.9).abs() < 1.0,
        "{auskunft:?}"
    );
}

#[test]
fn eine_offene_strecke_meldet_ihre_beiden_enden() {
    let a = aufbau("offen");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    a.plan()
        .ansetzen(
            a.anlage,
            Some(erstes.id),
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let auskunft = a.plan().auskunft(a.anlage).unwrap();

    assert_eq!(auskunft.offene_enden.len(), 2);
    assert!(!auskunft.geschlossen);
    assert!(auskunft.ausdehnung.breite_mm() > 199.0);
}

// ---------------------------------------------------------------------------
// Soll gegen Ist — der eigentliche Gewinn
// ---------------------------------------------------------------------------

#[test]
fn der_bestandsabgleich_stellt_zeichnung_und_bestand_gegenueber() {
    // Die Frage, für die die Zeichnung in dieser Anwendung liegt und nicht in
    // einer eigenen: *ich habe hier zwölf Bögen gezeichnet und liegen habe ich
    // neun.*
    let a = aufbau("abgleich");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));

    // Zwölf im Plan …
    let mut vorher: Option<i64> = None;
    for _ in 0..12 {
        vorher = Some(
            a.plan()
                .ansetzen(a.anlage, vorher, &a.bogen(), Some(bogen))
                .unwrap()
                .id,
        );
    }
    // … und neun im Bestand.
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Verbaut, 9, None)
        .unwrap();

    let abgleich = a.plan().bestandsabgleich(a.anlage).unwrap();

    assert_eq!(abgleich.zeilen.len(), 1, "{abgleich:?}");
    let zeile = &abgleich.zeilen[0];
    assert_eq!(zeile.soll, 12, "Zwölf liegen in der Zeichnung");
    assert_eq!(zeile.ist, 9, "Neun sind zugeordnet");
    assert_eq!(zeile.fehlt, 3, "Drei fehlen — das ist die Einkaufsliste");
}

#[test]
fn was_im_bestand_ueber_das_soll_hinausgeht_zaehlt_nicht_als_fehlend() {
    // Wer mehr liegen hat als er verbaut, hat Reserve und kein Problem.
    let a = aufbau("ueberschuss");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    a.plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Verbaut, 6, None)
        .unwrap();

    let zeile = &a.plan().bestandsabgleich(a.anlage).unwrap().zeilen[0];

    assert_eq!(zeile.soll, 1);
    assert_eq!(zeile.ist, 6);
    assert_eq!(zeile.fehlt, 0, "Reserve ist kein Mangel");
}

#[test]
fn vorgesehene_stuecke_zaehlen_zum_ist() {
    // „Vorgesehen" heißt: liegt in der Kiste, gehört hierher. Für die Frage
    // „muss ich noch etwas kaufen" ist das dasselbe wie verbaut. „Fehlt noch"
    // ist es nicht — das ist ja gerade die Aussage, dass es nicht da ist.
    let a = aufbau("vorgesehen");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    let mut vorher: Option<i64> = None;
    for _ in 0..4 {
        vorher = Some(
            a.plan()
                .ansetzen(a.anlage, vorher, &a.bogen(), Some(bogen))
                .unwrap()
                .id,
        );
    }
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Verbaut, 1, None)
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Vorgesehen, 2, None)
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Fehlt, 5, None)
        .unwrap();

    let zeile = &a.plan().bestandsabgleich(a.anlage).unwrap().zeilen[0];

    assert_eq!(zeile.ist, 3, "verbaut + vorgesehen, nicht „fehlt noch“");
    assert_eq!(zeile.fehlt, 1);
}

#[test]
fn ein_segment_ohne_datensatz_steht_als_solches_da() {
    // Wer zeichnet, bevor er kauft, hat Stücke ohne Datensatz. Sie zu
    // verschweigen hieße, die Zeichnung kleiner zu rechnen als sie ist.
    let a = aufbau("ohne-datensatz");
    a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();

    let abgleich = a.plan().bestandsabgleich(a.anlage).unwrap();

    assert_eq!(abgleich.ohne_datensatz, 1);
}

// ---------------------------------------------------------------------------
// Übernehmen
// ---------------------------------------------------------------------------

#[test]
fn die_uebernahme_sagt_erst_was_sie_taete() {
    // Wie bei jedem Import: erst sehen, dann tun. Eine Übernahme, die
    // stillschweigend den Bestand überschreibt, wäre eine zweite Wahrheit.
    let a = aufbau("vorschau");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    for _ in 0..3 {
        a.plan()
            .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
            .unwrap();
    }

    let vorschau = a.plan().uebernahme_vorschau(a.anlage).unwrap();

    assert_eq!(vorschau.zeilen.len(), 1);
    assert_eq!(vorschau.zeilen[0].vorher, 0);
    assert_eq!(vorschau.zeilen[0].nachher, 3);
    // Und nichts ist passiert.
    assert!(a.anlagen().inhalt(a.anlage).unwrap().is_empty());
}

#[test]
fn die_uebernahme_schreibt_den_bestand_aus_dem_plan_fort() {
    let a = aufbau("uebernahme");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    for _ in 0..3 {
        a.plan()
            .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
            .unwrap();
    }

    let bericht = a
        .plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVorgesehen)
        .unwrap();

    // Planned is not owned: „vorgesehen“ means that it lies in the box.
    assert_eq!(bericht.geaendert, 1);
    let inhalt = a.anlagen().inhalt(a.anlage).unwrap();
    assert_eq!(inhalt.len(), 1);
    assert_eq!(inhalt[0].quantity, 3);
    assert_eq!(inhalt[0].role, Rolle::Fehlt);
}

#[test]
fn ein_geplantes_gleis_gilt_nicht_als_vorhanden() {
    let a = aufbau("uebernahme-geplant");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    for _ in 0..5 {
        a.plan()
            .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
            .unwrap();
    }
    for (rolle, menge) in [(Rolle::Verbaut, 1), (Rolle::Vorgesehen, 2)] {
        a.anlagen()
            .zuordnen(a.anlage, bogen, rolle, menge, None)
            .unwrap();
    }
    let vorschau = a.plan().uebernahme_vorschau(a.anlage).unwrap();
    assert_eq!(vorschau.zeilen[0].fehlt, 2);

    let stand = || {
        let mut stand: Vec<(&str, i64)> = a
            .anlagen()
            .inhalt(a.anlage)
            .unwrap()
            .iter()
            .map(|zeile| (zeile.role.as_str(), zeile.quantity))
            .collect();
        stand.sort_unstable();
        stand
    };
    for _ in 0..2 {
        a.plan()
            .uebernehmen(a.anlage, Uebernahme::AlsVorgesehen)
            .unwrap();
        assert_eq!(stand(), [("fehlt", 2), ("verbaut", 1), ("vorgesehen", 2)]);
        assert_eq!(a.plan().teileliste(a.anlage).unwrap()[0].fehlt, 2);
    }

    // Once it is built, nothing is missing any more.
    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();
    assert_eq!(stand(), [("verbaut", 5)]);
}

#[test]
fn die_uebernahme_setzt_und_addiert_nicht() {
    // Zweimal übernehmen darf nicht sechs aus drei machen. Der Plan ist das
    // Soll, und ein Soll wird gesetzt.
    let a = aufbau("uebernahme-zweimal");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    for _ in 0..3 {
        a.plan()
            .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
            .unwrap();
    }

    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();
    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();

    let inhalt = a.anlagen().inhalt(a.anlage).unwrap();
    assert_eq!(inhalt.len(), 1);
    assert_eq!(inhalt[0].quantity, 3, "Gesetzt, nicht addiert");
}

#[test]
fn die_uebernahme_laesst_zuordnungen_stehen_die_der_plan_nicht_kennt() {
    // Eine Lok gehört zur Anlage und liegt in keinem Gleisplan. Sie beim
    // Übernehmen zu löschen wäre ein stiller Verlust — und der Nutzer hätte ihn
    // mit einem Knopf ausgelöst, der „Bestand aus dem Plan" heißt.
    let a = aufbau("uebernahme-fremdes");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    let lok = a.gleis("BR 01", "", None, None);
    a.plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, lok, Rolle::Verbaut, 1, Some("die schöne"))
        .unwrap();

    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();

    let inhalt = a.anlagen().inhalt(a.anlage).unwrap();
    assert_eq!(inhalt.len(), 2, "{inhalt:?}");
    let geblieben = inhalt.iter().find(|z| z.item.id == lok).unwrap();
    assert_eq!(geblieben.notes.as_deref(), Some("die schöne"));
}

// ---------------------------------------------------------------------------
// Was am Plan hängt
// ---------------------------------------------------------------------------

#[test]
fn eine_entfernte_anlage_nimmt_ihren_plan_mit() {
    let a = aufbau("kaskade");
    a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();

    a.anlagen().delete(a.anlage).unwrap();

    // Die Anlage ist weg; ihr Plan darf nicht als Waise zurückbleiben.
    let uebrig: i64 =
        a.db.with_connection(|conn| {
            conn.query_row("SELECT count(*) FROM track_segments", [], |row| row.get(0))
        })
        .unwrap();
    assert_eq!(uebrig, 0);
}

#[test]
fn ein_endgueltig_entfernter_datensatz_kostet_nicht_die_zeichnung() {
    // `ON DELETE SET NULL` und nicht `CASCADE`: wer einen Datensatz endgültig
    // entfernt, soll nicht seine Zeichnung verlieren. Das Stück bleibt liegen
    // und steht danach ohne Datensatz da.
    let a = aufbau("datensatz-weg");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    a.plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
        .unwrap();

    ItemService::new(&a.db).delete(bogen).unwrap();
    let medien = eisenbahn_core::services::media::MediaService::new(&a.db, &a.dir);
    ItemService::new(&a.db).purge(bogen, &medien).unwrap();

    let segmente = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(segmente.len(), 1, "Die Zeichnung bleibt");
    assert!(segmente[0].item.is_none());
}

#[test]
fn vorschau_und_uebernahme_rechnen_dieselbe_zahl() {
    // Die Vorschau zeigte als „bisher" die Summe aus verbaut **und**
    // vorgesehen; die Übernahme setzte nur die eine gewählte Rolle. Aus
    // „5 → 4" wurden in Wahrheit 4 + 3 = 7 (#463). Eine Vorschau, die eine
    // andere Zahl verspricht, als die Tat liefert, ist schlimmer als keine.
    let a = aufbau("zwei-rollen");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    for _ in 0..4 {
        a.plan()
            .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
            .unwrap();
    }
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Verbaut, 2, None)
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Vorgesehen, 3, None)
        .unwrap();

    let vorschau = a.plan().uebernahme_vorschau(a.anlage).unwrap();
    assert_eq!(vorschau.zeilen[0].vorher, 5);
    assert_eq!(vorschau.zeilen[0].nachher, 4);

    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();

    // Danach führt der Bestand genau vier — und nicht sieben.
    let inhalt = a.anlagen().inhalt(a.anlage).unwrap();
    let summe: i64 = inhalt
        .iter()
        .filter(|zeile| zeile.item.id == bogen && zeile.role != Rolle::Fehlt)
        .map(|zeile| zeile.quantity)
        .sum();
    assert_eq!(
        summe, 4,
        "Vorschau sagte 4, also müssen es vier sein: {inhalt:?}"
    );
}

#[test]
fn die_uebernahme_ruehrt_die_rolle_fehlt_nicht_an() {
    // „Fehlt noch" ist die Einkaufsliste und keine Bestandsangabe. Sie beim
    // Fortschreiben zu löschen nähme dem Nutzer, was er sich notiert hat.
    let a = aufbau("fehlt-bleibt");
    let bogen = a.gleis("Bogen R2", "Bogen", Some(437.5), Some(30.0));
    a.plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(bogen))
        .unwrap();
    a.anlagen()
        .zuordnen(a.anlage, bogen, Rolle::Fehlt, 7, Some("beim Händler"))
        .unwrap();

    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();

    let inhalt = a.anlagen().inhalt(a.anlage).unwrap();
    let fehlt = inhalt
        .iter()
        .find(|zeile| zeile.role == Rolle::Fehlt)
        .expect("Die Einkaufsliste bleibt");
    assert_eq!(fehlt.quantity, 7);
    assert_eq!(fehlt.notes.as_deref(), Some("beim Händler"));
}

// ---------------------------------------------------------------------------
// Die Kanten (#466)
// ---------------------------------------------------------------------------

#[test]
fn an_den_abzweig_einer_weiche_laesst_sich_ansetzen() {
    // `ansetzen` nahm immer das Stammgleis. Der Abzweig wurde als offenes Ende
    // gerechnet und angezeigt, war aber nicht zu erreichen — damit ließ sich
    // keine Abstellgruppe bauen, und eine Weiche war eine teure Gerade (#466).
    let a = aufbau("abzweig");
    let weiche = a
        .plan()
        .ansetzen(
            a.anlage,
            None,
            &Bauform::Weiche {
                laenge_mm: 200.0,
                radius_mm: 900.0,
                winkel_grad: 15.0,
            },
            None,
        )
        .unwrap();

    let am_stamm = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            weiche.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();
    let am_abzweig = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            weiche.id,
            2,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    // Das Stammgleis läuft gerade durch, der Abzweig biegt ab — die beiden
    // Fortsetzungen liegen woanders.
    assert!(am_stamm.lage.y_mm.abs() < 0.001, "{am_stamm:?}");
    assert!(am_abzweig.lage.y_mm > 1.0, "{am_abzweig:?}");
    assert!((am_abzweig.lage.richtung_grad - 15.0).abs() < 0.001);
}

#[test]
fn ein_ende_das_es_nicht_gibt_wird_abgewiesen() {
    let a = aufbau("ende-fehlt");
    let gerade = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    // Eine Gerade hat keinen Abzweig.
    let shown = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            gerade.id,
            2,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0006");
}

#[test]
fn ein_vollkreis_als_einzelnes_stueck_wird_abgewiesen() {
    // Ein Gleisstück mit 360° gibt es nicht — und die Zeichenfläche kann es
    // nicht darstellen: ein einzelner SVG-Bogen endet dann am Startpunkt und
    // wird unsichtbar (#466).
    let a = aufbau("vollkreis");

    for winkel in [360.0, -360.0, 720.0] {
        let shown = a
            .plan()
            .ansetzen(
                a.anlage,
                None,
                &Bauform::Bogen {
                    radius_mm: 437.5,
                    winkel_grad: winkel,
                },
                None,
            )
            .unwrap_err()
            .to_user_error();
        assert_eq!(shown.code, "EBV-PLAN-0007", "Winkel {winkel}");
    }

    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Das Ende am Anfang (#490)
// ---------------------------------------------------------------------------

/// **Der Fehler, den #490 beschreibt.**
///
/// `alle_enden` erzeugt für jedes Segment ein Ende mit `nummer: 0` an
/// `lage.umgekehrt()`, und die Zeichenfläche malt es als offenes Ende hin.
/// `ansetzen_intern` bildete aber jede Nummer außer 2 auf das Stammende ab —
/// ein Ansetzen an 0 legte das Stück **still** ans andere Ende.
///
/// Still ist dabei das Schlimme: Der Nutzer bekam keinen Fehler, sondern ein
/// Stück an der falschen Stelle, und musste selbst darauf kommen.
#[test]
fn an_das_ende_null_angesetzt_liegt_das_stueck_auf_der_gegenseite() {
    let a = aufbau("ende-null");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    // Das erste Stück läuft von (0,0) nach (100,0). Ende 0 sitzt bei (0,0) und
    // zeigt nach links; was dort ansetzt, wächst nach links.
    let rueckwaerts = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            0,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    assert!(
        rueckwaerts.lage.x_mm.abs() < 0.001,
        "Das Stück beginnt nicht am Anfang des vorigen: {rueckwaerts:?}"
    );
    assert!(rueckwaerts.lage.y_mm.abs() < 0.001, "{rueckwaerts:?}");
    assert!(
        (rueckwaerts.lage.richtung_grad - 180.0).abs() < 0.001,
        "Das Stück zeigt nicht nach hinten: {rueckwaerts:?}"
    );
}

/// Und die Gegenprobe über die Auskunft, die der Nutzer sieht.
///
/// **Nicht über die Anzahl.** Der erste Anlauf dieses Tests zählte die offenen
/// Enden vorher und nachher und verlangte dieselbe Zahl — er war auch mit dem
/// Fehler grün: Ob das Stück am Anfang oder am Stammende landet, eines geht zu
/// und eines kommt dazu, die Summe stimmt so oder so. Ein Test, der beide
/// Verhaltensweisen durchlässt, prüft nichts.
///
/// Gefragt ist deshalb, **welches** Ende zugeht.
#[test]
fn ein_ansetzen_an_das_ende_null_schliesst_genau_dieses_ende() {
    let a = aufbau("ende-null-offen");
    let bogen = a
        .plan()
        .ansetzen(
            a.anlage,
            None,
            &Bauform::Bogen {
                radius_mm: 360.0,
                winkel_grad: 30.0,
            },
            None,
        )
        .unwrap();

    let offen_vorher = a.plan().auskunft(a.anlage).unwrap().offene_enden;
    assert!(
        offen_vorher
            .iter()
            .any(|e| e.segment_id == bogen.id && e.nummer == 0),
        "Voraussetzung: Ende 0 des Bogens ist offen — {offen_vorher:?}"
    );

    a.plan()
        .ansetzen_an_ende(
            a.anlage,
            bogen.id,
            0,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let offen_nachher = a.plan().auskunft(a.anlage).unwrap().offene_enden;
    assert!(
        !offen_nachher
            .iter()
            .any(|e| e.segment_id == bogen.id && e.nummer == 0),
        "Ende 0 des Bogens ist noch offen — dort wurde nichts angesetzt: {offen_nachher:?}"
    );
    assert!(
        offen_nachher
            .iter()
            .any(|e| e.segment_id == bogen.id && e.nummer == 1),
        "Das Stammende des Bogens muss offen geblieben sein: {offen_nachher:?}"
    );
}

/// **Eine Nummer, die es nicht gibt, ist ein Fehler und kein Stammende.**
///
/// Vorher fing `_ =>` alles ab: Ansetzen an Ende 7 legte das Stück ans
/// Stammende, als wäre nichts gewesen. Wer sich vertippt oder über die lokale
/// Schnittstelle eine falsche Zahl schickt, bekommt jetzt eine Antwort.
#[test]
fn eine_endnummer_die_es_nicht_gibt_wird_abgelehnt() {
    let a = aufbau("ende-unbekannt");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    let shown = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            7,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0006", "{shown:?}");
    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        1,
        "Nach einem abgelehnten Ansetzen darf nichts dazugekommen sein"
    );
}

/// **Ein Code, drei Auslöser — und eine Empfehlung, die für alle drei gilt.**
///
/// `EBV-PLAN-0006` riet bis zur Nachlese von #490 stets: „Nur eine Weiche hat
/// einen Abzweig." Für den Abzweig stimmt das; für Ende 1 eines Prellbocks und
/// für die Nummer 7 ist es ein Rat, der ins Leere zeigt — der Nutzer sucht dann
/// nach einer Weiche, die gar nicht gemeint war.
///
/// Geprüft wird die **Empfehlung** und nicht der Code: Dass alle drei Wege
/// hierher führen, steht in den Zusicherungen darüber und darunter.
#[test]
fn die_absage_fuer_ein_fehlendes_ende_passt_auf_alle_drei_auslöser() {
    let a = aufbau("ende-empfehlung");
    let gerade = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    let prellbock = a
        .plan()
        .ansetzen_an_ende(a.anlage, gerade.id, 1, &Bauform::Prellbock, None)
        .unwrap();

    let auslöser = [
        // Der Abzweig an einem Stück, das keine Weiche ist.
        (gerade.id, 2u8),
        // Das Ende hinter einem Prellbock.
        (prellbock.id, 1),
        // Und eine Nummer, die es gar nicht gibt.
        (gerade.id, 7),
    ];

    for (segment, nummer) in auslöser {
        let shown = a
            .plan()
            .ansetzen_an_ende(
                a.anlage,
                segment,
                nummer,
                &Bauform::Gerade { laenge_mm: 100.0 },
                None,
            )
            .unwrap_err()
            .to_user_error();

        assert_eq!(shown.code, "EBV-PLAN-0006", "{shown:?}");
        for wort in ["Prellbock", "Weiche", "offen"] {
            assert!(
                shown.remedy.contains(wort),
                "Die Handlungsempfehlung zu EBV-PLAN-0006 nennt „{wort}“ nicht, \
                 gilt also nicht für alle drei Auslöser (Ende {nummer}):\n  {}",
                shown.remedy
            );
        }
    }
}

/// Ende 1 einer Geraden ist das Stammende — das muss so bleiben.
///
/// Ohne diese Zusicherung ließe sich #490 „beheben", indem man alle Nummern
/// vertauscht, und die Strecken merkten es nicht.
#[test]
fn das_ende_eins_bleibt_das_stammende() {
    let a = aufbau("ende-eins");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    let vorwaerts = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    assert!((vorwaerts.lage.x_mm - 100.0).abs() < 0.001, "{vorwaerts:?}");
    assert!(vorwaerts.lage.richtung_grad.abs() < 0.001, "{vorwaerts:?}");
}

/// **Hinter einem Prellbock geht es nicht weiter** (#490).
///
/// `alle_enden` gibt einem Prellbock kein Ende 1 — dort hört das Gleis auf, und
/// das ist der Zweck des Bauteils. `ansetzen_intern` rechnete die Lage trotzdem
/// aus und legte das Stück dahinter. Wieder ein Ende, das die Auskunft nicht
/// kennt und der Befehl bedient — nur diesmal andersherum als bei Ende 0.
///
/// Ende **0** eines Prellbocks gibt es dagegen sehr wohl: Das ist die Seite, an
/// der er angesetzt wird.
#[test]
fn hinter_einem_prellbock_laesst_sich_nichts_ansetzen() {
    let a = aufbau("prellbock-ende");
    let prellbock = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Prellbock, None)
        .unwrap();

    let shown = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            prellbock.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0006", "{shown:?}");
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);

    // Die Gegenprobe: an seiner offenen Seite geht es weiter.
    a.plan()
        .ansetzen_an_ende(
            a.anlage,
            prellbock.id,
            0,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 2);
}

// ---------------------------------------------------------------------------
// Ein belegtes Ende ist besetzt (#492)
// ---------------------------------------------------------------------------

/// **Die Maske allein schützt nicht.**
///
/// Seit #492 bietet „Ansetzen an" nur noch offene Enden an. Das ist die halbe
/// Miete und keine Absicherung: Die lokale Schnittstelle und MCP gehen am
/// Formular vorbei, und `ansetzen_intern` prüfte bis hierher nur Sammlung und
/// Winkel.
///
/// Wer dort an ein belegtes Ende ansetzt, legt ein Stück auf ein anderes. Der
/// Plan sieht danach richtig aus — die Zeichnung zeichnet beide übereinander —,
/// bis jemand nachmisst oder den Bestand abgleicht. Das ist Datenverlust in
/// klein, und still ist daran das Schlimme.
#[test]
fn an_ein_belegtes_ende_laesst_sich_nichts_ansetzen() {
    let a = aufbau("belegtes-ende");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    // Ende 1 des ersten Stücks ist jetzt belegt.
    a.plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let shown = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0011", "{shown:?}");
    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        2,
        "Nach dem abgewiesenen Ansetzen darf nichts dazugekommen sein"
    );
}

/// Und die Gegenprobe: Ein Ende, das offen ist, bleibt bedienbar.
///
/// Ohne sie ließe sich die Prüfung „beheben", indem man **jedes** Ansetzen
/// ablehnt, und die Strecke merkte es nicht.
#[test]
fn ein_offenes_ende_bleibt_bedienbar_auch_wenn_das_stueck_schon_nachbarn_hat() {
    let a = aufbau("offenes-ende-mit-nachbar");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    // Ende 1 ist belegt, Ende 0 nicht — dort muss es weitergehen.
    a.plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            0,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 3);
}

// ---------------------------------------------------------------------------
// Der Schleifenschluss (#495)
// ---------------------------------------------------------------------------
//
// Der Punkt, an dem eine Strecke zur Anlage wird. Bis hierher meldete
// `Planauskunft.geschlossen` einen Schluss nur, wenn zwei Enden **zufällig**
// innerhalb der Toleranz zusammenfielen; ein Lückenstück ließ sich nicht
// rechnen. Der Nutzer musste die letzte Lücke durch Probieren treffen — und
// erfuhr nicht einmal, wie weit er danebenlag.
//
// Gerechnet wird **ein** Stück: ein Flexgleis. Die übrigen werden nicht
// umgerechnet, die Kette wird nicht aufgebogen, und geprüft wird nicht auf
// Kollisionen. Passt kein Flexstück, wird das gesagt und nicht geraten.

/// Kurzschreibweise für „dieses Ende dieses Stücks“.
fn ende_nr(segment_id: i64, nummer: u8) -> Endkennung {
    Endkennung { segment_id, nummer }
}

/// Elf Bögen zu 30 Grad — ein Kreis, dem der zwölfte fehlt.
///
/// Der Fall, für den es diese Fähigkeit gibt. Zurück kommen das erste und das
/// letzte Stück; dazwischen liegen die anderen neun.
fn fast_ein_kreis(a: &Aufbau, winkel_grad: f64) -> (i64, i64) {
    let bogen = Bauform::Bogen {
        radius_mm: 437.5,
        winkel_grad,
    };
    let erstes = a.plan().ansetzen(a.anlage, None, &bogen, None).unwrap();
    let mut letztes = erstes.clone();
    for _ in 0..10 {
        letztes = a
            .plan()
            .ansetzen_an_ende(a.anlage, letztes.id, 1, &bogen, None)
            .unwrap();
    }
    assert_eq!(a.plan().auskunft(a.anlage).unwrap().offene_enden.len(), 2);
    assert!(!a.plan().auskunft(a.anlage).unwrap().geschlossen);
    (erstes.id, letztes.id)
}

#[test]
fn ein_kreis_dem_ein_bogen_fehlt_laesst_sich_schliessen() {
    let a = aufbau("schluss-kreis");
    let (erstes, letztes) = fast_ein_kreis(&a, 30.0);

    let bericht = a
        .plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    // Gerechnet wird genau der fehlende Bogen: Radius 437,5 über 30 Grad sind
    // 229,07 mm Bogenlänge.
    match bericht.segment.bauform {
        Bauform::Flex {
            laenge_mm,
            radius_mm,
        } => {
            assert!((radius_mm - 437.5).abs() < 0.01, "Radius {radius_mm}");
            assert!((laenge_mm - 229.0731).abs() < 0.01, "Länge {laenge_mm}");
        }
        andere => panic!("Gelegt wird ein Flexstück, gelegt wurde {andere:?}"),
    }

    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 12);
    let auskunft = a.plan().auskunft(a.anlage).unwrap();
    assert!(
        auskunft.offene_enden.is_empty(),
        "Nach dem Schluss ist noch etwas offen: {:?}",
        auskunft.offene_enden
    );
    assert!(
        auskunft.geschlossen,
        "Der Kreis schließt sich nicht — dann war der Schluss keiner"
    );
}

#[test]
fn der_schluss_meldet_restluecke_und_restwinkel() {
    // Die beiden Zahlen, die die Rückfrage anzeigt. Sie sind das Maß dafür, wie
    // gut das Stück wirklich passt — und sie müssen unter derselben Toleranz
    // bleiben, nach der `offene_enden` entscheidet. Sonst meldete der Bericht
    // einen Schluss, den die Auskunft nicht kennt.
    let a = aufbau("schluss-rest");
    let (erstes, letztes) = fast_ein_kreis(&a, 30.0);

    let bericht = a
        .plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    assert!(
        bericht.schluss.restluecke_mm < eisenbahn_core::services::gleis::TOLERANZ_MM,
        "Restlücke {} mm",
        bericht.schluss.restluecke_mm
    );
    assert!(
        bericht.schluss.restwinkel_grad < eisenbahn_core::services::gleis::TOLERANZ_GRAD,
        "Restwinkel {} Grad",
        bericht.schluss.restwinkel_grad
    );
}

#[test]
fn der_schluss_geht_auch_dorthin_wo_es_nach_rechts_biegt() {
    // Ein Flexstück biegt in dieser Anwendung nur nach links: `Bauform::Flex`
    // rechnet seinen Winkel aus Länge durch Radius, und beide sind positiv.
    //
    // Ein Kreis, der nach rechts herumläuft, wäre damit nicht zu schließen —
    // wenn man ihn nur von einer Seite betrachtet. Vom **anderen** Ende her
    // gefahren biegt dasselbe Stück nach links. Der Dienst versucht deshalb
    // beide Richtungen und legt das Stück an das Ende, an dem es passt.
    let a = aufbau("schluss-rechts");
    let (erstes, letztes) = fast_ein_kreis(&a, -30.0);

    let bericht = a
        .plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    assert_eq!(
        bericht.schluss.an,
        ende_nr(erstes, 0),
        "Das Stück muss am anderen Ende anfangen, sonst müsste es nach rechts biegen"
    );
    assert!(
        a.plan().auskunft(a.anlage).unwrap().geschlossen,
        "Auch der Kreis nach rechts muss sich schließen lassen"
    );
}

#[test]
fn die_vorschau_legt_nichts_und_verspricht_dasselbe() {
    // Erst sehen, dann tun — wie bei jedem Import. Die Rückfrage vor dem Legen
    // braucht Restlücke und Restwinkel, und die kann sie nur von einem Aufruf
    // bekommen, der nichts anfasst.
    let a = aufbau("schluss-vorschau");
    let (erstes, letztes) = fast_ein_kreis(&a, 30.0);

    let vorschau = a
        .plan()
        .schluss_vorschau(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        11,
        "Die Vorschau hat etwas gelegt"
    );
    assert!(
        vorschau.schliesst_den_plan,
        "Die Vorschau muss sagen, dass danach nichts mehr offen ist"
    );

    let bericht = a
        .plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    assert_eq!(
        bericht.schluss, vorschau,
        "Die Vorschau hat etwas anderes versprochen, als die Tat gebracht hat"
    );
}

#[test]
fn ein_belegtes_ende_laesst_sich_nicht_anschliessen() {
    let a = aufbau("schluss-belegt");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    let zweites = a
        .plan()
        .ansetzen_an_ende(
            a.anlage,
            erstes.id,
            1,
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let shown = a
        .plan()
        .schliessen(a.anlage, ende_nr(erstes.id, 1), ende_nr(zweites.id, 1))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0011", "{shown:?}");
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 2);
}

#[test]
fn ein_ende_das_es_nicht_gibt_laesst_sich_nicht_anschliessen() {
    // Nummer 2 ist der Abzweig, und den hat nur eine Weiche. „Belegt" wäre hier
    // schlicht falsch — dieselbe Unterscheidung wie beim Ansetzen (#492).
    let a = aufbau("schluss-kein-ende");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    let zweites = a
        .plan()
        .legen(
            a.anlage,
            Lage {
                x_mm: 300.0,
                y_mm: 0.0,
                richtung_grad: 180.0,
            },
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let shown = a
        .plan()
        .schliessen(a.anlage, ende_nr(erstes.id, 2), ende_nr(zweites, 1))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0006", "{shown:?}");
}

#[test]
fn ein_stueck_das_es_nicht_gibt_laesst_sich_nicht_anschliessen() {
    let a = aufbau("schluss-kein-stueck");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    let shown = a
        .plan()
        .schliessen(a.anlage, ende_nr(erstes.id, 1), ende_nr(9999, 0))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0001", "{shown:?}");
}

#[test]
fn ein_stueck_laesst_sich_nicht_mit_sich_selbst_verbinden() {
    // Beide Enden gehören demselben Stück. Was dabei herauskäme, wäre ein Kreis
    // aus einem Bogen und einem Flexstück — und vor allem eine Frage, die der
    // Nutzer so nicht gemeint hat.
    let a = aufbau("schluss-selbst");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();

    let shown = a
        .plan()
        .schliessen(a.anlage, ende_nr(erstes.id, 0), ende_nr(erstes.id, 1))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0012", "{shown:?}");
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);
}

#[test]
fn eine_lage_die_kein_flexstueck_schliesst_wird_gesagt_und_nicht_geraten() {
    // Zwei Enden, die voneinander wegzeigen. Es gibt kein Flexstück dazwischen,
    // und eines zu erfinden hieße, dem Nutzer eine Zeichnung zu geben, die
    // seine Anlage nicht ist.
    let a = aufbau("schluss-unmoeglich");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 100.0 }, None)
        .unwrap();
    let zweites = a
        .plan()
        .legen(
            a.anlage,
            Lage {
                x_mm: 300.0,
                y_mm: 0.0,
                richtung_grad: 180.0,
            },
            &Bauform::Gerade { laenge_mm: 100.0 },
            None,
        )
        .unwrap();

    let shown = a
        .plan()
        .schliessen(a.anlage, ende_nr(erstes.id, 1), ende_nr(zweites, 0))
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0013", "{shown:?}");
    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        2,
        "Nach dem abgewiesenen Schluss darf nichts dazugekommen sein"
    );
}

#[test]
fn ein_schluss_laesst_sich_zuruecknehmen() {
    // Jede verändernde Planoperation merkt sich vorher den Stand (#497). Diese
    // auch — sonst wäre der Schluss die eine Handlung ohne Weg zurück.
    let a = aufbau("schluss-zurueck");
    let (erstes, letztes) = fast_ein_kreis(&a, 30.0);
    a.plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 12);

    a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 11);
    assert!(!a.plan().auskunft(a.anlage).unwrap().geschlossen);
}

/// Die Gestalt, auf die sich die Oberfläche verlässt (#495).
///
/// Der Bericht reicht die Vorschau **flach** durch: Was die Rückfrage vorher
/// angezeigt hat, steht hinterher unter denselben Schlüsseln. Ginge das
/// verloren — etwa weil jemand `serde(flatten)` streicht —, suchte die
/// Oberfläche `restluecke_mm` in einem Unterobjekt, das es nicht mehr gibt.
/// Auffallen würde das erst im Fenster, an einer leeren Stelle im Text.
#[test]
fn der_bericht_traegt_dieselben_schluessel_wie_die_vorschau() {
    let a = aufbau("schluss-gestalt");
    let (erstes, letztes) = fast_ein_kreis(&a, 30.0);
    let vorschau = a
        .plan()
        .schluss_vorschau(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();
    let bericht = a
        .plan()
        .schliessen(a.anlage, ende_nr(letztes, 1), ende_nr(erstes, 0))
        .unwrap();

    let als_vorschau = serde_json::to_value(&vorschau).unwrap();
    let als_bericht = serde_json::to_value(&bericht).unwrap();

    for schluessel in [
        "an",
        "nach",
        "bauform",
        "restluecke_mm",
        "restwinkel_grad",
        "schliesst_den_plan",
    ] {
        assert!(
            als_vorschau.get(schluessel).is_some(),
            "Die Vorschau nennt „{schluessel}“ nicht"
        );
        assert_eq!(
            als_bericht.get(schluessel),
            als_vorschau.get(schluessel),
            "„{schluessel}“ steht im Bericht anders als in der Vorschau"
        );
    }
    assert!(
        als_bericht.get("segment").is_some(),
        "Der Bericht nennt das gelegte Stück nicht"
    );
}
