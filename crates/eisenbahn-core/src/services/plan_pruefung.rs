//! What is wrong with a plan, and where (#593).
//!
//! Hints, not errors: nothing here keeps anybody from drawing on. Each finding
//! names the pieces and the spot, so that the interface can lead there.

use serde::Serialize;

use crate::error::AppError;

use super::gleis::{self, Ausdehnung, Ende, Lage, Segment};
use super::plan::PlanService;
use super::plan_bau::steigung_prozent;
use super::plan_objekte::{Objektart, Planobjekt};

/// Two open ends closer than this are most likely meant to meet.
const LUECKE_MM: f64 = 20.0;
const LUECKE_GRAD: f64 = 20.0;
/// Steeper than this, a train of any length gets stuck.
const STEIL_PROZENT: f64 = 3.5;
/// A step between two joined ends that a wheel notices.
const STUFE_MM: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Befundart {
    OffenesEnde,
    KleineLuecke,
    Hoehensprung,
    SteileSteigung,
    Ueberschneidung,
    NebenDerPlatte,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Befund {
    pub art: Befundart,
    pub segmente: Vec<i64>,
    pub x_mm: f64,
    pub y_mm: f64,
    /// Millimetres, or percent for a gradient. Missing where there is nothing
    /// to measure.
    pub wert: Option<f64>,
}

impl Befund {
    fn neu(art: Befundart, segmente: Vec<i64>, ort: Lage, wert: Option<f64>) -> Self {
        Self {
            art,
            segmente,
            x_mm: ort.x_mm,
            y_mm: ort.y_mm,
            wert,
        }
    }
}

/// How much room a train needs above the rails, by scale.
fn lichte_hoehe_mm(spurweite: Option<&str>) -> f64 {
    let spur = spurweite.unwrap_or_default().trim().to_uppercase();
    match spur.as_str() {
        s if s.starts_with('Z') => 27.0,
        s if s.starts_with('N') => 38.0,
        s if s.starts_with("TT") => 50.0,
        s if s.starts_with('0') => 125.0,
        s if s.starts_with('1') || s.starts_with('G') => 180.0,
        _ => 65.0,
    }
}

impl PlanService<'_> {
    pub fn pruefen(&self, layout_id: i64) -> Result<Vec<Befund>, AppError> {
        let anlage = super::layout::LayoutService::new(self.datenbank()).get(layout_id)?;
        let segmente = self.nur_geometrie(layout_id)?;
        let platten: Vec<Planobjekt> = self
            .objekte(layout_id)?
            .into_iter()
            .filter(|objekt| objekt.art == Objektart::Platte)
            .collect();
        Ok(befunde(
            &segmente,
            &platten,
            lichte_hoehe_mm(anlage.gauge.as_deref()),
        ))
    }
}

#[must_use]
pub fn befunde(segmente: &[Segment], platten: &[Planobjekt], licht_mm: f64) -> Vec<Befund> {
    let mut raus = Vec::new();
    let anschluesse = gleis::anschluesse(segmente);

    enden_pruefen(&gleis::offene_enden(segmente), licht_mm, &mut raus);
    for (eins, zwei) in &anschluesse {
        let stufe = (eins.hoehe_mm - zwei.hoehe_mm).abs();
        if stufe > STUFE_MM {
            raus.push(Befund::neu(
                Befundart::Hoehensprung,
                vec![eins.segment_id, zwei.segment_id],
                eins.lage,
                Some(stufe),
            ));
        }
    }
    for segment in segmente {
        let steigung = steigung_prozent(segment).abs();
        if steigung > STEIL_PROZENT {
            raus.push(Befund::neu(
                Befundart::SteileSteigung,
                vec![segment.id],
                mitte(segment),
                Some(steigung),
            ));
        }
    }
    ueberschneidungen(segmente, &anschluesse, licht_mm, &mut raus);
    if !platten.is_empty() {
        for segment in segmente {
            let daneben = punkte(segment).into_iter().find(|punkt| {
                !platten
                    .iter()
                    .any(|platte| platte.enthaelt(punkt.x_mm, punkt.y_mm))
            });
            if let Some(punkt) = daneben {
                raus.push(Befund::neu(
                    Befundart::NebenDerPlatte,
                    vec![segment.id],
                    punkt,
                    None,
                ));
            }
        }
    }
    raus
}

/// Open ends — two that nearly meet are one finding, not two, whether they miss
/// each other sideways or in height.
fn enden_pruefen(offene: &[Ende], licht_mm: f64, raus: &mut Vec<Befund>) {
    let mut vergeben = vec![false; offene.len()];
    for (nummer, eins) in offene.iter().enumerate() {
        if vergeben.get(nummer).copied().unwrap_or(true) {
            continue;
        }
        let nachbar = offene
            .iter()
            .enumerate()
            .skip(nummer + 1)
            .filter(|(anderer, zwei)| {
                !vergeben.get(*anderer).copied().unwrap_or(true)
                    && zwei.segment_id != eins.segment_id
                    && beinahe(eins, zwei, licht_mm)
            })
            .min_by(|(_, a), (_, b)| {
                abstand(eins.lage, a.lage).total_cmp(&abstand(eins.lage, b.lage))
            });
        match nachbar {
            Some((anderer, zwei)) => {
                if let Some(platz) = vergeben.get_mut(anderer) {
                    *platz = true;
                }
                let stufe = (eins.hoehe_mm - zwei.hoehe_mm).abs();
                let (art, wert) = if stufe > gleis::HOEHENTOLERANZ_MM {
                    (Befundart::Hoehensprung, stufe)
                } else {
                    (Befundart::KleineLuecke, abstand(eins.lage, zwei.lage))
                };
                raus.push(Befund::neu(
                    art,
                    vec![eins.segment_id, zwei.segment_id],
                    eins.lage,
                    Some(wert),
                ));
            }
            None => raus.push(Befund::neu(
                Befundart::OffenesEnde,
                vec![eins.segment_id],
                eins.lage,
                None,
            )),
        }
    }
}

fn beinahe(eins: &Ende, zwei: &Ende, licht_mm: f64) -> bool {
    let versatz = (eins.lage.richtung_grad - zwei.lage.richtung_grad - 180.0).rem_euclid(360.0);
    abstand(eins.lage, zwei.lage) <= LUECKE_MM
        && versatz.min(360.0 - versatz) <= LUECKE_GRAD
        && (eins.hoehe_mm - zwei.hoehe_mm).abs() < licht_mm
}

fn abstand(a: Lage, b: Lage) -> f64 {
    (a.x_mm - b.x_mm).hypot(a.y_mm - b.y_mm)
}

fn mitte(segment: &Segment) -> Lage {
    gleis::linien(segment.lage, &segment.bauform)
        .first()
        .map_or(segment.lage, |linie| linie.bei(0.5))
}

fn punkte(segment: &Segment) -> Vec<Lage> {
    gleis::linien(segment.lage, &segment.bauform)
        .iter()
        .flat_map(gleis::Linie::punkte)
        .collect()
}

/// Pieces that cross on the same level although neither is a crossing.
fn ueberschneidungen(
    segmente: &[Segment],
    anschluesse: &[(Ende, Ende)],
    licht_mm: f64,
    raus: &mut Vec<Befund>,
) {
    let verbunden: std::collections::HashSet<(i64, i64)> = anschluesse
        .iter()
        .flat_map(|(eins, zwei)| {
            [
                (eins.segment_id, zwei.segment_id),
                (zwei.segment_id, eins.segment_id),
            ]
        })
        .collect();

    // From left to right, so that each piece only meets those it can touch.
    let mut sortiert: Vec<(Ausdehnung, &Segment, Vec<Vec<Lage>>)> = segmente
        .iter()
        .map(|segment| {
            (
                gleis::ausdehnung(segment.lage, &segment.bauform),
                segment,
                gleis::linien(segment.lage, &segment.bauform)
                    .iter()
                    .map(gleis::Linie::punkte)
                    .collect(),
            )
        })
        .collect();
    sortiert.sort_by(|(a, ..), (b, ..)| a.links.total_cmp(&b.links));

    for (nummer, (kasten, eins, linien)) in sortiert.iter().enumerate() {
        for (anderer, zwei, andere_linien) in sortiert.iter().skip(nummer + 1) {
            if anderer.links > kasten.rechts {
                break;
            }
            if anderer.unten > kasten.oben
                || anderer.oben < kasten.unten
                || verbunden.contains(&(eins.id, zwei.id))
            {
                continue;
            }
            let hoehe = |segment: &Segment| (segment.hoehe.anfang_mm + segment.hoehe.ende_mm) / 2.0;
            if (hoehe(eins) - hoehe(zwei)).abs() >= licht_mm {
                continue;
            }
            let ort = linien
                .iter()
                .flat_map(|a| andere_linien.iter().map(move |b| (a, b)))
                .find_map(|(a, b)| schnitt(a, b));
            if let Some(ort) = ort {
                raus.push(Befund::neu(
                    Befundart::Ueberschneidung,
                    vec![eins.id, zwei.id],
                    ort,
                    None,
                ));
            }
        }
    }
}

/// Where two chains of points cross, or run on top of each other.
fn schnitt(a: &[Lage], b: &[Lage]) -> Option<Lage> {
    for eins in a.windows(2) {
        for zwei in b.windows(2) {
            let ([p, q], [r, s]) = (eins, zwei) else {
                continue;
            };
            let (dx, dy) = (q.x_mm - p.x_mm, q.y_mm - p.y_mm);
            let (ex, ey) = (s.x_mm - r.x_mm, s.y_mm - r.y_mm);
            let kreuz = dx * ey - dy * ex;
            let laengen = dx.hypot(dy) * ex.hypot(ey);
            if laengen <= 0.0 {
                continue;
            }
            let (fx, fy) = (r.x_mm - p.x_mm, r.y_mm - p.y_mm);
            if kreuz.abs() < 1e-3 * laengen {
                // Parallel. On the same line, the middle of one lies on the
                // other.
                let quer = (fx * dy - fy * dx).abs() / dx.hypot(dy);
                let mx = (r.x_mm + s.x_mm) / 2.0 - p.x_mm;
                let my = (r.y_mm + s.y_mm) / 2.0 - p.y_mm;
                let entlang = (mx * dx + my * dy) / (dx * dx + dy * dy);
                if quer < 1.0 && (0.0..=1.0).contains(&entlang) {
                    return Some(*r);
                }
                continue;
            }
            let t = (fx * ey - fy * ex) / kreuz;
            let u = (fx * dy - fy * dx) / kreuz;
            // Meeting at a very end is touching, not crossing.
            let innen = 0.001..=0.999;
            if innen.contains(&t) && innen.contains(&u) {
                return Some(Lage {
                    x_mm: p.x_mm + t * dx,
                    y_mm: p.y_mm + t * dy,
                    richtung_grad: 0.0,
                });
            }
        }
    }
    None
}
