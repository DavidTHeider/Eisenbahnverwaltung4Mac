//! Ready-made figures, and pieces that close a gap (#593).
//!
//! An empty sheet is the hardest start there is. A figure from the starter set
//! is something everybody knows from the carpet, and it can be changed from
//! there.

use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};

use super::gleis::{self, Bauform, Lage};
use super::gleissysteme::{self, Gleissystem, Systemstueck};
use super::plan::{offenes_ende, Einzulegendes, Endkennung, PlanService};
use super::plan_bau::{angelegt, freier_platz, Neustueck};
use super::plan_gedaechtnis::Planschritt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vorlage {
    Kreis,
    Oval,
    /// An oval with a second track to pass on.
    Ausweichgleis,
    /// An oval with a siding that ends at a buffer stop.
    Abstellgleis,
    /// Two ovals, one inside the other.
    Zweigleisig,
}

/// More straights than this on one side are no template any more.
const MAX_GERADEN: usize = 20;

/// Pieces that fill a gap, and how well.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Luecke {
    pub stuecke: Vec<Lueckenstueck>,
    pub restluecke_mm: f64,
    pub restwinkel_grad: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lueckenstueck {
    pub artikel: String,
    pub rechts: bool,
}

/// Puts pieces together without a database.
struct Zeichner<'a> {
    system: &'a Gleissystem,
    zeilen: Vec<Einzulegendes>,
}

impl Zeichner<'_> {
    /// Lays one piece and tells where each of its ends lies.
    fn lege(
        &mut self,
        nummer: &str,
        rechts: bool,
        mit_ende: u8,
        an: Lage,
    ) -> Result<Vec<(u8, Lage)>, AppError> {
        let artikel = format!("{}/{nummer}", self.system.kennung);
        let bauform = Neustueck::artikel(&artikel, rechts).form()?;
        let lage = angelegt(&bauform, mit_ende, an)?;
        let enden = gleis::enden_von(lage, &bauform);
        self.zeilen.push(Einzulegendes {
            artikel: Some(artikel),
            ..Einzulegendes::neu(lage, bauform)
        });
        Ok(enden)
    }

    fn reihe(&mut self, nummer: &str, anzahl: usize, mut an: Lage) -> Result<Lage, AppError> {
        for _ in 0..anzahl {
            an = ende(&self.lege(nummer, false, 0, an)?, 1)?;
        }
        Ok(an)
    }
}

fn ende(enden: &[(u8, Lage)], nummer: u8) -> Result<Lage, AppError> {
    enden
        .iter()
        .find(|(welches, _)| *welches == nummer)
        .map(|(_, lage)| *lage)
        .ok_or_else(|| AppError::new(&catalog::PLAN_END_NOT_FOUND))
}

/// The pieces of a figure, starting at `start`, with `geraden` straights more
/// on each side than it needs.
pub fn zeichnung(
    system: &Gleissystem,
    vorlage: Vorlage,
    geraden: usize,
    start: Lage,
) -> Result<Vec<Einzulegendes>, AppError> {
    let teile = system.vorlage;
    let geraden = geraden.min(MAX_GERADEN);
    let mut z = Zeichner {
        system,
        zeilen: Vec::new(),
    };

    match vorlage {
        Vorlage::Kreis => {
            z.reihe(teile.bogen, 12, start)?;
        }
        Vorlage::Oval => oval(&mut z, teile.bogen, geraden, start)?,
        Vorlage::Zweigleisig => {
            oval(&mut z, teile.bogen, geraden, start)?;
            let aussen = Lage {
                y_mm: start.y_mm - system.abstand_mm,
                ..start
            };
            oval(&mut z, teile.aussenbogen, geraden, aussen)?;
        }
        Vorlage::Ausweichgleis | Vorlage::Abstellgleis => {
            let mit_ausfahrt = vorlage == Vorlage::Ausweichgleis;
            let einfahrt = z.lege(teile.weiche_links, false, 0, start)?;
            let haupt = z.reihe(teile.fuellstueck, 2, ende(&einfahrt, 1)?)?;
            let haupt = z.reihe(teile.gerade, geraden, haupt)?;
            // Seen from this side the second turnout stands the other way
            // round, so it has to be a right one.
            let weiter = if mit_ausfahrt {
                ende(&z.lege(teile.weiche_rechts, false, 1, haupt)?, 0)?
            } else {
                z.reihe(teile.statt_weiche, 1, haupt)?
            };

            let neben = ende(&z.lege(teile.gegenbogen, true, 0, ende(&einfahrt, 2)?)?, 1)?;
            let neben = z.reihe(teile.gerade, geraden, neben)?;
            if mit_ausfahrt {
                z.lege(teile.gegenbogen, true, 0, neben)?;
            } else {
                z.lege(teile.prellbock, false, 0, neben)?;
            }

            let kehre = z.reihe(teile.bogen, 6, weiter)?;
            let zurueck = z.reihe(teile.statt_weiche, 1, kehre)?;
            let zurueck = z.reihe(teile.fuellstueck, 2, zurueck)?;
            let zurueck = z.reihe(teile.gerade, geraden, zurueck)?;
            let zurueck = z.reihe(teile.statt_weiche, 1, zurueck)?;
            z.reihe(teile.bogen, 6, zurueck)?;
        }
    }
    Ok(z.zeilen)
}

fn oval(z: &mut Zeichner<'_>, bogen: &str, geraden: usize, start: Lage) -> Result<(), AppError> {
    let gerade = z.system.vorlage.gerade;
    // An oval without a straight is a circle, and that is another figure.
    let geraden = geraden.max(1);
    let lage = z.reihe(gerade, geraden, start)?;
    let lage = z.reihe(bogen, 6, lage)?;
    let lage = z.reihe(gerade, geraden, lage)?;
    z.reihe(bogen, 6, lage)?;
    Ok(())
}

impl PlanService<'_> {
    /// Lays a figure, below what is already there.
    pub fn vorlage_legen(
        &self,
        layout_id: i64,
        system: &str,
        vorlage: Vorlage,
        geraden: usize,
    ) -> Result<Vec<i64>, AppError> {
        self.sammlung_der_anlage(layout_id)?;
        let system = gleissysteme::system(system)
            .ok_or_else(|| AppError::new(&catalog::PLAN_ARTICLE_UNKNOWN))?;

        let mut start = freier_platz(&self.nur_geometrie(layout_id)?);
        let probe = zeichnung(system, vorlage, geraden, start)?;
        // The figures grow upwards from their start. Lift them down by their
        // own height, or they would cover what is there.
        let mut kasten = gleis::Ausdehnung::leer();
        for zeile in &probe {
            kasten.vereinen(gleis::ausdehnung(zeile.lage, &zeile.bauform));
        }
        start.y_mm -= kasten.oben - start.y_mm;
        start.x_mm += start.x_mm - kasten.links;

        let zeilen = zeichnung(system, vorlage, geraden, start)?;
        self.alle_einfuegen(layout_id, Planschritt::Ansetzen, &zeilen, &[])
            .map(|(stuecke, _)| stuecke)
    }

    /// Which pieces of a system lead from one open end to the other.
    ///
    /// The fewest pieces come first. An empty answer means that no four pieces
    /// do it — a flexible one still might.
    pub fn lueckenfueller(
        &self,
        layout_id: i64,
        system: &str,
        von: Endkennung,
        nach: Endkennung,
    ) -> Result<Vec<Luecke>, AppError> {
        let system = gleissysteme::system(system)
            .ok_or_else(|| AppError::new(&catalog::PLAN_ARTICLE_UNKNOWN))?;
        let alle = self.nur_geometrie(layout_id)?;
        let offene = gleis::offene_enden(&alle);
        let von = offenes_ende(&alle, &offene, von)?;
        let nach = offenes_ende(&alle, &offene, nach)?;
        Ok(fuelle(system, von.lage, nach.lage))
    }
}

const TIEFE: usize = 4;
const VORSCHLAEGE: usize = 5;

/// One way of laying a piece.
struct Wahl {
    stueck: &'static Systemstueck,
    rechts: bool,
    bauform: Bauform,
    laenge_mm: f64,
    winkel_grad: f64,
}

fn fuelle(system: &Gleissystem, von: Lage, nach: Lage) -> Vec<Luecke> {
    let mut auswahl: Vec<Wahl> = Vec::new();
    for stueck in system.stuecke {
        let seiten: &[bool] = match stueck.bauform {
            Bauform::Gerade { .. } => &[false],
            Bauform::Bogen { .. } => &[false, true],
            _ => &[],
        };
        for &rechts in seiten {
            let bauform = stueck.gelegt(rechts);
            auswahl.push(Wahl {
                stueck,
                rechts,
                laenge_mm: bauform.laenge_mm(),
                winkel_grad: match bauform {
                    Bauform::Bogen { winkel_grad, .. } => winkel_grad,
                    _ => 0.0,
                },
                bauform,
            });
        }
    }
    let laengstes = auswahl
        .iter()
        .map(|wahl| wahl.laenge_mm)
        .fold(0.0, f64::max);
    let staerkster = auswahl
        .iter()
        .map(|wahl| wahl.winkel_grad.abs())
        .fold(0.0, f64::max);

    let mut suche = Suche {
        kennung: system.kennung,
        auswahl: &auswahl,
        ziel: nach.umgekehrt(),
        laengstes,
        staerkster,
        weg: Vec::new(),
        gefunden: Vec::new(),
    };
    suche.weiter(von, TIEFE);

    let mut gefunden = suche.gefunden;
    gefunden.sort_by(|a, b| {
        a.stuecke
            .len()
            .cmp(&b.stuecke.len())
            .then(a.restluecke_mm.total_cmp(&b.restluecke_mm))
    });
    // The same pieces in another order are the same shopping list; the first
    // one found lies closest.
    let mut gesehen = std::collections::HashSet::new();
    gefunden.retain(|luecke| {
        let mut teile: Vec<(String, bool)> = luecke
            .stuecke
            .iter()
            .map(|stueck| (stueck.artikel.clone(), stueck.rechts))
            .collect();
        teile.sort();
        gesehen.insert(teile)
    });
    gefunden.truncate(VORSCHLAEGE);
    gefunden
}

struct Suche<'a> {
    kennung: &'a str,
    auswahl: &'a [Wahl],
    ziel: Lage,
    laengstes: f64,
    staerkster: f64,
    weg: Vec<usize>,
    gefunden: Vec<Luecke>,
}

impl Suche<'_> {
    fn weiter(&mut self, lage: Lage, uebrig: usize) {
        let abstand = (self.ziel.x_mm - lage.x_mm).hypot(self.ziel.y_mm - lage.y_mm);
        let versatz = {
            let grad = (self.ziel.richtung_grad - lage.richtung_grad).rem_euclid(360.0);
            grad.min(360.0 - grad)
        };
        if !self.weg.is_empty() && lage.deckt_sich(self.ziel) {
            self.gefunden.push(Luecke {
                stuecke: self
                    .weg
                    .iter()
                    .filter_map(|nummer| self.auswahl.get(*nummer))
                    .map(|wahl| Lueckenstueck {
                        artikel: format!("{}/{}", self.kennung, wahl.stueck.nummer),
                        rechts: wahl.rechts,
                    })
                    .collect(),
                restluecke_mm: abstand,
                restwinkel_grad: versatz,
            });
            return;
        }
        // What cannot be reached any more is not worth trying.
        let reichweite = uebrig as f64;
        if uebrig == 0
            || abstand > reichweite * self.laengstes + gleis::TOLERANZ_MM
            || versatz > reichweite * self.staerkster + gleis::TOLERANZ_GRAD
        {
            return;
        }
        for (nummer, wahl) in self.auswahl.iter().enumerate() {
            self.weg.push(nummer);
            self.weiter(gleis::ende(lage, &wahl.bauform), uebrig - 1);
            self.weg.pop();
        }
    }
}
