//! Field catalogues: what a field offers the user to pick from (#151).
//!
//! A catalogue is switched on per field, and its entries come from up to two
//! places: the ones that apply everywhere, and the ones that apply to a single
//! collection. Turning that into the one list the form shows is the whole job
//! of this module.
//!
//! Three rules decide the outcome, and each of them is visible on screen:
//!
//! * **The more specific setting wins.** A row for this collection beats the
//!   general one; without a row anywhere, the catalogue is off. „Off" and „on
//!   but empty" are different answers — the first draws a text field, the
//!   second an empty choice — so they never collapse into one another.
//! * **A value appears once.** Comparison folds case and diacritics exactly the
//!   way the search does, and on a tie the collection's own entry wins. Anything
//!   else would make adding your own spelling a no-op.
//! * **Origin is shown, not sorted by.** Position first, then the value itself.
//!   Ordering by origin would split the list into two blocks and leave the user
//!   searching both.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog as codes, AppError};
use crate::services::import_export::ImportReport;

/// Fields that may carry a catalogue.
///
/// An allow-list, because the name reaches the statement text as a bound value
/// and, more importantly, because the interface must not be able to ask for a
/// catalogue on something that cannot sensibly have one (Z-9, same reasoning as
/// `SearchService::FILTERABLE_FIELDS`).
///
/// Every text field of a record except the ones below — the rule the client
/// released (Entscheidung F1). Which field
/// actually *has* a catalogue is user data and lives in `catalog_fields` — this
/// list only says which ones may.
///
/// **37 today, not the 29 the decision counted.** The record has grown since —
/// the four track figures came with #441 — and the rule stayed the same, so the
/// number moved with it. `crates/eisenbahn-app/tests/funktionen.rs` counts this
/// list and holds the documents against it; a number written down here would be
/// one more place to forget.
///
/// Diese Liste und die drei darunter teilen jede Textspalte von `items` ein.
/// Dass sie sich dabei mit `IMPORTABLE_FIELDS` in `import_export.rs` deckt,
/// hält `tests/feldnamen.rs` fest (#507).
pub const CATALOGABLE_FIELDS: &[&str] = &[
    "catalog_name",
    "manufacturer",
    "category",
    "gattung",
    "railway_administration",
    "axle_arrangement",
    "scale",
    "epoch",
    "series",
    "edition",
    "digital_system",
    "drive_type",
    "power_system",
    "interface",
    "decoder_manufacturer",
    "decoder_type",
    "presence",
    "value_source",
    "seller",
    "buyer",
    "sale_status",
    "coupling",
    "train_class",
    "storage_location",
    "condition",
    "color",
    "geared",
    "original_packaging",
    "limited_edition",
    "played",
    "spring_buffer",
    "traction_tires",
    "interior_lighting",
    "smoke_generator",
    "sound",
    "top_signal",
    // Die Bauform eines Gleisstücks (#441). Die einzige der vier Kennzahlen mit
    // einem Katalog: Länge, Radius und Winkel sind Zahlen, die Bauform ist eine
    // Handvoll wiederkehrender Wörter — genau der Fall, für den es die Kataloge
    // gibt.
    "track_kind",
];

/// Text fields that are prose. A catalogue of paragraphs helps nobody.
pub const FREE_TEXT_FIELDS: &[&str] = &[
    "model_description",
    "prototype_description",
    "notes",
    "decoder_cvs",
];

/// Text fields that identify one single record or one single model.
///
/// Excluded for a structural reason, not a matter of taste: their values are
/// unique by definition. A catalogue there would ask the user to pick an
/// inventory number that is already taken.
pub const IDENTIFIER_FIELDS: &[&str] = &[
    "name",
    // Ein Datum ist bei jedem Datensatz ein anderes — ein Katalog dafür
    // verlangte, ein schon vergebenes auszuwählen (#264, #267).
    "last_seen_at",
    "value_date",
    "purchase_date",
    "sale_date",
    "inventory_number",
    "catalog_number",
    "article_number",
    "operating_number",
    "digital_address",
];

/// Text columns the application maintains. The user never types into them.
pub const MANAGED_FIELDS: &[&str] = &["area", "deleted_at", "created_at", "updated_at"];

/// Where the entries of a catalogue are taken from.
///
/// Serialised in lower case, the same spelling the column holds and the same
/// one the commands accept. Serde's default is the variant name — and a value
/// that comes back as `"Combined"` but has to go out as `"combined"` is a trap
/// that only springs at the far end of the bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CatalogScope {
    /// Only what applies everywhere.
    Global,
    /// Only what belongs to this collection.
    Collection,
    /// Both, merged.
    Combined,
}

impl CatalogScope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Collection => "collection",
            Self::Combined => "combined",
        }
    }

    /// Anything unknown reads as `Combined`.
    ///
    /// A `CHECK` keeps the column to the three values, so this can only be
    /// reached by a database written by something else — and showing a merged
    /// list is the harmless answer.
    fn from_str(text: &str) -> Self {
        match text {
            "global" => Self::Global,
            "collection" => Self::Collection,
            _ => Self::Combined,
        }
    }
}

/// Where a single entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogOrigin {
    /// Applies in every collection.
    Global,
    /// Belongs to the collection that was asked about.
    Collection,
}

/// How a field's catalogue is configured, once resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogSetting {
    pub field_name: String,
    pub enabled: bool,
    pub scope: CatalogScope,
    /// True when this collection has a setting of its own rather than following
    /// the general one. The interface says so, so nobody wonders why a change
    /// „did not work" — it did, just not here.
    pub collection_specific: bool,
}

/// One entry of a resolved catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogEntry {
    pub id: i64,
    pub value: String,
    pub sort_order: i64,
    pub active: bool,
    /// Shipped entries can be reordered and hidden, but not deleted.
    pub is_system: bool,
    pub origin: CatalogOrigin,
    /// In **dieser** Sammlung ausgeblendet (#261).
    ///
    /// Nur die Pflegeansicht sieht solche Einträge; das Formular bekommt sie
    /// gar nicht erst. Ohne dieses Feld war Ausblenden eine Falle: der Eintrag
    /// verschwand auch aus der Pflege, und niemand konnte ihn je wieder
    /// hervorholen.
    pub hidden: bool,
}

/// The comparison form of a value: trimmed, then folded like the search folds.
///
/// **The one place this formula exists.** The database cannot enforce it — an
/// application-defined function backs neither a generated column nor a `CHECK`
/// without making the file unreadable for anything that does not register it
/// (#150). So it is enforced here instead, and everything that writes an entry
/// goes through this function.
pub fn normalize(value: &str) -> String {
    crate::services::search::fold(value.trim())
}

/// True when `field` is allowed to carry a catalogue.
pub fn is_catalogable(field: &str) -> bool {
    catalogable_name(field).is_some()
}

/// The constant behind a field name, or `None` when it may not carry a catalogue.
///
/// Callers that name a **column** need the constant and not the text they were
/// handed: a column cannot travel as a bound value, so the only defence is that
/// the name never came from outside (Z-9). The same move [`allow`] makes, and
/// the reason the seed in `settings.rs` may name one at all.
#[must_use]
pub fn catalogable_name(field: &str) -> Option<&'static str> {
    CATALOGABLE_FIELDS
        .iter()
        .copied()
        .find(|name| *name == field)
}

#[derive(Debug)]
pub struct CatalogService<'a> {
    db: &'a Database,
}

impl<'a> CatalogService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// How the catalogue of `field` is configured in `collection_id`.
    pub fn setting(&self, field: &str, collection_id: i64) -> Result<CatalogSetting, AppError> {
        let field = allow(field)?;

        // Die spezifische Zeile zuerst, die allgemeine als Rückfall. In einer
        // Abfrage, damit zwischen beiden nichts dazwischenkommt.
        let row: Option<(bool, String, bool)> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT enabled, scope, collection_id IS NOT NULL FROM catalog_fields \
                     WHERE field_name = ?1 AND (collection_id = ?2 OR collection_id IS NULL) \
                     ORDER BY collection_id IS NULL \
                     LIMIT 1",
                    rusqlite::params![field, collection_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
            })
            .map_err(|_| {
                unreachable_db(
                    "Die Katalogeinstellung ließ sich nicht laden.",
                    "The catalogue setting could not be loaded.",
                )
            })?;

        Ok(match row {
            Some((enabled, scope, specific)) => CatalogSetting {
                field_name: field.to_owned(),
                enabled,
                scope: CatalogScope::from_str(&scope),
                collection_specific: specific,
            },
            None => CatalogSetting {
                field_name: field.to_owned(),
                enabled: false,
                scope: CatalogScope::Combined,
                collection_specific: false,
            },
        })
    }

    /// The list the form offers: merged, deduplicated, ordered.
    ///
    /// Hidden and deactivated entries are left out. What the maintenance screen
    /// needs instead is [`Self::all_entries`].
    pub fn entries(&self, field: &str, collection_id: i64) -> Result<Vec<CatalogEntry>, AppError> {
        self.collect(field, collection_id, false)
    }

    /// Everything the maintenance screen has to show — deactivated entries
    /// included, because they still sit in records and have to be reachable.
    pub fn all_entries(
        &self,
        field: &str,
        collection_id: i64,
    ) -> Result<Vec<CatalogEntry>, AppError> {
        self.collect(field, collection_id, true)
    }

    fn collect(
        &self,
        field: &str,
        collection_id: i64,
        include_inactive: bool,
    ) -> Result<Vec<CatalogEntry>, AppError> {
        let field = allow(field)?;
        let scope = self.setting(field, collection_id)?.scope;

        // Ausgeblendetes fällt schon in SQL heraus, Deaktiviertes je nach
        // Aufrufer. Die Dublettenauflösung steht darunter in Rust: sie braucht
        // den Vergleich „spezifisch schlägt allgemein", und den in SQL zu
        // schreiben macht die Abfrage länger als die Regel wert ist.
        let sql = format!(
            "SELECT e.id, e.value, e.sort_order, e.active, e.is_system, e.collection_id, \
                    e.normalized, \
                    EXISTS ( \
                        SELECT 1 FROM catalog_hidden h \
                        WHERE h.entry_id = e.id AND h.collection_id = ?2 \
                    ) AS hidden \
             FROM catalog_entries e \
             WHERE e.field_name = ?1 \
               AND {source} \
               AND ({include_inactive} OR e.active = 1) \
               AND ({include_inactive} OR NOT EXISTS ( \
                   SELECT 1 FROM catalog_hidden h \
                   WHERE h.entry_id = e.id AND h.collection_id = ?2 \
               )) \
             ORDER BY e.sort_order, e.value COLLATE NOCASE, e.id",
            source = match scope {
                CatalogScope::Global => "e.collection_id IS NULL",
                CatalogScope::Collection => "e.collection_id = ?2",
                CatalogScope::Combined => "(e.collection_id IS NULL OR e.collection_id = ?2)",
            },
            include_inactive = i64::from(include_inactive),
        );

        let rows: Vec<(CatalogEntry, String)> = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt
                    .query_map(rusqlite::params![field, collection_id], |row| {
                        let owner: Option<i64> = row.get(5)?;
                        Ok((
                            CatalogEntry {
                                id: row.get(0)?,
                                value: row.get(1)?,
                                sort_order: row.get(2)?,
                                active: row.get(3)?,
                                is_system: row.get(4)?,
                                origin: if owner.is_some() {
                                    CatalogOrigin::Collection
                                } else {
                                    CatalogOrigin::Global
                                },
                                hidden: row.get(7)?,
                            },
                            row.get::<_, String>(6)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .map_err(|_| {
                unreachable_db(
                    "Die Auswahlliste ließ sich nicht laden.",
                    "The list of choices could not be loaded.",
                )
            })?;

        Ok(dedupe(rows))
    }
}

/// Keeps one entry per folded value: the collection's own beats the global one.
///
/// Order is preserved — the winner takes the losing entry's place if it came
/// first, so switching a value from global to collection-specific does not make
/// it jump.
fn dedupe(rows: Vec<(CatalogEntry, String)>) -> Vec<CatalogEntry> {
    let mut out: Vec<CatalogEntry> = Vec::with_capacity(rows.len());
    // Faltung → Stelle in `out`. Bei fünftausend Einträgen ist die lineare
    // Suche sonst der teuerste Teil der Auflösung.
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for (entry, normalized) in rows {
        match seen.get(&normalized) {
            Some(&position) => {
                let vorhanden = out.get(position).map(|e| e.origin);
                if entry.origin == CatalogOrigin::Collection
                    && vorhanden == Some(CatalogOrigin::Global)
                {
                    if let Some(platz) = out.get_mut(position) {
                        *platz = entry;
                    }
                }
            }
            None => {
                seen.insert(normalized, out.len());
                out.push(entry);
            }
        }
    }

    out
}

/// Confirms a field may carry a catalogue before its name goes anywhere.
fn allow(field: &str) -> Result<&'static str, AppError> {
    catalogable_name(field).ok_or_else(|| {
        // Drei Gründe, und der Nutzer soll den richtigen hören — in seiner
        // Sprache, deshalb paarweise (#504).
        let (reason, reason_en) = if FREE_TEXT_FIELDS.contains(&field) {
            (
                "Für ein Beschreibungsfeld lässt sich kein Katalog anlegen — dort steht \
                 Fließtext, kein wiederkehrender Wert.",
                "A description field cannot have a catalogue — it holds running text, \
                 not a recurring value.",
            )
        } else if IDENTIFIER_FIELDS.contains(&field) {
            (
                "Für dieses Feld lässt sich kein Katalog anlegen: sein Wert ist bei jedem \
                 Datensatz ein anderer.",
                "This field cannot have a catalogue: its value differs from record to \
                 record.",
            )
        } else {
            (
                "Für dieses Feld lässt sich kein Katalog anlegen.",
                "This field cannot have a catalogue.",
            )
        };

        AppError::new(&codes::CATALOG_FIELD_NOT_ALLOWED)
            .with_reason_en(reason.to_owned(), reason_en.to_owned())
            .with_detail("catalog_field_not_allowed")
    })
}

fn unreachable_db(reason: &str, reason_en: &str) -> AppError {
    AppError::new(&codes::DATABASE_UNREACHABLE)
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("catalog_query_failed")
}

// --- Pflegen (#152) ---------------------------------------------------------

/// Where a new entry belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogTarget {
    /// Applies in every collection.
    Global,
    /// Belongs to this collection alone.
    Collection(i64),
}

impl CatalogTarget {
    fn collection_id(self) -> Option<i64> {
        match self {
            Self::Global => None,
            Self::Collection(id) => Some(id),
        }
    }
}

/// How often an entry's value actually occurs in records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogUsage {
    pub total: i64,
    /// `(collection_id, count)`, in collection order. The user should see
    /// *where* a deletion would land, not only how often.
    pub per_collection: Vec<(i64, i64)>,
    /// Wie oft der Wert in **Papierkorbdatensätzen** steht (#228).
    ///
    /// Getrennt von `total`, weil „steht in 3 Datensätzen" drei meinen muss,
    /// die man sieht. Gezählt trotzdem: ein Wert, den nur der Papierkorb trägt,
    /// galt als unbenutzt und ließ sich ohne Ersatz löschen — und der
    /// wiederhergestellte Datensatz trug dann einen Wert, den der Katalog nicht
    /// mehr kennt.
    pub in_trash: i64,
}

/// One entry as it sits in the database, before any resolving.
struct StoredEntry {
    id: i64,
    field_name: String,
    collection_id: Option<i64>,
    value: String,
    normalized: String,
    is_system: bool,
}

impl<'a> CatalogService<'a> {
    /// Adds an entry at the end of the list.
    ///
    /// „Am Ende" heißt: hinter allem, was für dieses Feld schon da ist —
    /// unabhängig vom Geltungsbereich. Zählte jeder Bereich für sich, schöben
    /// sich globale und sammlungseigene Einträge in der aufgelösten Liste
    /// ineinander, und ein neu angelegter Wert stünde irgendwo in der Mitte.
    ///
    /// A value that already exists after folding is reported rather than added
    /// a second time: two spellings of one value in one list is exactly what a
    /// catalogue is there to prevent.
    pub fn add(
        &self,
        field: &str,
        target: CatalogTarget,
        value: &str,
    ) -> Result<CatalogEntry, AppError> {
        let field = allow(field)?;
        let value = value.trim();
        if value.is_empty() {
            return Err(
                AppError::new(&codes::CATALOG_ENTRY_EMPTY).with_detail("catalog_entry_empty")
            );
        }
        let normalized = normalize(value);
        let owner = target.collection_id();

        // Die Position wird zurückgelesen, nicht angenommen: eine Oberfläche,
        // die den Rückgabewert in ihre Liste einsortiert, setzte den neuen
        // Eintrag sonst an den Anfang statt ans Ende — bis zum nächsten Laden.
        let (id, sort_order) = self
            .db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO catalog_entries \
                     (field_name, collection_id, value, normalized, sort_order) \
                     VALUES (?1, ?2, ?3, ?4, \
                        (SELECT coalesce(max(sort_order), -1) + 1 FROM catalog_entries \
                         WHERE field_name = ?1))",
                    rusqlite::params![field, owner, value, &normalized],
                )?;
                let id = conn.last_insert_rowid();
                let sort_order: i64 = conn.query_row(
                    "SELECT sort_order FROM catalog_entries WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )?;
                Ok((id, sort_order))
            })
            .map_err(|error| duplicate_or(error, value))?;

        tracing::info!(field = field, entry_id = id, "Katalogeintrag angelegt");

        Ok(CatalogEntry {
            id,
            value: value.to_owned(),
            sort_order,
            active: true,
            is_system: false,
            origin: match owner {
                Some(_) => CatalogOrigin::Collection,
                None => CatalogOrigin::Global,
            },
            hidden: false,
        })
    }

    /// Renames an entry and carries every record that used it along.
    ///
    /// Returns how many records changed. Leaving them behind would turn each of
    /// them into a value the catalogue does not know — a correction of spelling
    /// would produce a screen full of warnings.
    ///
    /// Renaming onto an existing value is refused rather than merged: merging
    /// is a decision about someone else's data, and the user takes it through
    /// [`Self::delete`] with a replacement.
    pub fn rename(&self, entry_id: i64, new_value: &str) -> Result<usize, AppError> {
        let new_value = new_value.trim();
        if new_value.is_empty() {
            return Err(
                AppError::new(&codes::CATALOG_ENTRY_EMPTY).with_detail("catalog_entry_empty")
            );
        }
        let stored = self.stored(entry_id)?;
        // Wie beim Löschen. Ein umbenannter Systemeintrag hätte eine andere
        // Faltung, der Teilindex bei der nächsten Saat griffe nicht, und der
        // ursprüngliche Wert stünde beim nächsten Start wieder daneben — jetzt
        // zweimal dasselbe gemeint, einmal unlöschbar.
        if stored.is_system {
            return Err(AppError::new(&codes::CATALOG_ENTRY_SHIPPED)
                .with_reason_en(
                    format!("„{}“ gehört zur Grundausstattung.", stored.value),
                    format!("“{}” is part of the shipped set.", stored.value),
                )
                .with_detail("catalog_rename_system"));
        }
        let normalized = normalize(new_value);

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Erst die Datensätze, dann der Eintrag.
                //
                // Andersherum wäre billiger — der eindeutige Teilindex schlüge
                // zu, bevor ein Datensatz angefasst ist. Aber dann liefe der
                // Rückweg der Transaktion nie, und ein Test darüber prüfte
                // nichts. So ist der teure Fall der geprüfte Fall.
                let changed = tx.execute(
                    &update_records_sql(&stored.field_name),
                    rusqlite::params![stored.normalized, new_value, stored.collection_id],
                )?;
                tx.execute(
                    "UPDATE catalog_entries SET value = ?2, normalized = ?3 WHERE id = ?1",
                    rusqlite::params![entry_id, new_value, &normalized],
                )?;
                tx.commit()?;
                Ok(changed)
            })
            .map_err(|error| duplicate_or(error, new_value))
            .inspect(|changed| {
                tracing::info!(entry_id, changed = *changed, "Katalogeintrag umbenannt");
            })
    }

    /// Applies an order to the list one collection sees for one field.
    ///
    /// Entries not named keep their place behind the named ones. Both the field
    /// and the collection are part of the statement: an id from another field —
    /// a stale screen is enough — would otherwise jump to the front of a list
    /// nobody was looking at.
    pub fn reorder(
        &self,
        field: &str,
        collection_id: i64,
        ids_in_order: &[i64],
    ) -> Result<(), AppError> {
        let field = allow(field)?;

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Die Genannten nach vorn, in der genannten Folge. Die übrigen
                // rücken dahinter, ohne ihre Reihenfolge untereinander zu
                // verlieren — sonst würde ein Verschieben zweier Einträge den
                // Rest der Liste durcheinanderbringen.
                let offset = ids_in_order.len() as i64;
                tx.execute(
                    "UPDATE catalog_entries SET sort_order = sort_order + ?1 \
                     WHERE field_name = ?2 AND (collection_id IS NULL OR collection_id = ?3)",
                    rusqlite::params![offset, field, collection_id],
                )?;
                for (position, id) in ids_in_order.iter().enumerate() {
                    tx.execute(
                        "UPDATE catalog_entries SET sort_order = ?1 \
                         WHERE id = ?2 AND field_name = ?3 \
                           AND (collection_id IS NULL OR collection_id = ?4)",
                        rusqlite::params![position as i64, id, field, collection_id],
                    )?;
                }
                tx.commit()
            })
            .map_err(|_| {
                unreachable_db(
                    "Die neue Reihenfolge ließ sich nicht speichern.",
                    "The new order could not be saved.",
                )
            })
    }

    /// How often the entry's value occurs in records, in total and per collection.
    pub fn usage(&self, entry_id: i64) -> Result<CatalogUsage, AppError> {
        let stored = self.stored(entry_id)?;

        let per_collection: Vec<(i64, i64)> = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "SELECT i.collection_id, count(*) FROM items i \
                     WHERE {} \
                     GROUP BY i.collection_id ORDER BY i.collection_id",
                    records_matching(&stored.field_name, "?2", true)
                ))?;
                let rows = stmt
                    .query_map(
                        rusqlite::params![stored.normalized, stored.collection_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .map_err(|_| {
                unreachable_db(
                    "Die Verwendung ließ sich nicht ermitteln.",
                    "The use of this value could not be determined.",
                )
            })?;

        let in_trash: i64 = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    &format!(
                        "SELECT count(*) FROM items i WHERE i.deleted_at IS NOT NULL AND {}",
                        records_matching(&stored.field_name, "?2", false)
                    ),
                    rusqlite::params![stored.normalized, stored.collection_id],
                    |row| row.get(0),
                )
            })
            .unwrap_or(0);

        Ok(CatalogUsage {
            total: per_collection.iter().map(|(_, count)| count).sum(),
            per_collection,
            in_trash,
        })
    }

    /// Removes an entry, moving records that used it onto `replacement`.
    ///
    /// Returns how many records changed. Without a replacement, an entry that
    /// is in use is refused — a deletion must not leave records with an empty
    /// field unless someone decided that.
    pub fn delete(&self, entry_id: i64, replacement: Option<&str>) -> Result<usize, AppError> {
        let stored = self.stored(entry_id)?;
        if stored.is_system {
            return Err(AppError::new(&codes::CATALOG_ENTRY_SHIPPED)
                .with_reason_en(
                    format!("„{}“ gehört zur Grundausstattung.", stored.value),
                    format!("“{}” is part of the shipped set.", stored.value),
                )
                .with_detail("catalog_delete_system"));
        }

        let usage = self.usage(entry_id)?;
        let replacement = replacement.map(str::trim).filter(|text| !text.is_empty());
        let mut geschrieben: Option<String> = None;

        // Auch der Papierkorb zählt (#228): er ist das, was hier
        // unwiederbringlich verloren ginge.
        if usage.total + usage.in_trash > 0 && replacement.is_none() {
            return Err(AppError::new(&codes::CATALOG_ENTRY_IN_USE)
                .with_reason_en(
                    format!(
                        "„{}“ steht in {} {}.",
                        stored.value,
                        usage.total,
                        if usage.total == 1 {
                            "Datensatz"
                        } else {
                            "Datensätzen"
                        }
                    ),
                    format!(
                        "“{}” appears in {} {}.",
                        stored.value,
                        usage.total,
                        if usage.total == 1 {
                            "record"
                        } else {
                            "records"
                        }
                    ),
                )
                .with_detail("catalog_delete_in_use"));
        }

        // Ein Ersatzwert, den der Katalog nicht führt, schriebe einen Tippfehler
        // in alle betroffenen Datensätze — in einem geschlossenen Katalog,
        // dessen ganzer Zweck es ist, das zu verhindern (#228).
        if let Some(text) = replacement {
            // Über alle Geltungsbereiche des Feldes gefragt: ein Eintrag, den
            // die eine Sammlung führt und die andere nicht, ist trotzdem ein
            // Katalogeintrag — und der Nutzer sieht in der Auswahl, was gilt.
            let gefaltet = normalize(text);
            let bekannt: Option<String> = self
                .db
                .with_connection(|conn| {
                    conn.query_row(
                        "SELECT value FROM catalog_entries \
                         WHERE field_name = ?1 AND normalized = ?2 AND id <> ?3 \
                         ORDER BY collection_id IS NULL DESC, id LIMIT 1",
                        rusqlite::params![stored.field_name, gefaltet, entry_id],
                        |row| row.get(0),
                    )
                })
                .ok();

            let Some(schreibweise) = bekannt else {
                return Err(AppError::new(&codes::CATALOG_REPLACEMENT_UNKNOWN)
                    .with_reason_en(
                        format!("„{text}“ steht nicht im Katalog."),
                        format!("“{text}” is not in the catalogue."),
                    )
                    .with_detail("catalog_replacement_unknown"));
            };
            // Die Schreibweise des Katalogs, nicht die getippte: „Marklin" und
            // „Märklin" fallen nach der Faltung zusammen, und in den Datensätzen
            // soll stehen, was der Katalog führt.
            geschrieben = Some(schreibweise);
        }

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                let changed = match geschrieben.as_deref() {
                    Some(text) => tx.execute(
                        &update_records_sql(&stored.field_name),
                        rusqlite::params![stored.normalized, text, stored.collection_id],
                    )?,
                    None => 0,
                };
                tx.execute("DELETE FROM catalog_entries WHERE id = ?1", [entry_id])?;
                tx.commit()?;
                Ok(changed)
            })
            .map_err(|_| {
                unreachable_db(
                    "Der Eintrag ließ sich nicht entfernen.",
                    "The entry could not be removed.",
                )
            })
            .inspect(|changed| {
                tracing::info!(entry_id, changed = *changed, "Katalogeintrag entfernt");
            })
    }

    /// Takes an entry out of the offered list without touching records.
    ///
    /// The way to retire a shipped value, and the gentle way to retire any
    /// other: the entry stays visible in maintenance, and records keep it.
    pub fn set_active(&self, entry_id: i64, active: bool) -> Result<(), AppError> {
        self.stored(entry_id)?;
        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE catalog_entries SET active = ?2 WHERE id = ?1",
                    rusqlite::params![entry_id, i64::from(active)],
                )
            })
            .map(|_| ())
            .map_err(|_| {
                unreachable_db(
                    "Der Eintrag ließ sich nicht ändern.",
                    "The entry could not be changed.",
                )
            })
    }

    /// Hides a global entry in one collection, or shows it again.
    ///
    /// Only global entries: an entry that belongs to one collection is deleted
    /// or deactivated there. Two ways to the same end is two ways to drift.
    pub fn set_hidden(
        &self,
        entry_id: i64,
        collection_id: i64,
        hidden: bool,
    ) -> Result<(), AppError> {
        let stored = self.stored(entry_id)?;
        if stored.collection_id.is_some() {
            return Err(AppError::new(&codes::CATALOG_HIDE_NOT_GLOBAL)
                .with_detail("catalog_hide_not_global"));
        }

        self.db
            .with_connection(|conn| {
                if hidden {
                    conn.execute(
                        "INSERT OR IGNORE INTO catalog_hidden (entry_id, collection_id) \
                         VALUES (?1, ?2)",
                        rusqlite::params![entry_id, collection_id],
                    )
                } else {
                    conn.execute(
                        "DELETE FROM catalog_hidden WHERE entry_id = ?1 AND collection_id = ?2",
                        rusqlite::params![entry_id, collection_id],
                    )
                }
            })
            .map(|_| ())
            .map_err(|_| {
                unreachable_db(
                    "Die Ausblendung ließ sich nicht ändern.",
                    "The entry could not be shown or hidden.",
                )
            })
    }

    /// Switches a catalogue on or off, generally or for one collection.
    ///
    /// The scope is kept when switching off, so switching back on restores what
    /// was there rather than a default (#157).
    pub fn set_setting(
        &self,
        field: &str,
        collection_id: Option<i64>,
        enabled: bool,
        scope: CatalogScope,
    ) -> Result<(), AppError> {
        let field = allow(field)?;

        self.db
            .with_connection(|conn| {
                // Kein Upsert: die Eindeutigkeit hängt an zwei Teilindizes, und
                // ein `ON CONFLICT` müsste beide benennen.
                let changed = conn.execute(
                    "UPDATE catalog_fields SET enabled = ?3, scope = ?4, \
                        updated_at = datetime('now') \
                     WHERE field_name = ?1 AND collection_id IS ?2",
                    rusqlite::params![field, collection_id, i64::from(enabled), scope.as_str()],
                )?;
                if changed == 0 {
                    conn.execute(
                        "INSERT INTO catalog_fields (field_name, collection_id, enabled, scope) \
                         VALUES (?1, ?2, ?3, ?4)",
                        rusqlite::params![field, collection_id, i64::from(enabled), scope.as_str()],
                    )?;
                }
                Ok(())
            })
            .map_err(|_| {
                unreachable_db(
                    "Die Katalogeinstellung ließ sich nicht speichern.",
                    "The catalogue setting could not be saved.",
                )
            })
            .inspect(|()| {
                tracing::info!(field = field, enabled, "Katalogeinstellung geändert");
            })
    }

    /// Drops a collection's own setting so the general one applies again.
    pub fn clear_setting(&self, field: &str, collection_id: i64) -> Result<(), AppError> {
        let field = allow(field)?;
        self.db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM catalog_fields WHERE field_name = ?1 AND collection_id = ?2",
                    rusqlite::params![field, collection_id],
                )
            })
            .map(|_| ())
            .map_err(|_| {
                unreachable_db(
                    "Die Katalogeinstellung ließ sich nicht zurücksetzen.",
                    "The catalogue setting could not be reset.",
                )
            })
    }

    fn stored(&self, entry_id: i64) -> Result<StoredEntry, AppError> {
        let found = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT id, field_name, collection_id, value, normalized, is_system \
                     FROM catalog_entries WHERE id = ?1",
                    [entry_id],
                    |row| {
                        Ok(StoredEntry {
                            id: row.get(0)?,
                            field_name: row.get(1)?,
                            collection_id: row.get(2)?,
                            value: row.get(3)?,
                            normalized: row.get(4)?,
                            is_system: row.get(5)?,
                        })
                    },
                )
                .optional()
            })
            .map_err(|_| {
                unreachable_db(
                    "Der Eintrag ließ sich nicht laden.",
                    "The entry could not be loaded.",
                )
            })?;

        let stored = found.ok_or_else(|| {
            AppError::new(&codes::CATALOG_ENTRY_NOT_FOUND).with_detail("catalog_entry_not_found")
        })?;
        // Der Feldname stammt aus der Datenbank, geht aber gleich in einen
        // Anweisungstext. Er wird deshalb genauso geprüft wie einer von außen —
        // und weitergereicht wird die **Konstante**, nicht der gelesene Text.
        let field = allow(&stored.field_name)?;
        let _ = stored.id;
        Ok(StoredEntry {
            field_name: field.to_owned(),
            ..stored
        })
    }
}

/// The records an entry's value applies to.
///
/// A global entry reaches every collection **except** those that have an entry
/// of their own for the same folded value — there, the value belongs to that
/// entry and renaming the general one must not reach it.
///
/// `only_active` is deliberately asymmetric between the two callers:
///
/// * **Counting** leaves the trash out. A record the user threw away is not
///   „in use", and asking them to name a replacement for it would be absurd.
/// * **Writing** takes the trash along. Deletion is reversible for 30 days
///   (Z-4); a record that comes back carrying a value the catalogue no longer
///   knows is exactly the silent damage this whole issue is against.
///
/// `column` comes from [`CATALOGABLE_FIELDS`] and is therefore a constant; both
/// values travel as bound parameters (Z-9).
fn records_matching(column: &str, scope: &str, only_active: bool) -> String {
    format!(
        "{trash} \
         {FOLD}(coalesce(i.{column}, '')) = ?1 \
         AND ({scope} IS NULL OR i.collection_id = {scope}) \
         AND NOT EXISTS ( \
             SELECT 1 FROM catalog_entries own \
             WHERE own.field_name = '{column}' \
               AND own.collection_id = i.collection_id \
               AND own.normalized = ?1 \
               AND {scope} IS NULL \
         )",
        FOLD = crate::services::search::FOLD_FUNCTION,
        trash = if only_active {
            "i.deleted_at IS NULL AND"
        } else {
            ""
        },
    )
}

/// `?1` faltet den alten Wert, `?2` ist der neue, `?3` der Geltungsbereich.
///
/// Die Nummern sind bewusst durchgereicht statt fest: dieselbe Bedingung dient
/// dem Zählen (dort ohne neuen Wert), und zwei Aufrufer, die verschiedene
/// Platzhalter meinen, war genau der Fehler, den die Tests hier gefangen haben.
fn update_records_sql(column: &str) -> String {
    format!(
        "UPDATE items SET {column} = ?2, updated_at = datetime('now') \
         WHERE id IN (SELECT i.id FROM items i WHERE {})",
        records_matching(column, "?3", false)
    )
}

/// A unique-index violation means the value is already in the list.
///
/// The **extended** code, not the primary one: a foreign key violation is a
/// `SQLITE_CONSTRAINT` too, and it happens for real — adding an entry to a
/// collection that another window has just deleted. Telling that user their
/// value „is already in the list" and advising them to rename the entry they
/// already have sends them looking for something that is not there.
fn duplicate_or(error: rusqlite::Error, value: &str) -> AppError {
    let is_conflict = matches!(
        &error,
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                || inner.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    );

    if is_conflict {
        AppError::new(&codes::CATALOG_ENTRY_DUPLICATE)
            .with_reason_en(
                format!("„{value}“ steht bereits in dieser Liste."),
                format!("“{value}” is already in this list."),
            )
            .with_detail("catalog_entry_duplicate")
    } else {
        unreachable_db(
            "Der Eintrag ließ sich nicht speichern.",
            "The entry could not be saved.",
        )
    }
}

// --- Bestandswerte (#153) ---------------------------------------------------

/// One value the records already hold, with everything needed to decide about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueProposal {
    /// The spelling to propose: the most common one. On a tie the database's
    /// ordering decides — with three spellings used once each there is no most
    /// common one, and every one of them is in [`Self::spellings`] anyway.
    pub value: String,
    /// The folded form all [`Self::spellings`] share.
    pub normalized: String,
    /// How many records carry any of the spellings.
    pub count: i64,
    /// Every spelling found, most common first. Shown next to the proposal so
    /// the user sees what they are deciding about — collapsing silently would
    /// be deciding about their text for them.
    pub spellings: Vec<String>,
}

/// A value that sits in records but not in the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForeignValue {
    pub value: String,
    pub count: i64,
}

impl<'a> CatalogService<'a> {
    /// What the records of one collection already hold for this field.
    ///
    /// Grouped by folded value, most common first, each group carrying the
    /// spellings it merged. Empty values and the trash are left out: neither is
    /// something the user would want to see in a catalogue.
    pub fn existing_values(
        &self,
        field: &str,
        collection_id: i64,
    ) -> Result<Vec<ValueProposal>, AppError> {
        let field = allow(field)?;

        // Getrimmt und gefaltet in SQL, gezählt in SQL, gruppiert in Rust: die
        // Gruppierung braucht die Schreibweisen in Häufigkeitsreihenfolge, und
        // das in einer Abfrage zu formulieren macht sie länger als die Regel.
        let rows: Vec<(String, String, i64)> = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "SELECT trim({field}) AS wert, {FOLD}(trim({field})) AS gefaltet, count(*) \
                     FROM items \
                     WHERE collection_id = ?1 AND deleted_at IS NULL \
                       AND {field} IS NOT NULL AND trim({field}) <> '' \
                     GROUP BY wert \
                     ORDER BY count(*) DESC, wert COLLATE NOCASE",
                    FOLD = crate::services::search::FOLD_FUNCTION,
                ))?;
                let rows = stmt
                    .query_map([collection_id], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .map_err(|_| {
                unreachable_db(
                    "Die vorhandenen Werte ließen sich nicht ermitteln.",
                    "The existing values could not be determined.",
                )
            })?;

        let mut groups: Vec<ValueProposal> = Vec::new();
        let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

        for (value, normalized, count) in rows {
            match seen.get(&normalized) {
                Some(&position) => {
                    if let Some(group) = groups.get_mut(position) {
                        group.count += count;
                        group.spellings.push(value);
                    }
                }
                None => {
                    seen.insert(normalized.clone(), groups.len());
                    groups.push(ValueProposal {
                        value: value.clone(),
                        normalized,
                        count,
                        spellings: vec![value],
                    });
                }
            }
        }

        // Die Gruppen sind nach der Häufigkeit ihrer *ersten* Schreibweise
        // sortiert, nicht nach der Summe. Nach dem Zusammenlegen kann eine
        // Gruppe eine andere überholt haben.
        groups.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.value.to_lowercase().cmp(&right.value.to_lowercase()))
        });
        Ok(groups)
    }

    /// Turns a selection of values into catalogue entries, in the given order.
    ///
    /// Returns how many were new. A value that is already there is skipped
    /// rather than reported: the user is picking from a list, and being stopped
    /// by an error for choosing the same thing twice would be a poor reward.
    ///
    /// **No record is touched.** Adopting fills the catalogue; what the records
    /// hold is their own business until the user says otherwise (Entscheidung F3).
    pub fn adopt(
        &self,
        field: &str,
        target: CatalogTarget,
        values: &[&str],
    ) -> Result<usize, AppError> {
        let field = allow(field)?;
        let mut created = 0;

        for value in values {
            match self.add(field, target, value) {
                Ok(_) => created += 1,
                Err(error) if error.code() == codes::CATALOG_ENTRY_DUPLICATE.code => {}
                Err(error) => return Err(error),
            }
        }

        tracing::info!(field = field, created, "Bestandswerte übernommen");
        Ok(created)
    }

    /// Values that sit in records but not in the resolved catalogue.
    ///
    /// Empty while the catalogue is off: without one, every value is right, and
    /// a list of „unknown" values would simply be the list of all values.
    pub fn foreign_values(
        &self,
        field: &str,
        collection_id: i64,
    ) -> Result<Vec<ForeignValue>, AppError> {
        let field = allow(field)?;
        if !self.setting(field, collection_id)?.enabled {
            return Ok(Vec::new());
        }

        let known: std::collections::HashSet<String> = self
            .entries(field, collection_id)?
            .into_iter()
            .map(|entry| normalize(&entry.value))
            .collect();

        Ok(self
            .existing_values(field, collection_id)?
            .into_iter()
            .filter(|proposal| !known.contains(&proposal.normalized))
            .map(|proposal| ForeignValue {
                value: proposal.value,
                count: proposal.count,
            })
            .collect())
    }

    /// Writes `to` into every record of this collection that holds `from`.
    ///
    /// Every spelling of `from` is caught, the same way the search catches
    /// them. Returns how many records changed.
    pub fn map_value(
        &self,
        field: &str,
        collection_id: i64,
        from: &str,
        to: &str,
    ) -> Result<usize, AppError> {
        let field = allow(field)?;
        let to = to.trim();
        let from = from.trim();
        if to.is_empty() || from.is_empty() {
            return Err(AppError::new(&codes::CATALOG_ENTRY_EMPTY).with_detail("catalog_map_empty"));
        }
        let from_normalized = normalize(from);

        self.db
            .with_connection(|conn| {
                conn.execute(
                    &format!(
                        "UPDATE items SET {field} = ?2, updated_at = datetime('now') \
                         WHERE collection_id = ?3 \
                           AND {FOLD}(coalesce({field}, '')) = ?1",
                        FOLD = crate::services::search::FOLD_FUNCTION,
                    ),
                    rusqlite::params![from_normalized, to, collection_id],
                )
            })
            .map_err(|_| {
                unreachable_db(
                    "Der Wert ließ sich nicht ändern.",
                    "The value could not be changed.",
                )
            })
            .inspect(|changed| {
                tracing::info!(field = field, changed = *changed, "Wert abgebildet");
            })
    }
}

// --- Was das Formular braucht (#156) ----------------------------------------

/// One field's catalogue as the record form needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogForField {
    pub field_name: String,
    /// True: a closed choice. False: a text field, with the entries as
    /// suggestions if there are any.
    pub enabled: bool,
    pub entries: Vec<CatalogEntry>,
}

impl<'a> CatalogService<'a> {
    /// Every field that has something to say, in one go.
    ///
    /// The form draws 37 catalogue-capable fields. Asking twice per field would
    /// be 74 crossings before the first record is on screen, and Z-2 gives the
    /// whole view change 120 ms. Fields with neither a setting nor an entry are
    /// left out — for them the form does what it always did.
    pub fn overview(&self, collection_id: i64) -> Result<Vec<CatalogForField>, AppError> {
        let mut out = Vec::new();

        for field in CATALOGABLE_FIELDS {
            let setting = self.setting(field, collection_id)?;
            let entries = self.entries(field, collection_id)?;
            if !setting.enabled && entries.is_empty() {
                continue;
            }
            out.push(CatalogForField {
                field_name: (*field).to_owned(),
                enabled: setting.enabled,
                entries,
            });
        }

        Ok(out)
    }
}

// --- Sichern und weitergeben (#158) -----------------------------------------

/// The columns of a catalogue file, in order.
///
/// German, because the file is opened in a spreadsheet by the person who owns
/// the collection — the same reasoning as for the record export.
const EXPORT_COLUMNS: &[&str] = &["Feld", "Gilt", "Wert", "Reihenfolge", "Aktiv"];

fn note_known(report: &mut ImportReport, row_number: usize, value: &str) {
    report.note(
        row_number,
        &format!("„{value}“ steht schon im Katalog."),
        &format!("“{value}” is already in the catalogue."),
    );
}

impl<'a> CatalogService<'a> {
    /// Writes every entry this collection can see to a file.
    ///
    /// Both scopes, active and inactive: a backup that quietly leaves out the
    /// entries somebody switched off is not a backup of the catalogue.
    pub fn export(&self, path: &std::path::Path, collection_id: i64) -> Result<usize, AppError> {
        let mut rows: Vec<Vec<String>> = Vec::new();

        for field in CATALOGABLE_FIELDS {
            for entry in self.all_entries(field, collection_id)? {
                rows.push(vec![
                    (*field).to_owned(),
                    match entry.origin {
                        CatalogOrigin::Global => "überall".to_owned(),
                        CatalogOrigin::Collection => "diese Sammlung".to_owned(),
                    },
                    entry.value,
                    entry.sort_order.to_string(),
                    if entry.active { "ja" } else { "nein" }.to_owned(),
                ]);
            }
        }

        let headings: Vec<String> = EXPORT_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
        match crate::services::import_export::FileFormat::of(path)? {
            crate::services::import_export::FileFormat::Csv => {
                crate::services::import_export::write_csv(path, &headings, &rows)?;
            }
            crate::services::import_export::FileFormat::Xlsx => {
                crate::services::import_export::write_xlsx(path, &headings, &rows)?;
            }
        }

        tracing::info!(count = rows.len(), "Katalogexport geschrieben");
        Ok(rows.len())
    }

    /// What reading `path` would do — without doing it.
    pub fn import_preview(
        &self,
        path: &std::path::Path,
        collection_id: i64,
    ) -> Result<ImportReport, AppError> {
        self.read_file(path, collection_id, false)
    }

    /// Reads `path` into the catalogues.
    pub fn import(
        &self,
        path: &std::path::Path,
        collection_id: i64,
    ) -> Result<ImportReport, AppError> {
        self.read_file(path, collection_id, true)
    }

    /// Nimmt zurück, was dieser Lauf angelegt hat (#341).
    ///
    /// Bewusst ohne `?`. Der Aufrufer meldet gleich den **ursprünglichen**
    /// Fehler, und den durch einen Folgefehler zu ersetzen verschöbe die
    /// Ursache. Was sich nicht wegnehmen lässt, steht im Protokoll — mit
    /// Kennungen, nicht mit Werten (Z-6).
    fn nimm_zurueck(&self, angelegt: &[i64]) {
        if angelegt.is_empty() {
            return;
        }
        let mut gescheitert = 0_usize;
        for id in angelegt {
            // Ohne Ersatzwert: die Einträge sind eben erst entstanden, es hängt
            // nichts an ihnen, was umgehängt werden müsste.
            if self.delete(*id, None).is_err() {
                gescheitert += 1;
            }
        }
        tracing::warn!(
            zurueckgenommen = angelegt.len() - gescheitert,
            offen = gescheitert,
            "Katalogimport abgebrochen, Angelegtes zurückgenommen"
        );
    }

    /// Reads the file and reports; writes only when `apply`.
    ///
    /// A row that cannot be used is skipped and named — never the whole file.
    /// A file from someone else's collection will mention fields this version
    /// does not know, and refusing everything over one of them would make the
    /// other three hundred rows worthless.
    fn read_file(
        &self,
        path: &std::path::Path,
        collection_id: i64,
        apply: bool,
    ) -> Result<ImportReport, AppError> {
        let table = crate::services::import_export::read_table(path)?;
        let (headings, rows) = (table.columns, table.rows);
        let column = |name: &str| headings.iter().position(|h| h.trim() == name);

        let (Some(feld), Some(wert)) = (column("Feld"), column("Wert")) else {
            return Err(AppError::new(&codes::IMPORT_FIELD_UNKNOWN)
                .with_reason_en(
                    "Diese Datei hat keine Spalten „Feld“ und „Wert“ — sie stammt \
                     vermutlich nicht aus einem Katalogexport."
                        .to_owned(),
                    "This file has no “Feld” and “Wert” columns — it probably does not \
                     come from a catalogue export."
                        .to_owned(),
                )
                .with_detail("catalog_import_columns"));
        };
        let gilt = column("Gilt");
        let aktiv = column("Aktiv");

        let mut report = ImportReport::default();
        // Was in dieser Datei schon vorkam. Ohne das meldete eine Datei mit
        // Dubletten in der Vorschau weniger Übersprungene als der Lauf.
        let mut seen: std::collections::HashSet<(String, Option<i64>, String)> =
            std::collections::HashSet::new();

        // Was dieser Lauf angelegt hat — um es wieder wegnehmen zu können (#341).
        //
        // Kein `BEGIN`/`ROLLBACK`, und das ist eine bewusste Entscheidung: die
        // Verbindung liegt hinter einem Mutex, den jeder Aufruf einzeln nimmt.
        // Eine Transaktion über mehrere Aufrufe hinweg gibt den Mutex zwischen
        // ihnen frei, und ein anderer Faden schriebe mitten hinein — genau
        // daran ist der Versuch in #382 gescheitert. Ein Rückbau von Hand hält
        // dieselbe Zusage, ohne diese Falle aufzustellen.
        let mut angelegt: Vec<i64> = Vec::new();

        for (index, row) in rows.iter().enumerate() {
            // Zeile 1 ist die Überschrift; der Nutzer zählt in der Tabelle mit.
            let zeile = index + 2;
            let feld_wert = row.get(feld).map(|v| v.trim()).unwrap_or_default();
            let text = row.get(wert).map(|v| v.trim()).unwrap_or_default();

            if !is_catalogable(feld_wert) {
                report.skipped += 1;
                report.note(
                    zeile,
                    &format!("„{feld_wert}“ ist kein Feld mit Katalog."),
                    &format!("“{feld_wert}” is not a field with a catalogue."),
                );
                continue;
            }
            if text.is_empty() {
                report.skipped += 1;
                report.note(zeile, "kein Wert.", "no value.");
                continue;
            }

            let ziel = match gilt.and_then(|spalte| row.get(spalte)).map(|v| v.trim()) {
                Some("diese Sammlung") => CatalogTarget::Collection(collection_id),
                _ => CatalogTarget::Global,
            };
            let schluessel = (feld_wert.to_owned(), ziel.collection_id(), normalize(text));
            if !seen.insert(schluessel) {
                report.skipped += 1;
                report.note(
                    zeile,
                    &format!("„{text}“ steht schon weiter oben."),
                    &format!("“{text}” is already further up."),
                );
                continue;
            }

            if apply {
                match self.add(feld_wert, ziel, text) {
                    Ok(entry) => {
                        angelegt.push(entry.id);
                        report.imported += 1;
                        let an = aktiv
                            .and_then(|spalte| row.get(spalte))
                            .map(|v| v.trim() != "nein")
                            .unwrap_or(true);
                        if !an {
                            if let Err(fehler) = self.set_active(entry.id, false) {
                                self.nimm_zurueck(&angelegt);
                                return Err(fehler);
                            }
                        }
                    }
                    // Eine Dublette ist **kein** technischer Fehler. Sie gehört
                    // in den Bericht und bricht nichts ab: eine Datei, die einen
                    // Wert doppelt nennt, ist eine gewöhnliche Datei.
                    Err(error) if error.code() == codes::CATALOG_ENTRY_DUPLICATE.code => {
                        report.skipped += 1;
                        note_known(&mut report, zeile, text);
                    }
                    Err(error) => {
                        self.nimm_zurueck(&angelegt);
                        return Err(error);
                    }
                }
            } else {
                // In der Vorschau wird nichts geschrieben, also auch nicht
                // geprüft — gefragt wird nur, ob der Wert schon dasteht.
                let vorhanden = self
                    .all_entries(feld_wert, collection_id)?
                    .into_iter()
                    .any(|entry| normalize(&entry.value) == normalize(text));
                if vorhanden {
                    report.skipped += 1;
                    note_known(&mut report, zeile, text);
                } else {
                    report.imported += 1;
                }
            }
        }

        if apply {
            tracing::info!(
                imported = report.imported,
                skipped = report.skipped,
                "Katalogimport gelaufen"
            );
        }
        Ok(report)
    }
}
