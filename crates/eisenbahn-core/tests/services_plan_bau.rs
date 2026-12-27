//! Building a plan the way the 1.6.0 planner does (#593): several pieces at
//! once, heights, objects, checks, parts list, gaps.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::gleis::{Bauform, Bewegung, Lage};
use eisenbahn_core::services::layout::{LayoutFields, LayoutService, Rolle};
use eisenbahn_core::services::plan::{Endkennung, PlanService, Uebernahme};
use eisenbahn_core::services::plan_austausch::einlesen;
use eisenbahn_core::services::plan_bau::{Ansichtsstueck, Legeort, Neustueck, Planansicht};
use eisenbahn_core::services::plan_objekte::{Objektart, Planobjekt};
use eisenbahn_core::services::plan_pruefung::Befundart;
use eisenbahn_core::services::plan_vorlagen::Vorlage;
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
        "ebv-planbau-{label}-{}-{:?}",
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

const GERADE: &str = "maerklin-c/24188";
const BOGEN: &str = "maerklin-c/24130";
const WEICHE: &str = "maerklin-c/24611";

fn frei() -> Legeort {
    Legeort::default()
}

fn an(segment_id: i64, nummer: u8) -> Legeort {
    Legeort {
        an: Some(ende(segment_id, nummer)),
        ..Legeort::default()
    }
}

fn ende(segment_id: i64, nummer: u8) -> Endkennung {
    Endkennung { segment_id, nummer }
}

fn code<T: std::fmt::Debug>(ergebnis: Result<T, eisenbahn_core::error::AppError>) -> String {
    ergebnis.unwrap_err().to_user_error().code.to_owned()
}

fn platte(breite_mm: f64, tiefe_mm: f64) -> Planobjekt {
    Planobjekt {
        id: None,
        art: Objektart::Platte,
        x_mm: 0.0,
        y_mm: 0.0,
        breite_mm,
        tiefe_mm,
        drehung_grad: 0.0,
        text: None,
    }
}

impl Aufbau {
    fn plan(&self) -> PlanService<'_> {
        PlanService::new(&self.db)
    }

    fn lege(&self, ort: Legeort, artikel: &[&str]) -> Vec<i64> {
        let neue: Vec<Neustueck> = artikel
            .iter()
            .map(|artikel| Neustueck::artikel(artikel, false))
            .collect();
        self.plan().verlegen(self.anlage, ort, &neue).unwrap()
    }

    fn ansicht(&self) -> Planansicht {
        self.plan().ansicht(self.anlage).unwrap()
    }

    fn stueck(&self, id: i64) -> Ansichtsstueck {
        self.ansicht()
            .stuecke
            .into_iter()
            .find(|stueck| stueck.id == id)
            .unwrap()
    }

    fn arten(&self) -> Vec<Befundart> {
        self.plan()
            .pruefen(self.anlage)
            .unwrap()
            .into_iter()
            .map(|befund| befund.art)
            .collect()
    }

    fn schritte(&self) -> usize {
        self.ansicht().historie.zurueck
    }
}

// --- laying -------------------------------------------------------------

#[test]
fn zwoelf_boegen_in_einem_griff_sind_ein_kreis_und_ein_schritt() {
    let a = aufbau("kreis");
    a.lege(frei(), &[BOGEN; 12]);
    let ansicht = a.ansicht();
    assert!(ansicht.geschlossen);
    assert_eq!(ansicht.stuecke.len(), 12);
    assert_eq!(a.schritte(), 1);

    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!(a.ansicht().stuecke.is_empty());
    a.plan().wiederholen(a.anlage).unwrap();
    let wieder = a.ansicht();
    assert!(wieder.geschlossen);
    assert_eq!(wieder.stuecke[0].artikel.as_deref(), Some(BOGEN));
}

#[test]
fn ein_stueck_laesst_sich_mit_jedem_ende_ansetzen() {
    for mit_ende in [0, 1, 2] {
        let a = aufbau(&format!("mit-ende-{mit_ende}"));
        let gerade = a.lege(frei(), &[GERADE])[0];
        let weiche = a.lege(
            Legeort {
                mit_ende,
                ..an(gerade, 1)
            },
            &[WEICHE],
        )[0];
        let offen: Vec<(i64, u8)> = a
            .ansicht()
            .offene_enden
            .iter()
            .map(|ende| (ende.segment_id, ende.nummer))
            .collect();
        assert_eq!(offen.len(), 3, "{offen:?}");
        assert!(!offen.contains(&(weiche, mit_ende)), "{offen:?}");
        assert!(!offen.contains(&(gerade, 1)), "{offen:?}");
    }
}

#[test]
fn an_einem_belegten_ende_wird_nichts_gelegt() {
    let a = aufbau("belegt");
    let ids = a.lege(frei(), &[GERADE, GERADE]);
    let neu = [Neustueck::artikel(GERADE, false)];
    assert!(a.plan().verlegen(a.anlage, an(ids[0], 1), &neu).is_err());
    assert_eq!(a.ansicht().stuecke.len(), 2);
}

#[test]
fn ein_unbekanntes_gleis_wird_abgewiesen_und_nichts_liegt_halb_da() {
    let a = aufbau("unbekannt");
    let neue = [
        Neustueck::artikel(GERADE, false),
        Neustueck::artikel("maerklin-c/99999", false),
    ];
    assert_eq!(
        code(a.plan().verlegen(a.anlage, frei(), &neue)),
        "EBV-PLAN-0024"
    );
    assert!(a.ansicht().stuecke.is_empty());
    assert_eq!(a.schritte(), 0);
}

#[test]
fn ein_neuer_strang_liegt_nicht_auf_dem_alten() {
    let a = aufbau("neuer-strang");
    a.lege(frei(), &[BOGEN; 12]);
    a.lege(frei(), &[GERADE, GERADE]);
    assert!(!a.arten().contains(&Befundart::Ueberschneidung));
    a.plan()
        .vorlage_legen(a.anlage, "maerklin-c", Vorlage::Ausweichgleis, 1)
        .unwrap();
    assert!(!a.arten().contains(&Befundart::Ueberschneidung));
}

// --- moving, copying, turning, mirroring --------------------------------

#[test]
fn eine_gruppe_rastet_ein_und_bleibt_in_sich_verbunden() {
    let a = aufbau("einrasten");
    let fest = a.lege(frei(), &[GERADE])[0];
    let gruppe = a.lege(frei(), &[BOGEN, GERADE]);
    a.plan()
        .hoehen_setzen(a.anlage, &[fest], 40.0, 40.0)
        .unwrap();

    a.plan()
        .schieben(
            a.anlage,
            &gruppe,
            &[],
            // What the hand did does not matter once it snaps.
            Bewegung {
                von: Lage::ursprung(),
                nach: Lage::ursprung(),
            },
            Some((ende(gruppe[0], 0), ende(fest, 1))),
        )
        .unwrap();

    let ansicht = a.ansicht();
    assert_eq!(ansicht.offene_enden.len(), 2);
    assert!((a.stueck(gruppe[1]).hoehe.anfang_mm - 40.0).abs() < 0.001);
}

#[test]
fn frei_verschobenes_nimmt_seine_objekte_mit() {
    let a = aufbau("frei");
    let ids = a.lege(frei(), &[GERADE]);
    let bahnsteig = a
        .plan()
        .objekt_speichern(a.anlage, &platte(300.0, 50.0))
        .unwrap()
        .id
        .unwrap();
    a.plan()
        .schieben(
            a.anlage,
            &ids,
            &[bahnsteig],
            Bewegung {
                von: Lage::ursprung(),
                nach: Lage {
                    x_mm: 100.0,
                    y_mm: 0.0,
                    richtung_grad: 90.0,
                },
            },
            None,
        )
        .unwrap();
    let ansicht = a.ansicht();
    assert!((ansicht.stuecke[0].lage.x_mm - 100.0).abs() < 0.001);
    assert!((ansicht.objekte[0].x_mm - 100.0).abs() < 0.001);
    assert!((ansicht.objekte[0].drehung_grad - 90.0).abs() < 0.001);

    a.plan().zuruecknehmen(a.anlage).unwrap();
    let zurueck = a.ansicht();
    assert!(zurueck.objekte[0].x_mm.abs() < 0.001);
    assert!(zurueck.stuecke[0].lage.x_mm.abs() < 0.001);
}

#[test]
fn niemand_schiebt_ein_gleis_ins_unendliche() {
    let a = aufbau("unendlich");
    let ids = a.lege(frei(), &[GERADE]);
    for x_mm in [f64::NAN, f64::INFINITY, 1e12] {
        let weg = Bewegung {
            von: Lage::ursprung(),
            nach: Lage {
                x_mm,
                ..Lage::ursprung()
            },
        };
        assert_eq!(
            code(a.plan().schieben(a.anlage, &ids, &[], weg, None)),
            "EBV-PLAN-0022"
        );
    }
}

#[test]
fn eine_kopie_ist_ein_eigenes_stueck_mit_demselben_artikel() {
    let a = aufbau("kopie");
    let ids = a.lege(frei(), &[GERADE, WEICHE]);
    let (neue, _) = a.plan().verdoppeln(a.anlage, &ids, &[]).unwrap();
    assert_eq!(neue.len(), 2);
    assert_eq!(a.ansicht().stuecke.len(), 4);
    assert_eq!(a.stueck(neue[1]).artikel.as_deref(), Some(WEICHE));
    // The copy hangs together as the original does.
    assert_eq!(a.ansicht().offene_enden.len(), 6);
}

#[test]
fn das_spiegelbild_einer_linken_weiche_ist_die_rechte() {
    let a = aufbau("spiegel");
    let ids = a.lege(frei(), &[GERADE, WEICHE, BOGEN]);
    let vorher = a.ansicht().offene_enden.len();
    a.plan().spiegeln(a.anlage, &ids).unwrap();
    assert_eq!(
        a.stueck(ids[1]).artikel.as_deref(),
        Some("maerklin-c/24612")
    );
    assert!(matches!(
        a.stueck(ids[1]).bauform,
        Bauform::Weiche { winkel_grad, .. } if winkel_grad < 0.0
    ));
    assert_eq!(a.ansicht().offene_enden.len(), vorher);

    a.plan().spiegeln(a.anlage, &ids).unwrap();
    assert_eq!(a.stueck(ids[1]).artikel.as_deref(), Some(WEICHE));
}

/// The most common reason to mirror: this curve should bend the other way. What
/// hangs on it comes along, as it does when a piece is exchanged.
#[test]
fn ein_einzelner_bogen_biegt_in_die_andere_richtung_und_nimmt_das_folgende_mit() {
    let a = aufbau("spiegel-einzeln");
    let ids = a.lege(frei(), &[GERADE, BOGEN, GERADE, WEICHE]);
    a.plan().spiegeln(a.anlage, &[ids[1]]).unwrap();
    assert_eq!(a.ansicht().offene_enden.len(), 3);
    assert!((a.stueck(ids[3]).lage.richtung_grad - 330.0).abs() < 0.001);
    assert_eq!(a.stueck(ids[3]).artikel.as_deref(), Some(WEICHE));
}

#[test]
fn ein_gespiegeltes_flexgleis_bleibt_verbunden() {
    let a = aufbau("spiegel-flex");
    let gerade = Neustueck::artikel(GERADE, false);
    let flex = Neustueck {
        artikel: None,
        rechts: false,
        bauform: Some(Bauform::Flex {
            laenge_mm: 400.0,
            radius_mm: 600.0,
        }),
        item_id: None,
    };
    let ids = a
        .plan()
        .verlegen(a.anlage, frei(), &[gerade.clone(), flex, gerade])
        .unwrap();
    let vorher = a.stueck(ids[2]).lage;
    a.plan().spiegeln(a.anlage, &ids).unwrap();
    assert_eq!(a.ansicht().offene_enden.len(), 2);
    let nachher = a.stueck(ids[2]).lage;
    assert!((vorher.richtung_grad + nachher.richtung_grad - 360.0).abs() < 0.001);
}

#[test]
fn eine_weiche_dreht_sich_an_ihrem_anschluss_durch() {
    let a = aufbau("wenden");
    let gerade = a.lege(frei(), &[GERADE])[0];
    let weiche = a.lege(an(gerade, 1), &[WEICHE])[0];
    let start = a.stueck(weiche).lage;
    for _ in 0..3 {
        a.plan().wenden(a.anlage, weiche).unwrap();
        assert_eq!(a.ansicht().offene_enden.len(), 3);
    }
    let wieder = a.stueck(weiche).lage;
    assert!((start.x_mm - wieder.x_mm).abs() < 0.001);
    assert!((start.y_mm - wieder.y_mm).abs() < 0.001);

    // Between two pieces it still fits the other way round …
    a.lege(an(weiche, 1), &[GERADE]);
    a.plan().wenden(a.anlage, weiche).unwrap();
    assert_eq!(a.ansicht().offene_enden.len(), 3);
    let gewendet = a.stueck(weiche).lage;
    assert!((gewendet.richtung_grad - 180.0).abs() < 0.001);
    // … with something on every end it does not.
    a.lege(an(weiche, 2), &[GERADE]);
    assert_eq!(code(a.plan().wenden(a.anlage, weiche)), "EBV-PLAN-0023");
}

/// The most common change there is: a turnout goes where a straight was, in
/// the middle of a closed oval.
#[test]
fn im_geschlossenen_oval_wird_aus_einer_geraden_eine_weiche() {
    let a = aufbau("tauschen");
    let ids = a
        .plan()
        .vorlage_legen(a.anlage, "maerklin-c", Vorlage::Oval, 1)
        .unwrap();
    a.plan()
        .austauschen(a.anlage, ids[0], &Neustueck::artikel(WEICHE, false))
        .unwrap();
    assert_eq!(a.stueck(ids[0]).artikel.as_deref(), Some(WEICHE));
    let offen = a.ansicht().offene_enden;
    assert_eq!(offen.len(), 1);
    assert_eq!((offen[0].segment_id, offen[0].nummer), (ids[0], 2));

    // A longer piece would tear the oval open.
    assert_eq!(
        code(a.plan().austauschen(
            a.anlage,
            ids[7],
            &Neustueck::artikel("maerklin-c/24229", false)
        )),
        "EBV-PLAN-0018"
    );
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!(a.ansicht().geschlossen);
}

#[test]
fn beim_austauschen_rueckt_das_folgende_mit() {
    let a = aufbau("tauschen-kette");
    let ids = a.lege(frei(), &[GERADE, GERADE, GERADE]);
    let mitgegangen = a
        .plan()
        .austauschen(a.anlage, ids[0], &Neustueck::artikel(BOGEN, true))
        .unwrap();
    assert_eq!(mitgegangen, 2);
    assert_eq!(a.ansicht().offene_enden.len(), 2);
    assert!((a.stueck(ids[2]).lage.richtung_grad - 330.0).abs() < 0.001);
}

#[test]
fn gleise_der_sammlung_lassen_sich_verlegen() {
    let a = aufbau("aus-der-sammlung");
    let dienst = ItemService::new(&a.db);
    let gleis = |name: &str, kind: &str, masse: [Option<f64>; 3]| ItemFields {
        track_kind: Some(kind.to_owned()),
        track_length_mm: masse[0],
        track_radius_mm: masse[1],
        track_angle_deg: masse[2],
        ..ItemFields::named(name)
    };
    for felder in [
        gleis("Bogen", "Bogen", [None, Some(400.0), Some(30.0)]),
        gleis(
            "Weiche",
            "Weiche rechts",
            [Some(200.0), Some(400.0), Some(20.0)],
        ),
        gleis("Ohne Maße", "Gerade", [None, None, None]),
        ItemFields::named("Lok"),
    ] {
        dienst.create(a.sammlung, Area::Sammlung, &felder).unwrap();
    }
    let gleise = a.plan().sammlungsgleise(a.anlage).unwrap();
    assert_eq!(gleise.len(), 2);
    assert_eq!(gleise[0].name, "Bogen");
    assert!(matches!(
        gleise[1].bauform,
        Bauform::Weiche { winkel_grad, .. } if winkel_grad < 0.0
    ));
    let id = a
        .plan()
        .verlegen(
            a.anlage,
            frei(),
            &[Neustueck {
                artikel: None,
                rechts: true,
                bauform: Some(gleise[0].bauform),
                item_id: Some(gleise[0].item_id),
            }],
        )
        .unwrap()[0];
    let gelegt = a.stueck(id);
    assert_eq!(gelegt.name.as_deref(), Some("Bogen"));
    assert!(matches!(
        gelegt.bauform,
        Bauform::Bogen { winkel_grad, .. } if winkel_grad < 0.0
    ));
}

#[test]
fn was_verbaut_ist_schreibt_den_bestand_fort_auch_ohne_datensatz() {
    let a = aufbau("fortschreiben");
    a.lege(frei(), &[BOGEN, BOGEN, GERADE]);
    // The preview says so before it happens: two records are new.
    let vorschau = a.plan().uebernahme_vorschau(a.anlage).unwrap().zeilen;
    assert_eq!(vorschau.len(), 2);
    assert!(vorschau.iter().all(|zeile| zeile.item_id.is_none()));
    assert_eq!(vorschau.iter().map(|zeile| zeile.nachher).sum::<i64>(), 3);
    let bericht = a
        .plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();
    assert_eq!(bericht.geaendert, 2);
    assert!(a
        .plan()
        .teileliste(a.anlage)
        .unwrap()
        .iter()
        .all(|zeile| zeile.fehlt == 0 && zeile.item_id.is_some()));
    // A second time changes nothing.
    a.plan()
        .uebernehmen(a.anlage, Uebernahme::AlsVerbaut)
        .unwrap();
    assert_eq!(
        ItemService::new(&a.db).counts_by_area(a.sammlung).unwrap()[0].1,
        2
    );
}

/// A piece nobody owns must not turn up in the collection because it is drawn.
#[test]
fn was_nur_geplant_ist_kommt_auf_die_suchliste_und_nicht_in_die_sammlung() {
    let a = aufbau("nur-geplant");
    a.lege(frei(), &[BOGEN, BOGEN, GERADE]);
    for _ in 0..2 {
        a.plan()
            .uebernehmen(a.anlage, Uebernahme::AlsVorgesehen)
            .unwrap();
        let teile = a.plan().teileliste(a.anlage).unwrap();
        assert_eq!(teile.iter().map(|teil| teil.fehlt).sum::<i64>(), 3);
        assert!(teile.iter().all(|teil| teil.auf_suchliste));
        let anzahl = ItemService::new(&a.db).counts_by_area(a.sammlung).unwrap();
        let in_bereich = |bereich: Area| {
            anzahl
                .iter()
                .find(|(area, _)| *area == bereich)
                .map_or(0, |(_, menge)| *menge)
        };
        assert_eq!(in_bereich(Area::Sammlung), 0);
        assert_eq!(in_bereich(Area::Suchliste), 2);
    }
}

#[test]
fn mehrere_stuecke_gehen_in_einem_schritt() {
    let a = aufbau("loeschen");
    let ids = a.lege(frei(), &[GERADE; 4]);
    a.plan().alle_entfernen(a.anlage, &ids[1..3], &[]).unwrap();
    assert_eq!(a.ansicht().stuecke.len(), 2);
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert_eq!(a.ansicht().stuecke.len(), 4);

    // One number that is not there, and nothing happens at all.
    let ids: Vec<i64> = a.ansicht().stuecke.iter().map(|stueck| stueck.id).collect();
    assert!(a
        .plan()
        .alle_entfernen(a.anlage, &[ids[0], 999_999], &[])
        .is_err());
    assert_eq!(a.ansicht().stuecke.len(), 4);
}

// --- heights ------------------------------------------------------------

#[test]
fn eine_rampe_steigt_gleichmaessig_auch_ueber_verkehrt_liegende_stuecke() {
    let a = aufbau("rampe");
    let erste = a.lege(frei(), &[GERADE])[0];
    // Laid by its far end: it runs against the direction of travel.
    let zweite = a.lege(
        Legeort {
            mit_ende: 1,
            ..an(erste, 1)
        },
        &[GERADE],
    )[0];
    let dritte = a.lege(an(zweite, 0), &[GERADE])[0];
    a.plan()
        .hoehen_setzen(a.anlage, &[dritte, erste, zweite], 0.0, 30.0)
        .unwrap();

    let hoehe = |id: i64| a.stueck(id).hoehe;
    assert!((hoehe(erste).ende_mm - 10.0).abs() < 0.001);
    assert!((hoehe(zweite).ende_mm - 10.0).abs() < 0.001);
    assert!((hoehe(zweite).anfang_mm - 20.0).abs() < 0.001);
    assert!((hoehe(dritte).ende_mm - 30.0).abs() < 0.001);
    assert!(!a.arten().contains(&Befundart::Hoehensprung));
    // 10 mm on 188 are too steep, and it says so for each piece.
    let steil = a
        .arten()
        .into_iter()
        .filter(|art| *art == Befundart::SteileSteigung)
        .count();
    assert_eq!(steil, 3);

    let strecke = a
        .plan()
        .strecke(a.anlage, &[dritte, erste, zweite])
        .unwrap()
        .unwrap();
    assert_eq!(strecke.reihenfolge, [erste, zweite, dritte]);
    assert!((strecke.laenge_mm - 3.0 * 188.3).abs() < 0.001);
}

#[test]
fn eine_wendel_geht_ueber_sich_selbst_hinweg() {
    let a = aufbau("wendel");
    let ids = a.lege(frei(), &[BOGEN; 12]);
    a.plan().hoehen_setzen(a.anlage, &ids, 0.0, 80.0).unwrap();
    // Raised, the circle is open again: its end lies above its start.
    let offen = a.ansicht().offene_enden;
    assert_eq!(offen.len(), 2);
    let oben = offen
        .iter()
        .find(|ende| ende.hoehe_mm > 70.0)
        .copied()
        .unwrap();
    let naechste = a.lege(an(oben.segment_id, oben.nummer), &[BOGEN; 12]);
    a.plan()
        .hoehen_setzen(a.anlage, &naechste, 80.0, 160.0)
        .unwrap();
    assert_eq!(a.ansicht().offene_enden.len(), 2);
    let arten = a.arten();
    assert!(!arten.contains(&Befundart::Ueberschneidung), "{arten:?}");
    assert!(!arten.contains(&Befundart::Hoehensprung), "{arten:?}");
}

#[test]
fn eine_weiche_mit_beiden_straengen_ist_keine_strecke() {
    let a = aufbau("verzweigt");
    let weiche = a.lege(frei(), &[GERADE, WEICHE])[1];
    let haupt = a.lege(an(weiche, 1), &[GERADE])[0];
    let neben = a.lege(an(weiche, 2), &[GERADE])[0];
    let ids: Vec<i64> = a.ansicht().stuecke.iter().map(|stueck| stueck.id).collect();
    assert!(a.plan().strecke(a.anlage, &ids).unwrap().is_none());
    assert_eq!(
        code(a.plan().hoehen_setzen(a.anlage, &ids, 0.0, 10.0)),
        "EBV-PLAN-0021"
    );
    assert_eq!(
        code(a.plan().hoehen_setzen(a.anlage, &[haupt, neben], 0.0, 10.0)),
        "EBV-PLAN-0021"
    );
    // Level needs no line.
    a.plan().hoehen_setzen(a.anlage, &ids, 25.0, 25.0).unwrap();
    assert!((a.stueck(neben).hoehe.ende_mm - 25.0).abs() < 0.001);
    assert_eq!(
        code(a.plan().hoehen_setzen(a.anlage, &ids, 0.0, f64::NAN)),
        "EBV-PLAN-0022"
    );
}

// --- objects ------------------------------------------------------------

#[test]
fn objekte_lassen_sich_aendern_und_zuruecknehmen() {
    let a = aufbau("objekte");
    let mut objekt = platte(2000.0, 1000.0);
    objekt.text = Some("  Keller  ".to_owned());
    let mut objekt = a.plan().objekt_speichern(a.anlage, &objekt).unwrap();
    assert_eq!(objekt.text.as_deref(), Some("Keller"));

    objekt.breite_mm = 2400.0;
    let geaendert = a.plan().objekt_speichern(a.anlage, &objekt).unwrap();
    assert_eq!(geaendert.id, objekt.id);
    assert_eq!(a.ansicht().objekte.len(), 1);

    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!((a.ansicht().objekte[0].breite_mm - 2000.0).abs() < 0.001);
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!(a.ansicht().objekte.is_empty());
    a.plan().wiederholen(a.anlage).unwrap();
    assert_eq!(a.ansicht().objekte.len(), 1);

    assert_eq!(
        code(a.plan().objekt_speichern(a.anlage, &platte(5.0, 100.0))),
        "EBV-PLAN-0022"
    );
}

#[test]
fn ein_objekt_einer_anderen_anlage_ist_unerreichbar() {
    let a = aufbau("fremdes-objekt");
    let andere = LayoutService::new(&a.db)
        .create(
            a.sammlung,
            &LayoutFields {
                name: "Dachboden".to_owned(),
                description: None,
                gauge: None,
                track_system: None,
            },
        )
        .unwrap()
        .id;
    let fremd = a
        .plan()
        .objekt_speichern(andere, &platte(1000.0, 1000.0))
        .unwrap();
    assert!(a.plan().objekt_speichern(a.anlage, &fremd).is_err());
    assert!(a
        .plan()
        .alle_entfernen(a.anlage, &[], &[fremd.id.unwrap()])
        .is_err());
    assert_eq!(a.plan().objekte(andere).unwrap().len(), 1);
}

#[test]
fn ein_gemerkter_stand_aus_1_5_2_laesst_sich_noch_zuruecknehmen() {
    let a = aufbau("alter-stand");
    a.lege(frei(), &[GERADE, GERADE]);
    a.plan().leeren(a.anlage).unwrap();
    // Up to 1.5.2 a snapshot was the bare list, without heights or articles.
    a.db.with_connection(|conn| {
        let (id, stand): (i64, String) = conn.query_row(
            "SELECT id, plan_json FROM plan_snapshots ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut alt: serde_json::Value = serde_json::from_str(&stand).unwrap();
        let mut segmente = alt["segmente"].take();
        for segment in segmente.as_array_mut().unwrap() {
            let felder = segment.as_object_mut().unwrap();
            for neu in ["height_start_mm", "height_end_mm", "article"] {
                felder.remove(neu).unwrap();
            }
        }
        conn.execute(
            "UPDATE plan_snapshots SET plan_json = ?2 WHERE id = ?1",
            rusqlite::params![id, segmente.to_string()],
        )
    })
    .unwrap();
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert_eq!(a.ansicht().stuecke.len(), 2);
}

// --- checks -------------------------------------------------------------

#[test]
fn die_pruefung_nennt_was_nicht_stimmt() {
    let a = aufbau("pruefung");
    let ids = a.lege(frei(), &[GERADE, GERADE]);
    assert_eq!(a.arten(), [Befundart::OffenesEnde, Befundart::OffenesEnde]);

    // A piece straight across the first one.
    a.lege(
        Legeort {
            lage: Some(Lage {
                x_mm: 90.0,
                y_mm: -50.0,
                richtung_grad: 90.0,
            }),
            ..frei()
        },
        &[GERADE],
    );
    assert!(a.arten().contains(&Befundart::Ueberschneidung));
    // High enough above it, it is a bridge.
    a.plan().hoehen_setzen(a.anlage, &ids, 80.0, 80.0).unwrap();
    assert!(!a.arten().contains(&Befundart::Ueberschneidung));

    assert!(!a.arten().contains(&Befundart::NebenDerPlatte));
    a.plan()
        .objekt_speichern(a.anlage, &platte(200.0, 200.0))
        .unwrap();
    assert!(a.arten().contains(&Befundart::NebenDerPlatte));
}

#[test]
fn zwei_enden_die_sich_fast_treffen_sind_ein_befund() {
    let a = aufbau("luecke");
    a.lege(frei(), &[GERADE]);
    a.lege(
        Legeort {
            lage: Some(Lage {
                x_mm: 195.0,
                y_mm: 0.0,
                richtung_grad: 0.0,
            }),
            ..frei()
        },
        &[GERADE],
    );
    let befunde = a.plan().pruefen(a.anlage).unwrap();
    let luecken: Vec<_> = befunde
        .iter()
        .filter(|befund| befund.art == Befundart::KleineLuecke)
        .collect();
    assert_eq!(luecken.len(), 1);
    assert!((luecken[0].wert.unwrap() - 6.7).abs() < 0.001);
    assert_eq!(befunde.len(), 3);
}

/// "The track ends here" would send somebody looking for a missing piece.
#[test]
fn zwei_gleise_in_verschiedener_hoehe_sind_eine_stufe_und_kein_ende() {
    let a = aufbau("stufe");
    let ids = a.lege(frei(), &[GERADE, GERADE]);
    a.plan()
        .hoehen_setzen(a.anlage, &ids[1..], 50.0, 50.0)
        .unwrap();
    let befunde = a.plan().pruefen(a.anlage).unwrap();
    let stufe = befunde
        .iter()
        .find(|befund| befund.art == Befundart::Hoehensprung)
        .unwrap();
    assert_eq!(stufe.wert, Some(50.0));
    assert_eq!(stufe.segmente.len(), 2);
    assert_eq!(befunde.len(), 3, "{befunde:?}");

    // High enough for a train below, it is another level.
    a.plan()
        .hoehen_setzen(a.anlage, &ids[1..], 90.0, 90.0)
        .unwrap();
    assert_eq!(a.arten(), [Befundart::OffenesEnde; 4]);
}

// --- parts --------------------------------------------------------------

#[test]
fn die_teileliste_findet_die_gleise_der_sammlung_von_selbst() {
    let a = aufbau("teile");
    a.lege(frei(), &[BOGEN; 12]);
    let felder = ItemFields {
        manufacturer: Some("märklin".to_owned()),
        article_number: Some("24 130".to_owned()),
        purchase_price: Some(4.5),
        ..ItemFields::named("Bogen aus der Kiste")
    };
    let item = ItemService::new(&a.db)
        .create(a.sammlung, Area::Sammlung, &felder)
        .unwrap()
        .id;
    LayoutService::new(&a.db)
        .zuordnen(a.anlage, item, Rolle::Verbaut, 5, None)
        .unwrap();

    let teile = a.plan().teileliste(a.anlage).unwrap();
    assert_eq!(teile.len(), 1);
    assert_eq!(
        (teile[0].gebraucht, teile[0].vorhanden, teile[0].fehlt),
        (12, 5, 7)
    );
    assert_eq!(teile[0].item_id, Some(item));
    assert_eq!(teile[0].preis, Some(4.5));

    // Fewer than are built in: the rest leaves the list as well.
    a.plan()
        .bestand_setzen(a.anlage, Some(BOGEN), None, 8)
        .unwrap();
    assert_eq!(a.plan().teileliste(a.anlage).unwrap()[0].vorhanden, 8);
    a.plan()
        .bestand_setzen(a.anlage, Some(BOGEN), None, 3)
        .unwrap();
    assert_eq!(a.plan().teileliste(a.anlage).unwrap()[0].vorhanden, 3);
    let inhalt = LayoutService::new(&a.db).inhalt(a.anlage).unwrap();
    assert_eq!(inhalt.len(), 1);
    assert_eq!(
        ItemService::new(&a.db).counts_by_area(a.sammlung).unwrap()[0].1,
        1
    );
}

#[test]
fn wer_seinen_bestand_eintraegt_bekommt_den_datensatz_dazu() {
    let a = aufbau("bestand");
    a.lege(frei(), &[WEICHE]);
    a.plan()
        .bestand_setzen(a.anlage, Some(WEICHE), None, 1)
        .unwrap();
    let teile = a.plan().teileliste(a.anlage).unwrap();
    assert_eq!((teile[0].vorhanden, teile[0].fehlt), (1, 0));
    let item = ItemService::new(&a.db)
        .get(teile[0].item_id.unwrap())
        .unwrap();
    assert_eq!(item.fields.article_number.as_deref(), Some("24611"));
    assert_eq!(item.fields.track_kind.as_deref(), Some("Weiche links"));
    assert_eq!(item.area, Area::Sammlung);
}

#[test]
fn was_fehlt_kommt_auf_die_suchliste_und_nur_einmal() {
    let a = aufbau("wunsch");
    a.lege(frei(), &[BOGEN; 3]);
    let eigenes = Neustueck {
        artikel: None,
        rechts: false,
        bauform: Some(Bauform::Gerade { laenge_mm: 111.0 }),
        item_id: None,
    };
    a.plan().verlegen(a.anlage, frei(), &[eigenes]).unwrap();

    let erst = a.plan().wuenschen(a.anlage).unwrap();
    assert_eq!((erst.angelegt, erst.schon_da, erst.ohne_artikel), (1, 0, 1));
    let dann = a.plan().wuenschen(a.anlage).unwrap();
    assert_eq!((dann.angelegt, dann.schon_da, dann.ohne_artikel), (0, 1, 1));
    // Being wished for is not being there.
    let teile = a.plan().teileliste(a.anlage).unwrap();
    assert!(teile
        .iter()
        .any(|zeile| zeile.auf_suchliste && zeile.fehlt == 3));
}

// --- gaps ---------------------------------------------------------------

#[test]
fn die_luecke_im_oval_schliesst_das_stueck_das_dort_lag() {
    let a = aufbau("fueller");
    for system in ["maerklin-c", "maerklin-k", "trix-c", "piko-a", "minitrix"] {
        a.plan().leeren(a.anlage).unwrap();
        let ids = a
            .plan()
            .vorlage_legen(a.anlage, system, Vorlage::Oval, 1)
            .unwrap();
        for weg in [ids[0], ids[3]] {
            let fehlt = a.stueck(weg).artikel.unwrap();
            a.plan().alle_entfernen(a.anlage, &[weg], &[]).unwrap();
            let offen = a.ansicht().offene_enden;
            assert_eq!(offen.len(), 2);
            let (von, nach) = (offen[0], offen[1]);
            let vorschlaege = a
                .plan()
                .lueckenfueller(
                    a.anlage,
                    system,
                    ende(von.segment_id, von.nummer),
                    ende(nach.segment_id, nach.nummer),
                )
                .unwrap();
            let erster = &vorschlaege[0];
            assert_eq!(erster.stuecke.len(), 1, "{system}: {erster:?}");
            assert_eq!(erster.stuecke[0].artikel, fehlt);

            // And laying it really closes the oval.
            let neue: Vec<Neustueck> = erster
                .stuecke
                .iter()
                .map(|stueck| Neustueck::artikel(&stueck.artikel, stueck.rechts))
                .collect();
            a.plan()
                .verlegen(a.anlage, an(von.segment_id, von.nummer), &neue)
                .unwrap();
            assert!(a.ansicht().geschlossen, "{system}");
        }
    }
}

// --- the file -----------------------------------------------------------

#[test]
fn hoehen_artikel_und_objekte_reisen_in_der_datei_mit() {
    let a = aufbau("datei");
    let ids = a.lege(frei(), &[GERADE, WEICHE]);
    a.plan()
        .hoehen_setzen(a.anlage, &ids[..1], 0.0, 5.0)
        .unwrap();
    a.plan()
        .objekt_speichern(a.anlage, &platte(900.0, 600.0))
        .unwrap();
    let datei = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &datei).unwrap();
    a.plan().leeren(a.anlage).unwrap();
    assert!(a.ansicht().objekte.is_empty());

    einlesen(&a.db, a.anlage, &datei).unwrap();
    let wieder = a.ansicht();
    assert!((wieder.stuecke[0].hoehe.ende_mm - 5.0).abs() < 0.001);
    assert_eq!(wieder.stuecke[1].artikel.as_deref(), Some(WEICHE));
    assert_eq!(wieder.objekte.len(), 1);

    let svg = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &svg).unwrap();
    assert!(std::fs::read_to_string(svg)
        .unwrap()
        .contains("data-rolle=\"platte\""));
}

#[test]
fn eine_datei_der_fassung_1_loescht_keine_platte() {
    let a = aufbau("fassung-1");
    a.plan()
        .objekt_speichern(a.anlage, &platte(900.0, 600.0))
        .unwrap();
    let datei = a.dir.join("alt.ebvgleis");
    std::fs::write(
        &datei,
        r#"{"fassung":1,"anlage":{"name":"Alt","spurweite":null,"gleissystem":null},
            "segmente":[{"bauform":"kreuzung","laenge_mm":188.0,"radius_mm":null,
            "winkel_grad":null,"x_mm":0,"y_mm":0,"richtung_grad":0,"artikelnummer":null,
            "hersteller":null,"bezeichnung":null}]}"#,
    )
    .unwrap();
    einlesen(&a.db, a.anlage, &datei).unwrap();
    let ansicht = a.ansicht();
    assert_eq!(ansicht.objekte.len(), 1);
    assert!(matches!(
        ansicht.stuecke[0].bauform,
        Bauform::Kreuzung { .. }
    ));
}
