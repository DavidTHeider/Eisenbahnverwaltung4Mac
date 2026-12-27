//! What stands on a layout besides track (#593): base plates, platforms,
//! buildings, tunnels, captions.
//!
//! All of them are rectangles with a rotation and a caption. That is enough to
//! see whether the station fits next to the tracks, and it is as much as
//! somebody wants to draw before building it.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};

use super::gleis::{Ausdehnung, Bewegung, Lage};
use super::plan::{fehlschlag, pruefe_beschriftung, PlanService};
use super::plan_gedaechtnis::{merken, Planschritt};

/// One object. `id` is missing until it has been stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planobjekt {
    #[serde(default)]
    pub id: Option<i64>,
    pub art: Objektart,
    /// The centre.
    pub x_mm: f64,
    pub y_mm: f64,
    pub breite_mm: f64,
    pub tiefe_mm: f64,
    #[serde(default)]
    pub drehung_grad: f64,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Objektart {
    Platte,
    Bahnsteig,
    Gebaeude,
    Tunnel,
    Strasse,
    Flaeche,
    Text,
}

impl Objektart {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Platte => "platte",
            Self::Bahnsteig => "bahnsteig",
            Self::Gebaeude => "gebaeude",
            Self::Tunnel => "tunnel",
            Self::Strasse => "strasse",
            Self::Flaeche => "flaeche",
            Self::Text => "text",
        }
    }

    /// An unknown word becomes a plain area: a plan must open even if one line
    /// in it is newer than this version.
    fn aus(text: &str) -> Self {
        match text {
            "platte" => Self::Platte,
            "bahnsteig" => Self::Bahnsteig,
            "gebaeude" => Self::Gebaeude,
            "tunnel" => Self::Tunnel,
            "strasse" => Self::Strasse,
            "text" => Self::Text,
            _ => Self::Flaeche,
        }
    }
}

impl Planobjekt {
    /// The pose of the centre, so that an object moves like a track piece.
    #[must_use]
    pub fn lage(&self) -> Lage {
        Lage {
            x_mm: self.x_mm,
            y_mm: self.y_mm,
            richtung_grad: self.drehung_grad,
        }
    }

    #[must_use]
    pub fn bewegt(&self, bewegung: Bewegung) -> Self {
        let lage = bewegung.auf(self.lage());
        Self {
            x_mm: lage.x_mm,
            y_mm: lage.y_mm,
            drehung_grad: lage.richtung_grad,
            ..self.clone()
        }
    }

    /// The rectangle parallel to the sheet that holds all of it.
    #[must_use]
    pub fn ausdehnung(&self) -> Ausdehnung {
        let (sin, cos) = self.drehung_grad.to_radians().sin_cos();
        let halb_x = (self.breite_mm * cos.abs() + self.tiefe_mm * sin.abs()) / 2.0;
        let halb_y = (self.breite_mm * sin.abs() + self.tiefe_mm * cos.abs()) / 2.0;
        Ausdehnung {
            links: self.x_mm - halb_x,
            rechts: self.x_mm + halb_x,
            unten: self.y_mm - halb_y,
            oben: self.y_mm + halb_y,
        }
    }

    /// Whether a point lies on it.
    #[must_use]
    pub fn enthaelt(&self, x_mm: f64, y_mm: f64) -> bool {
        let (sin, cos) = (-self.drehung_grad).to_radians().sin_cos();
        let (dx, dy) = (x_mm - self.x_mm, y_mm - self.y_mm);
        (dx * cos - dy * sin).abs() <= self.breite_mm / 2.0
            && (dx * sin + dy * cos).abs() <= self.tiefe_mm / 2.0
    }
}

/// The object with a tidy caption, or why it cannot be built.
pub(crate) fn geprueft(objekt: &Planobjekt) -> Result<Planobjekt, AppError> {
    let masse_passen = [objekt.breite_mm, objekt.tiefe_mm]
        .iter()
        .all(|mass| (10.0..=50_000.0).contains(mass));
    let ort_passt = [objekt.x_mm, objekt.y_mm, objekt.drehung_grad]
        .iter()
        .all(|wert| wert.abs() <= 1_000_000.0);
    if !masse_passen || !ort_passt {
        return Err(AppError::new(&catalog::PLAN_VALUE_OUT_OF_RANGE).with_detail("plan_object"));
    }
    Ok(Planobjekt {
        text: pruefe_beschriftung(objekt.text.as_deref())?,
        drehung_grad: objekt.drehung_grad.rem_euclid(360.0),
        ..objekt.clone()
    })
}

pub(crate) fn lesen(conn: &Connection, layout_id: i64) -> Result<Vec<Planobjekt>, rusqlite::Error> {
    conn.prepare(
        "SELECT id, kind, x_mm, y_mm, width_mm, depth_mm, rotation_deg, label \
         FROM plan_objects WHERE layout_id = ?1 ORDER BY id",
    )?
    .query_map([layout_id], |row| {
        Ok(Planobjekt {
            id: Some(row.get(0)?),
            art: Objektart::aus(&row.get::<_, String>(1)?),
            x_mm: row.get(2)?,
            y_mm: row.get(3)?,
            breite_mm: row.get(4)?,
            tiefe_mm: row.get(5)?,
            drehung_grad: row.get(6)?,
            text: row.get(7)?,
        })
    })?
    .collect()
}

/// Writes an object, under its own number if it brings one along.
pub(crate) fn schreiben(
    conn: &Connection,
    layout_id: i64,
    objekt: &Planobjekt,
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO plan_objects \
         (id, layout_id, kind, x_mm, y_mm, width_mm, depth_mm, rotation_deg, label) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, x_mm = excluded.x_mm, \
            y_mm = excluded.y_mm, width_mm = excluded.width_mm, \
            depth_mm = excluded.depth_mm, rotation_deg = excluded.rotation_deg, \
            label = excluded.label \
         WHERE layout_id = excluded.layout_id",
        rusqlite::params![
            objekt.id,
            layout_id,
            objekt.art.as_str(),
            objekt.x_mm,
            objekt.y_mm,
            objekt.breite_mm,
            objekt.tiefe_mm,
            objekt.drehung_grad,
            objekt.text,
        ],
    )?;
    Ok(objekt.id.unwrap_or_else(|| conn.last_insert_rowid()))
}

/// Puts these objects in place of all others.
///
/// They keep their numbers unless another layout has taken one since — for the
/// same reason as the pieces of track.
pub(crate) fn einspielen(
    conn: &Connection,
    layout_id: i64,
    objekte: &[Planobjekt],
) -> Result<(), rusqlite::Error> {
    conn.execute("DELETE FROM plan_objects WHERE layout_id = ?1", [layout_id])?;
    let mut vergeben = conn.prepare("SELECT 1 FROM plan_objects WHERE id = ?1")?;
    let mut ohne = Vec::new();
    for objekt in objekte {
        match objekt.id {
            Some(id) if !vergeben.exists([id])? => {
                schreiben(conn, layout_id, objekt)?;
            }
            _ => ohne.push(Planobjekt {
                id: None,
                ..objekt.clone()
            }),
        }
    }
    for objekt in &ohne {
        schreiben(conn, layout_id, objekt)?;
    }
    Ok(())
}

impl PlanService<'_> {
    pub fn objekte(&self, layout_id: i64) -> Result<Vec<Planobjekt>, AppError> {
        self.datenbank()
            .with_connection(|conn| lesen(conn, layout_id))
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht laden.",
                    "The track plan could not be loaded.",
                )
            })
    }

    /// Adds an object, or changes the one with this number.
    pub fn objekt_speichern(
        &self,
        layout_id: i64,
        objekt: &Planobjekt,
    ) -> Result<Planobjekt, AppError> {
        self.sammlung_der_anlage(layout_id)?;
        let mut objekt = geprueft(objekt)?;
        let bekannt = self.objekte(layout_id)?;
        if objekt.id.is_some() && !bekannt.iter().any(|anderes| anderes.id == objekt.id) {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                .with_detail("plan_object_not_found"));
        }

        let id = self.in_einem_schritt(layout_id, Planschritt::Objekt, |tx| {
            schreiben(tx, layout_id, &objekt)
        })?;
        objekt.id = Some(id);
        Ok(objekt)
    }

    /// One change that can be undone as a whole.
    pub(crate) fn in_einem_schritt<T>(
        &self,
        layout_id: i64,
        schritt: Planschritt,
        aenderung: impl FnOnce(&Connection) -> Result<T, rusqlite::Error>,
    ) -> Result<T, AppError> {
        self.datenbank()
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                merken(&tx, layout_id, schritt)?;
                let ergebnis = aenderung(&tx)?;
                tx.commit()?;
                Ok(ergebnis)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht ändern.",
                    "The track plan could not be changed.",
                )
            })
    }
}
