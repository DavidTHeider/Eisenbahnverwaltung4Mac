//! Trains — named, ordered arrangements of records.
//!
//! Three decisions shape this module:
//!
//! * **A train owns an order, not the records.** `train_items` holds nothing but
//!   a position, so deleting a train can never cost the user a model, and one
//!   record can appear in as many trains as it really runs in.
//! * **The trash is respected.** A record in the trash drops out of its trains
//!   but keeps its seat: deleting is reversible for 30 days (Z-4), and a restore
//!   that returned the record to the collection but not to its train would be a
//!   silent, quiet loss. Once the record is purged, `ON DELETE CASCADE` takes
//!   the assignment with it.
//! * **A train stays inside its collection.** Mixing collections would produce a
//!   train that shows records the active collection does not contain and that
//!   breaks when the other collection is deleted.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::item::{row_to_item, Item, SELECT_ITEM};

/// A named train inside one collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Train {
    pub id: i64,
    pub collection_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// What the train list shows next to each name.
///
/// Computed from the same records [`TrainService::items`] returns, so the header
/// of a train can never contradict the list underneath it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrainOverview {
    pub train: Train,
    /// Records currently in the train; anything in the trash is not counted.
    pub item_count: i64,
    /// Sum over the records that have a length. Missing lengths count as
    /// nothing, because "unknown" is the normal state of a fresh record.
    pub total_length_mm: f64,
    /// Sum of the collector values, same rule.
    pub total_value: f64,
}

#[derive(Debug)]
pub struct TrainService<'a> {
    db: &'a Database,
}

impl<'a> TrainService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn create(
        &self,
        collection_id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<Train, AppError> {
        let name = normalise_name(name)?;
        let description = normalise_optional(description);

        let id = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO trains (collection_id, name, description) VALUES (?1, ?2, ?3)",
                    rusqlite::params![collection_id, &name, &description],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Zug ließ sich nicht anlegen.",
                    "The train could not be created.",
                )
            })?;

        tracing::info!(train_id = id, collection_id, "Zug angelegt");
        self.get(id)
    }

    pub fn get(&self, id: i64) -> Result<Train, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(&format!("{SELECT_TRAIN} WHERE id = ?1"), [id], row_to_train)
                    .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Zug ließ sich nicht laden.",
                    "The train could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::TRAIN_NOT_FOUND).with_detail(format!("get id={id}"))
            })
    }

    /// Every train of one collection, alphabetically.
    pub fn list(&self, collection_id: i64) -> Result<Vec<Train>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "{SELECT_TRAIN} WHERE collection_id = ?1 ORDER BY name COLLATE NOCASE, id"
                ))?;
                let rows = stmt.query_map([collection_id], row_to_train)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Zugliste ließ sich nicht laden.",
                    "The list of trains could not be loaded.",
                )
            })
    }

    pub fn rename(&self, id: i64, new_name: &str) -> Result<Train, AppError> {
        let name = normalise_name(new_name)?;
        self.get(id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE trains SET name = ?1, updated_at = datetime('now') WHERE id = ?2",
                    rusqlite::params![&name, id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Zug ließ sich nicht umbenennen.",
                    "The train could not be renamed.",
                )
            })?;

        self.get(id)
    }

    pub fn set_description(&self, id: i64, description: Option<&str>) -> Result<Train, AppError> {
        self.get(id)?;
        let description = normalise_optional(description);

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE trains SET description = ?1, updated_at = datetime('now') \
                     WHERE id = ?2",
                    rusqlite::params![&description, id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Beschreibung ließ sich nicht speichern.",
                    "The description could not be saved.",
                )
            })?;

        self.get(id)
    }

    /// Removes the train. The records it held stay exactly where they were.
    pub fn delete(&self, id: i64) -> Result<(), AppError> {
        self.get(id)?;

        // Only `train_items` cascades from here (see migration 1); `items` hangs
        // off `collections`, not off a train.
        self.db
            .with_connection(|conn| conn.execute("DELETE FROM trains WHERE id = ?1", [id]))
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Zug ließ sich nicht löschen.",
                    "The train could not be deleted.",
                )
            })?;

        tracing::info!(train_id = id, "Zug gelöscht");
        Ok(())
    }

    /// Puts a record at the end of a train.
    ///
    /// Adding the same record twice is not an error: the user's goal — "this
    /// model runs in this train" — is already met, and the `UNIQUE (train_id,
    /// item_id)` constraint keeps it at one row and one position.
    pub fn attach_item(&self, train_id: i64, item_id: i64) -> Result<(), AppError> {
        let train = self.get(train_id)?;
        self.require_attachable(train.collection_id, item_id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO train_items (train_id, item_id, sort_order) \
                     VALUES (?1, ?2, \
                       (SELECT coalesce(max(sort_order), -1) + 1 FROM train_items \
                        WHERE train_id = ?1)) \
                     ON CONFLICT (train_id, item_id) DO NOTHING",
                    rusqlite::params![train_id, item_id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich dem Zug nicht zuordnen.",
                    "The record could not be added to the train.",
                )
            })?;

        tracing::info!(train_id, item_id, "Datensatz einem Zug zugeordnet");
        Ok(())
    }

    /// Takes a record out of a train. The record itself is untouched.
    pub fn detach_item(&self, train_id: i64, item_id: i64) -> Result<(), AppError> {
        self.get(train_id)?;

        let removed = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM train_items WHERE train_id = ?1 AND item_id = ?2",
                    rusqlite::params![train_id, item_id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Zuordnung ließ sich nicht aufheben.",
                    "The assignment could not be undone.",
                )
            })?;

        if removed == 0 {
            return Err(AppError::new(&catalog::TRAIN_ITEM_NOT_ATTACHED)
                .with_detail(format!("detach_missing train={train_id} item={item_id}")));
        }

        tracing::info!(train_id, item_id, "Zuordnung aufgehoben");
        Ok(())
    }

    /// Applies a new order, given the record ids front to back.
    ///
    /// The list need not be complete: whatever is left over keeps its relative
    /// order and follows behind. That makes "move this one to the front" a
    /// one-element call and keeps positions unique either way.
    pub fn reorder(&self, train_id: i64, item_ids_in_order: &[i64]) -> Result<(), AppError> {
        self.get(train_id)?;
        let current = self.attached_ids(train_id)?;

        if let Some(stray) = item_ids_in_order
            .iter()
            .find(|id| !current.contains(*id))
            .copied()
        {
            return Err(AppError::new(&catalog::TRAIN_ITEM_NOT_ATTACHED)
                .with_detail(format!("reorder_stray train={train_id} item={stray}")));
        }

        // Named first, in the order given; then everything else, in the order it
        // already had. Duplicates in the input collapse to their first mention.
        let mut order: Vec<i64> = Vec::with_capacity(current.len());
        for id in item_ids_in_order {
            if !order.contains(id) {
                order.push(*id);
            }
        }
        let rest: Vec<i64> = current
            .into_iter()
            .filter(|id| !order.contains(id))
            .collect();
        order.extend(rest);

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (position, item_id) in order.iter().enumerate() {
                    tx.execute(
                        "UPDATE train_items SET sort_order = ?1 \
                         WHERE train_id = ?2 AND item_id = ?3",
                        rusqlite::params![position as i64, train_id, item_id],
                    )?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die neue Reihenfolge ließ sich nicht speichern.",
                    "The new order could not be saved.",
                )
            })
    }

    /// The records of a train, front to back.
    ///
    /// Records in the trash are left out — they are not part of the collection
    /// right now, and showing them would make the train contradict every other
    /// view.
    pub fn items(&self, train_id: i64) -> Result<Vec<Item>, AppError> {
        self.get(train_id)?;

        self.db
            .with_connection(|conn| {
                // Two statements rather than a join: `SELECT_ITEM` reads
                // unqualified column names, and `train_items` has an `id` of its
                // own — joining would make `id` ambiguous. A train holds a
                // handful of records, so the extra lookups cost nothing.
                let mut ids = conn.prepare(
                    "SELECT item_id FROM train_items WHERE train_id = ?1 ORDER BY sort_order, id",
                )?;
                let ids: Vec<i64> = ids
                    .query_map([train_id], |row| row.get(0))?
                    .collect::<Result<Vec<_>, _>>()?;

                let mut one = conn.prepare(&format!(
                    "{SELECT_ITEM} WHERE id = ?1 AND deleted_at IS NULL"
                ))?;
                let mut items = Vec::with_capacity(ids.len());
                for id in ids {
                    if let Some(item) = one.query_row([id], row_to_item).optional()? {
                        items.push(item);
                    }
                }
                Ok(items)
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Bestandteile des Zuges ließen sich nicht laden.",
                    "The parts of the train could not be loaded.",
                )
            })
    }

    /// Count, total length and total value of one train.
    pub fn overview(&self, train_id: i64) -> Result<TrainOverview, AppError> {
        let train = self.get(train_id)?;
        let items = self.items(train_id)?;

        Ok(TrainOverview {
            train,
            item_count: i64::try_from(items.len()).unwrap_or(i64::MAX),
            total_length_mm: ohne_vorzeichennull(
                items.iter().filter_map(|item| item.fields.length_mm).sum(),
            ),
            total_value: ohne_vorzeichennull(
                items
                    .iter()
                    .filter_map(|item| item.fields.collector_value)
                    .sum(),
            ),
        })
    }

    /// Same, for every train of a collection — what the train list renders.
    pub fn overviews(&self, collection_id: i64) -> Result<Vec<TrainOverview>, AppError> {
        self.list(collection_id)?
            .into_iter()
            .map(|train| self.overview(train.id))
            .collect()
    }

    /// The trains a record runs in, for the „Zugzuordnung“ panel of a record.
    pub fn trains_of_item(&self, item_id: i64) -> Result<Vec<Train>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "{SELECT_TRAIN} WHERE id IN \
                     (SELECT train_id FROM train_items WHERE item_id = ?1) \
                     ORDER BY name COLLATE NOCASE, id"
                ))?;
                let rows = stmt.query_map([item_id], row_to_train)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Zugzuordnungen ließen sich nicht laden.",
                    "The train assignments could not be loaded.",
                )
            })
    }

    /// The record ids of a train, in order — including any that are in the
    /// trash, because they still hold their place.
    fn attached_ids(&self, train_id: i64) -> Result<Vec<i64>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT item_id FROM train_items WHERE train_id = ?1 ORDER BY sort_order, id",
                )?;
                let rows = stmt.query_map([train_id], |row| row.get(0))?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Bestandteile des Zuges ließen sich nicht laden.",
                    "The parts of the train could not be loaded.",
                )
            })
    }

    /// Refuses everything that would produce a train the user cannot explain.
    fn require_attachable(&self, collection_id: i64, item_id: i64) -> Result<(), AppError> {
        let found: Option<(i64, Option<String>)> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT collection_id, deleted_at FROM items WHERE id = ?1",
                    [item_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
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
                .with_detail(format!("attach_missing item={item_id}"))),
            Some((_, Some(_))) => Err(AppError::new(&catalog::TRAIN_ITEM_DELETED)
                .with_detail(format!("attach_deleted item={item_id}"))),
            Some((owner, None)) if owner != collection_id => {
                Err(AppError::new(&catalog::TRAIN_ITEM_FOREIGN_COLLECTION)
                    .with_detail(format!("attach_foreign item={item_id} owner={owner}")))
            }
            Some(_) => Ok(()),
        }
    }
}

/// Column order is what `row_to_train` indexes into; the two change together.
const SELECT_TRAIN: &str =
    "SELECT id, collection_id, name, description, created_at, updated_at FROM trains";

fn row_to_train(row: &rusqlite::Row<'_>) -> rusqlite::Result<Train> {
    Ok(Train {
        id: row.get(0)?,
        collection_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn normalise_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(&catalog::TRAIN_NAME_EMPTY));
    }
    Ok(trimmed.to_owned())
}

/// Turns blank input into "no value" so no train carries a description of three
/// spaces that every "is it filled in?" check then disagrees about.
fn normalise_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("train_query_failed")
}

/// Macht aus negativer Null die gewöhnliche (#418).
///
/// Das neutrale Element einer Fließkommasumme ist in Rusts Standardbibliothek
/// `-0.0` und nicht `0.0` — nur so bleibt `-0.0 + -0.0 == -0.0`. Über eine
/// leere Folge kommt damit negative Null heraus. Sie rechnet sich wie jede
/// Null, aber sie **schreibt** sich anders: Serde macht `-0.0` daraus,
/// `Intl.NumberFormat` zeigt „-0", und im Zugfenster stand „Gesamtlänge -0 mm"
/// — bei fehlenden Preisen „-0,00 €", ein Preis mit Minuszeichen.
///
/// `+ 0.0` ist der übliche Weg: `-0.0 + 0.0 == 0.0`, und für jeden anderen
/// Wert ändert es nichts.
///
/// Hier und nicht erst in der Oberfläche, weil dieselbe Zahl über die lokale
/// Schnittstelle das Haus verlässt (#375). Ein anderes Programm bekäme sonst
/// eine negative Null geliefert und müsste denselben Handgriff noch einmal
/// tun.
fn ohne_vorzeichennull(wert: f64) -> f64 {
    wert + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_statement_and_the_row_reader_agree_on_the_columns() {
        // A miscount here would put a description into the name column without
        // any test noticing until the interface showed it.
        let selected = SELECT_TRAIN
            .split(" FROM ")
            .next()
            .unwrap_or_default()
            .matches(',')
            .count()
            + 1;
        assert_eq!(selected, 6, "SELECT liest {selected} Spalten, erwartet 6");
    }

    #[test]
    fn a_name_of_only_spaces_is_not_a_name() {
        let shown = normalise_name(" \t\n ").unwrap_err().to_user_error();
        assert_eq!(shown.code, "EBV-TRAIN-0002");
    }

    #[test]
    fn a_blank_description_becomes_no_description() {
        assert_eq!(normalise_optional(Some("   ")), None);
        assert_eq!(normalise_optional(None), None);
        assert_eq!(
            normalise_optional(Some("  Sommerfahrplan  ")),
            Some("Sommerfahrplan".to_owned())
        );
    }
}
