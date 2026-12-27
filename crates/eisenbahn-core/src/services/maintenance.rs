//! Spare parts and the service history of a record.
//!
//! Both tables hang off one record and share the same two rules:
//!
//! * **Ownership is checked, not assumed.** Every change names the record it
//!   belongs to. Two screens open on two records must not be able to edit each
//!   other's entries — the old application guarded this and it stays guarded.
//! * **The record is the anchor.** Spare parts and history rows cascade from
//!   `items`, so a record removed for good takes them with it and never leaves
//!   rows behind that no view can reach.
//!
//! The kind of a history entry is an [`EventType`]: four offered values plus
//! whatever the collector writes instead. A closed list would be tidier and
//! would force people to file „Lackierung" under „Umbau".

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

/// What kind of work an entry records.
///
/// [`EventType::Sonstiges`] carries the collector's own wording. It is stored
/// exactly like the offered four — a single text column — so nothing has to be
/// migrated when a fifth one becomes common enough to offer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum EventType {
    /// The everyday case, and therefore what a fresh entry starts as.
    #[default]
    Wartung,
    Umbau,
    Reparatur,
    Reinigung,
    /// Free text, trimmed, never empty.
    Sonstiges(String),
}

impl EventType {
    /// The kinds the interface offers as buttons, in the order it shows them.
    pub fn offered() -> [EventType; 4] {
        [Self::Wartung, Self::Umbau, Self::Reparatur, Self::Reinigung]
    }

    /// The text stored in the database and shown to the user.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Wartung => "Wartung",
            Self::Umbau => "Umbau",
            Self::Reparatur => "Reparatur",
            Self::Reinigung => "Reinigung",
            Self::Sonstiges(text) => text,
        }
    }

    /// Reads a stored or typed value.
    ///
    /// Text matching one of the offered four becomes that variant, so a value
    /// typed by hand and one picked from the list stay the same thing.
    pub fn parse(value: &str) -> Result<Self, AppError> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(AppError::new(&catalog::MAINTENANCE_EVENT_TYPE_EMPTY)
                .with_detail("event_type_empty"));
        }

        Ok(Self::offered()
            .into_iter()
            .find(|known| known.as_str() == trimmed)
            .unwrap_or_else(|| Self::Sonstiges(trimmed.to_owned())))
    }
}

/// The kind travels as the text it is, in both directions.
///
/// The derived representation would tag the free-text case as
/// `{"Sonstiges":"Lackierung"}`: the interface would render an object instead
/// of a word, and a kind the collector typed could not be sent back at all.
impl Serialize for EventType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EventType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        // Deliberately lenient: an empty kind is refused by
        // `MaintenanceFields::normalised` with EBV-MAINT-0004 and a German
        // recommendation, whereas a serde error would reach the user as raw
        // English (Z-5).
        Ok(Self::parse(&text).unwrap_or(Self::Sonstiges(text)))
    }
}

/// A stored spare part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SparePart {
    pub id: i64,
    pub item_id: i64,
    pub name: String,
    pub part_number: Option<String>,
    pub manufacturer: Option<String>,
    pub quantity: i64,
    pub notes: Option<String>,
    pub created_at: String,
}

/// What the user can type about a spare part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SparePartFields {
    pub name: String,
    pub part_number: Option<String>,
    pub manufacturer: Option<String>,
    /// At least one. Zero pieces is a deletion, not a quantity.
    pub quantity: i64,
    pub notes: Option<String>,
}

impl Default for SparePartFields {
    fn default() -> Self {
        Self {
            name: String::new(),
            part_number: None,
            manufacturer: None,
            quantity: 1,
            notes: None,
        }
    }
}

impl SparePartFields {
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    fn normalised(&self) -> Result<Self, AppError> {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::new(&catalog::MAINTENANCE_SPARE_PART_NAME_EMPTY));
        }
        if self.quantity < 1 {
            return Err(AppError::new(&catalog::MAINTENANCE_QUANTITY_INVALID)
                .with_detail("quantity_below_one"));
        }

        Ok(Self {
            name,
            part_number: clean(&self.part_number),
            manufacturer: clean(&self.manufacturer),
            quantity: self.quantity,
            notes: clean(&self.notes),
        })
    }
}

/// One entry in the service history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaintenanceEvent {
    pub id: i64,
    pub item_id: i64,
    pub event_type: EventType,
    pub title: String,
    /// ISO date, or nothing when the collector no longer remembers when.
    pub event_date: Option<String>,
    pub cost: Option<f64>,
    pub notes: Option<String>,
    /// Betriebsstunden, die das Modell **bei** dieser Wartung hatte (#273).
    pub operating_hours: Option<f64>,
    pub created_at: String,
}

/// What the user can type about a maintenance or conversion entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MaintenanceFields {
    pub event_type: EventType,
    pub title: String,
    pub event_date: Option<String>,
    pub cost: Option<f64>,
    pub notes: Option<String>,
    /// Betriebsstunden, die das Modell bei dieser Wartung hatte (#273).
    pub operating_hours: Option<f64>,
}

impl MaintenanceFields {
    pub fn new(event_type: EventType, title: &str) -> Self {
        Self {
            event_type,
            title: title.to_owned(),
            ..Self::default()
        }
    }

    fn normalised(&self) -> Result<Self, AppError> {
        let event_type = EventType::parse(self.event_type.as_str())?;

        let title = self.title.trim().to_owned();
        if title.is_empty() {
            return Err(AppError::new(&catalog::MAINTENANCE_TITLE_EMPTY));
        }

        if self.cost.is_some_and(|cost| cost < 0.0) {
            return Err(
                AppError::new(&catalog::MAINTENANCE_COST_INVALID).with_detail("cost_negative")
            );
        }

        // Negative Betriebsstunden gibt es nicht — und eine Wartung „bei −5
        // Stunden" ergäbe eine Differenz, die niemand deuten kann (#273).
        if self.operating_hours.is_some_and(|hours| hours < 0.0) {
            return Err(AppError::new(&catalog::MAINTENANCE_HOURS_INVALID)
                .with_detail("operating_hours_negative"));
        }

        Ok(Self {
            event_type,
            title,
            event_date: clean(&self.event_date),
            cost: self.cost,
            notes: clean(&self.notes),
            operating_hours: self.operating_hours,
        })
    }
}

/// Ein Modell, an dem ein Ersatzteil hängt (#272).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StockUse {
    pub item_id: i64,
    pub name: String,
    pub quantity: i64,
}

/// Ein Ersatzteil über die ganze Sammlung hinweg (#272).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StockEntry {
    pub name: String,
    pub part_number: Option<String>,
    pub manufacturer: Option<String>,
    /// Die Summe über alle Modelle — die Zahl, nach der gefragt wird.
    pub quantity: i64,
    /// An welchen Modellen es hängt, mit ihrer jeweiligen Menge.
    pub items: Vec<StockUse>,
}

/// Wie lange die letzte Wartung einer Art her ist — in Stunden (#273).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServiceInterval {
    pub event_type: EventType,
    /// Stunden seit dieser Wartung.
    pub hours: f64,
    /// Das Datum der Wartung, auf die sich der Abstand bezieht.
    pub since: String,
}

/// Stunden seit der letzten Wartung **je Art**.
///
/// Eine reine Rechnung, keine Abfrage: die Werkstatt hat den Stand und die
/// Einträge längst geladen, und eine Funktion ohne Datenbank lässt sich in
/// jedem Grenzfall prüfen.
///
/// Ausgelassen wird alles, was keine Aussage ergäbe:
///
/// * **Kein Stand am Modell** — dann gibt es nichts zu rechnen. „0 Stunden
///   seit der Wartung" wäre eine Aussage, und zwar die falsche.
/// * **Eine Wartung ohne Stand** — sie weiß nicht, wann sie war.
/// * **Ein Stand, der zurückgegangen ist** — neuer Motor, vertippt. „−20
///   Stunden seit der Wartung" liest niemand als das, was es ist.
///
/// Maßgeblich ist je Art die **jüngste** Wartung. Ohne Datum zählt der Eintrag
/// nicht: er lässt sich nicht einordnen.
#[must_use]
pub fn hours_since_last(current: Option<f64>, events: &[MaintenanceEvent]) -> Vec<ServiceInterval> {
    let Some(stand) = current else {
        return Vec::new();
    };

    let mut juengste: Vec<(EventType, String, f64)> = Vec::new();
    for event in events {
        let (Some(datum), Some(bei)) = (event.event_date.as_ref(), event.operating_hours) else {
            continue;
        };
        match juengste
            .iter_mut()
            .find(|(art, _, _)| *art == event.event_type)
        {
            Some(gefunden) if gefunden.1 < *datum => {
                gefunden.1 = datum.clone();
                gefunden.2 = bei;
            }
            Some(_) => {}
            None => juengste.push((event.event_type.clone(), datum.clone(), bei)),
        }
    }

    juengste
        .into_iter()
        .filter(|(_, _, bei)| *bei <= stand)
        .map(|(art, datum, bei)| ServiceInterval {
            event_type: art,
            hours: stand - bei,
            since: datum,
        })
        .collect()
}

#[derive(Debug)]
pub struct MaintenanceService<'a> {
    db: &'a Database,
}

impl<'a> MaintenanceService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // --- Spare parts --------------------------------------------------------

    pub fn add_spare_part(
        &self,
        item_id: i64,
        fields: &SparePartFields,
    ) -> Result<SparePart, AppError> {
        self.require_active_item(item_id)?;
        let fields = fields.normalised()?;

        let id = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO spare_parts \
                     (item_id, name, part_number, manufacturer, quantity, notes) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    rusqlite::params![
                        item_id,
                        &fields.name,
                        &fields.part_number,
                        &fields.manufacturer,
                        fields.quantity,
                        &fields.notes,
                    ],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Das Ersatzteil ließ sich nicht speichern.",
                    "The spare part could not be saved.",
                )
            })?;

        tracing::info!(item_id, spare_part_id = id, "Ersatzteil angelegt");
        self.spare_part(item_id, id)
    }

    /// One spare part, if it belongs to this record.
    pub fn spare_part(&self, item_id: i64, part_id: i64) -> Result<SparePart, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    &format!("{SELECT_SPARE_PART} WHERE id = ?1 AND item_id = ?2"),
                    rusqlite::params![part_id, item_id],
                    row_to_spare_part,
                )
                .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Das Ersatzteil ließ sich nicht laden.",
                    "The spare part could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::MAINTENANCE_SPARE_PART_NOT_FOUND)
                    .with_detail(format!("spare_part_foreign item={item_id} part={part_id}"))
            })
    }

    /// Every spare part of one record, in the order they were added.
    pub fn spare_parts(&self, item_id: i64) -> Result<Vec<SparePart>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "{SELECT_SPARE_PART} WHERE item_id = ?1 ORDER BY id"
                ))?;
                let rows = stmt.query_map([item_id], row_to_spare_part)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Ersatzteile ließen sich nicht laden.",
                    "The spare parts could not be loaded.",
                )
            })
    }

    pub fn update_spare_part(
        &self,
        item_id: i64,
        part_id: i64,
        fields: &SparePartFields,
    ) -> Result<SparePart, AppError> {
        self.spare_part(item_id, part_id)?;
        let fields = fields.normalised()?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE spare_parts SET name = ?3, part_number = ?4, manufacturer = ?5, \
                     quantity = ?6, notes = ?7 WHERE id = ?1 AND item_id = ?2",
                    rusqlite::params![
                        part_id,
                        item_id,
                        &fields.name,
                        &fields.part_number,
                        &fields.manufacturer,
                        fields.quantity,
                        &fields.notes,
                    ],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Änderungen am Ersatzteil ließen sich nicht speichern.",
                    "The changes to the spare part could not be saved.",
                )
            })?;

        self.spare_part(item_id, part_id)
    }

    pub fn delete_spare_part(&self, item_id: i64, part_id: i64) -> Result<(), AppError> {
        self.spare_part(item_id, part_id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM spare_parts WHERE id = ?1 AND item_id = ?2",
                    rusqlite::params![part_id, item_id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Das Ersatzteil ließ sich nicht entfernen.",
                    "The spare part could not be removed.",
                )
            })?;

        tracing::info!(item_id, spare_part_id = part_id, "Ersatzteil entfernt");
        Ok(())
    }

    // --- Service history ----------------------------------------------------

    pub fn add_event(
        &self,
        item_id: i64,
        fields: &MaintenanceFields,
    ) -> Result<MaintenanceEvent, AppError> {
        self.require_active_item(item_id)?;
        let fields = fields.normalised()?;

        let id = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO maintenance_events \
                     (item_id, event_type, title, event_date, cost, notes, operating_hours) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    rusqlite::params![
                        item_id,
                        fields.event_type.as_str(),
                        &fields.title,
                        &fields.event_date,
                        fields.cost,
                        &fields.notes,
                        fields.operating_hours,
                    ],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Eintrag ließ sich nicht speichern.",
                    "The entry could not be saved.",
                )
            })?;

        tracing::info!(item_id, event_id = id, "Wartungseintrag angelegt");
        self.event(item_id, id)
    }

    /// One history entry, if it belongs to this record.
    pub fn event(&self, item_id: i64, event_id: i64) -> Result<MaintenanceEvent, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    &format!("{SELECT_EVENT} WHERE id = ?1 AND item_id = ?2"),
                    rusqlite::params![event_id, item_id],
                    row_to_event,
                )
                .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Eintrag ließ sich nicht laden.",
                    "The entry could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::MAINTENANCE_EVENT_NOT_FOUND)
                    .with_detail(format!("event_foreign item={item_id} event={event_id}"))
            })
    }

    /// The service history of one record, newest first.
    ///
    /// Entries without a date go last: they are the ones the collector could no
    /// longer place, and sorting them to the top would push the recent work out
    /// of sight.
    ///
    /// `event_date IS NULL` is deliberately redundant today — SQLite treats
    /// `NULL` as the smallest value, so `DESC` already sends undated entries to
    /// the end. It is spelled out so the rule survives a later switch to
    /// ascending order instead of quietly inverting.
    pub fn events(&self, item_id: i64) -> Result<Vec<MaintenanceEvent>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "{SELECT_EVENT} WHERE item_id = ?1 \
                     ORDER BY event_date IS NULL, event_date DESC, id DESC"
                ))?;
                let rows = stmt.query_map([item_id], row_to_event)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Wartungseinträge ließen sich nicht laden.",
                    "The maintenance records could not be loaded.",
                )
            })
    }

    /// Alle Ersatzteile der Sammlung, nach Teil zusammengefasst (#272).
    ///
    /// Ersatzteile hängen an einem Datensatz. Das ist richtig für „welche
    /// Haftreifen passen auf diese Lok" und falsch für die Frage, die man vor
    /// der Bestellung stellt: **„Habe ich noch Haftreifen 7154?"**
    ///
    /// Keine zweite Tabelle: ein Lagerbestand neben den vorhandenen
    /// Ersatzteilen wären zwei Wahrheiten über dasselbe. Die Antwort steht in
    /// den Daten, die es gibt.
    ///
    /// Zusammengefasst wird über die **Teilenummer**, wo es eine gibt, sonst
    /// über die Bezeichnung — gefaltet, damit „Haftreifen" und „haftreifen"
    /// nicht zwei Zeilen ergeben. Der Papierkorb bleibt draußen: was dort
    /// liegt, liegt nicht in der Schublade.
    pub fn stock(&self, collection_id: i64) -> Result<Vec<StockEntry>, AppError> {
        /// Eine Zeile der Abfrage: das Teil, seine Menge, und woran es hängt.
        struct Zeile {
            name: String,
            part_number: Option<String>,
            manufacturer: Option<String>,
            quantity: i64,
            item_id: i64,
            item_name: String,
        }

        let teile: Vec<Zeile> = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT p.name, p.part_number, p.manufacturer, p.quantity, i.id, i.name \
                     FROM spare_parts p JOIN items i ON i.id = p.item_id \
                     WHERE i.collection_id = ?1 AND i.deleted_at IS NULL \
                     ORDER BY p.name COLLATE NOCASE, p.id",
                )?;
                let rows = stmt.query_map([collection_id], |row| {
                    Ok(Zeile {
                        name: row.get(0)?,
                        part_number: row.get(1)?,
                        manufacturer: row.get(2)?,
                        quantity: row.get(3)?,
                        item_id: row.get(4)?,
                        item_name: row.get(5)?,
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Ersatzteilbestand ließ sich nicht laden.",
                    "The spare part stock could not be loaded.",
                )
            })?;

        let mut bestand: Vec<StockEntry> = Vec::new();
        for zeile in teile {
            let Zeile {
                name,
                part_number: nummer,
                manufacturer: hersteller,
                quantity: menge,
                item_id,
                item_name: modell,
            } = zeile;
            let schluessel = schluessel_des_teils(&nummer, &name);
            match bestand.iter_mut().find(|eintrag| {
                schluessel_des_teils(&eintrag.part_number, &eintrag.name) == schluessel
            }) {
                Some(eintrag) => {
                    eintrag.quantity += menge;
                    eintrag.items.push(StockUse {
                        item_id,
                        name: modell,
                        quantity: menge,
                    });
                }
                None => bestand.push(StockEntry {
                    name,
                    part_number: nummer,
                    manufacturer: hersteller,
                    quantity: menge,
                    items: vec![StockUse {
                        item_id,
                        name: modell,
                        quantity: menge,
                    }],
                }),
            }
        }
        Ok(bestand)
    }

    /// Stunden seit der letzten Wartung je Art (#273).
    ///
    /// Holt den Stand am Modell und die Einträge und übergibt beides an
    /// [`hours_since_last`]. Die Rechnung steht dort, damit sie sich ohne
    /// Datenbank in jedem Grenzfall prüfen lässt.
    pub fn intervals(&self, item_id: i64) -> Result<Vec<ServiceInterval>, AppError> {
        let stand: Option<f64> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT operating_hours FROM items WHERE id = ?1 AND deleted_at IS NULL",
                    [item_id],
                    |row| row.get(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Betriebsstunden ließen sich nicht laden.",
                    "The operating hours could not be loaded.",
                )
            })?
            .flatten();

        Ok(hours_since_last(stand, &self.events(item_id)?))
    }

    pub fn update_event(
        &self,
        item_id: i64,
        event_id: i64,
        fields: &MaintenanceFields,
    ) -> Result<MaintenanceEvent, AppError> {
        self.event(item_id, event_id)?;
        let fields = fields.normalised()?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE maintenance_events SET event_type = ?3, title = ?4, event_date = ?5, \
                     cost = ?6, notes = ?7, operating_hours = ?8 WHERE id = ?1 AND item_id = ?2",
                    rusqlite::params![
                        event_id,
                        item_id,
                        fields.event_type.as_str(),
                        &fields.title,
                        &fields.event_date,
                        fields.cost,
                        &fields.notes,
                        fields.operating_hours,
                    ],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Änderungen am Eintrag ließen sich nicht speichern.",
                    "The changes to the entry could not be saved.",
                )
            })?;

        self.event(item_id, event_id)
    }

    pub fn delete_event(&self, item_id: i64, event_id: i64) -> Result<(), AppError> {
        self.event(item_id, event_id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM maintenance_events WHERE id = ?1 AND item_id = ?2",
                    rusqlite::params![event_id, item_id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Eintrag ließ sich nicht entfernen.",
                    "The entry could not be removed.",
                )
            })?;

        tracing::info!(item_id, event_id, "Wartungseintrag entfernt");
        Ok(())
    }

    /// What the maintenance of one record has cost so far.
    ///
    /// Entries without an amount count as nothing — `sum` skips them — so a
    /// history of ten entries with two prices still reports those two prices
    /// rather than nothing at all.
    pub fn total_cost(&self, item_id: i64) -> Result<f64, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT coalesce(sum(cost), 0.0) FROM maintenance_events WHERE item_id = ?1",
                    [item_id],
                    |row| row.get(0),
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Wartungskosten ließen sich nicht ermitteln.",
                    "The maintenance cost could not be determined.",
                )
            })
    }

    /// Refuses entries for a record that is gone or in the trash.
    ///
    /// Writing to a deleted record would look like the delete had failed, and
    /// the entry would vanish again the moment the trash is emptied.
    fn require_active_item(&self, item_id: i64) -> Result<(), AppError> {
        let found: Option<Option<String>> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT deleted_at FROM items WHERE id = ?1",
                    [item_id],
                    |row| row.get(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht prüfen.",
                    "The record could not be checked.",
                )
            })?;

        match found {
            None => Err(AppError::new(&catalog::ITEM_NOT_FOUND)
                .with_detail(format!("maintenance_item_missing id={item_id}"))),
            Some(Some(_)) => Err(AppError::new(&catalog::ITEM_NOT_FOUND)
                .with_reason_en(
                    "Der Datensatz liegt im Papierkorb.",
                    "The record is in the wastebasket.",
                )
                .with_detail(format!("maintenance_item_deleted id={item_id}"))),
            Some(None) => Ok(()),
        }
    }
}

/// Column order is what `row_to_spare_part` indexes into; change them together.
const SELECT_SPARE_PART: &str = "SELECT id, item_id, name, part_number, manufacturer, quantity, \
     notes, created_at FROM spare_parts";

/// Same for `row_to_event`.
const SELECT_EVENT: &str = "SELECT id, item_id, event_type, title, event_date, cost, notes, \
     operating_hours, created_at FROM maintenance_events";

fn row_to_spare_part(row: &rusqlite::Row<'_>) -> rusqlite::Result<SparePart> {
    Ok(SparePart {
        id: row.get(0)?,
        item_id: row.get(1)?,
        name: row.get(2)?,
        part_number: row.get(3)?,
        manufacturer: row.get(4)?,
        quantity: row.get(5)?,
        notes: row.get(6)?,
        created_at: row.get(7)?,
    })
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<MaintenanceEvent> {
    let event_type: String = row.get(2)?;
    Ok(MaintenanceEvent {
        id: row.get(0)?,
        item_id: row.get(1)?,
        // An empty kind would mean a hand-edited database. Falling back keeps
        // the entry visible instead of hiding the record's whole history.
        event_type: EventType::parse(&event_type).unwrap_or_default(),
        title: row.get(3)?,
        event_date: row.get(4)?,
        cost: row.get(5)?,
        notes: row.get(6)?,
        operating_hours: row.get(7)?,
        created_at: row.get(8)?,
    })
}

/// Trims a text field and turns blanks into "no value", so no row ends up with
/// a part number consisting of one space.
fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("maintenance_query_failed")
}

/// Worüber ein Ersatzteil zusammengefasst wird: die Nummer, sonst der Name.
///
/// Gefaltet wie die Suche, damit „7153" und „7153 " und „Haftreifen" und
/// „haftreifen" nicht je zwei Zeilen ergeben (#272).
fn schluessel_des_teils(part_number: &Option<String>, name: &str) -> String {
    match part_number.as_deref().map(str::trim) {
        Some(nummer) if !nummer.is_empty() => format!("nr:{}", super::search::fold(nummer)),
        _ => format!("name:{}", super::search::fold(name.trim())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_statements_and_the_row_readers_agree_on_the_columns() {
        for (label, statement, expected) in [
            ("spare_parts", SELECT_SPARE_PART, 8),
            ("maintenance_events", SELECT_EVENT, 9),
        ] {
            let selected = statement
                .split(" FROM ")
                .next()
                .unwrap_or_default()
                .matches(',')
                .count()
                + 1;
            assert_eq!(
                selected, expected,
                "SELECT für {label} liest {selected} Spalten, erwartet {expected}"
            );
        }
    }

    #[test]
    fn the_offered_kinds_round_trip_through_their_stored_text() {
        for kind in EventType::offered() {
            assert_eq!(EventType::parse(kind.as_str()).unwrap(), kind);
        }
    }

    #[test]
    fn a_kind_crosses_the_boundary_as_plain_text() {
        // The interface shows this value; an externally tagged enum would send
        // it `{"Sonstiges":"Lackierung"}` and the screen would render an
        // object instead of a word.
        assert_eq!(
            serde_json::to_value(EventType::Wartung).unwrap(),
            serde_json::Value::String("Wartung".to_owned())
        );
        assert_eq!(
            serde_json::to_value(EventType::Sonstiges("Lackierung".to_owned())).unwrap(),
            serde_json::Value::String("Lackierung".to_owned())
        );
    }

    #[test]
    fn a_kind_typed_by_hand_survives_the_way_back() {
        let fields: MaintenanceFields = serde_json::from_str(
            r#"{"event_type":"Lackierung","title":"Neu lackiert","event_date":null,
                "cost":null,"notes":null}"#,
        )
        .unwrap();

        assert_eq!(
            fields.event_type,
            EventType::Sonstiges("Lackierung".to_owned())
        );
    }

    #[test]
    fn an_empty_kind_from_the_boundary_is_refused_with_its_code() {
        // Reading is lenient so that the refusal comes from the catalogue with
        // EBV-MAINT-0004 (Z-5) instead of a raw English serde message.
        let fields: MaintenanceFields = serde_json::from_str(
            r#"{"event_type":"  ","title":"Irgendwas","event_date":null,"cost":null,"notes":null}"#,
        )
        .unwrap();

        assert_eq!(
            fields.normalised().unwrap_err().to_user_error().code,
            "EBV-MAINT-0004"
        );
    }

    #[test]
    fn an_own_kind_keeps_its_wording_but_loses_its_padding() {
        assert_eq!(
            EventType::parse("  Lackierung  ").unwrap(),
            EventType::Sonstiges("Lackierung".to_owned())
        );
    }

    #[test]
    fn an_empty_kind_is_refused_with_the_four_offered_ones() {
        let shown = EventType::parse("   ").unwrap_err().to_user_error();
        assert_eq!(shown.code, "EBV-MAINT-0004");
        for kind in EventType::offered() {
            assert!(
                shown.remedy.contains(kind.as_str()),
                "Die Empfehlung nennt „{}“ nicht: {:?}",
                kind.as_str(),
                shown.remedy
            );
        }
    }

    #[test]
    fn a_spare_part_starts_at_one_piece() {
        assert_eq!(SparePartFields::named("Haftreifen").quantity, 1);
    }
}
