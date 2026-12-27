//! Building with several pieces at once (#593).
//!
//! Everything here is one step for the undo history, however many pieces it
//! touches. Moving is always rigid: what lay together keeps lying together,
//! to the last decimal.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};

use super::gleis::{self, Bauform, Bewegung, Ende, Hoehe, Lage, Linie, Segment};
use super::gleissysteme;
use super::plan::{einfuegen, offenes_ende, Anhangzusage, Einzulegendes, Endkennung, PlanService};
use super::plan_gedaechtnis::{Planhistorie, Planschritt};
use super::plan_objekte::{schreiben, Planobjekt};

/// Where a new strand starts when nothing says otherwise: this far below what
/// is already there.
const ABSTAND_MM: f64 = 150.0;

/// Everything a drawing needs, in one answer.
#[derive(Debug, Clone, Serialize)]
pub struct Planansicht {
    pub stuecke: Vec<Ansichtsstueck>,
    pub objekte: Vec<Planobjekt>,
    pub offene_enden: Vec<Ende>,
    pub geschlossen: bool,
    pub gesamtlaenge_mm: f64,
    pub historie: Planhistorie,
}

/// One piece with its geometry worked out.
#[derive(Debug, Clone, Serialize)]
pub struct Ansichtsstueck {
    pub id: i64,
    pub lage: Lage,
    pub bauform: Bauform,
    pub hoehe: Hoehe,
    pub linien: Vec<Linie>,
    pub enden: Vec<Ende>,
    pub steigung_prozent: f64,
    pub item_id: Option<i64>,
    pub name: Option<String>,
    pub artikel: Option<String>,
    pub label: Option<String>,
}

/// A piece to be laid. With an `artikel` its shape is looked up; `links` then
/// tells which way a curve bends.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Neustueck {
    #[serde(default)]
    pub artikel: Option<String>,
    #[serde(default)]
    pub rechts: bool,
    #[serde(default)]
    pub bauform: Option<Bauform>,
    #[serde(default)]
    pub item_id: Option<i64>,
}

impl Neustueck {
    #[must_use]
    pub fn artikel(kennung: &str, rechts: bool) -> Self {
        Self {
            artikel: Some(kennung.to_owned()),
            rechts,
            bauform: None,
            item_id: None,
        }
    }

    pub(crate) fn form(&self) -> Result<Bauform, AppError> {
        if let Some(kennung) = self.artikel.as_deref() {
            return gleissysteme::stueck(kennung)
                .map(|stueck| stueck.gelegt(self.rechts))
                .ok_or_else(|| AppError::new(&catalog::PLAN_ARTICLE_UNKNOWN));
        }
        self.bauform
            .map(|bauform| gedreht(bauform, self.rechts))
            .ok_or_else(|| AppError::new(&catalog::PLAN_ARTICLE_UNKNOWN))
    }
}

/// A curve bends to the right if asked to. Everything else has its side in its
/// own dimensions.
fn gedreht(bauform: Bauform, rechts: bool) -> Bauform {
    match bauform {
        Bauform::Bogen {
            radius_mm,
            winkel_grad,
        } if rechts => Bauform::Bogen {
            radius_mm,
            winkel_grad: -winkel_grad,
        },
        andere => andere,
    }
}

/// Where new pieces go.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
pub struct Legeort {
    /// At this open end …
    #[serde(default)]
    pub an: Option<Endkennung>,
    /// … or freely here …
    #[serde(default)]
    pub lage: Option<Lage>,
    /// … with this end of the first piece. 0 unless told otherwise.
    #[serde(default)]
    pub mit_ende: u8,
}

/// A marked line of track, in the order a train would run along it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Streckenauskunft {
    pub reihenfolge: Vec<i64>,
    pub anfang: Option<Ende>,
    pub ende: Option<Ende>,
    pub laenge_mm: f64,
    pub geschlossen: bool,
}

/// One piece of a line: which end the train enters and which it leaves by.
#[derive(Debug, Clone, Copy)]
struct Wegstueck {
    id: i64,
    hinein: u8,
    hinaus: u8,
}

impl PlanService<'_> {
    pub fn ansicht(&self, layout_id: i64) -> Result<Planansicht, AppError> {
        let stuecke = self.segmente(layout_id)?;
        let segmente: Vec<Segment> = stuecke
            .iter()
            .map(|stueck| stueck.segment.clone())
            .collect();
        let offene_enden = gleis::offene_enden(&segmente);

        Ok(Planansicht {
            geschlossen: offene_enden.is_empty() && !segmente.is_empty(),
            offene_enden,
            gesamtlaenge_mm: gleis::gesamtlaenge(&segmente),
            stuecke: stuecke
                .into_iter()
                .map(|stueck| Ansichtsstueck {
                    id: stueck.segment.id,
                    linien: gleis::linien(stueck.segment.lage, &stueck.segment.bauform),
                    enden: gleis::enden(&stueck.segment),
                    steigung_prozent: steigung_prozent(&stueck.segment),
                    lage: stueck.segment.lage,
                    bauform: stueck.segment.bauform,
                    hoehe: stueck.segment.hoehe,
                    item_id: stueck.item.as_ref().map(|item| item.id),
                    name: stueck.item.map(|item| item.fields.name),
                    artikel: stueck.artikel,
                    label: stueck.label,
                })
                .collect(),
            objekte: self.objekte(layout_id)?,
            historie: self.historie(layout_id)?,
        })
    }

    /// Lays pieces one behind the other and tells their numbers.
    ///
    /// Without a place they start a new strand below the existing plan, where
    /// they are visible and in nobody's way.
    pub fn verlegen(
        &self,
        layout_id: i64,
        ort: Legeort,
        neue: &[Neustueck],
    ) -> Result<Vec<i64>, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        let alle = self.nur_geometrie(layout_id)?;

        let ziel = match (ort.an, ort.lage) {
            (Some(an), _) => {
                let ende = offenes_ende(&alle, &gleis::offene_enden(&alle), an)?;
                (ende.lage, ende.hoehe_mm)
            }
            (None, Some(lage)) => (endlich(lage)?, 0.0),
            (None, None) => (freier_platz(&alle), 0.0),
        };

        let (mut lage, hoehe) = ziel;
        let mut mit_ende = ort.mit_ende;
        let mut zeilen = Vec::with_capacity(neue.len());
        for neu in neue {
            if let Some(id) = neu.item_id {
                self.pruefe_datensatz(id, sammlung)?;
            }
            let bauform = neu.form()?;
            super::plan::pruefe_masse(&bauform)?;
            let anfang = angelegt(&bauform, mit_ende, lage)?;
            // A piece that was entered by its far end is left by its start.
            let weiter = if mit_ende == 0 {
                gleis::ende(anfang, &bauform)
            } else {
                anfang.umgekehrt()
            };
            zeilen.push(Einzulegendes {
                hoehe: Hoehe::eben(hoehe),
                artikel: neu.artikel.clone(),
                item_id: neu.item_id,
                ..Einzulegendes::neu(anfang, bauform)
            });
            lage = weiter;
            mit_ende = 0;
        }
        self.alle_einfuegen(layout_id, Planschritt::Ansetzen, &zeilen, &[])
            .map(|(stuecke, _)| stuecke)
    }

    pub(crate) fn alle_einfuegen(
        &self,
        layout_id: i64,
        schritt: Planschritt,
        stuecke: &[Einzulegendes],
        objekte: &[Planobjekt],
    ) -> Result<(Vec<i64>, Vec<i64>), AppError> {
        self.in_einem_schritt(layout_id, schritt, |tx| {
            let stuecke = stuecke
                .iter()
                .map(|zeile| einfuegen(tx, layout_id, zeile))
                .collect::<Result<_, _>>()?;
            let objekte = objekte
                .iter()
                .map(|objekt| schreiben(tx, layout_id, objekt))
                .collect::<Result<_, _>>()?;
            Ok((stuecke, objekte))
        })
    }

    /// Moves pieces and objects freely, or so that one of their ends meets
    /// another one exactly.
    ///
    /// `einrasten` names the own end and the open end it goes to. The movement
    /// is then worked out from the two ends and not from the hand that dragged.
    pub fn schieben(
        &self,
        layout_id: i64,
        stuecke: &[i64],
        objekte: &[i64],
        bewegung: Bewegung,
        einrasten: Option<(Endkennung, Endkennung)>,
    ) -> Result<(), AppError> {
        let alle = self.nur_geometrie(layout_id)?;
        let gewaehlt = gewaehlte(&alle, stuecke)?;

        let (bewegung, gehoben) = match einrasten {
            None => {
                endlich(bewegung.von)?;
                endlich(bewegung.nach)?;
                (bewegung, 0.0)
            }
            Some((eigenes, ziel)) => {
                let eigenes = gewaehlt
                    .iter()
                    .flat_map(gleis::enden)
                    .find(|ende| {
                        ende.segment_id == eigenes.segment_id && ende.nummer == eigenes.nummer
                    })
                    .ok_or_else(|| AppError::new(&catalog::PLAN_END_NOT_FOUND))?;
                // What moves away leaves ends open behind it, and those are
                // where somebody wants to put it back.
                let bleibt: Vec<Segment> = alle
                    .iter()
                    .filter(|segment| !stuecke.contains(&segment.id))
                    .cloned()
                    .collect();
                let ziel = offenes_ende(&bleibt, &gleis::offene_enden(&bleibt), ziel)?;
                (
                    Bewegung {
                        von: eigenes.lage,
                        nach: ziel.lage.umgekehrt(),
                    },
                    ziel.hoehe_mm - eigenes.hoehe_mm,
                )
            }
        };

        let gegenstaende = self.gewaehlte_objekte(layout_id, objekte)?;
        self.in_einem_schritt(layout_id, Planschritt::Verschieben, |tx| {
            for segment in &gewaehlt {
                lage_schreiben(
                    tx,
                    layout_id,
                    segment.id,
                    bewegung.auf(segment.lage),
                    segment.hoehe.angehoben(gehoben),
                )?;
            }
            for objekt in &gegenstaende {
                schreiben(tx, layout_id, &objekt.bewegt(bewegung))?;
            }
            Ok(())
        })
    }

    pub fn alle_entfernen(
        &self,
        layout_id: i64,
        stuecke: &[i64],
        objekte: &[i64],
    ) -> Result<(), AppError> {
        gewaehlte(&self.nur_geometrie(layout_id)?, stuecke)?;
        self.gewaehlte_objekte(layout_id, objekte)?;
        self.in_einem_schritt(layout_id, Planschritt::Entfernen, |tx| {
            for id in stuecke {
                tx.execute(
                    "DELETE FROM track_segments WHERE layout_id = ?1 AND id = ?2",
                    [layout_id, *id],
                )?;
            }
            for id in objekte {
                tx.execute(
                    "DELETE FROM plan_objects WHERE layout_id = ?1 AND id = ?2",
                    [layout_id, *id],
                )?;
            }
            Ok(())
        })
    }

    /// Lays a copy next to the original. Returns the new pieces and objects.
    pub fn verdoppeln(
        &self,
        layout_id: i64,
        stuecke: &[i64],
        objekte: &[i64],
    ) -> Result<(Vec<i64>, Vec<i64>), AppError> {
        let versatz = Bewegung {
            von: Lage::ursprung(),
            nach: Lage {
                x_mm: 60.0,
                y_mm: -60.0,
                richtung_grad: 0.0,
            },
        };
        let zeilen: Vec<Einzulegendes> = self
            .zeilen(layout_id, stuecke)?
            .into_iter()
            .map(|(_, zeile)| Einzulegendes {
                lage: versatz.auf(zeile.lage),
                ..zeile
            })
            .collect();
        let gegenstaende: Vec<Planobjekt> = self
            .gewaehlte_objekte(layout_id, objekte)?
            .iter()
            .map(|objekt| Planobjekt {
                id: None,
                ..objekt.bewegt(versatz)
            })
            .collect();
        self.alle_einfuegen(layout_id, Planschritt::Verdoppeln, &zeilen, &gegenstaende)
    }

    /// Mirrors pieces in place, top to bottom, around their common middle.
    ///
    /// A left turnout becomes a right one, and that is another article. If the
    /// track system has it, it is taken; a record of the collection is let go,
    /// because the piece in the box does not change.
    pub fn spiegeln(&self, layout_id: i64, stuecke: &[i64]) -> Result<(), AppError> {
        let zeilen = self.zeilen(layout_id, stuecke)?;
        // One piece alone keeps its joint, and what hangs on it comes along. A
        // bent flexible track cannot: mirrored, it lies the other way round.
        if let [(id, zeile)] = zeilen.as_slice() {
            let neu = gespiegelt(zeile, 0.0);
            let flex = matches!(neu.bauform, Bauform::Flex { radius_mm, .. } if radius_mm > 0.0);
            if !flex {
                return self
                    .einsetzen(
                        layout_id,
                        *id,
                        &neu.bauform,
                        neu.item_id,
                        neu.artikel.as_deref(),
                    )
                    .map(|_| ());
            }
        }
        let segmente: Vec<Segment> = zeilen
            .iter()
            .map(|(id, zeile)| Segment {
                id: *id,
                lage: zeile.lage,
                bauform: zeile.bauform,
                hoehe: zeile.hoehe,
            })
            .collect();
        let kasten = gleis::ausdehnung_aller(&segmente);
        if kasten.ist_leer() {
            return Ok(());
        }
        let achse = kasten.unten + kasten.oben;

        self.in_einem_schritt(layout_id, Planschritt::Spiegeln, |tx| {
            for (id, zeile) in &zeilen {
                let neu = gespiegelt(zeile, achse);
                let (kind, laenge, radius, winkel) = neu.bauform.teile();
                tx.execute(
                    "UPDATE track_segments SET kind = ?3, length_mm = ?4, radius_mm = ?5, \
                     angle_deg = ?6, item_id = ?7, article = ?8 \
                     WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![
                        layout_id,
                        id,
                        kind,
                        laenge,
                        radius,
                        winkel,
                        neu.item_id,
                        neu.artikel
                    ],
                )?;
                lage_schreiben(tx, layout_id, *id, neu.lage, neu.hoehe)?;
            }
            Ok(())
        })
    }

    /// Puts another piece in the place of this one. What hangs on it moves along;
    /// the answer says how many pieces that were.
    pub fn austauschen(
        &self,
        layout_id: i64,
        segment_id: i64,
        neu: &Neustueck,
    ) -> Result<usize, AppError> {
        self.einsetzen(
            layout_id,
            segment_id,
            &neu.form()?,
            neu.item_id,
            neu.artikel.as_deref(),
        )
    }

    fn einsetzen(
        &self,
        layout_id: i64,
        segment_id: i64,
        bauform: &Bauform,
        item_id: Option<i64>,
        artikel: Option<&str>,
    ) -> Result<usize, AppError> {
        let anhang = self.anhang(layout_id, segment_id)?.segmente;
        self.umbauen_in(
            layout_id,
            segment_id,
            bauform,
            item_id,
            artikel,
            &Anhangzusage::Genau(anhang),
        )
        .map(|bericht| bericht.mitgegangen)
    }

    /// Holds a piece where it is joined and turns its next end there.
    ///
    /// A turnout can be built in by any of its ends; this goes through them.
    pub fn wenden(&self, layout_id: i64, segment_id: i64) -> Result<(), AppError> {
        let alle = self.nur_geometrie(layout_id)?;
        let stueck = gewaehlte(&alle, &[segment_id])?
            .pop()
            .ok_or_else(|| AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND))?;
        let belegt: Vec<u8> = gleis::anschluesse(&alle)
            .into_iter()
            .flat_map(|(eins, zwei)| [eins, zwei])
            .filter(|ende| ende.segment_id == segment_id)
            .map(|ende| ende.nummer)
            .collect();
        let enden = gleis::enden(&stueck);
        let besetzt: Vec<Ende> = enden
            .iter()
            .filter(|ende| belegt.contains(&ende.nummer))
            .copied()
            .collect();
        let Some(jetzt) = besetzt.first().or(enden.first()).copied() else {
            return Err(AppError::new(&catalog::PLAN_END_NOT_FOUND));
        };
        // The next end that can take this place, with every neighbour still met.
        let naechste = enden
            .iter()
            .cycle()
            .skip_while(|ende| ende.nummer != jetzt.nummer)
            .skip(1)
            .take(enden.len().saturating_sub(1));
        let gewendet = naechste
            .map(|ende| {
                let bewegung = Bewegung {
                    von: ende.lage,
                    nach: jetzt.lage,
                };
                let hoehe = if besetzt.len() > 1 {
                    // Turned round between two neighbours, the ramp has to keep
                    // rising the same way.
                    Hoehe {
                        anfang_mm: stueck.hoehe.ende_mm,
                        ende_mm: stueck.hoehe.anfang_mm,
                    }
                } else {
                    stueck.hoehe.angehoben(jetzt.hoehe_mm - ende.hoehe_mm)
                };
                Segment {
                    lage: bewegung.auf(stueck.lage),
                    hoehe,
                    ..stueck.clone()
                }
            })
            .find(|gewendet| {
                let neue = gleis::enden(gewendet);
                besetzt
                    .iter()
                    .all(|platz| neue.iter().any(|ende| ende.lage.deckt_sich(platz.lage)))
            })
            .ok_or_else(|| AppError::new(&catalog::PLAN_TURN_FIXED))?;
        self.in_einem_schritt(layout_id, Planschritt::Drehen, |tx| {
            lage_schreiben(tx, layout_id, segment_id, gewendet.lage, gewendet.hoehe)
        })
    }

    /// The line the marked pieces form, if they form one.
    pub fn strecke(
        &self,
        layout_id: i64,
        stuecke: &[i64],
    ) -> Result<Option<Streckenauskunft>, AppError> {
        let gewaehlt = gewaehlte(&self.nur_geometrie(layout_id)?, stuecke)?;
        Ok(weg(&gewaehlt).map(|(schritte, geschlossen)| {
            let ende_von = |id: i64, nummer: u8| {
                gewaehlt
                    .iter()
                    .find(|segment| segment.id == id)
                    .and_then(|segment| {
                        gleis::enden(segment)
                            .into_iter()
                            .find(|ende| ende.nummer == nummer)
                    })
            };
            Streckenauskunft {
                anfang: schritte.first().and_then(|s| ende_von(s.id, s.hinein)),
                ende: schritte.last().and_then(|s| ende_von(s.id, s.hinaus)),
                reihenfolge: schritte.iter().map(|schritt| schritt.id).collect(),
                laenge_mm: gewaehlt
                    .iter()
                    .map(|segment| segment.bauform.stammlaenge_mm())
                    .sum(),
                geschlossen,
            }
        }))
    }

    /// Gives the marked pieces a height: one and the same, or rising evenly
    /// from the start of the line to its end.
    pub fn hoehen_setzen(
        &self,
        layout_id: i64,
        stuecke: &[i64],
        von_mm: f64,
        bis_mm: f64,
    ) -> Result<(), AppError> {
        super::plan::pruefe_hoehe(&[von_mm, bis_mm])?;
        let gewaehlt = gewaehlte(&self.nur_geometrie(layout_id)?, stuecke)?;

        let neue: Vec<(Segment, Hoehe)> = if (von_mm - bis_mm).abs() < f64::EPSILON {
            gewaehlt
                .into_iter()
                .map(|segment| (segment, Hoehe::eben(von_mm)))
                .collect()
        } else {
            let (schritte, _) =
                weg(&gewaehlt).ok_or_else(|| AppError::new(&catalog::PLAN_NO_PATH))?;
            let gesamt: f64 = gewaehlt
                .iter()
                .map(|segment| segment.bauform.stammlaenge_mm())
                .sum();
            let mut bisher = 0.0;
            let bei = |weg_mm: f64| {
                if gesamt > 0.0 {
                    von_mm + (bis_mm - von_mm) * weg_mm / gesamt
                } else {
                    von_mm
                }
            };
            let mut raus = Vec::with_capacity(schritte.len());
            for schritt in schritte {
                let Some(segment) = gewaehlt.iter().find(|segment| segment.id == schritt.id) else {
                    continue;
                };
                let hinein = bei(bisher);
                bisher += segment.bauform.stammlaenge_mm();
                let hinaus = bei(bisher);
                // Laid against the direction of travel, the piece starts where
                // the train leaves it.
                let hoehe = if schritt.hinein == 0 {
                    Hoehe {
                        anfang_mm: hinein,
                        ende_mm: hinaus,
                    }
                } else {
                    Hoehe {
                        anfang_mm: hinaus,
                        ende_mm: hinein,
                    }
                };
                raus.push((segment.clone(), hoehe));
            }
            raus
        };

        self.in_einem_schritt(layout_id, Planschritt::Hoehe, |tx| {
            for (segment, hoehe) in &neue {
                lage_schreiben(tx, layout_id, segment.id, segment.lage, *hoehe)?;
            }
            Ok(())
        })
    }

    fn gewaehlte_objekte(
        &self,
        layout_id: i64,
        gesucht: &[i64],
    ) -> Result<Vec<Planobjekt>, AppError> {
        let alle = self.objekte(layout_id)?;
        gesucht
            .iter()
            .map(|id| {
                alle.iter()
                    .find(|objekt| objekt.id == Some(*id))
                    .cloned()
                    .ok_or_else(|| {
                        AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                            .with_detail(format!("plan_object_not_found id={id}"))
                    })
            })
            .collect()
    }

    fn zeilen(
        &self,
        layout_id: i64,
        gesucht: &[i64],
    ) -> Result<Vec<(i64, Einzulegendes)>, AppError> {
        let alle = self.rohe_segmente(layout_id)?;
        gesucht
            .iter()
            .map(|id| {
                alle.iter()
                    .find(|zeile| zeile.segment.id == *id)
                    .map(|zeile| {
                        (
                            *id,
                            Einzulegendes {
                                lage: zeile.segment.lage,
                                bauform: zeile.segment.bauform,
                                hoehe: zeile.segment.hoehe,
                                artikel: zeile.artikel.clone(),
                                item_id: zeile.item_id,
                                label: zeile.label.clone(),
                            },
                        )
                    })
                    .ok_or_else(|| nicht_da(*id))
            })
            .collect()
    }
}

fn nicht_da(id: i64) -> AppError {
    AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
        .with_detail(format!("plan_segment_not_found id={id}"))
}

/// The marked pieces, in the order in which they were laid.
///
/// Not in the order in which they were marked: which end of a ramp is its start
/// must not depend on where somebody clicked first.
fn gewaehlte(alle: &[Segment], gesucht: &[i64]) -> Result<Vec<Segment>, AppError> {
    let gesucht: BTreeSet<i64> = gesucht.iter().copied().collect();
    gesucht
        .into_iter()
        .map(|id| {
            alle.iter()
                .find(|segment| segment.id == id)
                .cloned()
                .ok_or_else(|| nicht_da(id))
        })
        .collect()
}

pub(crate) fn endlich(lage: Lage) -> Result<Lage, AppError> {
    // A kilometre in either direction: far beyond any layout, and still small
    // enough that no rounding shows.
    let passt = [lage.x_mm, lage.y_mm, lage.richtung_grad]
        .iter()
        .all(|wert| wert.abs() <= 1_000_000.0);
    if passt {
        Ok(lage)
    } else {
        Err(AppError::new(&catalog::PLAN_VALUE_OUT_OF_RANGE).with_detail("plan_position"))
    }
}

pub(crate) fn freier_platz(alle: &[Segment]) -> Lage {
    let kasten = gleis::ausdehnung_aller(alle);
    if kasten.ist_leer() {
        return Lage::ursprung();
    }
    Lage {
        x_mm: kasten.links,
        y_mm: kasten.unten - ABSTAND_MM,
        richtung_grad: 0.0,
    }
}

/// The pose a piece needs for one of its ends to meet an end pointing there.
pub(crate) fn angelegt(bauform: &Bauform, mit_ende: u8, ziel: Lage) -> Result<Lage, AppError> {
    let eigenes = gleis::endlage(Lage::ursprung(), bauform, mit_ende)
        .ok_or_else(|| AppError::new(&catalog::PLAN_END_NOT_FOUND))?;
    Ok(Bewegung {
        von: eigenes,
        nach: ziel.umgekehrt(),
    }
    .auf(Lage::ursprung()))
}

fn lage_schreiben(
    conn: &rusqlite::Connection,
    layout_id: i64,
    id: i64,
    lage: Lage,
    hoehe: Hoehe,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE track_segments SET x_mm = ?3, y_mm = ?4, heading_deg = ?5, \
         height_start_mm = ?6, height_end_mm = ?7 WHERE layout_id = ?1 AND id = ?2",
        rusqlite::params![
            layout_id,
            id,
            lage.x_mm,
            lage.y_mm,
            lage.richtung_grad,
            hoehe.anfang_mm,
            hoehe.ende_mm
        ],
    )?;
    Ok(())
}

pub(crate) fn steigung_prozent(segment: &Segment) -> f64 {
    let laenge = segment.bauform.stammlaenge_mm();
    if laenge > 0.0 {
        (segment.hoehe.ende_mm - segment.hoehe.anfang_mm) / laenge * 100.0
    } else {
        0.0
    }
}

/// The mirror image across the horizontal line `y = achse / 2`.
fn gespiegelt(zeile: &Einzulegendes, achse: f64) -> Einzulegendes {
    let gespiegelte_lage = |lage: Lage| Lage {
        x_mm: lage.x_mm,
        y_mm: achse - lage.y_mm,
        richtung_grad: (-lage.richtung_grad).rem_euclid(360.0),
    };

    // A flexible piece only ever bends to the left. Its mirror image is the
    // same piece laid from the other end.
    if let Bauform::Flex { radius_mm, .. } = zeile.bauform {
        if radius_mm > 0.0 {
            let ende = gleis::ende(zeile.lage, &zeile.bauform);
            return Einzulegendes {
                lage: gespiegelte_lage(ende).umgekehrt(),
                hoehe: Hoehe {
                    anfang_mm: zeile.hoehe.ende_mm,
                    ende_mm: zeile.hoehe.anfang_mm,
                },
                ..zeile.clone()
            };
        }
    }

    let mut bauform = zeile.bauform;
    let hat_seite = match &mut bauform {
        Bauform::Weiche { winkel_grad, .. } | Bauform::Bogenweiche { winkel_grad, .. } => {
            *winkel_grad = -*winkel_grad;
            true
        }
        Bauform::Bogen { winkel_grad, .. }
        | Bauform::Kreuzung { winkel_grad, .. }
        | Bauform::Kreuzungsweiche { winkel_grad, .. } => {
            *winkel_grad = -*winkel_grad;
            false
        }
        _ => false,
    };
    Einzulegendes {
        lage: gespiegelte_lage(zeile.lage),
        bauform,
        artikel: zeile
            .artikel
            .as_deref()
            .and_then(|artikel| gleissysteme::spiegelbild(artikel).or(Some(artikel.to_owned()))),
        item_id: zeile.item_id.filter(|_| !hat_seite),
        ..zeile.clone()
    }
}

/// The order in which a train runs over all pieces, or `None` if they do not
/// form a single line. The flag tells that the line ends where it began.
fn weg(stuecke: &[Segment]) -> Option<(Vec<Wegstueck>, bool)> {
    let paare = gleis::anschluesse(stuecke);
    let nachbarn = |id: i64| -> Vec<(u8, Endkennung)> {
        paare
            .iter()
            .flat_map(|(eins, zwei)| [(eins, zwei), (zwei, eins)])
            .filter(|(eigenes, _)| eigenes.segment_id == id)
            .map(|(eigenes, anderes)| {
                (
                    eigenes.nummer,
                    Endkennung {
                        segment_id: anderes.segment_id,
                        nummer: anderes.nummer,
                    },
                )
            })
            .collect()
    };
    if stuecke.iter().any(|segment| nachbarn(segment.id).len() > 2) {
        return None;
    }

    // A line starts at a piece with one neighbour; the first one laid, so that
    // "start" means where building began. A circle is cut open there.
    let rand = stuecke
        .iter()
        .find(|segment| nachbarn(segment.id).len() < 2);
    let geschlossen = rand.is_none();
    let erstes = rand.or_else(|| stuecke.first())?;
    let gegenueber = |id: i64, belegt: u8| -> u8 {
        let buffer = stuecke
            .iter()
            .any(|segment| segment.id == id && segment.bauform.schliesst_ab());
        match belegt {
            0 if buffer => 0,
            0 => 1,
            _ => 0,
        }
    };

    let mut raus = Vec::with_capacity(stuecke.len());
    let mut jetzt = erstes.id;
    let mut hinein = match (geschlossen, nachbarn(jetzt).first()) {
        (false, Some((belegt, _))) => gegenueber(jetzt, *belegt),
        _ => 0,
    };
    loop {
        let weiter = nachbarn(jetzt)
            .into_iter()
            .find(|(eigenes, _)| *eigenes != hinein);
        raus.push(Wegstueck {
            id: jetzt,
            hinein,
            hinaus: weiter.map_or_else(|| gegenueber(jetzt, hinein), |(eigenes, _)| eigenes),
        });
        match weiter {
            Some((_, naechstes)) if naechstes.segment_id != erstes.id => {
                jetzt = naechstes.segment_id;
                hinein = naechstes.nummer;
            }
            _ => break,
        }
        if raus.len() > stuecke.len() {
            return None;
        }
    }
    (raus.len() == stuecke.len()).then_some((raus, geschlossen))
}
