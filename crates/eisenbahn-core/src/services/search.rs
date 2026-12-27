//! Finding records.
//!
//! One search definition, used by every view. `docs/Architektur.md` § 3 is explicit that
//! quick search, filters and sorting are state of the core, not of the screen —
//! two views showing different results for the same search is a bug, and the
//! only way to guarantee that is to have one implementation.
//!
//! ## Why searching is tolerant
//!
//! The user types „guterwagen" and means „Güterwagen". A collection is useless
//! if finding something requires spelling it the way it was typed years ago, so
//! comparison folds case and diacritics on both sides.

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::item::{
    row_to_item, row_to_summary, Area, Item, ItemSummary, SELECT_ITEM, SELECT_ITEM_SUMMARY,
};

/// Fields the quick search looks through.
///
/// Taken from the old application and extended by article number and series —
/// both are what a collector actually types when hunting for a model.
pub const QUICK_SEARCH_FIELDS: &[&str] = &[
    "name",
    "inventory_number",
    "manufacturer",
    "category",
    "gattung",
    "catalog_number",
    "article_number",
    "operating_number",
    "series",
    "railway_administration",
    "storage_location",
    "notes",
];

/// Fields that may be filtered on.
///
/// An allow-list, because the column name goes into the statement text. Values
/// always travel as parameters, but a name cannot — so it may only ever be one
/// of these constants (Z-9).
pub const FILTERABLE_FIELDS: &[&str] = &[
    "area",
    "category",
    "manufacturer",
    "gattung",
    "railway_administration",
    "epoch",
    "scale",
    "condition",
    "storage_location",
    "digital_system",
    "drive_type",
    "power_system",
    "series",
    "edition",
    "color",
    "original_packaging",
    "limited_edition",
    "played",
    "sound",
];

/// Fields that may be sorted on. Same reasoning as above.
pub const SORTABLE_FIELDS: &[&str] = &[
    "name",
    "inventory_number",
    "manufacturer",
    "category",
    "gattung",
    "railway_administration",
    "epoch",
    "scale",
    "year_built",
    "condition",
    "storage_location",
    "purchase_price",
    "sale_price",
    "collector_value",
    "created_at",
    "updated_at",
];

/// Wonach die Auswertung gruppiert (#269).
///
/// Eine feste, kurze Liste und nicht alle neunzehn Filterfelder: eine
/// Auswertung mit neunzehn Tabellen liest niemand, und die Fragen, die man
/// einer Sammlung stellt, sind diese sechs.
pub const STATISTIC_FIELDS: &[&str] = &[
    "manufacturer",
    "category",
    "scale",
    "epoch",
    "condition",
    "storage_location",
];

/// Eine Gruppe der Auswertung: ein Wert, seine Anzahl, sein Sammlerwert.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatGroup {
    /// Leer heißt „ohne Angabe" — die Oberfläche benennt es.
    pub value: String,
    pub count: i64,
    pub collector_value: f64,
}

/// Die Verteilung über ein Feld (#269).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatField {
    pub field: String,
    pub groups: Vec<StatGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Ascending,
    Descending,
}

impl Direction {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Ascending => "ASC",
            Self::Descending => "DESC",
        }
    }
}

/// One level of the sort order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortBy {
    pub field: String,
    pub direction: Direction,
}

impl SortBy {
    pub fn ascending(field: &str) -> Self {
        Self {
            field: field.to_owned(),
            direction: Direction::Ascending,
        }
    }

    pub fn descending(field: &str) -> Self {
        Self {
            field: field.to_owned(),
            direction: Direction::Descending,
        }
    }
}

/// One field filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    pub field: String,
    /// Empty: the records that hold nothing in this field.
    pub value: String,
}

/// Everything that decides which records are shown, and in which order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub collection_id: i64,
    /// `None` means every area — what the "Alle anzeigen" action produces.
    pub area: Option<Area>,
    pub text: Option<String>,
    pub filters: Vec<Filter>,
    /// Applied in order; the first entry wins ties in the second.
    pub sort: Vec<SortBy>,
}

impl SearchQuery {
    pub fn in_collection(collection_id: i64) -> Self {
        Self {
            collection_id,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn in_area(mut self, area: Area) -> Self {
        self.area = Some(area);
        self
    }

    #[must_use]
    pub fn matching(mut self, text: &str) -> Self {
        self.text = Some(text.to_owned());
        self
    }

    #[must_use]
    pub fn filtered_by(mut self, field: &str, value: &str) -> Self {
        self.filters.push(Filter {
            field: field.to_owned(),
            value: value.to_owned(),
        });
        self
    }

    #[must_use]
    pub fn sorted_by(mut self, sort: SortBy) -> Self {
        self.sort.push(sort);
        self
    }
}

/// Folds a string for comparison: lower case, no diacritics, no ß.
///
/// Registered on the SQLite connection as `ebv_fold` so both sides of a
/// comparison go through exactly the same rules. Doing it only in Rust would
/// mean the stored text and the search term were folded differently.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            'ä' | 'Ä' => out.push('a'),
            'ö' | 'Ö' => out.push('o'),
            'ü' | 'Ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => out.push('e'),
            'á' | 'à' | 'â' | 'Á' | 'À' | 'Â' => out.push('a'),
            'í' | 'ì' | 'î' | 'Í' | 'Ì' | 'Î' => out.push('i'),
            'ó' | 'ò' | 'ô' | 'Ó' | 'Ò' | 'Ô' => out.push('o'),
            'ú' | 'ù' | 'û' | 'Ú' | 'Ù' | 'Û' => out.push('u'),
            'ç' | 'Ç' => out.push('c'),
            'ñ' | 'Ñ' => out.push('n'),
            other => out.extend(other.to_lowercase()),
        }
    }
    out
}

/// Name under which [`fold`] is available inside SQL.
pub const FOLD_FUNCTION: &str = "ebv_fold";

/// Name under which [`matches`] is available inside SQL.
pub const MATCH_FUNCTION: &str = "ebv_matches";

/// Whether a record is meant by what somebody typed.
///
/// `fields` are the searched fields, one per line; `wanted` is already folded.
/// Either the text stands in one field as typed, or every word of it stands
/// somewhere: „marklin dampf" is a manufacturer and a category. Words of one or
/// two characters then have to begin a word, or „BR 01" would find every „BR"
/// with a 01 somewhere in its article number.
pub fn matches(fields: &str, wanted: &str) -> bool {
    let fields = fold(fields);
    if fields.contains(wanted) {
        return true;
    }
    let mut words = wanted.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|word| {
            if word.chars().count() > 2 {
                return fields.contains(word);
            }
            fields.match_indices(word).any(|(at, _)| {
                !fields[..at]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
            })
        })
}

#[derive(Debug)]
pub struct SearchService<'a> {
    db: &'a Database,
}

impl<'a> SearchService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// The records a query selects, in the order it defines.
    pub fn find(&self, query: &SearchQuery) -> Result<Vec<Item>, AppError> {
        let (sql, values) = build_statement(query)?;

        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows =
                    stmt.query_map(rusqlite::params_from_iter(values.iter()), row_to_item)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                AppError::new(crate::db::failure_spec(&fehler))
                    .with_reason_en(
                        "Die Suche ließ sich nicht ausführen.",
                        "The search could not be carried out.",
                    )
                    .with_detail("search_failed")
            })
    }

    /// A slice of the result set, in the same order as [`Self::find`].
    ///
    /// The window has to be usable before ten thousand records have crossed the
    /// bridge (Z-2). `limit == 0` means no limit, so the caller that wants
    /// everything does not have to invent a number.
    pub fn page(
        &self,
        query: &SearchQuery,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<Item>, AppError> {
        if limit == 0 && offset == 0 {
            return self.find(query);
        }

        let (mut sql, mut values) = build_statement(query)?;

        // -1 is SQLite's own way of saying "no limit", which keeps OFFSET
        // usable without a limit.
        values.push(Box::new(if limit <= 0 { -1 } else { limit }));
        sql.push_str(&format!(" LIMIT ?{}", values.len()));
        values.push(Box::new(offset.max(0)));
        sql.push_str(&format!(" OFFSET ?{}", values.len()));

        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows =
                    stmt.query_map(rusqlite::params_from_iter(values.iter()), row_to_item)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                AppError::new(crate::db::failure_spec(&fehler))
                    .with_reason_en(
                        "Die Suche ließ sich nicht ausführen.",
                        "The search could not be carried out.",
                    )
                    .with_detail("search_page_failed")
            })
    }

    /// Dieselbe Treffermenge wie [`Self::page`], nur mit den Feldern, die die
    /// Listensichten zeigen.
    ///
    /// docs/Architektur.md § 3 verlangt, dass alle Sichten dieselbe Ergebnismenge in
    /// derselben Sortierung zeigen: die Kurzfassung lässt Felder weg, keine
    /// Zeilen, und sie ordnet nicht anders — dieselbe Abfrage, nur eine andere
    /// Spaltenliste. `limit == 0` heißt „ohne Grenze".
    pub fn summaries(
        &self,
        query: &SearchQuery,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ItemSummary>, AppError> {
        let (mut sql, mut values) = build_statement_for(SELECT_ITEM_SUMMARY, query)?;

        if limit != 0 || offset != 0 {
            values.push(Box::new(if limit <= 0 { -1 } else { limit }));
            sql.push_str(&format!(" LIMIT ?{}", values.len()));
            values.push(Box::new(offset.max(0)));
            sql.push_str(&format!(" OFFSET ?{}", values.len()));
        }

        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows =
                    stmt.query_map(rusqlite::params_from_iter(values.iter()), row_to_summary)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                AppError::new(crate::db::failure_spec(&fehler))
                    .with_reason_en(
                        "Die Suche ließ sich nicht ausführen.",
                        "The search could not be carried out.",
                    )
                    .with_detail("search_summaries_failed")
            })
    }

    /// Die Verteilung der Treffermenge über die Auswertungsfelder (#269).
    ///
    /// Die Preistabelle summiert drei Spalten über die Treffermenge. Was
    /// fehlte, ist der Blick auf die Sammlung als Ganzes: wie viele Stücke je
    /// Hersteller, je Nenngröße, je Epoche — und welcher Wert daran hängt.
    ///
    /// **Über dieselbe Abfrage wie alles andere.** Eine Auswertung, die über
    /// einen anderen Bestand rechnet als die Liste daneben, wäre schlimmer als
    /// keine: sie sähe aus wie eine Antwort.
    ///
    /// Was kein Wert ist — leer oder nur Leerzeichen —, wird als eigene Gruppe
    /// „ohne Angabe" ausgewiesen, wie in der Preistabelle. Es zu übergehen
    /// hieße, dass die Anzahlen nicht mehr zur Trefferzahl aufgehen, und dann
    /// zählt der Nutzer zu Recht nach.
    pub fn statistics(&self, query: &SearchQuery) -> Result<Vec<StatField>, AppError> {
        let mut felder = Vec::with_capacity(STATISTIC_FIELDS.len());
        for feld in STATISTIC_FIELDS {
            let column = allow(feld, FILTERABLE_FIELDS)?;
            let (sql, values) = build_statement_for(
                &format!(
                    "SELECT coalesce(nullif(trim({column}), ''), '') AS wert, count(*), \
                     coalesce(sum(collector_value), 0) FROM items",
                ),
                query,
            )?;
            // Die Sortierung der Suche gehört nicht in eine Gruppierung — dort
            // stünde eine Spalte, die nicht gruppiert ist.
            let ohne_ordnung = sql
                .rsplit_once(" ORDER BY ")
                .map_or(sql.as_str(), |(kopf, _)| kopf)
                .to_owned();
            let gruppiert =
                format!("{ohne_ordnung} GROUP BY wert ORDER BY count(*) DESC, wert COLLATE NOCASE");

            let gruppen = self
                .db
                .with_connection(|conn| {
                    let mut stmt = conn.prepare(&gruppiert)?;
                    let params: Vec<&dyn rusqlite::ToSql> =
                        values.iter().map(std::convert::AsRef::as_ref).collect();
                    let rows = stmt.query_map(params.as_slice(), |row| {
                        Ok(StatGroup {
                            value: row.get(0)?,
                            count: row.get(1)?,
                            collector_value: row.get(2)?,
                        })
                    })?;
                    rows.collect::<Result<Vec<_>, _>>()
                })
                .map_err(|fehler| {
                    AppError::new(crate::db::failure_spec(&fehler))
                        .with_reason_en(
                            "Die Auswertung ließ sich nicht berechnen.",
                            "The statistics could not be calculated.",
                        )
                        .with_detail("statistics_failed")
                })?;

            felder.push(StatField {
                field: (*feld).to_owned(),
                groups: gruppen,
            });
        }
        Ok(felder)
    }

    /// How many records a query selects, without loading them.
    ///
    /// Used for "1 von 137" in the toolbar, where loading 137 records to count
    /// them would be wasteful.
    pub fn count(&self, query: &SearchQuery) -> Result<i64, AppError> {
        let (sql, values) = build_statement(query)?;
        let counting = format!(
            "SELECT count(*) FROM ({})",
            sql.rsplit_once(" ORDER BY ")
                .map_or(sql.as_str(), |(head, _)| head)
        );

        self.db
            .with_connection(|conn| {
                conn.query_row(
                    &counting,
                    rusqlite::params_from_iter(values.iter()),
                    |row| row.get(0),
                )
            })
            .map_err(|fehler| {
                AppError::new(crate::db::failure_spec(&fehler))
                    .with_reason_en(
                        "Die Anzahl der Treffer ließ sich nicht ermitteln.",
                        "The number of matches could not be determined.",
                    )
                    .with_detail("search_count_failed")
            })
    }

    /// Distinct values a field actually holds, for the filter drop-downs.
    ///
    /// Offering a filter for a manufacturer the collection does not contain
    /// leads to an empty result and a puzzled user.
    pub fn distinct_values(
        &self,
        collection_id: i64,
        field: &str,
    ) -> Result<Vec<String>, AppError> {
        let column = allow(field, FILTERABLE_FIELDS)?;
        let sql = format!(
            "SELECT DISTINCT {column} FROM items \
             WHERE collection_id = ?1 AND deleted_at IS NULL \
               AND {column} IS NOT NULL AND {column} <> '' \
             ORDER BY {column} COLLATE NOCASE"
        );

        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map([collection_id], |row| row.get::<_, String>(0))?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                AppError::new(crate::db::failure_spec(&fehler))
                    .with_reason_en(
                        "Die Filterwerte ließen sich nicht laden.",
                        "The filter values could not be loaded.",
                    )
                    .with_detail("distinct_failed")
            })
    }
}

/// Confirms a field name is on its allow-list before it goes into a statement.
fn allow(field: &str, allowed: &[&'static str]) -> Result<&'static str, AppError> {
    allowed
        .iter()
        .copied()
        .find(|name| *name == field)
        .ok_or_else(|| {
            // Not a user error in the normal sense — it means the interface asked
            // for something that does not exist. Still worth a readable message
            // rather than a blank screen.
            AppError::new(&catalog::APP_UNEXPECTED)
                .with_reason_en(
                    "Nach diesem Feld kann nicht gesucht oder sortiert werden.",
                    "This field cannot be searched or sorted by.",
                )
                .with_detail("field_not_allowed")
        })
}

type Bindings = Vec<Box<dyn rusqlite::ToSql>>;

/// Assembles the statement.
///
/// Column names come from the allow-lists above and are therefore constants;
/// every value the user supplied travels as a bound parameter (Z-9).
fn build_statement(query: &SearchQuery) -> Result<(String, Bindings), AppError> {
    build_statement_for(SELECT_ITEM, query)
}

/// Dieselbe Abfrage, andere Spaltenliste.
///
/// Bedingungen und Sortierung stehen nur hier — sonst liefen volle Suche und
/// Kurzfassung irgendwann auseinander, und die Zusage aus docs/Architektur.md § 3 wäre
/// eine Behauptung.
fn build_statement_for(select: &str, query: &SearchQuery) -> Result<(String, Bindings), AppError> {
    let mut sql = format!("{select} WHERE collection_id = ?1 AND deleted_at IS NULL");
    let mut values: Bindings = vec![Box::new(query.collection_id)];

    if let Some(area) = query.area {
        values.push(Box::new(area.as_str().to_owned()));
        sql.push_str(&format!(" AND area = ?{}", values.len()));
    }

    if let Some(text) = query
        .text
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        values.push(Box::new(fold(text)));
        let fields: Vec<String> = QUICK_SEARCH_FIELDS
            .iter()
            .map(|field| format!("coalesce({field}, '')"))
            .collect();
        sql.push_str(&format!(
            " AND {MATCH_FUNCTION}({}, ?{})",
            fields.join(" || char(10) || "),
            values.len()
        ));
    }

    for filter in &query.filters {
        let column = allow(&filter.field, FILTERABLE_FIELDS)?;
        if filter.value.trim().is_empty() {
            sql.push_str(&format!(" AND coalesce(trim({column}), '') = ''"));
            continue;
        }
        values.push(Box::new(filter.value.clone()));
        sql.push_str(&format!(" AND {column} = ?{}", values.len()));
    }

    let mut order: Vec<String> = Vec::new();
    for sort in &query.sort {
        let column = allow(&sort.field, SORTABLE_FIELDS)?;
        // NOCASE so „ICE" and „ice" sort together rather than in two blocks.
        order.push(format!(
            "{column} COLLATE NOCASE {}",
            sort.direction.as_sql()
        ));
    }
    if order.is_empty() {
        order.push("name COLLATE NOCASE ASC".to_owned());
    }
    // The id breaks remaining ties so two identical records never swap places
    // between two runs — otherwise "next record" would loop.
    order.push("id ASC".to_owned());
    sql.push_str(&format!(" ORDER BY {}", order.join(", ")));

    Ok((sql, values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_makes_german_spelling_forgiving() {
        assert_eq!(fold("Güterwagen"), "guterwagen");
        assert_eq!(fold("MÄRKLIN"), "marklin");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("Öchsle"), "ochsle");
        assert_eq!(fold("BR 01"), "br 01");
    }

    #[test]
    fn folding_leaves_everything_else_alone() {
        assert_eq!(fold("37912-A/2"), "37912-a/2");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn a_field_outside_the_allow_list_is_refused() {
        // The defence against a column name reaching the statement text.
        assert!(allow("name", SORTABLE_FIELDS).is_ok());
        assert!(allow("notes; DROP TABLE items", SORTABLE_FIELDS).is_err());
        assert!(allow("deleted_at", FILTERABLE_FIELDS).is_err());
    }

    #[test]
    fn the_statement_binds_every_user_value() {
        let query = SearchQuery::in_collection(1)
            .matching("Märklin")
            .filtered_by("category", "Dampfloks")
            .sorted_by(SortBy::descending("collector_value"));

        let (sql, values) = build_statement(&query).unwrap();

        assert_eq!(values.len(), 3, "Sammlung, Suchtext, Filterwert");
        assert!(!sql.contains("Märklin"), "Suchtext steht im Anweisungstext");
        assert!(
            !sql.contains("Dampfloks"),
            "Filterwert steht im Anweisungstext"
        );
        assert!(sql.contains("collector_value COLLATE NOCASE DESC"));
    }

    #[test]
    fn sorting_always_ends_with_the_id() {
        // Without a final tie-break two identical records could swap places
        // between runs, and "next record" would loop instead of advancing.
        let (sql, _) = build_statement(&SearchQuery::in_collection(1)).unwrap();
        assert!(sql.trim_end().ends_with("id ASC"));
    }
}
