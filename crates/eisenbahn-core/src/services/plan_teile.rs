//! What a plan needs, what is there and what has to be bought (#593).
//!
//! A piece in the plan is either tied to a record of the collection, or it is a
//! piece of a track system, or it only has dimensions. A record of the same
//! manufacturer with the same article number *is* that piece of the track
//! system, so both are counted in one row — nobody wants to link two hundred
//! pieces by hand to learn that three curves are missing.

use std::collections::{BTreeMap, HashMap};

use rusqlite::Connection;
use serde::Serialize;

use crate::error::{catalog, AppError};

use super::gleis::{self, Bauform, Lage, Linie};
use super::gleissysteme::{self, Gleissystem, Systemstueck};
use super::item::{self, Area, ItemFields};
use super::layout::Rolle;
use super::plan::{fehlschlag, PlanService, Uebernahme, Uebernahmebericht};

/// One kind of piece, and how many of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Teilezeile {
    pub artikel: Option<String>,
    pub item_id: Option<i64>,
    pub hersteller: Option<String>,
    pub nummer: Option<String>,
    pub name: String,
    pub bauform: Bauform,
    pub gebraucht: i64,
    pub vorhanden: i64,
    pub fehlt: i64,
    /// What one of them cost, if the collection knows.
    pub preis: Option<f64>,
    pub auf_suchliste: bool,
    /// Every record that counts as this piece, and those that only wish for it.
    #[serde(skip)]
    datensaetze: Vec<i64>,
    #[serde(skip)]
    wuensche: Vec<i64>,
}

/// What putting the missing pieces on the wish list did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Wunschbericht {
    pub angelegt: usize,
    /// Already there, and left exactly as they were.
    pub schon_da: usize,
    /// Without an article there is nothing to look for in a shop.
    pub ohne_artikel: usize,
}

/// A record that carries an article number.
struct Bekanntes {
    id: i64,
    area: String,
    preis: Option<f64>,
}

/// Manufacturer and number as they are compared: spaces and case do not count.
type Schluessel = (String, String);

fn schluessel(hersteller: &str, nummer: &str) -> Schluessel {
    let nummer = nummer.split_whitespace().collect::<String>().to_lowercase();
    let hersteller = hersteller.trim().to_lowercase();
    // The same company writes both on the box.
    let hersteller = if hersteller == "minitrix" {
        "trix".to_owned()
    } else {
        hersteller
    };
    (hersteller, nummer)
}

fn schluessel_von(artikel: &str) -> Option<Schluessel> {
    gleissysteme::nachschlagen(artikel)
        .map(|(system, stueck)| schluessel(system.hersteller, stueck.nummer))
}

/// How a piece is called in a record.
#[must_use]
pub fn gleisname(bauform: &Bauform) -> String {
    let zahl = |wert: f64| {
        let text = format!("{:.2}", wert.abs());
        text.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    };
    let seite = |winkel: f64| if winkel < 0.0 { "rechts" } else { "links" };
    match *bauform {
        Bauform::Gerade { laenge_mm } => format!("Gerades Gleis {} mm", zahl(laenge_mm)),
        Bauform::Bogen {
            radius_mm,
            winkel_grad,
        } => format!(
            "Gebogenes Gleis R {} mm, {}°",
            zahl(radius_mm),
            zahl(winkel_grad)
        ),
        Bauform::Weiche { winkel_grad, .. } => {
            format!("Weiche {} {}°", seite(winkel_grad), zahl(winkel_grad))
        }
        Bauform::Bogenweiche { winkel_grad, .. } => format!("Bogenweiche {}", seite(winkel_grad)),
        Bauform::Dreiwegweiche { winkel_grad, .. } => {
            format!("Dreiwegweiche {}°", zahl(winkel_grad))
        }
        Bauform::Kreuzung { winkel_grad, .. } => format!("Kreuzung {}°", zahl(winkel_grad)),
        Bauform::Kreuzungsweiche { winkel_grad, .. } => {
            format!("Doppelkreuzungsweiche {}°", zahl(winkel_grad))
        }
        Bauform::Prellbock => "Prellbock".to_owned(),
        Bauform::Flex { laenge_mm, .. } => format!("Flexgleis {} mm", zahl(laenge_mm)),
    }
}

/// The word of the catalogue `track_kinds` for a shape.
#[must_use]
pub fn bauart(bauform: &Bauform) -> &'static str {
    match *bauform {
        Bauform::Gerade { .. } => "Gerade",
        Bauform::Bogen { .. } => "Bogen",
        Bauform::Weiche { winkel_grad, .. } if winkel_grad < 0.0 => "Weiche rechts",
        Bauform::Weiche { .. } => "Weiche links",
        Bauform::Bogenweiche { winkel_grad, .. } if winkel_grad < 0.0 => "Bogenweiche rechts",
        Bauform::Bogenweiche { .. } => "Bogenweiche links",
        Bauform::Dreiwegweiche { .. } => "Dreiwegweiche",
        Bauform::Kreuzung { .. } => "Kreuzung",
        Bauform::Kreuzungsweiche { .. } => "Doppelkreuzungsweiche",
        Bauform::Prellbock => "Prellbock",
        Bauform::Flex { .. } => "Flexgleis",
    }
}

/// The other way round: what a record describes, if its dimensions suffice.
#[must_use]
pub fn form_aus_feldern(felder: &ItemFields) -> Option<Bauform> {
    let laenge_mm = felder.track_length_mm.filter(|mass| *mass > 0.0);
    let radius_mm = felder.track_radius_mm.filter(|mass| *mass > 0.0);
    let winkel = felder
        .track_angle_deg
        .map(f64::abs)
        .filter(|grad| *grad > 0.0);
    let art = felder.track_kind.as_deref()?.trim().to_lowercase();
    let winkel_grad = if art.ends_with("rechts") {
        winkel.map(|grad| -grad)
    } else {
        winkel
    };
    let art = art
        .trim_end_matches("links")
        .trim_end_matches("rechts")
        .trim();
    Some(match art {
        "gerade" => Bauform::Gerade {
            laenge_mm: laenge_mm?,
        },
        "bogen" => Bauform::Bogen {
            radius_mm: radius_mm?,
            winkel_grad: winkel_grad?,
        },
        "weiche" => Bauform::Weiche {
            laenge_mm: laenge_mm?,
            radius_mm: radius_mm?,
            winkel_grad: winkel_grad?,
        },
        "bogenweiche" => Bauform::Bogenweiche {
            laenge_mm: laenge_mm?,
            radius_mm: radius_mm?,
            winkel_grad: winkel_grad?,
        },
        "dreiwegweiche" => Bauform::Dreiwegweiche {
            laenge_mm: laenge_mm?,
            radius_mm: radius_mm?,
            winkel_grad: winkel_grad?,
        },
        "kreuzung" => Bauform::Kreuzung {
            laenge_mm: laenge_mm?,
            winkel_grad: winkel_grad.unwrap_or_default(),
        },
        "doppelkreuzungsweiche" => Bauform::Kreuzungsweiche {
            laenge_mm: laenge_mm?,
            winkel_grad: winkel_grad?,
        },
        "prellbock" => Bauform::Prellbock,
        "flexgleis" => Bauform::Flex {
            laenge_mm: laenge_mm?,
            radius_mm: radius_mm.unwrap_or_default(),
        },
        _ => return None,
    })
}

/// A track piece of the collection, ready to be laid.
#[derive(Debug, Clone, Serialize)]
pub struct Sammlungsgleis {
    pub item_id: i64,
    pub name: String,
    pub hersteller: Option<String>,
    pub nummer: Option<String>,
    pub bauform: Bauform,
    pub linien: Vec<Linie>,
    pub enden: Vec<(u8, Lage)>,
}

/// The record a library piece becomes.
fn felder(system: &Gleissystem, stueck: &Systemstueck) -> ItemFields {
    let (_, laenge, radius, winkel) = stueck.bauform.teile();
    ItemFields {
        name: gleisname(&stueck.bauform),
        manufacturer: Some(system.hersteller.to_owned()),
        article_number: Some(stueck.nummer.to_owned()),
        series: Some(system.name.to_owned()),
        scale: Some(system.spurweite.to_owned()),
        category: Some("Zubehör".to_owned()),
        track_kind: Some(bauart(&stueck.bauform).to_owned()),
        track_length_mm: laenge,
        track_radius_mm: radius,
        track_angle_deg: winkel,
        ..ItemFields::default()
    }
}

/// Every record of a collection that could be a track piece by its number.
fn bekannte(
    conn: &Connection,
    sammlung: i64,
) -> Result<HashMap<Schluessel, Vec<Bekanntes>>, rusqlite::Error> {
    let mut raus: HashMap<Schluessel, Vec<Bekanntes>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT id, area, manufacturer, article_number, purchase_price FROM items \
         WHERE collection_id = ?1 AND deleted_at IS NULL \
           AND manufacturer IS NOT NULL AND article_number IS NOT NULL ORDER BY id",
    )?;
    let mut zeilen = stmt.query([sammlung])?;
    while let Some(row) = zeilen.next()? {
        let hersteller: String = row.get(2)?;
        let nummer: String = row.get(3)?;
        raus.entry(schluessel(&hersteller, &nummer))
            .or_default()
            .push(Bekanntes {
                id: row.get(0)?,
                area: row.get(1)?,
                preis: row.get(4)?,
            });
    }
    Ok(raus)
}

/// What two pieces have to share to stand in one row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Art {
    Nummer(Schluessel),
    Datensatz(i64),
    Masse(String),
}

impl PlanService<'_> {
    /// The parts list: every kind of piece once, the missing ones first.
    pub fn teileliste(&self, layout_id: i64) -> Result<Vec<Teilezeile>, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        let stuecke = self.segmente(layout_id)?;
        let bestand = self.bestand_je_artikel(layout_id)?;
        let bekannt = self
            .datenbank()
            .with_connection(|conn| bekannte(conn, sammlung))
            .map_err(|fehler| nicht_gelesen(&fehler))?;

        let mut zeilen: BTreeMap<Art, (Teilezeile, Vec<i64>)> = BTreeMap::new();
        for stueck in stuecke {
            let aus_system = stueck.artikel.as_deref().and_then(schluessel_von);
            let aus_datensatz = stueck.item.as_ref().and_then(|item| {
                Some(schluessel(
                    item.fields.manufacturer.as_deref()?,
                    item.fields.article_number.as_deref()?,
                ))
            });
            let item_id = stueck.item.as_ref().map(|item| item.id);
            let art = match (aus_system.or(aus_datensatz), item_id) {
                (Some(nummer), _) => Art::Nummer(nummer),
                (None, Some(id)) => Art::Datensatz(id),
                // Left and right are the same piece in the box.
                (None, None) => Art::Masse(gleisname(&stueck.segment.bauform)),
            };

            let (zeile, datensaetze) = zeilen.entry(art).or_insert_with(|| {
                let katalog = stueck
                    .artikel
                    .as_deref()
                    .and_then(gleissysteme::nachschlagen);
                let felder = stueck.item.as_ref().map(|item| &item.fields);
                (
                    Teilezeile {
                        artikel: stueck.artikel.clone(),
                        item_id,
                        hersteller: felder
                            .and_then(|felder| felder.manufacturer.clone())
                            .or(katalog.map(|(system, _)| system.hersteller.to_owned())),
                        nummer: felder
                            .and_then(|felder| felder.article_number.clone())
                            .or(katalog.map(|(_, teil)| teil.nummer.to_owned())),
                        name: felder.map_or_else(
                            || gleisname(&stueck.segment.bauform),
                            |felder| felder.name.clone(),
                        ),
                        bauform: stueck.segment.bauform,
                        gebraucht: 0,
                        vorhanden: 0,
                        fehlt: 0,
                        preis: felder.and_then(|felder| felder.purchase_price),
                        auf_suchliste: false,
                        datensaetze: Vec::new(),
                        wuensche: Vec::new(),
                    },
                    Vec::new(),
                )
            });
            zeile.gebraucht += 1;
            zeile.artikel = zeile.artikel.take().or(stueck.artikel);
            datensaetze.extend(item_id);
        }

        let mut raus: Vec<Teilezeile> = zeilen
            .into_iter()
            .map(|(art, (mut zeile, mut datensaetze))| {
                if let Art::Nummer(nummer) = &art {
                    for eintrag in bekannt.get(nummer).into_iter().flatten() {
                        if eintrag.area == Area::Suchliste.as_str() {
                            zeile.auf_suchliste = true;
                            zeile.wuensche.push(eintrag.id);
                        } else {
                            // One that was sold still tells the price.
                            if eintrag.area == Area::Sammlung.as_str() {
                                datensaetze.push(eintrag.id);
                            }
                            zeile.preis = zeile.preis.or(eintrag.preis);
                        }
                    }
                }
                datensaetze.sort_unstable();
                datensaetze.dedup();
                zeile.item_id = zeile.item_id.or(datensaetze.first().copied());
                zeile.vorhanden = datensaetze.iter().filter_map(|id| bestand.get(id)).sum();
                zeile.fehlt = (zeile.gebraucht - zeile.vorhanden).max(0);
                zeile.datensaetze = datensaetze;
                zeile
            })
            .collect();
        raus.sort_by(|a, b| {
            (a.fehlt == 0, &a.hersteller, &a.nummer, &a.name).cmp(&(
                b.fehlt == 0,
                &b.hersteller,
                &b.nummer,
                &b.name,
            ))
        });
        Ok(raus)
    }

    /// The track pieces of the collection whose dimensions are known.
    pub fn sammlungsgleise(&self, layout_id: i64) -> Result<Vec<Sammlungsgleis>, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        let ids: Vec<i64> = self
            .datenbank()
            .with_connection(|conn| {
                conn.prepare(
                    "SELECT id FROM items WHERE collection_id = ?1 AND area = ?2 \
                     AND deleted_at IS NULL AND track_kind IS NOT NULL \
                     ORDER BY name COLLATE NOCASE, id",
                )?
                .query_map(
                    rusqlite::params![sammlung, Area::Sammlung.as_str()],
                    |row| row.get(0),
                )?
                .collect()
            })
            .map_err(|fehler| nicht_gelesen(&fehler))?;
        let dienst = item::ItemService::new(self.datenbank());
        let mut raus = Vec::new();
        for id in ids {
            let felder = dienst.get(id)?.fields;
            let Some(bauform) = form_aus_feldern(&felder) else {
                continue;
            };
            raus.push(Sammlungsgleis {
                item_id: id,
                name: felder.name,
                hersteller: felder.manufacturer,
                nummer: felder.article_number,
                bauform,
                linien: gleis::linien(Lage::ursprung(), &bauform),
                enden: gleis::enden_von(Lage::ursprung(), &bauform),
            });
        }
        Ok(raus)
    }

    /// Notes how many of a piece are there for this layout.
    ///
    /// A piece of a track system the collection does not have yet gets a record:
    /// saying "I have twelve of these" is all somebody should have to do.
    pub fn bestand_setzen(
        &self,
        layout_id: i64,
        artikel: Option<&str>,
        item_id: Option<i64>,
        menge: i64,
    ) -> Result<(), AppError> {
        if menge < 0 {
            return Err(AppError::new(&catalog::LAYOUT_QUANTITY_INVALID)
                .with_detail(format!("layout_quantity_invalid menge={menge}")));
        }
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        if let Some(id) = item_id {
            self.pruefe_datensatz(id, sammlung)?;
        }
        let katalog = artikel.and_then(gleissysteme::nachschlagen);
        if item_id.is_none() && katalog.is_none() {
            return Err(AppError::new(&catalog::PLAN_ARTICLE_UNKNOWN));
        }
        let neue_felder = katalog
            .map(|(system, stueck)| felder(system, stueck).normalised())
            .transpose()?;

        self.datenbank()
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                let nummer = artikel.and_then(schluessel_von);
                let mut datensaetze: Vec<i64> = match nummer {
                    Some(nummer) => bekannte(&tx, sammlung)?
                        .remove(&nummer)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|eintrag| eintrag.area == Area::Sammlung.as_str())
                        .map(|eintrag| eintrag.id)
                        .collect(),
                    None => Vec::new(),
                };
                if let Some(id) = item_id {
                    datensaetze.retain(|anderer| *anderer != id);
                    datensaetze.insert(0, id);
                }
                if datensaetze.is_empty() && menge > 0 {
                    if let Some(felder) = &neue_felder {
                        datensaetze.push(item::insert(&tx, sammlung, Area::Sammlung, felder)?);
                    }
                }

                // What is built in stays built in as far as the number reaches;
                // the rest lies in the box.
                let mut uebrig = menge;
                for id in &datensaetze {
                    let verbaut: i64 = tx.query_row(
                        "SELECT coalesce(sum(quantity), 0) FROM layout_items \
                         WHERE layout_id = ?1 AND item_id = ?2 AND role = 'verbaut'",
                        [layout_id, *id],
                        |row| row.get(0),
                    )?;
                    let bleibt = verbaut.min(uebrig);
                    rolle_setzen(&tx, layout_id, *id, Rolle::Verbaut, bleibt)?;
                    uebrig -= bleibt;
                }
                for (stelle, id) in datensaetze.iter().enumerate() {
                    let hier = if stelle == 0 { uebrig } else { 0 };
                    rolle_setzen(&tx, layout_id, *id, Rolle::Vorgesehen, hier)?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Bestand ließ sich nicht fortschreiben.",
                    "The stock could not be updated.",
                )
            })?;
        tracing::info!(layout_id, menge, "Gleisbestand gesetzt");
        Ok(())
    }

    /// Writes the plan into the stock of the layout.
    ///
    /// Set and not added: doing it twice must not make six out of three. And
    /// only what the plan knows — an engine belongs to the layout and lies in no
    /// track plan; a button called "take over from the plan" must not lose it.
    pub fn uebernehmen(
        &self,
        layout_id: i64,
        wie: Uebernahme,
    ) -> Result<Uebernahmebericht, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        let mut zeilen = Vec::new();
        for zeile in self.teileliste(layout_id)? {
            let neu = zeile
                .artikel
                .as_deref()
                .and_then(gleissysteme::nachschlagen)
                .map(|(system, stueck)| felder(system, stueck).normalised())
                .transpose()?;
            if neu.is_some() || !zeile.datensaetze.is_empty() {
                zeilen.push((zeile, neu));
            }
        }

        self.datenbank()
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (zeile, neu) in &zeilen {
                    match wie {
                        Uebernahme::AlsVerbaut => {
                            als_verbaut(&tx, layout_id, sammlung, zeile, neu.as_ref())?;
                        }
                        Uebernahme::AlsVorgesehen => {
                            als_geplant(&tx, layout_id, sammlung, zeile, neu.as_ref())?;
                        }
                    }
                }
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Bestand ließ sich nicht fortschreiben.",
                    "The stock could not be updated.",
                )
            })?;
        let geaendert = zeilen.len();
        tracing::info!(layout_id, geaendert, "Bestand aus dem Plan fortgeschrieben");
        Ok(Uebernahmebericht { geaendert })
    }

    /// Puts what is missing on the wish list. What is already there is not
    /// touched: somebody may have noted a price or a shop.
    pub fn wuenschen(&self, layout_id: i64) -> Result<Wunschbericht, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        let anlage = super::layout::LayoutService::new(self.datenbank()).get(layout_id)?;
        let mut bericht = Wunschbericht {
            angelegt: 0,
            schon_da: 0,
            ohne_artikel: 0,
        };
        let mut neue = Vec::new();
        for zeile in self.teileliste(layout_id)? {
            if zeile.fehlt == 0 {
                continue;
            }
            if zeile.auf_suchliste {
                bericht.schon_da += 1;
                continue;
            }
            let katalog = zeile
                .artikel
                .as_deref()
                .and_then(gleissysteme::nachschlagen)
                .map(|(system, stueck)| felder(system, stueck));
            let vorlage = match (katalog, zeile.item_id) {
                (Some(felder), _) => felder,
                (None, Some(id)) => {
                    let da = item::ItemService::new(self.datenbank()).get(id)?.fields;
                    ItemFields {
                        name: da.name,
                        manufacturer: da.manufacturer,
                        article_number: da.article_number,
                        series: da.series,
                        scale: da.scale,
                        category: da.category,
                        track_kind: da.track_kind,
                        track_length_mm: da.track_length_mm,
                        track_radius_mm: da.track_radius_mm,
                        track_angle_deg: da.track_angle_deg,
                        ..ItemFields::default()
                    }
                }
                (None, None) => {
                    bericht.ohne_artikel += 1;
                    continue;
                }
            };
            neue.push(
                ItemFields {
                    notes: Some(format!(
                        "{} Stück für die Anlage „{}“",
                        zeile.fehlt, anlage.name
                    )),
                    ..vorlage
                }
                .normalised()?,
            );
        }

        self.datenbank()
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for felder in &neue {
                    item::insert(&tx, sammlung, Area::Suchliste, felder)?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die fehlenden Gleise ließen sich nicht auf die Suchliste setzen.",
                    "The missing track could not be put on the wish list.",
                )
            })?;
        bericht.angelegt = neue.len();
        tracing::info!(layout_id, angelegt = bericht.angelegt, "Suchliste ergänzt");
        Ok(bericht)
    }
}

/// The whole need lies on the layout now.
fn als_verbaut(
    conn: &Connection,
    layout_id: i64,
    sammlung: i64,
    zeile: &Teilezeile,
    neu: Option<&ItemFields>,
) -> Result<(), rusqlite::Error> {
    let id = match (zeile.item_id, neu) {
        (Some(id), _) => id,
        (None, Some(felder)) => item::insert(conn, sammlung, Area::Sammlung, felder)?,
        (None, None) => return Ok(()),
    };
    for anderer in zeile.datensaetze.iter().filter(|anderer| **anderer != id) {
        rolle_setzen(conn, layout_id, *anderer, Rolle::Verbaut, 0)?;
        rolle_setzen(conn, layout_id, *anderer, Rolle::Vorgesehen, 0)?;
    }
    rolle_setzen(conn, layout_id, id, Rolle::Vorgesehen, 0)?;
    rolle_setzen(conn, layout_id, id, Rolle::Verbaut, zeile.gebraucht)?;
    fehlendes_setzen(conn, layout_id, zeile, None)
}

/// What is there stays; what is missing is noted, never as something owned.
fn als_geplant(
    conn: &Connection,
    layout_id: i64,
    sammlung: i64,
    zeile: &Teilezeile,
    neu: Option<&ItemFields>,
) -> Result<(), rusqlite::Error> {
    if zeile.fehlt == 0 {
        return fehlendes_setzen(conn, layout_id, zeile, None);
    }
    let ziel = match (zeile.wuensche.first(), zeile.item_id, neu) {
        (Some(id), _, _) => *id,
        (None, Some(id), _) => id,
        (None, None, Some(felder)) => item::insert(conn, sammlung, Area::Suchliste, felder)?,
        (None, None, None) => return Ok(()),
    };
    fehlendes_setzen(conn, layout_id, zeile, Some(ziel))
}

/// Leaves one line „fehlt noch“ for this piece, or none.
///
/// A line somebody has written a note on is kept: the note is theirs.
fn fehlendes_setzen(
    conn: &Connection,
    layout_id: i64,
    zeile: &Teilezeile,
    ziel: Option<i64>,
) -> Result<(), rusqlite::Error> {
    for id in zeile.datensaetze.iter().chain(&zeile.wuensche) {
        if Some(*id) != ziel {
            conn.execute(
                "DELETE FROM layout_items WHERE layout_id = ?1 AND item_id = ?2 \
                 AND role = 'fehlt' AND coalesce(trim(notes), '') = ''",
                [layout_id, *id],
            )?;
        }
    }
    match ziel {
        Some(id) => rolle_setzen(conn, layout_id, id, Rolle::Fehlt, zeile.fehlt),
        None => Ok(()),
    }
}

fn nicht_gelesen(fehler: &rusqlite::Error) -> AppError {
    fehlschlag(
        fehler,
        "Der Bestand der Anlage ließ sich nicht lesen.",
        "The stock of the layout could not be read.",
    )
}

fn rolle_setzen(
    conn: &Connection,
    layout_id: i64,
    item_id: i64,
    rolle: Rolle,
    menge: i64,
) -> Result<(), rusqlite::Error> {
    if menge == 0 {
        conn.execute(
            "DELETE FROM layout_items WHERE layout_id = ?1 AND item_id = ?2 AND role = ?3",
            rusqlite::params![layout_id, item_id, rolle.as_str()],
        )?;
    } else {
        conn.execute(
            "INSERT INTO layout_items (layout_id, item_id, role, quantity) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(layout_id, item_id, role) DO UPDATE SET quantity = excluded.quantity",
            rusqlite::params![layout_id, item_id, rolle.as_str(), menge],
        )?;
    }
    Ok(())
}
