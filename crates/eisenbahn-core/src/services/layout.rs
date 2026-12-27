//! Anlagen — benannte Gruppen von Stücken mit einer Rolle darin (#405).
//!
//! Der Gleisplan dazu steht in [`super::plan`]. Eine Anlage ist zunächst das, was sie für den Sammler wirklich ist — eine
//! Liste dessen, was verbaut ist, was bereitliegt und was noch fehlt.
//!
//! # Warum so nah an den Zügen
//!
//! Der Bauplan ist der von [`super::train`], und das ist Absicht. Ein Zug ist
//! eine benannte Gruppe von Modellen; eine Anlage ist eine benannte Gruppe von
//! Modellen mit einer Rolle. Dieselbe Gestalt, dieselbe Bedienung, kein zweites
//! Muster für dieselbe Sache — wer die Züge kennt, kennt die Anlagen.
//!
//! Drei Entscheidungen, dieselben wie dort:
//!
//! * **Eine Anlage besitzt die Stücke nicht, sie ordnet sie.** Wer eine Anlage
//!   aufgibt, verliert keine Modelle.
//! * **Der Papierkorb wird geachtet.** Ein Stück im Papierkorb fällt aus der
//!   Anlage und kommt mit der Wiederherstellung zurück. Löschen ist dreißig
//!   Tage lang rückgängig zu machen (Z-4), und eine Wiederherstellung, die den
//!   Datensatz in die Sammlung zurückholt, aber nicht in seine Anlage, wäre ein
//!   stiller Verlust.
//! * **Eine Anlage bleibt in ihrer Sammlung.** Sonst zeigt sie Stücke, die die
//!   offene Sammlung nicht enthält, und bricht, sobald jemand die andere
//!   löscht.
//!
//! # Und was hier anders ist
//!
//! Die **Rolle**. Sie ist der ganze Unterschied und der eigentliche Gewinn:
//! ohne sie wäre eine Anlage nur eine zweite Sammlung. Mit ihr beantwortet sie
//! die Frage, für die man sonst alles auf den Tisch legt — *reicht das, was ich
//! habe, für den nächsten Bauabschnitt?*
//!
//! Dazu eine **Menge**. Ein Zug hat eine Lok und sechs Wagen, einzeln benannt;
//! eine Anlage hat zwölf Bögen desselben Artikels. Sie einzeln zu führen wäre
//! zwölf Zeilen für eine Auskunft.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::item::{row_to_item, Item, SELECT_ITEM};

/// Wozu ein Stück in dieser Anlage gehört.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rolle {
    /// Liegt und ist angeschlossen.
    Verbaut,
    /// Ist da, gehört hierher, liegt noch in der Kiste.
    Vorgesehen,
    /// Wird gebraucht und ist nicht da — die Einkaufsliste.
    Fehlt,
}

impl Rolle {
    /// Wie sie in der Datenbank steht.
    ///
    /// Als Text und nicht als Zahl: wer die Datei von Hand ansieht, soll lesen
    /// können, was dasteht.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verbaut => "verbaut",
            Self::Vorgesehen => "vorgesehen",
            Self::Fehlt => "fehlt",
        }
    }

    /// Aus dem, was in der Datenbank steht.
    ///
    /// Ein unbekannter Wert wird zu `Verbaut` und **nicht** zu einem Fehler:
    /// eine Anlage, die sich wegen einer einzigen unerwarteten Zeile nicht mehr
    /// öffnen lässt, ist der schlechtere Tausch. Der Fall entsteht nur, wenn
    /// jemand von Hand in die Datei geschrieben hat.
    #[must_use]
    pub fn aus(text: &str) -> Self {
        match text {
            "vorgesehen" => Self::Vorgesehen,
            "fehlt" => Self::Fehlt,
            _ => Self::Verbaut,
        }
    }
}

/// Eine Anlage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub id: i64,
    pub collection_id: i64,
    pub name: String,
    pub description: Option<String>,
    /// Freier Text: wer H0 und N mischt, mischt sie.
    pub gauge: Option<String>,
    /// Ebenso frei — „Roco Line mit Bettung" ist ein Gleissystem.
    pub track_system: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Was der Nutzer über eine Anlage eingeben kann.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutFields {
    pub name: String,
    pub description: Option<String>,
    pub gauge: Option<String>,
    pub track_system: Option<String>,
}

/// Ein Stück in einer Anlage, mit seiner Rolle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutItem {
    pub item: Item,
    pub role: Rolle,
    pub quantity: i64,
    pub notes: Option<String>,
}

/// Die Zahlen über einer Anlage.
///
/// Aus denselben Zeilen gerechnet, die [`LayoutService::inhalt`] zurückgibt —
/// die Überschrift einer Anlage kann der Liste darunter also nicht
/// widersprechen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutOverview {
    pub layout: Layout,
    pub verbaut: i64,
    pub vorgesehen: i64,
    pub fehlt: i64,
}

/// Wie ein Stück heißt, dessen Gattung nicht gepflegt ist.
///
/// Als sichtbarer Eintrag und nicht als Auslassung: wer die Zeile sieht, weiß,
/// dass er etwas nachtragen kann. Wer sie nicht sieht, hält die Liste für
/// vollständig.
pub const OHNE_ANGABE: &str = "ohne Angabe";

/// Eine Zeile der Stückliste: eine Bauart, drei Zahlen (#406).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bauartzeile {
    pub gattung: String,
    pub verbaut: i64,
    pub vorgesehen: i64,
    pub fehlt: i64,
}

/// Eine Anlage samt der Rolle, in der ein bestimmtes Stück darin steckt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutMembership {
    pub layout: Layout,
    pub role: Rolle,
    pub quantity: i64,
}

#[derive(Debug)]
pub struct LayoutService<'a> {
    db: &'a Database,
}

impl<'a> LayoutService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn create(&self, collection_id: i64, fields: &LayoutFields) -> Result<Layout, AppError> {
        let name = pflichtname(&fields.name)?;

        let id = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO layouts (collection_id, name, description, gauge, track_system) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        collection_id,
                        &name,
                        leer_ist_nichts(fields.description.as_deref()),
                        leer_ist_nichts(fields.gauge.as_deref()),
                        leer_ist_nichts(fields.track_system.as_deref()),
                    ],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlage ließ sich nicht anlegen.",
                    "The layout could not be created.",
                )
            })?;

        tracing::info!(layout_id = id, collection_id, "Anlage angelegt");
        self.get(id)
    }

    pub fn get(&self, id: i64) -> Result<Layout, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT id, collection_id, name, description, gauge, track_system, \
                     created_at, updated_at FROM layouts WHERE id = ?1",
                    [id],
                    zeile_zu_anlage,
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlage ließ sich nicht laden.",
                    "The layout could not be loaded.",
                )
            })?
            .ok_or_else(unbekannt)
    }

    pub fn list(&self, collection_id: i64) -> Result<Vec<Layout>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, collection_id, name, description, gauge, track_system, \
                     created_at, updated_at FROM layouts WHERE collection_id = ?1 \
                     ORDER BY name COLLATE NOCASE",
                )?;
                let raus: Result<Vec<_>, _> =
                    stmt.query_map([collection_id], zeile_zu_anlage)?.collect();
                raus
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlagen ließen sich nicht laden.",
                    "The layouts could not be loaded.",
                )
            })
    }

    pub fn update(&self, id: i64, fields: &LayoutFields) -> Result<Layout, AppError> {
        let name = pflichtname(&fields.name)?;
        self.get(id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE layouts SET name = ?2, description = ?3, gauge = ?4, \
                     track_system = ?5, updated_at = datetime('now') WHERE id = ?1",
                    rusqlite::params![
                        id,
                        &name,
                        leer_ist_nichts(fields.description.as_deref()),
                        leer_ist_nichts(fields.gauge.as_deref()),
                        leer_ist_nichts(fields.track_system.as_deref()),
                    ],
                )
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlage ließ sich nicht ändern.",
                    "The layout could not be changed.",
                )
            })?;

        self.get(id)
    }

    /// Löscht die Anlage — **nicht** die Stücke darin.
    pub fn delete(&self, id: i64) -> Result<(), AppError> {
        self.get(id)?;
        self.db
            .with_connection(|conn| conn.execute("DELETE FROM layouts WHERE id = ?1", [id]))
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlage ließ sich nicht entfernen.",
                    "The layout could not be removed.",
                )
            })?;

        tracing::info!(layout_id = id, "Anlage entfernt");
        Ok(())
    }

    /// Ordnet ein Stück der Anlage zu.
    ///
    /// Dasselbe Stück in derselben Rolle noch einmal **zählt zusammen**, statt
    /// zu scheitern: zweimal dieselbe Zuordnung ist ein Versehen oder ein
    /// Nachtragen, und beides ist mit „jetzt sind es sechzehn" besser bedient
    /// als mit einer Fehlermeldung.
    pub fn zuordnen(
        &self,
        layout_id: i64,
        item_id: i64,
        rolle: Rolle,
        menge: i64,
        notiz: Option<&str>,
    ) -> Result<(), AppError> {
        let anlage = self.get(layout_id)?;

        // Abweisen und nicht heben (#435). `menge.max(1)` machte aus 0 und aus
        // jeder negativen Zahl kommentarlos eine 1. Innerhalb des Fensters
        // fällt das nicht auf, weil dort niemand 0 tippt; über die
        // Schnittstelle ist es der einzige Weg herein, und der Aufrufer bekam
        // etwas gebucht, das er nicht geschickt hatte. Z-5 verlangt eine
        // verständliche Meldung, keine stille Auslegung.
        if menge < 1 {
            return Err(AppError::new(&catalog::LAYOUT_QUANTITY_INVALID)
                .with_detail(format!("layout_quantity_invalid menge={menge}")));
        }

        // **Dieselbe Sammlung** — sonst zeigt die Anlage Stücke, die die offene
        // Sammlung nicht enthält, und bricht, sobald jemand die andere löscht.
        let passt = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT 1 FROM items WHERE id = ?1 AND collection_id = ?2 \
                     AND deleted_at IS NULL",
                    rusqlite::params![item_id, anlage.collection_id],
                    |_| Ok(()),
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Datensatz ließ sich nicht prüfen.",
                    "The record could not be checked.",
                )
            })?;
        if passt.is_none() {
            return Err(AppError::new(&catalog::LAYOUT_ITEM_FOREIGN_COLLECTION)
                .with_detail("layout_item_other_collection"));
        }

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO layout_items (layout_id, item_id, role, quantity, notes) \
                     VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT(layout_id, item_id, role) DO UPDATE SET \
                        quantity = quantity + excluded.quantity, \
                        notes = coalesce(excluded.notes, notes)",
                    rusqlite::params![layout_id, item_id, rolle.as_str(), menge, notiz],
                )
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Datensatz ließ sich der Anlage nicht zuordnen.",
                    "The record could not be added to the layout.",
                )
            })?;

        tracing::info!(layout_id, item_id, rolle = rolle.as_str(), "zugeordnet");
        Ok(())
    }

    /// Setzt eine vorhandene Zuordnung auf **genau** diese Menge und Notiz.
    ///
    /// # Warum neben `zuordnen` und nicht statt seiner
    ///
    /// [`Self::zuordnen`] addiert, und beim **Nachtragen** ist das richtig: wer
    /// vier Bögen dazulegt, meint sechzehn und nicht vier. Beim **Berichtigen**
    /// ist dieselbe Regel falsch: wer zwölf gebucht hat und zehn meint, hätte
    /// die Zeile samt Notiz löschen und neu anlegen müssen (#437).
    ///
    /// Zwei Absichten, zwei Befehle. Ein Schalter `addieren: bool` sagte an der
    /// Aufrufstelle nichts darüber, was er bedeutet.
    ///
    /// # Was hier **nicht** passiert
    ///
    /// Eine Zeile, die es nicht gibt, wird nicht angelegt. Sonst legte ein
    /// Berichtigen mit der falschen Rolle stillschweigend eine zweite an, und
    /// der Nutzer sähe zwei, wo er eine ändern wollte.
    ///
    /// # Was `notiz` bedeutet
    ///
    /// `None` heißt **unverändert**, `Some("")` heißt **löschen**. Der
    /// Unterschied ist wichtig genug für diese vier Zeilen: wer nur die Menge
    /// von zwölf auf zehn berichtigt, soll dabei nicht seine Notiz verlieren,
    /// und wer die Notiz loswerden will, muss es ohne Umweg können.
    pub fn setzen(
        &self,
        layout_id: i64,
        item_id: i64,
        rolle: Rolle,
        menge: i64,
        notiz: Option<&str>,
    ) -> Result<(), AppError> {
        self.get(layout_id)?;
        if menge < 1 {
            return Err(AppError::new(&catalog::LAYOUT_QUANTITY_INVALID)
                .with_detail(format!("layout_quantity_invalid menge={menge}")));
        }

        let geaendert = self
            .db
            .with_connection(|conn| match notiz {
                None => conn.execute(
                    "UPDATE layout_items SET quantity = ?4 \
                     WHERE layout_id = ?1 AND item_id = ?2 AND role = ?3",
                    rusqlite::params![layout_id, item_id, rolle.as_str(), menge],
                ),
                Some(text) => conn.execute(
                    "UPDATE layout_items SET quantity = ?4, notes = ?5 \
                     WHERE layout_id = ?1 AND item_id = ?2 AND role = ?3",
                    rusqlite::params![
                        layout_id,
                        item_id,
                        rolle.as_str(),
                        menge,
                        leer_ist_nichts(Some(text)),
                    ],
                ),
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Zuordnung ließ sich nicht ändern.",
                    "The assignment could not be changed.",
                )
            })?;

        if geaendert == 0 {
            return Err(AppError::new(&catalog::LAYOUT_ENTRY_NOT_FOUND)
                .with_detail("layout_entry_not_found"));
        }

        tracing::info!(layout_id, item_id, rolle = rolle.as_str(), menge, "gesetzt");
        Ok(())
    }

    /// Löst eine Zuordnung wieder.
    pub fn loesen(&self, layout_id: i64, item_id: i64, rolle: Rolle) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM layout_items WHERE layout_id = ?1 AND item_id = ?2 AND role = ?3",
                    rusqlite::params![layout_id, item_id, rolle.as_str()],
                )
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Zuordnung ließ sich nicht lösen.",
                    "The assignment could not be released.",
                )
            })?;
        Ok(())
    }

    /// Was in dieser Anlage steckt — ohne, was im Papierkorb liegt.
    pub fn inhalt(&self, layout_id: i64) -> Result<Vec<LayoutItem>, AppError> {
        self.get(layout_id)?;

        self.db
            .with_connection(|conn| {
                // Zwei Abfragen statt eines Verbunds, aus demselben Grund wie
                // bei den Zügen: `SELECT_ITEM` liest unqualifizierte
                // Spaltennamen, und `layout_items` hat eine eigene `id`.
                let mut zeilen = conn.prepare(
                    "SELECT item_id, role, quantity, notes FROM layout_items \
                     WHERE layout_id = ?1 ORDER BY role, id",
                )?;
                let roh: Vec<(i64, String, i64, Option<String>)> = zeilen
                    .query_map([layout_id], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;

                let mut eins = conn.prepare(&format!(
                    "{SELECT_ITEM} WHERE id = ?1 AND deleted_at IS NULL"
                ))?;
                let mut raus = Vec::with_capacity(roh.len());
                for (item_id, rolle, menge, notiz) in roh {
                    if let Some(item) = eins.query_row([item_id], row_to_item).optional()? {
                        raus.push(LayoutItem {
                            item,
                            role: Rolle::aus(&rolle),
                            quantity: menge,
                            notes: notiz,
                        });
                    }
                }
                Ok(raus)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Inhalt der Anlage ließ sich nicht laden.",
                    "The contents of the layout could not be loaded.",
                )
            })
    }

    /// Die Zahlen über einer Anlage — aus demselben Inhalt gerechnet.
    pub fn uebersicht(&self, layout_id: i64) -> Result<LayoutOverview, AppError> {
        let layout = self.get(layout_id)?;
        let inhalt = self.inhalt(layout_id)?;

        let summe = |welche: Rolle| {
            inhalt
                .iter()
                .filter(|eintrag| eintrag.role == welche)
                .map(|eintrag| eintrag.quantity)
                .sum()
        };

        Ok(LayoutOverview {
            layout,
            verbaut: summe(Rolle::Verbaut),
            vorgesehen: summe(Rolle::Vorgesehen),
            fehlt: summe(Rolle::Fehlt),
        })
    }

    pub fn uebersichten(&self, collection_id: i64) -> Result<Vec<LayoutOverview>, AppError> {
        self.list(collection_id)?
            .into_iter()
            .map(|anlage| self.uebersicht(anlage.id))
            .collect()
    }

    /// Der Gleisbestand einer Anlage, nach Bauart zusammengezählt (#406).
    ///
    /// # Warum über die Gattung
    ///
    /// Die Frage lautet nicht „welche Artikel habe ich", sondern *wie viele
    /// Bögen, wie viele Weichen* — und die Antwort steht in der **Gattung**.
    /// Der Name ist frei: dasselbe Stück heißt bei zwei Menschen zweimal
    /// anders, und eine Stückliste über Namen wäre eine Liste der Namen.
    ///
    /// # Und warum jetzt doch über Radien und Längen (#441)
    ///
    /// Weil die Gattung die Frage nicht beantwortet. Sie lautet nicht „wie
    /// viele Bögen", sondern *wie viele Bögen **R2***, und zwei Bögen derselben
    /// Gattung mit verschiedenen Radien wurden zu **einer** Zeile verschmolzen.
    /// Die Stückliste antwortete auf eine andere Frage als die gestellte.
    ///
    /// Seit Migration 10 führen Gleisstücke ihre Kennzahlen: Bauform, Länge,
    /// Radius, Winkel.
    /// Wo sie da sind, zählt die Liste danach; wo nicht, fällt sie auf die
    /// Gattung zurück. Eine Lok hat keinen Radius, und sie soll trotzdem in der
    /// Liste stehen.
    ///
    /// # Was hier **nicht** passiert
    ///
    /// Ein Stück ohne Gattung wird **nicht** ausgelassen, sondern als „ohne
    /// Angabe" geführt. Eine Stückliste, die stillschweigend etwas weglässt,
    /// antwortet in die gefährliche Richtung falsch: sie sagt „das reicht", wo
    /// etwas fehlt.
    pub fn stueckliste(&self, layout_id: i64) -> Result<Vec<Bauartzeile>, AppError> {
        let inhalt = self.inhalt(layout_id)?;

        // `BTreeMap`, nicht `HashMap`: die Reihenfolge muss über zwei Aufrufe
        // dieselbe sein. Eine Anzeige, die springt, glaubt niemand.
        let mut nach_bauart: std::collections::BTreeMap<String, Bauartzeile> =
            std::collections::BTreeMap::new();

        for eintrag in inhalt {
            let gattung = bauartname(&eintrag.item.fields);

            let zeile = nach_bauart
                .entry(gattung.clone())
                .or_insert_with(|| Bauartzeile {
                    gattung,
                    verbaut: 0,
                    vorgesehen: 0,
                    fehlt: 0,
                });

            match eintrag.role {
                Rolle::Verbaut => zeile.verbaut += eintrag.quantity,
                Rolle::Vorgesehen => zeile.vorgesehen += eintrag.quantity,
                Rolle::Fehlt => zeile.fehlt += eintrag.quantity,
            }
        }

        Ok(nach_bauart.into_values().collect())
    }

    /// In welchen Anlagen dieses Stück steckt.
    ///
    /// Damit niemand zweimal einbaut, was schon liegt.
    pub fn anlagen_von(&self, item_id: i64) -> Result<Vec<LayoutMembership>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT l.id, l.collection_id, l.name, l.description, l.gauge, \
                     l.track_system, l.created_at, l.updated_at, li.role, li.quantity \
                     FROM layouts l JOIN layout_items li ON li.layout_id = l.id \
                     WHERE li.item_id = ?1 ORDER BY l.name COLLATE NOCASE",
                )?;
                let raus: Result<Vec<_>, _> = stmt
                    .query_map([item_id], |row| {
                        Ok(LayoutMembership {
                            layout: zeile_zu_anlage(row)?,
                            role: Rolle::aus(&row.get::<_, String>(8)?),
                            quantity: row.get(9)?,
                        })
                    })?
                    .collect();
                raus
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlagen dieses Datensatzes ließen sich nicht laden.",
                    "The layouts this record is in could not be loaded.",
                )
            })
    }
}

/// Wie eine Zeile der Stückliste heißt (#441).
///
/// Aus den Kennzahlen, wo sie gepflegt sind: „Bogen R 437,5 mm, 30°",
/// „Gerade 188 mm", „Weiche links R 900 mm". Sonst aus der Gattung, und wenn
/// auch die fehlt, [`OHNE_ANGABE`].
///
/// # Warum der Name die Kennzahlen trägt und nicht eigene Spalten
///
/// Eine Zeile der Stückliste ist eine **Auskunft**, kein Datensatz: sie geht
/// in eine Anzeige, in einen Ausdruck und in die Zwischenablage. Wer sie in
/// Bauform, Länge, Radius und Winkel zerlegte, müsste sie an jeder dieser drei
/// Stellen wieder zusammensetzen — dreimal, und dreimal anders.
///
/// # Warum das Komma und nicht der Punkt
///
/// Weil daneben Millimeter stehen und darunter ein deutscher Satz. Eine Zahl,
/// die in derselben Zeile anders geschrieben ist als in der Zeile darunter,
/// sieht aus wie zwei verschiedene Größen.
fn bauartname(felder: &crate::services::item::ItemFields) -> String {
    let zahl = |wert: f64| {
        // Ganze Zahlen ohne Nachkomma: „360 mm" und nicht „360,0 mm".
        if (wert.fract()).abs() < f64::EPSILON {
            format!("{}", wert as i64)
        } else {
            format!("{wert}").replace('.', ",")
        }
    };

    let bauform = felder
        .track_kind
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());

    if let Some(bauform) = bauform {
        let mut teile = vec![bauform.to_owned()];
        if let Some(radius) = felder.track_radius_mm.filter(|wert| *wert > 0.0) {
            teile.push(format!("R {} mm", zahl(radius)));
        }
        if let Some(laenge) = felder.track_length_mm.filter(|wert| *wert > 0.0) {
            teile.push(format!("{} mm", zahl(laenge)));
        }
        if let Some(winkel) = felder.track_angle_deg.filter(|wert| *wert != 0.0) {
            teile.push(format!("{}°", zahl(winkel)));
        }
        return teile.join(", ");
    }

    felder
        .gattung
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(OHNE_ANGABE)
        .to_owned()
}

fn zeile_zu_anlage(row: &rusqlite::Row<'_>) -> rusqlite::Result<Layout> {
    Ok(Layout {
        id: row.get(0)?,
        collection_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        gauge: row.get(4)?,
        track_system: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

/// Ein Name, der keiner ist, wird abgewiesen.
///
/// Eine Anlage ohne Namen steht in der Liste als leere Zeile — und der Nutzer
/// weiß nicht, ob er sie anklicken darf.
fn pflichtname(name: &str) -> Result<String, AppError> {
    let getrimmt = name.trim();
    if getrimmt.is_empty() {
        return Err(AppError::new(&catalog::LAYOUT_NAME_EMPTY).with_detail("layout_name_empty"));
    }
    Ok(getrimmt.to_owned())
}

/// Leere Eingabe heißt „nichts angegeben" und nicht „drei Leerzeichen".
fn leer_ist_nichts(wert: Option<&str>) -> Option<String> {
    wert.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn unbekannt() -> AppError {
    AppError::new(&catalog::LAYOUT_NOT_FOUND).with_detail("layout_not_found")
}

fn fehlschlag(fehler: &rusqlite::Error, grund: &str, grund_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(grund.to_owned(), grund_en.to_owned())
}

#[cfg(test)]
mod rollen_naht {
    use super::Rolle;

    /// Eine Rolle überlebt den Weg durch die Datenbank (#417).
    ///
    /// `als_text` schreibt kleingeschrieben in die Spalte; wer eine Zeile von
    /// Hand ansieht, soll lesen können, was dasteht. Beim Zurücklesen muss
    /// derselbe Text wieder dieselbe Rolle ergeben — sonst wäre eine
    /// gespeicherte „vorgesehen“-Zeile beim nächsten Öffnen verbaut.
    #[test]
    fn jede_rolle_ueberlebt_den_weg_durch_die_datenbank() {
        for rolle in [Rolle::Verbaut, Rolle::Vorgesehen, Rolle::Fehlt] {
            assert_eq!(
                Rolle::aus(rolle.as_str()),
                rolle,
                "In der Datenbank steht „{}“, zurückgelesen wird daraus {:?}",
                rolle.as_str(),
                Rolle::aus(rolle.as_str())
            );
        }
    }
}
