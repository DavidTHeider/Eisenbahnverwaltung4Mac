//! Getting records in and out as CSV or XLSX.
//!
//! The old application mapped exactly four columns on import and exported six
//! fixed ones. Both were hard limits in the code, not choices — so this version
//! lets the user map and export **every** field, which is the point of Z-11.
//!
//! The rule that shapes the import: **an unclear column is shown, never
//! guessed**. A silently mis-assigned column produces a collection that looks
//! right and is wrong, which is the worst possible outcome for someone who
//! trusts the result.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::settings::{default_label, default_label_en};
use crate::db::Database;
use crate::error::{catalog, AppError};

use super::item::{Area, ItemFields, ItemService};
use super::search::{SearchQuery, SearchService};

/// How many rows the preview reads. Enough to recognise a file, few enough that
/// a 10 000-row export previews instantly.
pub const PREVIEW_ROWS: usize = 10;

/// File formats understood on both directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileFormat {
    Csv,
    Xlsx,
}

impl FileFormat {
    /// Derived from the extension, which is what the user actually chose in the
    /// file dialog.
    pub fn of(path: &Path) -> Result<Self, AppError> {
        match path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default()
            .as_str()
        {
            "csv" | "txt" => Ok(Self::Csv),
            "xlsx" | "xlsm" => Ok(Self::Xlsx),
            other => {
                let (grund, grund_en) = if other.is_empty() {
                    (
                        "Die Datei hat keine erkennbare Endung.".to_owned(),
                        "The file has no recognisable extension.".to_owned(),
                    )
                } else {
                    (
                        format!("Dateien vom Typ „{other}“ können nicht gelesen werden."),
                        format!("Files of type “{other}” cannot be read."),
                    )
                };
                Err(AppError::new(&catalog::IMPORT_FORMAT_UNKNOWN)
                    .with_reason_en(grund, grund_en)
                    .with_detail("unknown_format"))
            }
        }
    }
}

/// Fields an import may write to.
///
/// Every one of them, unlike the old application's four. The order is the one
/// the export uses, which is roughly the order of the form.
///
/// Gehalten wird sie gegen die Spalten von `items` und gegen die Einteilung in
/// `catalog.rs` — `tests/feldnamen.rs` (#507). Zwei Listen, die dasselbe
/// meinen, laufen sonst auseinander, und genau das war #333.
pub const IMPORTABLE_FIELDS: &[&str] = &[
    "name",
    "inventory_number",
    "catalog_name",
    "catalog_number",
    "article_number",
    "manufacturer",
    "category",
    "gattung",
    "railway_administration",
    "operating_number",
    "axle_arrangement",
    "year_built",
    "scale",
    "epoch",
    "series",
    "edition",
    "digital_address",
    "digital_system",
    "drive_type",
    "power_system",
    "interface",
    // Mit 1.4.3 dazugekommen und bis 1.4.4 hier vergessen (#333): ein Export
    // war damit keine Sicherung, weil er Decoder, Inventur, Handel und
    // Bewertung still zurückließ.
    "decoder_manufacturer",
    "decoder_type",
    "decoder_cvs",
    "operating_hours",
    "last_seen_at",
    "presence",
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
    "length_mm",
    "weight_g",
    "model_description",
    "prototype_description",
    "notes",
    "purchase_price",
    "sale_price",
    "collector_value",
    "value_date",
    "value_source",
    "insurance_value",
    "purchase_date",
    "seller",
    "sale_date",
    "buyer",
    "sale_status",
    // Die Gleiskennzahlen (#441). Ohne sie käme ein Export der Gleisliste ohne
    // Radius heraus — die eine Zahl, wegen der man sie exportiert.
    "track_kind",
    "track_length_mm",
    "track_radius_mm",
    "track_angle_deg",
];

/// What the user sees before deciding to import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportPreview {
    /// Column headings found in the file.
    pub columns: Vec<String>,
    /// First rows, aligned to `columns`.
    pub rows: Vec<Vec<String>>,
    /// Total data rows in the file.
    pub total_rows: usize,
    /// Column heading → field name, guessed but always shown for confirmation.
    pub suggested_mapping: BTreeMap<String, String>,
    /// Headings that could not be matched to any field.
    pub unmatched_columns: Vec<String>,
}

/// What happened during an import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped: usize,
    /// One line per skipped row and per value that did not fit its field, naming
    /// the row number and the reason.
    pub problems: Vec<String>,
    /// The same lines in English.
    pub problems_en: Vec<String>,
}

impl ImportReport {
    pub(crate) fn note(&mut self, row_number: usize, german: &str, english: &str) {
        self.problems.push(format!("Zeile {row_number}: {german}"));
        self.problems_en
            .push(format!("Row {row_number}: {english}"));
    }
}

#[derive(Debug)]
pub struct ImportExportService<'a> {
    db: &'a Database,
}

impl<'a> ImportExportService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Reads the file far enough to show the user what it contains.
    pub fn preview(&self, path: &Path) -> Result<ImportPreview, AppError> {
        let Table { columns, rows, .. } = read_table(path)?;

        let suggested = suggest_mapping(&columns);
        // Deliberately surfaced rather than dropped: the user decides.
        let unmatched = columns
            .iter()
            .filter(|column| !suggested.contains_key(*column))
            .cloned()
            .collect();

        Ok(ImportPreview {
            total_rows: rows.len(),
            rows: rows.into_iter().take(PREVIEW_ROWS).collect(),
            columns,
            suggested_mapping: suggested,
            unmatched_columns: unmatched,
        })
    }

    /// Imports every row the mapping covers.
    ///
    /// A bad row is skipped and reported, never allowed to abort the rest: a
    /// user importing 400 records should not lose 399 of them to one typo.
    pub fn import(
        &self,
        path: &Path,
        collection_id: i64,
        area: Area,
        mapping: &BTreeMap<String, String>,
    ) -> Result<ImportReport, AppError> {
        for field in mapping.values() {
            if !IMPORTABLE_FIELDS.contains(&field.as_str()) {
                return Err(AppError::new(&catalog::IMPORT_FIELD_UNKNOWN)
                    .with_reason_en(
                        format!("Das Zielfeld „{field}“ gibt es nicht."),
                        format!("There is no target field named “{field}”."),
                    )
                    .with_detail("mapping_unknown_field"));
            }
        }
        if !mapping.values().any(|field| field == "name") {
            return Err(
                AppError::new(&catalog::IMPORT_NAME_UNMAPPED).with_detail("mapping_without_name")
            );
        }

        // Jedes Ziel höchstens einmal (#227). Ohne diese Prüfung gewann die
        // spätere Spalte, und die frühere verschwand lautlos — welche das ist,
        // entschied die Reihenfolge der Spalten in der Datei.
        let mut gesehen = std::collections::HashSet::new();
        for field in mapping.values() {
            if !gesehen.insert(field.as_str()) {
                return Err(AppError::new(&catalog::IMPORT_FIELD_TWICE)
                    .with_reason_en(
                        format!("Zwei Spalten zeigen auf „{field}“."),
                        format!("Two columns point at “{field}”."),
                    )
                    .with_detail("mapping_field_twice"));
            }
        }

        let Table {
            columns,
            rows,
            numbers,
        } = read_table(path)?;
        let items = ItemService::new(self.db);
        let mut report = ImportReport::default();

        // Welche Inventarnummern die Sammlung schon führt (#265).
        //
        // Die Nummer bezeichnet ein physisches Modell. Wer eine Tabelle
        // zweimal einliest — weil der erste Lauf abgebrochen schien —, hatte
        // seine Sammlung doppelt; es fiel erst in der Preistabelle auf, und
        // dann war die Summe falsch.
        //
        // Übersprungen und **benannt**, nicht stillschweigend zusammengeführt:
        // was mit einem vorhandenen Datensatz geschehen soll, entscheidet der
        // Nutzer, nicht der Import. Gefaltet wie die Suche, damit „A-100" und
        // „a-100 " als dieselbe Nummer gelten.
        let mut bekannte = self.bekannte_inventarnummern(collection_id)?;

        for (index, row) in rows.iter().enumerate() {
            // Row 1 is the heading, so the first data row is row 2 — that is
            // what the user sees when they open the file.
            let row_number = index + 2;
            let mut fields = ItemFields::default();
            let mut leftovers: Vec<String> = Vec::new();

            for (column_index, column) in columns.iter().enumerate() {
                let Some(field) = mapping.get(column) else {
                    continue;
                };
                let value = row
                    .get(column_index)
                    .map(String::as_str)
                    .unwrap_or_default()
                    .trim();
                if value.is_empty() {
                    continue;
                }
                if let Err(misfit) = assign(
                    &mut fields,
                    field,
                    value,
                    numbers.contains(&(index, column_index)),
                ) {
                    // The rest of the row is fine, and so the record is worth
                    // having. What the file said moves to the notes: the report
                    // is gone once it is closed.
                    let (label, label_en) = (default_label(field), default_label_en(field));
                    let (german, english) = misfit.reason();
                    leftovers.push(format!("{label}: {value}"));
                    report.note(
                        row_number,
                        &format!(
                            "„{value}“ ist {german}. „{label}“ blieb leer, die Angabe steht in \
                             den Bemerkungen."
                        ),
                        &format!(
                            "“{value}” is {english}. “{label_en}” was left empty, the value is in \
                             the notes."
                        ),
                    );
                }
            }

            if fields.name.trim().is_empty() {
                report.skipped += 1;
                report.note(
                    row_number,
                    "Ohne Bezeichnung kann kein Datensatz angelegt werden.",
                    "A record cannot be created without a name.",
                );
                continue;
            }
            if !leftovers.is_empty() {
                let notes = fields.notes.take().into_iter().chain(leftovers);
                fields.notes = Some(notes.collect::<Vec<_>>().join("\n"));
            }

            let nummer = fields
                .inventory_number
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(super::search::fold);
            if let Some(gefaltet) = &nummer {
                if bekannte.contains(gefaltet) {
                    report.skipped += 1;
                    let number = fields.inventory_number.as_deref().unwrap_or_default();
                    let number = number.trim();
                    report.note(
                        row_number,
                        &format!(
                            "Die Inventarnummer „{number}“ gibt es in dieser Sammlung schon. \
                             Der Datensatz wurde nicht angelegt."
                        ),
                        &format!(
                            "The inventory number “{number}” already exists in this collection. \
                             The record was not created."
                        ),
                    );
                    continue;
                }
            }

            match items.create(collection_id, area, &fields) {
                Ok(_) => {
                    report.imported += 1;
                    if let Some(gefaltet) = nummer {
                        bekannte.insert(gefaltet);
                    }
                }
                Err(error) if error.aborts_import() => {
                    // Kein übersprungener Datensatz, sondern ein Abbruch (#344):
                    // eine nicht schreibbare Datenbank sah sonst aus wie eine
                    // Datei voller fehlerhafter Zeilen, und der Nutzer suchte
                    // den Fehler dort, wo er nicht war.
                    //
                    // **Mit dem Stand bis hierher** (#344). Der Import
                    // ist nicht rückholbar: was vor dem Abbruch durchkam, steht
                    // in der Sammlung. Ein Fehler ohne diese Zahl ließe den
                    // Nutzer glauben, es sei nichts geschehen — und beim zweiten
                    // Versuch legte er alles doppelt an.
                    return Err(error.with_reason_en(
                        format!(
                            "Der Import wurde bei Zeile {row_number} abgebrochen. \
                             Bis dahin waren {} Datensätze übernommen und {} übersprungen; \
                             sie stehen bereits in der Sammlung.",
                            report.imported, report.skipped
                        ),
                        format!(
                            "The import stopped at row {row_number}. Up to that point \
                             {} records had been taken over and {} skipped; they are \
                             already in the collection.",
                            report.imported, report.skipped
                        ),
                    ));
                }
                Err(error) => {
                    report.skipped += 1;
                    // Mit Fehlerkennung: ohne sie lässt sich nicht nachschlagen,
                    // was dahintersteckt (Z-5).
                    let gezeigt = error.to_user_error();
                    report.note(
                        row_number,
                        &format!("{} ({})", gezeigt.message, gezeigt.code),
                        &format!("{} ({})", gezeigt.message_en, gezeigt.code),
                    );
                }
            }
        }

        tracing::info!(
            imported = report.imported,
            skipped = report.skipped,
            "Import abgeschlossen"
        );
        Ok(report)
    }

    /// Die Inventarnummern der Sammlung, gefaltet wie die Suche (#265).
    fn bekannte_inventarnummern(
        &self,
        collection_id: i64,
    ) -> Result<std::collections::HashSet<String>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT inventory_number FROM items \
                     WHERE collection_id = ?1 AND deleted_at IS NULL \
                       AND inventory_number IS NOT NULL AND trim(inventory_number) <> ''",
                )?;
                let rows = stmt.query_map([collection_id], |row| row.get::<_, String>(0))?;
                rows.map(|wert| wert.map(|text| super::search::fold(text.trim())))
                    .collect::<Result<std::collections::HashSet<_>, _>>()
            })
            .map_err(|error| {
                AppError::new(crate::db::failure_spec(&error))
                    .with_reason_en(
                        "Die vorhandenen Inventarnummern ließen sich nicht lesen.",
                        "The existing inventory numbers could not be read.",
                    )
                    .with_detail("known_inventory_numbers")
            })
    }

    /// Writes the current result set to a file.
    ///
    /// `fields` decides both which columns appear and in which order — the old
    /// application had six, fixed, in one order.
    /// `english` decides the column headings — nothing else.
    ///
    /// Was **in** der Datei steht, ist der Text der Datensätze und ändert sich
    /// nicht mit der Sprache. Eine Datei, deren Inhalt von einer Einstellung
    /// abhängt, wäre eine Falle (#163).
    pub fn export(
        &self,
        path: &Path,
        query: &SearchQuery,
        fields: &[String],
        english: bool,
    ) -> Result<usize, AppError> {
        for field in fields {
            if !IMPORTABLE_FIELDS.contains(&field.as_str()) {
                return Err(AppError::new(&catalog::IMPORT_FIELD_UNKNOWN)
                    .with_reason_en(
                        format!("Das Feld „{field}“ gibt es nicht."),
                        format!("There is no field named “{field}”."),
                    )
                    .with_detail("export_unknown_field"));
            }
        }
        let fields: Vec<&str> = if fields.is_empty() {
            IMPORTABLE_FIELDS.to_vec()
        } else {
            fields.iter().map(String::as_str).collect()
        };

        let items = SearchService::new(self.db).find(query)?;
        let headings: Vec<String> = fields
            .iter()
            .map(|field| {
                if english {
                    super::settings::default_label_en(field).to_owned()
                } else {
                    default_label(field).to_owned()
                }
            })
            .collect();
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                fields
                    .iter()
                    .map(|field| read_field(&item.fields, field, english))
                    .collect()
            })
            .collect();

        // Daneben schreiben, dann umbenennen (#227). Direkt auf das Ziel
        // geschrieben, kürzt CSV die vorhandene Datei sofort und schreibt sie
        // für den BOM sogar ein zweites Mal — ein Abbruch dazwischen ließ eine
        // zerschnittene Datei zurück, wo vorher eine gute lag. Dass der
        // Systemdialog vorher nach dem Überschreiben fragt, ändert daran
        // nichts: gefragt wird, ob ersetzt werden darf, nicht, ob **halb**
        // ersetzt werden darf.
        // **Vor** dem Reservieren: ein Ziel ohne bekannte Endung kehrte sonst
        // zurück und ließe die reservierte Datei liegen. Hundert solche
        // Versuche, und der Namensraum wäre erschöpft.
        let format = FileFormat::of(path)?;

        // Der Name kommt aus `paths`, samt Ausweichnamen bei Kollision: eine
        // vorhandene `…​.imbau` gehört dem Nutzer und wird nicht entfernt (#331).
        //
        // Die offene Datei wird hier bewusst geschlossen: `write_csv` und
        // `write_xlsx` nehmen einen Pfad. Das lässt ein Fenster zwischen
        // Reservierung und Schreiben offen, das #363 behandelt — die
        // Reservierung schützt hier den **Namen**, nicht den Schreibvorgang.
        let (daneben, handle) = crate::paths::reserve_sidecar(path)?;
        drop(handle);

        let geschrieben = match format {
            FileFormat::Csv => write_csv(&daneben, &headings, &rows),
            FileFormat::Xlsx => write_xlsx(&daneben, &headings, &rows),
        };
        if let Err(fehler) = geschrieben {
            let _ = std::fs::remove_file(&daneben);
            return Err(fehler);
        }
        std::fs::rename(&daneben, path).map_err(|error| {
            let _ = std::fs::remove_file(&daneben);
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Ausgabedatei ließ sich nicht ablegen.",
                    "The output file could not be stored.",
                )
                .with_detail(format!("export_rename kind={:?}", error.kind()))
        })?;

        tracing::info!(count = items.len(), "Export geschrieben");
        Ok(items.len())
    }
}

/// Reads headings and rows from either format.
pub(crate) fn read_table(path: &Path) -> Result<Table, AppError> {
    let mut table = match FileFormat::of(path)? {
        FileFormat::Csv => read_csv(path),
        FileFormat::Xlsx => read_xlsx(path),
    }?;
    make_unique(&mut table.columns);
    Ok(table)
}

/// A file as rows of text, below its headings.
pub(crate) struct Table {
    /// No two are the same, see [`make_unique`].
    pub(crate) columns: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
    /// Row and column of the cells the spreadsheet itself keeps as a number.
    /// There is nothing to guess about how those are written.
    numbers: std::collections::HashSet<(usize, usize)>,
}

/// Gives every column a name of its own: „Bemerkung“ and „Bemerkung (2)“.
///
/// The assignment knows columns by name. With two of the same name the later
/// one won, and what the earlier one held was gone without a word (#593).
fn make_unique(columns: &mut [String]) {
    let mut seen = std::collections::HashSet::new();
    for index in 0..columns.len() {
        let Some(name) = columns.get(index).cloned() else {
            continue;
        };
        let mut unique = name.clone();
        let mut count = 2;
        while !seen.insert(unique.clone()) {
            unique = format!("{name} ({count})").trim().to_owned();
            count += 1;
        }
        if let Some(column) = columns.get_mut(index) {
            *column = unique;
        }
    }
}

/// Wie groß eine Tabelle sein darf, die eingelesen wird.
///
/// Gelesen wird sie ganz — CSV wie XLSX —, bevor irgendetwas geprüft ist. Ohne
/// Grenze bekam der Nutzer, der versehentlich eine 2-GB-Datei auswählt, keinen
/// Hinweis, sondern eine Anwendung, die verschwindet (#227).
///
/// 256 MB: eine CSV mit 10 000 Datensätzen und allen 44 Feldern liegt bei
/// wenigen Megabyte. Wer darüber liegt, hat etwas anderes ausgewählt.
pub const MAX_IMPORT_BYTES: u64 = 256 * 1024 * 1024;

/// Bricht ab, wenn die Datei zu groß zum Einlesen ist.
fn pruefe_groesse(path: &Path) -> Result<(), AppError> {
    let groesse = std::fs::metadata(path)
        .map_err(|error| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die Datei ließ sich nicht öffnen.",
                    "The file could not be opened.",
                )
                .with_detail(format!("size kind={:?}", error.kind()))
        })?
        .len();

    if groesse > MAX_IMPORT_BYTES {
        return Err(AppError::new(&catalog::IMPORT_FILE_TOO_LARGE)
            .with_reason_en(
                format!("Die Datei ist {} MB groß.", groesse / (1024 * 1024)),
                format!("The file is {} MB.", groesse / (1024 * 1024)),
            )
            .with_detail(format!("import_too_large bytes={groesse}")));
    }
    Ok(())
}

fn read_csv(path: &Path) -> Result<Table, AppError> {
    pruefe_groesse(path)?;
    let bytes = std::fs::read(path).map_err(|error| {
        AppError::new(&catalog::FILE_NOT_READABLE)
            .with_reason_en(
                "Die Datei ließ sich nicht öffnen.",
                "The file could not be opened.",
            )
            .with_detail(format!("read_csv kind={:?}", error.kind()))
    })?;

    let text = decode(&bytes)
        .ok_or_else(|| AppError::new(&catalog::IMPORT_NOT_TEXT).with_detail("read_csv_no_text"))?;

    // Excel in German locales writes semicolons. Guessing from the heading line
    // is more reliable than asking a user who has never thought about it.
    let delimiter = detect_delimiter(&text);

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());

    let columns: Vec<String> = reader
        .headers()
        .map_err(|_| import_unreadable())?
        .iter()
        .map(|value| value.trim().to_owned())
        .collect();

    let mut rows: Vec<Vec<String>> = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| import_unreadable())?;
        rows.push(record.iter().map(str::to_owned).collect());
    }

    Ok(Table {
        columns,
        rows,
        numbers: std::collections::HashSet::new(),
    })
}

/// What Mac Roman puts at 0x80 to 0xFF.
const MAC_ROMAN: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü\
     †°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø\
     ¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ\
     ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/// What Windows-1252 puts at 0x80 to 0x9F. Above that it is Latin-1.
const WINDOWS_1252: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

/// The text of a file, whatever a spreadsheet stored it as.
///
/// A plain „CSV" is Windows-1252 from Excel on Windows and Mac Roman from Excel
/// on a Mac; neither says so in the file. Never `from_utf8_lossy`: it would
/// *store* replacement characters (#227). Reading the older encodings cannot
/// lose a byte, and the preview shows the first rows before anything is taken
/// over. `None` for what is no text at all.
///
/// The byte-order mark of UTF-8 is left to the `csv` crate, which strips it.
fn decode(bytes: &[u8]) -> Option<String> {
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => from_utf16(rest, u16::from_le_bytes)?,
        [0xFE, 0xFF, rest @ ..] => from_utf16(rest, u16::from_be_bytes)?,
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => from_one_byte_each(bytes),
        },
    };
    (!text.contains('\0')).then_some(text)
}

fn from_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units: Vec<u16> = pairs.iter().map(|pair| unit(*pair)).collect();
    String::from_utf16(&units).ok()
}

/// Windows-1252 or Mac Roman — whichever makes more of the letters and signs
/// that occur in such lists. In doubt Windows, by far the more frequent one.
fn from_one_byte_each(bytes: &[u8]) -> String {
    const EXPECTED: &str = "äöüßÄÖÜéèêáàçøå€„“”‚‘’–°";
    let read = |table: &str| -> String {
        let table: Vec<char> = table.chars().collect();
        bytes
            .iter()
            .map(|&byte| {
                usize::from(byte)
                    .checked_sub(0x80)
                    .and_then(|index| table.get(index).copied())
                    .unwrap_or_else(|| char::from(byte))
            })
            .collect()
    };
    let score = |text: &str| text.chars().filter(|sign| EXPECTED.contains(*sign)).count();

    let windows = read(WINDOWS_1252);
    let mac = read(MAC_ROMAN);
    if score(&mac) > score(&windows) {
        mac
    } else {
        windows
    }
}

/// Picks the separator by counting candidates in the heading line.
fn detect_delimiter(text: &str) -> u8 {
    // Excel on a Mac may end its lines with a lone carriage return.
    let heading = text.split(['\n', '\r']).next().unwrap_or_default();
    let semicolons = heading.matches(';').count();
    let commas = heading.matches(',').count();
    let tabs = heading.matches('\t').count();

    if tabs > semicolons && tabs > commas {
        b'\t'
    } else if semicolons > commas {
        b';'
    } else {
        b','
    }
}

fn read_xlsx(path: &Path) -> Result<Table, AppError> {
    use calamine::Reader;

    pruefe_groesse(path)?;

    let mut workbook: calamine::Xlsx<_> =
        calamine::open_workbook(path).map_err(|_| import_unreadable())?;
    let sheet_name = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(import_unreadable)?;
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|_| import_unreadable())?;

    let mut rows = range.rows();
    let columns: Vec<String> = rows
        .next()
        .map(|row| row.iter().map(zelle_als_text).collect())
        .unwrap_or_default();

    let mut numbers = std::collections::HashSet::new();
    let mut data: Vec<Vec<String>> = Vec::new();
    for (index, row) in rows.enumerate() {
        for (column, cell) in row.iter().enumerate() {
            if matches!(cell, calamine::Data::Float(_) | calamine::Data::Int(_)) {
                numbers.insert((index, column));
            }
        }
        data.push(row.iter().map(zelle_als_text).collect());
    }

    Ok(Table {
        columns,
        rows: data,
        numbers,
    })
}

/// Was in einer Zelle steht — so, wie der Nutzer es gesehen hat (#370).
///
/// `ToString` reichte nicht. `calamine` stellt ein formatiertes Excel-Datum als
/// `Data::DateTime` dar, und dessen `Display` gibt die **Seriennummer** aus:
/// ein Datum, das in Excel als `01.01.2026` dasteht, kam als `"46023"` im
/// Datensatz an.
///
/// Still — an der Stelle stand etwas, es war nur nicht das, was der Nutzer
/// gesehen hatte. Vor 1.4.4 fiel es nicht auf, weil es kein importierbares
/// Datumsfeld gab; mit #333 sind vier dazugekommen.
///
/// Ausgegeben wird **ISO** und nicht das deutsche Format. Der Kern speichert
/// Daten als ISO, und eine Umwandlung hier in `01.01.2026` müsste beim Ablegen
/// wieder zurückgedreht werden — zweimal raten statt einmal richtig.
fn zelle_als_text(zelle: &calamine::Data) -> String {
    use calamine::Data;

    match zelle {
        // Below zero there is no date in Excel either; the number stays.
        Data::DateTime(wert) if wert.as_f64() >= 0.0 => {
            let (year, month, day, hour, minute, second, milli) = wert.to_ymd_hms_milli();
            let date = format!("{year:04}-{month:02}-{day:02}");
            match (hour, minute, second, milli) {
                // Mitternacht ist keine Uhrzeit, sondern die Abwesenheit
                // einer. Sie mitzuschreiben machte aus jedem Kaufdatum
                // einen Zeitstempel.
                (0, 0, 0, 0) => date,
                (_, _, _, 0) => format!("{date}T{hour:02}:{minute:02}:{second:02}"),
                _ => format!("{date}T{hour:02}:{minute:02}:{second:02}.{milli:03}"),
            }
        }
        // `DateTimeIso` und `DurationIso` bringen ihre Zeichenkette schon mit.
        andere => andere.to_string(),
    }
    .trim()
    .to_owned()
}

/// Schreibt daneben und benennt erst am Ende um (#342).
///
/// Beide Exportwege schrieben unmittelbar auf das Ziel. Wählt der Nutzer eine
/// **vorhandene** Datei — und das tut er, wenn er einen Export auffrischt —,
/// dann war sie im selben Augenblick gekürzt. Bricht der Vorgang danach ab,
/// steht dort eine halbe Datei, die aussieht wie sein letzter Export und keiner
/// mehr ist.
///
/// Dieselbe Regel wie überall sonst in dieser Anwendung: erst danebenschreiben,
/// dann umbenennen. Ein `rename` innerhalb desselben Dateisystems ist
/// unteilbar; entweder steht der neue Export da oder der alte.
fn daneben_und_umbenennen(
    ziel: &Path,
    schreiben: impl FnOnce(&Path) -> Result<(), AppError>,
) -> Result<(), AppError> {
    let (weg, datei) = crate::paths::reserve_sidecar(ziel)?;
    // Der Griff wird nicht gebraucht — die Schreiber öffnen den Pfad selbst.
    // Reserviert wird er trotzdem so, damit kein zweiter Vorgang denselben
    // Namen bekommt (#365).
    drop(datei);

    if let Err(fehler) = schreiben(&weg) {
        let _ = std::fs::remove_file(&weg);
        return Err(fehler);
    }

    std::fs::rename(&weg, ziel).map_err(|fehler| {
        let _ = std::fs::remove_file(&weg);
        AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_reason_en(
                "Die Exportdatei konnte nicht abgelegt werden.",
                "The export file could not be stored.",
            )
            .with_detail(format!("export_rename kind={:?}", fehler.kind()))
    })
}

pub(crate) fn write_csv(
    path: &Path,
    headings: &[String],
    rows: &[Vec<String>],
) -> Result<(), AppError> {
    daneben_und_umbenennen(path, |path| schreibe_csv(path, headings, rows))
}

fn schreibe_csv(path: &Path, headings: &[String], rows: &[Vec<String>]) -> Result<(), AppError> {
    let mut writer = csv::WriterBuilder::new()
        // Semicolon, because this file is opened in a German Excel far more
        // often than in anything else.
        .delimiter(b';')
        .from_path(path)
        .map_err(|_| export_unwritable())?;

    writer
        .write_record(headings)
        .map_err(|_| export_unwritable())?;
    for row in rows {
        writer.write_record(row).map_err(|_| export_unwritable())?;
    }
    writer.flush().map_err(|_| export_unwritable())?;

    // Prepend the byte-order mark so Excel shows umlauts correctly.
    let contents = std::fs::read(path).map_err(|_| export_unwritable())?;
    let mut with_bom = b"\xef\xbb\xbf".to_vec();
    with_bom.extend_from_slice(&contents);
    std::fs::write(path, with_bom).map_err(|_| export_unwritable())?;

    Ok(())
}

pub(crate) fn write_xlsx(
    path: &Path,
    headings: &[String],
    rows: &[Vec<String>],
) -> Result<(), AppError> {
    daneben_und_umbenennen(path, |path| schreibe_xlsx(path, headings, rows))
}

fn schreibe_xlsx(path: &Path, headings: &[String], rows: &[Vec<String>]) -> Result<(), AppError> {
    use rust_xlsxwriter::{Format, Workbook};

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let bold = Format::new().set_bold();

    for (column, heading) in headings.iter().enumerate() {
        sheet
            .write_string_with_format(0, column as u16, heading, &bold)
            .map_err(|_| export_unwritable())?;
    }
    for (index, row) in rows.iter().enumerate() {
        for (column, value) in row.iter().enumerate() {
            sheet
                .write_string(index as u32 + 1, column as u16, value)
                .map_err(|_| export_unwritable())?;
        }
    }
    // Freeze the heading row so scrolling a long export stays readable.
    sheet
        .set_freeze_panes(1, 0)
        .map_err(|_| export_unwritable())?;

    workbook.save(path).map_err(|_| export_unwritable())?;
    Ok(())
}

fn import_unreadable() -> AppError {
    AppError::new(&catalog::IMPORT_FILE_UNREADABLE).with_detail("read_failed")
}

fn export_unwritable() -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Die Exportdatei konnte nicht geschrieben werden.",
            "The export file could not be written.",
        )
        .with_detail("export_write_failed")
}

/// Headings people use besides the captions of the application, in lower case.
const HEADING_SYNONYMS: &[(&str, &[&str])] = &[
    ("name", &["modell", "titel", "model"]),
    ("inventory_number", &["inventar-nr", "inv-nr"]),
    ("catalog_number", &["katalog-nr", "kat-nr"]),
    (
        "article_number",
        &[
            "artikel-nr",
            "art-nr",
            "bestellnummer",
            "bestell-nr",
            "item number",
            "item no",
        ],
    ),
    ("manufacturer", &["marke", "firma", "brand"]),
    (
        "category",
        &["art", "fahrzeugart", "modellart", "typ", "type"],
    ),
    (
        "railway_administration",
        &["bahngesellschaft", "bahn", "verwaltung"],
    ),
    (
        "operating_number",
        &[
            "betriebs-nr",
            "loknummer",
            "lok-nr",
            "wagennummer",
            "wagen-nr",
            "fahrzeugnummer",
        ],
    ),
    (
        "scale",
        &["spur", "spurweite", "maßstab", "baugröße", "gauge"],
    ),
    ("epoch", &["ep", "era"]),
    ("series", &["br"]),
    (
        "digital_address",
        &["adresse", "decoderadresse", "dcc-adresse"],
    ),
    ("decoder_type", &["decoder"]),
    (
        "storage_location",
        &[
            "standort",
            "regal",
            "platz",
            "ort",
            "lagerplatz",
            "aufbewahrungsort",
            "location",
        ],
    ),
    ("condition", &["erhaltung", "erhaltungszustand"]),
    ("original_packaging", &["ovp", "verpackung"]),
    ("length_mm", &["länge", "lüp", "länge über puffer"]),
    ("weight_g", &["gewicht"]),
    (
        "notes",
        &[
            "notiz",
            "notizen",
            "bemerkung",
            "anmerkung",
            "anmerkungen",
            "kommentar",
            "hinweise",
        ],
    ),
    (
        "purchase_price",
        &["preis", "einkaufspreis", "anschaffungspreis", "price"],
    ),
    (
        "collector_value",
        &["wert", "aktueller wert", "zeitwert", "schätzwert", "value"],
    ),
    (
        "purchase_date",
        &["kaufdatum", "gekauft", "erworben am", "anschaffungsdatum"],
    ),
    (
        "seller",
        &["händler", "verkäufer", "gekauft von", "bezugsquelle"],
    ),
    ("sale_date", &["verkaufsdatum", "verkauft"]),
    ("buyer", &["käufer"]),
];

/// Which column goes into which field, one column per field.
///
/// The captions of the application win over the synonyms, wherever they stand.
/// Whatever is left is reported as unmatched rather than guessed at.
fn suggest_mapping(columns: &[String]) -> BTreeMap<String, String> {
    let mut suggested: BTreeMap<String, String> = BTreeMap::new();
    for guess in [field_by_caption, field_by_synonym] {
        for column in columns {
            let Some(field) = guess(&heading_key(column)) else {
                continue;
            };
            if !suggested.contains_key(column) && !suggested.values().any(|taken| taken == field) {
                suggested.insert(column.clone(), field.to_owned());
            }
        }
    }
    suggested
}

/// A heading without case, umlauts, punctuation and currency: „Artikel-Nr.“ and
/// „Artikel Nr“ are the same, and so are „Kaufpreis“ and „Kaufpreis (€)“.
fn heading_key(heading: &str) -> String {
    super::search::fold(heading)
        .chars()
        .filter(|sign| sign.is_alphanumeric())
        .collect()
}

fn field_by_caption(key: &str) -> Option<&'static str> {
    if key.is_empty() {
        return None;
    }
    IMPORTABLE_FIELDS.iter().copied().find(|field| {
        [*field, default_label(field), default_label_en(field)]
            .iter()
            .any(|name| heading_key(name) == key)
    })
}

fn field_by_synonym(key: &str) -> Option<&'static str> {
    HEADING_SYNONYMS
        .iter()
        .find(|(_, names)| {
            names
                .iter()
                .any(|name| heading_key(name) == key || format!("{}mm", heading_key(name)) == key)
        })
        .map(|(field, _)| *field)
}

/// Why a value does not go into its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Misfit {
    Number,
    Year,
    Day,
}

impl Misfit {
    /// German and English, to follow „… ist“ and „… is“.
    fn reason(self) -> (&'static str, &'static str) {
        match self {
            Self::Number => ("keine gültige Zahl", "not a valid number"),
            Self::Year => ("keine gültige Jahreszahl", "not a valid year"),
            Self::Day => ("kein Tag im Kalender", "not a day in the calendar"),
        }
    }
}

/// Writes one value into the right field, refusing what does not fit.
fn assign(
    fields: &mut ItemFields,
    field: &str,
    value: &str,
    is_number: bool,
) -> Result<(), Misfit> {
    /// Reads a number written the German way, the English way, or either.
    ///
    /// The last separator is the decimal one, unless it only groups: several of
    /// the same kind always do. A single dot stays a decimal point — treating
    /// every dot as grouping would silently turn 45.5 into 455, a price the user
    /// never entered, in a field they will not re-check.
    fn number(value: &str) -> Result<f64, Misfit> {
        let text: String = value.chars().filter(|c| !c.is_whitespace()).collect();
        let normalised = match (text.rfind(','), text.rfind('.')) {
            (Some(comma), Some(dot)) if dot > comma => text.replace(',', ""),
            (Some(_), _) => text.replace('.', "").replace(',', "."),
            (None, _) if text.matches('.').count() > 1 => text.replace('.', ""),
            _ => text,
        };
        // `parse` also reads "nan", "inf" and "1e5". None is a price.
        if !normalised
            .bytes()
            .all(|byte| byte.is_ascii_digit() || b"+-.".contains(&byte))
        {
            return Err(Misfit::Number);
        }
        normalised.parse::<f64>().map_err(|_| Misfit::Number)
    }

    // A price: with or without its currency, and never with three decimals —
    // "1.250" is one thousand two hundred and fifty. Not so in a cell that
    // holds a number: there 1.25 and 1.250 are the same.
    let price = |value: &str| -> Result<f64, Misfit> {
        if is_number {
            return number(value);
        }
        let mut text = value.trim();
        for sign in ["€", "EUR", "Euro"] {
            text = text.strip_prefix(sign).unwrap_or(text).trim();
            text = text.strip_suffix(sign).unwrap_or(text).trim();
        }
        for nothing in [",--", ",-", ",–", ",—"] {
            text = text.strip_suffix(nothing).unwrap_or(text);
        }
        if let Some((whole, rest)) = text.split_once('.') {
            let digits = whole.trim_start_matches(['+', '-']);
            if (1..=3).contains(&digits.len())
                && !digits.starts_with('0')
                && rest.len() == 3
                && rest.bytes().all(|byte| byte.is_ascii_digit())
            {
                return number(&format!("{whole}{rest}"));
            }
        }
        number(text)
    };

    fn year(value: &str) -> Result<i64, Misfit> {
        value.trim().parse::<i64>().map_err(|_| Misfit::Year)
    }

    /// „Frühjahr 1998“ is all somebody knows and stays; the 31st of February is
    /// a slip.
    fn day(value: &str) -> Result<Option<String>, Misfit> {
        if super::item::is_impossible_day(value) {
            return Err(Misfit::Day);
        }
        Ok(Some(value.to_owned()))
    }

    let text = Some(value.to_owned());
    match field {
        "name" => fields.name = value.to_owned(),
        "inventory_number" => fields.inventory_number = text,
        "catalog_name" => fields.catalog_name = text,
        "catalog_number" => fields.catalog_number = text,
        "article_number" => fields.article_number = text,
        "manufacturer" => fields.manufacturer = text,
        "category" => fields.category = text,
        "gattung" => fields.gattung = text,
        "railway_administration" => fields.railway_administration = text,
        "operating_number" => fields.operating_number = text,
        "axle_arrangement" => fields.axle_arrangement = text,
        "year_built" => fields.year_built = Some(year(value)?),
        "scale" => fields.scale = text,
        "epoch" => fields.epoch = text,
        "series" => fields.series = text,
        "edition" => fields.edition = text,
        "digital_address" => fields.digital_address = text,
        "digital_system" => fields.digital_system = text,
        "drive_type" => fields.drive_type = text,
        "power_system" => fields.power_system = text,
        "interface" => fields.interface = text,
        "decoder_manufacturer" => fields.decoder_manufacturer = text,
        "decoder_type" => fields.decoder_type = text,
        "decoder_cvs" => fields.decoder_cvs = text,
        "operating_hours" => fields.operating_hours = Some(number(value)?),
        "last_seen_at" => fields.last_seen_at = day(value)?,
        "presence" => fields.presence = text,
        "coupling" => fields.coupling = text,
        "train_class" => fields.train_class = text,
        "storage_location" => fields.storage_location = text,
        "condition" => fields.condition = text,
        "color" => fields.color = text,
        "geared" => fields.geared = text,
        "original_packaging" => fields.original_packaging = text,
        "limited_edition" => fields.limited_edition = text,
        "played" => fields.played = text,
        "spring_buffer" => fields.spring_buffer = text,
        "traction_tires" => fields.traction_tires = text,
        "interior_lighting" => fields.interior_lighting = text,
        "smoke_generator" => fields.smoke_generator = text,
        "sound" => fields.sound = text,
        "top_signal" => fields.top_signal = text,
        "length_mm" => fields.length_mm = Some(number(value)?),
        "weight_g" => fields.weight_g = Some(number(value)?),
        "model_description" => fields.model_description = text,
        "prototype_description" => fields.prototype_description = text,
        "notes" => fields.notes = text,
        "purchase_price" => fields.purchase_price = Some(price(value)?),
        "sale_price" => fields.sale_price = Some(price(value)?),
        "collector_value" => fields.collector_value = Some(price(value)?),
        "value_date" => fields.value_date = day(value)?,
        "value_source" => fields.value_source = text,
        "insurance_value" => fields.insurance_value = Some(price(value)?),
        "purchase_date" => fields.purchase_date = day(value)?,
        "seller" => fields.seller = text,
        "sale_date" => fields.sale_date = day(value)?,
        "buyer" => fields.buyer = text,
        "sale_status" => fields.sale_status = text,
        "track_kind" => fields.track_kind = text,
        "track_length_mm" => fields.track_length_mm = Some(number(value)?),
        "track_radius_mm" => fields.track_radius_mm = Some(number(value)?),
        "track_angle_deg" => fields.track_angle_deg = Some(number(value)?),
        // Checked against `IMPORTABLE_FIELDS` before the first row.
        _ => {}
    }
    Ok(())
}

/// Reads one field back out as text for the export.
///
/// `english` entscheidet über den **Dezimaltrenner** (#504) — dieselbe
/// Einstellung, die schon über die Spaltenüberschriften entscheidet. Bis 1.5.0
/// stand „249,90" unter der Überschrift „Purchase price": eine englische
/// Tabellenkalkulation liest das Komma nicht als Dezimaltrenner, sondern als
/// Tausendertrennung, und aus 249,90 werden 24 990. Eine Zahl, die beim Öffnen
/// ihren Wert ändert, ist schlimmer als eine ohne Übersetzung.
///
/// Das widerspricht der Zusage darüber nicht, dass sich der **Inhalt** nicht
/// mit der Sprache ändert: der Wert bleibt derselbe, nur seine Schreibweise
/// folgt der Sprache — genau wie in der Oberfläche über `Intl`. Und weil
/// `assign` beide Schreibweisen liest, überlebt ein Rundlauf jede Richtung,
/// auch die über eine zwischenzeitlich umgestellte Sprache.
fn read_field(fields: &ItemFields, field: &str, english: bool) -> String {
    /// Der Dezimaltrenner der gewählten Sprache.
    fn trenner(english: bool) -> &'static str {
        if english {
            "."
        } else {
            ","
        }
    }

    /// Ein Geldbetrag: immer zwei Nachkommastellen.
    ///
    /// „249,90" statt „249,9" — so schreibt man Preise, und so erwartet sie
    /// eine Tabellenkalkulation.
    fn geld(value: Option<f64>, english: bool) -> String {
        value
            .map(|v| format!("{v:.2}").replace('.', trenner(english)))
            .unwrap_or_default()
    }

    /// Ein Messwert: so genau, wie er ist.
    ///
    /// Nicht `{:.2}` (#333). Betriebsstunden, Länge und Gewicht sind
    /// keine Geldbeträge; 1234,567 Stunden auf 1234,57 zu kürzen ist ein
    /// stiller Verlust, den ein Export als Sicherung nicht haben darf. Rust
    /// gibt für `f64` die kürzeste Darstellung aus, die denselben Wert wieder
    /// ergibt — genau das, was ein Rundlauf braucht.
    fn messwert(value: Option<f64>, english: bool) -> String {
        // Derselbe Trenner wie beim Geld: eine Datei mit zwei Schreibweisen
        // nebeneinander wäre in jeder Tabellenkalkulation halb kaputt.
        value
            .map(|v| v.to_string().replace('.', trenner(english)))
            .unwrap_or_default()
    }

    match field {
        "name" => fields.name.clone(),
        "inventory_number" => fields.inventory_number.clone().unwrap_or_default(),
        "catalog_name" => fields.catalog_name.clone().unwrap_or_default(),
        "catalog_number" => fields.catalog_number.clone().unwrap_or_default(),
        "article_number" => fields.article_number.clone().unwrap_or_default(),
        "manufacturer" => fields.manufacturer.clone().unwrap_or_default(),
        "category" => fields.category.clone().unwrap_or_default(),
        "gattung" => fields.gattung.clone().unwrap_or_default(),
        "railway_administration" => fields.railway_administration.clone().unwrap_or_default(),
        "operating_number" => fields.operating_number.clone().unwrap_or_default(),
        "axle_arrangement" => fields.axle_arrangement.clone().unwrap_or_default(),
        "year_built" => fields.year_built.map(|v| v.to_string()).unwrap_or_default(),
        "scale" => fields.scale.clone().unwrap_or_default(),
        "epoch" => fields.epoch.clone().unwrap_or_default(),
        "series" => fields.series.clone().unwrap_or_default(),
        "edition" => fields.edition.clone().unwrap_or_default(),
        "digital_address" => fields.digital_address.clone().unwrap_or_default(),
        "digital_system" => fields.digital_system.clone().unwrap_or_default(),
        "drive_type" => fields.drive_type.clone().unwrap_or_default(),
        "power_system" => fields.power_system.clone().unwrap_or_default(),
        "interface" => fields.interface.clone().unwrap_or_default(),
        "decoder_manufacturer" => fields.decoder_manufacturer.clone().unwrap_or_default(),
        "decoder_type" => fields.decoder_type.clone().unwrap_or_default(),
        "decoder_cvs" => fields.decoder_cvs.clone().unwrap_or_default(),
        "operating_hours" => messwert(fields.operating_hours, english),
        "last_seen_at" => fields.last_seen_at.clone().unwrap_or_default(),
        "presence" => fields.presence.clone().unwrap_or_default(),
        "coupling" => fields.coupling.clone().unwrap_or_default(),
        "train_class" => fields.train_class.clone().unwrap_or_default(),
        "storage_location" => fields.storage_location.clone().unwrap_or_default(),
        "condition" => fields.condition.clone().unwrap_or_default(),
        "color" => fields.color.clone().unwrap_or_default(),
        "geared" => fields.geared.clone().unwrap_or_default(),
        "original_packaging" => fields.original_packaging.clone().unwrap_or_default(),
        "limited_edition" => fields.limited_edition.clone().unwrap_or_default(),
        "played" => fields.played.clone().unwrap_or_default(),
        "spring_buffer" => fields.spring_buffer.clone().unwrap_or_default(),
        "traction_tires" => fields.traction_tires.clone().unwrap_or_default(),
        "interior_lighting" => fields.interior_lighting.clone().unwrap_or_default(),
        "smoke_generator" => fields.smoke_generator.clone().unwrap_or_default(),
        "sound" => fields.sound.clone().unwrap_or_default(),
        "top_signal" => fields.top_signal.clone().unwrap_or_default(),
        "length_mm" => messwert(fields.length_mm, english),
        "weight_g" => messwert(fields.weight_g, english),
        "model_description" => fields.model_description.clone().unwrap_or_default(),
        "prototype_description" => fields.prototype_description.clone().unwrap_or_default(),
        "notes" => fields.notes.clone().unwrap_or_default(),
        "purchase_price" => geld(fields.purchase_price, english),
        "sale_price" => geld(fields.sale_price, english),
        "collector_value" => geld(fields.collector_value, english),
        "value_date" => fields.value_date.clone().unwrap_or_default(),
        "value_source" => fields.value_source.clone().unwrap_or_default(),
        "insurance_value" => geld(fields.insurance_value, english),
        "purchase_date" => fields.purchase_date.clone().unwrap_or_default(),
        "seller" => fields.seller.clone().unwrap_or_default(),
        "sale_date" => fields.sale_date.clone().unwrap_or_default(),
        "buyer" => fields.buyer.clone().unwrap_or_default(),
        "sale_status" => fields.sale_status.clone().unwrap_or_default(),
        "track_kind" => fields.track_kind.clone().unwrap_or_default(),
        "track_length_mm" => messwert(fields.track_length_mm, english),
        "track_radius_mm" => messwert(fields.track_radius_mm, english),
        "track_angle_deg" => messwert(fields.track_angle_deg, english),
        // Ein Feld, das hier fehlt, kommt als Leerspalte heraus statt als
        // Fehler. `jedes_feld_ueberlebt_den_weg_durch_eine_datei` in
        // `services_import_export.rs` ist die Wache dagegen (#333).
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_can_be_written_and_read_back() {
        // `assign` and `read_field` are two long match arms. A field missing
        // from one of them would silently import or export as empty.
        for field in IMPORTABLE_FIELDS {
            let mut fields = ItemFields::default();
            let sample = match *field {
                "year_built" => "1938",
                "length_mm" | "weight_g" | "purchase_price" | "sale_price" | "collector_value"
                | "operating_hours" | "insurance_value" | "track_length_mm" | "track_radius_mm"
                | "track_angle_deg" => "12,50",
                _ => "Prüfwert",
            };
            assign(&mut fields, field, sample, false).unwrap_or_else(|error| {
                panic!("Feld `{field}` lässt sich nicht importieren: {error:?}")
            });
            // Beide Sprachen: seit #504 hängt der Dezimaltrenner daran, und
            // ein Feld, das nur auf Deutsch etwas hergibt, wäre nur halb da.
            for english in [false, true] {
                let read = read_field(&fields, field, english);
                assert!(
                    !read.is_empty(),
                    "Feld `{field}` kommt beim Export leer zurück (english={english})"
                );
            }
        }
    }

    fn guess(heading: &str) -> Option<&'static str> {
        let key = heading_key(heading);
        field_by_caption(&key).or_else(|| field_by_synonym(&key))
    }

    #[test]
    fn a_synonym_means_one_field_and_no_caption() {
        let mut seen = std::collections::HashSet::new();
        for (field, names) in HEADING_SYNONYMS {
            assert!(IMPORTABLE_FIELDS.contains(field), "{field}");
            for name in *names {
                assert!(seen.insert(heading_key(name)), "{name} steht zweimal da");
                assert_eq!(field_by_caption(&heading_key(name)), None, "{name}");
            }
        }
    }

    #[test]
    fn german_and_english_headings_both_find_their_field() {
        assert_eq!(guess("Hersteller"), Some("manufacturer"));
        assert_eq!(guess("hersteller"), Some("manufacturer"));
        assert_eq!(guess("manufacturer"), Some("manufacturer"));
        assert_eq!(guess("  Bezeichnung  "), Some("name"));
        assert_eq!(guess("Nenngröße"), Some("scale"));
        assert_eq!(guess("nenngrosse"), Some("scale"));
    }

    #[test]
    fn an_unrecognised_heading_is_not_guessed_at() {
        // Better an unmapped column the user assigns than a wrong one they
        // never notice.
        assert_eq!(guess("Regalbrett links"), None);
        assert_eq!(guess(""), None);
    }

    #[test]
    fn numbers_are_read_the_german_way_and_the_plain_way() {
        // The dangerous case is 45.5: treating every dot as grouping would turn
        // it into 455 — a price the user never entered, in a field they will
        // not re-check.
        let cases = [
            ("1.249,90", 1249.90),
            ("45,5", 45.5),
            ("45.5", 45.5),
            ("1.234.567", 1_234_567.0),
            ("0,01", 0.01),
            ("249", 249.0),
            (" 12,50 ", 12.50),
            // No price has three decimals: these are thousands.
            ("1.250", 1250.0),
            ("12.500", 12500.0),
            ("0.125", 0.125),
            ("1,249.90", 1249.90),
            ("1,234,567.5", 1_234_567.5),
            ("24,90 €", 24.90),
            ("EUR 24,90", 24.90),
            ("1 250,00 €", 1250.0),
            ("249,-", 249.0),
        ];

        for (input, expected) in cases {
            let mut fields = ItemFields::default();
            assign(&mut fields, "purchase_price", input, false).unwrap();
            assert_eq!(
                fields.purchase_price,
                Some(expected),
                "Eingabe {input:?} wurde falsch gelesen"
            );
        }
    }

    #[test]
    fn a_measure_may_have_three_decimals() {
        let mut fields = ItemFields::default();
        assign(&mut fields, "operating_hours", "1.125", false).unwrap();
        assert_eq!(fields.operating_hours, Some(1.125));
        for value in ["nan", "inf", "1e5", "24,90 DM"] {
            assert!(assign(&mut fields, "purchase_price", value, false).is_err());
        }
    }

    #[test]
    fn what_does_not_fit_is_refused_and_leaves_the_field_empty() {
        for (field, value, misfit) in [
            ("purchase_price", "teuer", Misfit::Number),
            ("year_built", "um 1957", Misfit::Year),
            ("purchase_date", "31.02.2020", Misfit::Day),
        ] {
            let mut fields = ItemFields::default();
            assert_eq!(assign(&mut fields, field, value, false), Err(misfit));
            assert_eq!(read_field(&fields, field, false), "");
        }
        let mut fields = ItemFields::default();
        assert_eq!(
            assign(&mut fields, "purchase_date", "Frühjahr 1998", false),
            Ok(())
        );
    }

    #[test]
    fn the_separator_is_recognised_from_the_heading_line() {
        assert_eq!(detect_delimiter("a;b;c\n1;2;3"), b';');
        assert_eq!(detect_delimiter("a,b,c\n1,2,3"), b',');
        assert_eq!(detect_delimiter("a\tb\tc"), b'\t');
        // A single column has no separator; the default must not panic.
        assert_eq!(detect_delimiter("Bezeichnung"), b',');
    }

    #[test]
    fn formats_come_from_the_extension() {
        assert_eq!(FileFormat::of(Path::new("a.csv")).unwrap(), FileFormat::Csv);
        assert_eq!(
            FileFormat::of(Path::new("a.XLSX")).unwrap(),
            FileFormat::Xlsx
        );
        assert!(FileFormat::of(Path::new("a.pdf")).is_err());
    }

    /// What a date cell of a spreadsheet turns into. Written against the
    /// `chrono` conversion and unchanged since it was replaced.
    #[test]
    fn excel_dates_come_out_as_the_user_saw_them() {
        use calamine::{Data, ExcelDateTime, ExcelDateTimeType};
        let cell = |value: f64, is_1904: bool| {
            super::zelle_als_text(&Data::DateTime(ExcelDateTime::new(
                value,
                ExcelDateTimeType::DateTime,
                is_1904,
            )))
        };
        assert_eq!(cell(46023.0, false), "2026-01-01");
        assert_eq!(cell(44561.0, true), "2026-01-01");
        assert_eq!(cell(45351.0, false), "2024-02-29");
        assert_eq!(cell(1.0, false), "1900-01-01");
        // 14:30 has no exact binary representation.
        assert_eq!(cell(46023.0 + 14.5 / 24.0, false), "2026-01-01T14:30:00");
        assert_eq!(cell(46023.0 + 59.0 / 86400.0, false), "2026-01-01T00:00:59");
    }
}
