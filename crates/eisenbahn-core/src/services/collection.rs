//! Collections — the logical drawers inside the single database file.
//!
//! One SQLite file holds every collection (`docs/Architektur.md` § 4). Switching
//! collections is therefore a filter, not a file open, which is what makes it
//! instant.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

/// Name given to the collection created on first start.
pub const DEFAULT_COLLECTION_NAME: &str = "Meine Sammlung";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub sort_order: i64,
}

/// What a collection holds, used to warn before deleting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CollectionContents {
    pub items: i64,
    pub trains: i64,
    /// Records in the trash, counted apart from `items`.
    ///
    /// Apart, because "3 Datensätze" must mean three the user can see — a
    /// number that silently includes the trash is a different lie. Counted at
    /// all, because a collection whose records are all in the trash used to
    /// report itself empty, and deleting it took them along through
    /// `ON DELETE CASCADE` — against the promise of 30 days that the user was
    /// given when they deleted them (#217).
    pub trashed: i64,
    /// Anlagen der Sammlung (#431).
    ///
    /// Sie zählen aus demselben Grund wie der Papierkorb — und aus einem
    /// schärferen: eine Anlage ist Arbeit, die in keinem Modell steckt. Name,
    /// Beschreibung, Spurweite, Gleissystem und die ganze Zusammenstellung
    /// hängen an der Zeile in `layouts`, und für sie gibt es **keine
    /// 30-Tage-Frist**. Die Kaskade aus Migration 9 nimmt sie endgültig mit.
    ///
    /// Bis 1.4.6 zählte diese Struktur Modelle, Züge und Papierkorb. Eine
    /// Sammlung, in der nur eine Anlage stand, meldete sich damit leer.
    pub layouts: i64,
}

impl CollectionContents {
    /// True only when nothing at all hangs off the collection.
    ///
    /// The trash counts. It is the whole point of a trash that what is in it
    /// still exists.
    pub fn is_empty(self) -> bool {
        self.items == 0 && self.trains == 0 && self.trashed == 0 && self.layouts == 0
    }
}

/// Whether the caller has accepted losing the contents.
///
/// An enum rather than a `bool`: `delete(id, true)` at a call site says nothing
/// about what `true` means, and this is a decision no one should make by
/// accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteMode {
    /// Refuse if anything is inside.
    OnlyIfEmpty,
    /// The user has seen what is inside and confirmed.
    IncludingContents,
}

#[derive(Debug)]
pub struct CollectionService<'a> {
    db: &'a Database,
}

impl<'a> CollectionService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// All collections, in the order the user arranged them.
    pub fn list(&self) -> Result<Vec<Collection>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, name, description, is_default, sort_order \
                     FROM collections ORDER BY sort_order, name COLLATE NOCASE",
                )?;
                let rows = stmt.query_map([], row_to_collection)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Liste Ihrer Sammlungen ließ sich nicht laden.",
                    "The list of your collections could not be loaded.",
                )
            })
    }

    pub fn get(&self, id: i64) -> Result<Collection, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT id, name, description, is_default, sort_order \
                     FROM collections WHERE id = ?1",
                    [id],
                    row_to_collection,
                )
                .optional()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Sammlung ließ sich nicht laden.",
                    "The collection could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::COLLECTION_NOT_FOUND).with_detail(format!("get id={id}"))
            })
    }

    /// The collection to show on first start, creating it if needed.
    ///
    /// A brand new user must land somewhere they can immediately add a record;
    /// an empty collection list with a "create one first" prompt is a wall, not
    /// a start (Z-7).
    pub fn ensure_default(&self) -> Result<Collection, AppError> {
        if let Some(existing) = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT id, name, description, is_default, sort_order \
                     FROM collections WHERE is_default = 1 ORDER BY id LIMIT 1",
                    [],
                    row_to_collection,
                )
                .optional()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Standardsammlung ließ sich nicht bestimmen.",
                    "The default collection could not be determined.",
                )
            })?
        {
            return Ok(existing);
        }

        // A database can hold collections without any of them being marked as
        // default — for instance after an import. Promote the first one rather
        // than adding a second empty drawer next to it.
        if let Some(id) = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT id FROM collections ORDER BY id LIMIT 1",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Sammlungen ließen sich nicht lesen.",
                    "The collections could not be read.",
                )
            })?
        {
            self.db
                .with_connection(|conn| {
                    conn.execute("UPDATE collections SET is_default = 1 WHERE id = ?1", [id])
                })
                .map_err(|fehler| {
                    database_failure(
                        &fehler,
                        "Die Standardsammlung ließ sich nicht setzen.",
                        "The default collection could not be set.",
                    )
                })?;
            return self.get(id);
        }

        self.create_internal(DEFAULT_COLLECTION_NAME, None, true)
    }

    pub fn create(&self, name: &str, description: Option<&str>) -> Result<Collection, AppError> {
        self.create_internal(name, description, false)
    }

    fn create_internal(
        &self,
        name: &str,
        description: Option<&str>,
        is_default: bool,
    ) -> Result<Collection, AppError> {
        let name = normalise_name(name)?;
        let description = normalise_optional(description);

        let id = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO collections (name, description, is_default, sort_order) \
                     VALUES (?1, ?2, ?3, (SELECT coalesce(max(sort_order), 0) + 1 FROM collections))",
                    rusqlite::params![&name, &description, is_default],
                )?;
                Ok(conn.last_insert_rowid())
            })
            .map_err(|error| {
                name_conflict_or(
                    error,
                    "Die Sammlung ließ sich nicht anlegen.",
                    "The collection could not be created.",
                )
            })?;

        tracing::info!(collection_id = id, "Sammlung angelegt");
        self.get(id)
    }

    pub fn rename(&self, id: i64, new_name: &str) -> Result<Collection, AppError> {
        let name = normalise_name(new_name)?;
        self.get(id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE collections SET name = ?1, updated_at = datetime('now') WHERE id = ?2",
                    rusqlite::params![&name, id],
                )
            })
            .map_err(|error| {
                name_conflict_or(
                    error,
                    "Die Sammlung ließ sich nicht umbenennen.",
                    "The collection could not be renamed.",
                )
            })?;

        self.get(id)
    }

    pub fn set_description(
        &self,
        id: i64,
        description: Option<&str>,
    ) -> Result<Collection, AppError> {
        self.get(id)?;
        let description = normalise_optional(description);

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE collections SET description = ?1, updated_at = datetime('now') \
                     WHERE id = ?2",
                    rusqlite::params![&description, id],
                )
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Beschreibung ließ sich nicht speichern.",
                    "The description could not be saved.",
                )
            })?;

        self.get(id)
    }

    /// What would be lost by deleting this collection.
    ///
    /// The interface shows these numbers before asking for confirmation —
    /// "3 Datensätze und 1 Zug" is a decision, "Wirklich löschen?" is a guess.
    pub fn contents(&self, id: i64) -> Result<CollectionContents, AppError> {
        self.get(id)?;

        self.db
            .with_connection(|conn| {
                let items = conn.query_row(
                    "SELECT count(*) FROM items WHERE collection_id = ?1 AND deleted_at IS NULL",
                    [id],
                    |row| row.get(0),
                )?;
                let trains = conn.query_row(
                    "SELECT count(*) FROM trains WHERE collection_id = ?1",
                    [id],
                    |row| row.get(0),
                )?;
                let trashed = conn.query_row(
                    "SELECT count(*) FROM items WHERE collection_id = ?1 AND deleted_at IS NOT NULL",
                    [id],
                    |row| row.get(0),
                )?;
                let layouts = conn.query_row(
                    "SELECT count(*) FROM layouts WHERE collection_id = ?1",
                    [id],
                    |row| row.get(0),
                )?;
                Ok(CollectionContents {
                    items,
                    trains,
                    trashed,
                    layouts,
                })
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Der Inhalt der Sammlung ließ sich nicht ermitteln.",
                    "The contents of the collection could not be determined.",
                )
            })
    }

    /// Deletes a collection, refusing anything that would surprise the user.
    pub fn delete(&self, id: i64, mode: DeleteMode) -> Result<(), AppError> {
        self.get(id)?;

        let total: i64 = self
            .db
            .with_connection(|conn| {
                conn.query_row("SELECT count(*) FROM collections", [], |r| r.get(0))
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Sammlungen ließen sich nicht zählen.",
                    "The collections could not be counted.",
                )
            })?;

        if total <= 1 {
            return Err(AppError::new(&catalog::COLLECTION_LAST_ONE)
                .with_detail(format!("delete_last id={id}")));
        }

        let contents = self.contents(id)?;
        if mode == DeleteMode::OnlyIfEmpty && !contents.is_empty() {
            return Err(AppError::new(&catalog::COLLECTION_NOT_EMPTY)
                .with_reason_en(
                    format!(
                        "Sie enthält noch {} Datensätze, {} im Papierkorb, {} Züge und {} Anlagen.",
                        contents.items, contents.trashed, contents.trains, contents.layouts
                    ),
                    format!(
                        "It still holds {} records, {} in the wastebasket, {} trains and {} layouts.",
                        contents.items, contents.trashed, contents.trains, contents.layouts
                    ),
                )
                .with_detail(format!(
                    "delete_non_empty id={id} items={} trashed={} trains={} layouts={}",
                    contents.items, contents.trashed, contents.trains, contents.layouts
                )));
        }

        // Child rows go with it through ON DELETE CASCADE (see migration 1).
        self.db
            .with_connection(|conn| conn.execute("DELETE FROM collections WHERE id = ?1", [id]))
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Sammlung ließ sich nicht löschen.",
                    "The collection could not be deleted.",
                )
            })?;

        tracing::info!(
            collection_id = id,
            items = contents.items,
            trains = contents.trains,
            layouts = contents.layouts,
            "Sammlung gelöscht"
        );

        // Never leave the user without a default to return to.
        self.ensure_default()?;
        Ok(())
    }

    /// Applies a new order, given the ids top to bottom.
    pub fn reorder(&self, ids_in_order: &[i64]) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (position, id) in ids_in_order.iter().enumerate() {
                    tx.execute(
                        "UPDATE collections SET sort_order = ?1 WHERE id = ?2",
                        rusqlite::params![position as i64, id],
                    )?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die neue Reihenfolge ließ sich nicht speichern.",
                    "The new order could not be saved.",
                )
            })
    }
}

fn row_to_collection(row: &rusqlite::Row<'_>) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        is_default: row.get(3)?,
        sort_order: row.get(4)?,
    })
}

fn normalise_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(&catalog::COLLECTION_NAME_EMPTY));
    }
    Ok(trimmed.to_owned())
}

/// Turns blank input into "no value" so the database never holds a row whose
/// description is three spaces.
fn normalise_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn database_failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("collection_query_failed")
}

/// Turns SQLite's uniqueness complaint into the sentence the user needs.
fn name_conflict_or(error: rusqlite::Error, fallback: &str, fallback_en: &str) -> AppError {
    let is_unique_violation = matches!(
        &error,
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.code == rusqlite::ErrorCode::ConstraintViolation
    );

    if is_unique_violation {
        AppError::new(&catalog::COLLECTION_NAME_TAKEN).with_detail("unique_name")
    } else {
        database_failure(&error, fallback, fallback_en)
    }
}
