//! The track systems, checked against themselves (#593).
//!
//! Nobody can test whether a manufacturer's drawing was copied correctly by
//! copying it a second time. But the pieces of a system fit together, and a
//! wrong number shows there: the circle does not close, the turnout misses the
//! parallel track.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;

use eisenbahn_core::services::gleis::{
    anschluesse, ende, enden_von, offene_enden, Bauform, Hoehe, Lage, Segment, TOLERANZ_MM,
};
use eisenbahn_core::services::gleissysteme::{nachschlagen, spiegelbild, stueck, SYSTEME};
use eisenbahn_core::services::plan::Einzulegendes;
use eisenbahn_core::services::plan_pruefung::{befunde, Befundart};
use eisenbahn_core::services::plan_vorlagen::{zeichnung, Vorlage};

const VORLAGEN: [Vorlage; 5] = [
    Vorlage::Kreis,
    Vorlage::Oval,
    Vorlage::Ausweichgleis,
    Vorlage::Abstellgleis,
    Vorlage::Zweigleisig,
];

fn segmente(zeilen: &[Einzulegendes]) -> Vec<Segment> {
    zeilen
        .iter()
        .zip(1..)
        .map(|(zeile, id)| Segment {
            id,
            lage: zeile.lage,
            bauform: zeile.bauform,
            hoehe: Hoehe::default(),
        })
        .collect()
}

#[test]
fn jede_nummer_gibt_es_in_ihrem_system_einmal() {
    for system in SYSTEME {
        let mut gesehen = HashSet::new();
        for stueck in system.stuecke {
            assert!(
                gesehen.insert(stueck.nummer),
                "{} {} steht zweimal da",
                system.name,
                stueck.nummer
            );
            assert!(!stueck.kurz.is_empty());
        }
        assert!(gesehen.len() >= 20, "{} ist zu kurz", system.name);
    }
}

#[test]
fn das_spiegelbild_eines_spiegelbilds_ist_das_stueck_selbst() {
    let mut geprueft = 0;
    for system in SYSTEME {
        for teil in system.stuecke {
            let artikel = format!("{}/{}", system.kennung, teil.nummer);
            let hat_seite = matches!(
                teil.bauform,
                Bauform::Weiche { .. } | Bauform::Bogenweiche { .. }
            );
            let Some(anderes) = spiegelbild(&artikel) else {
                assert!(!hat_seite, "{artikel} hat kein Gegenstück");
                continue;
            };
            assert_eq!(spiegelbild(&anderes).as_deref(), Some(artikel.as_str()));
            let (kind, laenge, radius, winkel) = teil.bauform.teile();
            assert_eq!(
                stueck(&anderes).unwrap().bauform.teile(),
                (kind, laenge, radius, winkel.map(|grad| -grad)),
                "{artikel} und {anderes} sind nicht dasselbe, nur andersherum"
            );
            geprueft += 1;
        }
    }
    assert!(geprueft >= 16);
}

#[test]
fn eine_weiche_und_ihr_gegenbogen_treffen_das_parallelgleis() {
    for (kennung, weiche, gegenbogen) in [
        ("maerklin-c", "24611", "24224"),
        ("maerklin-k", "2262", "2232"),
        ("trix-c", "62611", "62224"),
        ("piko-a", "55220", "55219"),
        ("minitrix", "14951", "14914"),
    ] {
        let (system, teil) = nachschlagen(&format!("{kennung}/{weiche}")).unwrap();
        let (_, bogen) = nachschlagen(&format!("{kennung}/{gegenbogen}")).unwrap();
        let abzweig = enden_von(Lage::ursprung(), &teil.bauform)
            .into_iter()
            .find(|(nummer, _)| *nummer == 2)
            .unwrap()
            .1;
        let daneben = ende(abzweig, &bogen.gelegt(true));
        assert!(
            (daneben.y_mm - system.abstand_mm).abs() < 1.0,
            "{kennung} {weiche}: das Nebengleis liegt {} mm neben dem Hauptgleis, \
             angegeben sind {}",
            daneben.y_mm,
            system.abstand_mm
        );
        assert!(daneben.richtung_grad.min(360.0 - daneben.richtung_grad) < 0.001);
    }
}

/// The slim turnouts belong to the narrower spacing of the circles R4 and R5,
/// and need the piece of 70.8 mm in between.
#[test]
fn die_schlanke_weiche_trifft_den_engen_gleisabstand() {
    let (_, weiche) = nachschlagen("maerklin-c/24711").unwrap();
    let (_, zwischen) = nachschlagen("maerklin-c/24071").unwrap();
    let (_, bogen) = nachschlagen("maerklin-c/24912").unwrap();
    let abzweig = enden_von(Lage::ursprung(), &weiche.bauform)
        .into_iter()
        .find(|(nummer, _)| *nummer == 2)
        .unwrap()
        .1;
    let daneben = ende(ende(abzweig, &zwischen.bauform), &bogen.gelegt(true));
    assert!((daneben.y_mm - 64.3).abs() < 0.2, "{} mm", daneben.y_mm);
}

#[test]
fn eine_bogenweiche_endet_auf_beiden_kreisen() {
    for system in SYSTEME {
        for teil in system.stuecke {
            let Bauform::Bogenweiche {
                radius_mm,
                winkel_grad,
                ..
            } = teil.bauform
            else {
                continue;
            };
            let enden = enden_von(Lage::ursprung(), &teil.bauform);
            let innen = enden.iter().find(|(nummer, _)| *nummer == 2).unwrap().1;
            let aussen = enden.iter().find(|(nummer, _)| *nummer == 1).unwrap().1;
            // Both leave in the same direction, one track apart sideways or
            // straight ahead — that is what makes it a curved turnout.
            assert!((innen.richtung_grad - aussen.richtung_grad).abs() < 0.001);
            let weite = (innen.x_mm - aussen.x_mm).hypot(innen.y_mm - aussen.y_mm);
            assert!(
                (weite - system.abstand_mm).abs() < 0.5,
                "{} {} (R {radius_mm}, {winkel_grad}°): {weite} mm",
                system.name,
                teil.nummer
            );
        }
    }
}

#[test]
fn jede_vorlage_geht_in_jedem_system_auf() {
    for system in SYSTEME {
        for vorlage in VORLAGEN {
            for geraden in [0, 1, 3] {
                let zeilen = zeichnung(system, vorlage, geraden, Lage::ursprung()).unwrap();
                let plan = segmente(&zeilen);
                let offen = offene_enden(&plan);
                assert!(
                    offen.is_empty(),
                    "{} {vorlage:?} mit {geraden} Geraden bleibt offen: {offen:?}",
                    system.name
                );
                let kreuzt: Vec<_> = befunde(&plan, &[], 65.0)
                    .into_iter()
                    .filter(|befund| befund.art == Befundart::Ueberschneidung)
                    .collect();
                assert!(
                    kreuzt.is_empty(),
                    "{} {vorlage:?} mit {geraden} Geraden: {kreuzt:?}",
                    system.name
                );
                for zeile in &zeilen {
                    let artikel = zeile.artikel.as_deref().unwrap();
                    assert!(stueck(artikel).is_some(), "{artikel}");
                }
            }
        }
    }
}

/// A closed figure must not only have no open ends: the joints have to be good
/// enough to be clicked together, everywhere.
#[test]
fn keine_vorlage_mogelt_an_einer_stossstelle() {
    for system in SYSTEME {
        for vorlage in VORLAGEN {
            let plan = segmente(&zeichnung(system, vorlage, 1, Lage::ursprung()).unwrap());
            for (eins, zwei) in anschluesse(&plan) {
                let weite =
                    (eins.lage.x_mm - zwei.lage.x_mm).hypot(eins.lage.y_mm - zwei.lage.y_mm);
                assert!(
                    weite <= TOLERANZ_MM,
                    "{} {vorlage:?}: {weite} mm",
                    system.name
                );
            }
        }
    }
}
