//! Taking over a collection from the previous application.
//!
//! The old database has the same shape but not the same schema: no
//! `deleted_at`, no `sort_order` on collections, and `Verkaeufe` spelled
//! without an umlaut in older rows. This reads it, translates it, and adds it —
//! **read-only on the source**, so a failed import leaves the old application
//! exactly as it was.
//!
//! The user gets a report before anything is written, for the same reason the
//! backup is inspected before it is restored: taking over data should be a
//! decision, not a leap.

use std::path::Path;

use serde::Serialize;

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::collection::CollectionService;
use super::item::{Area, ItemFields, ItemService};

/// What is in the old file, shown before anything is taken over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyReport {
    pub collections: i64,
    pub items: i64,
    pub trains: i64,
    pub value_list_entries: i64,
    /// Attachments the old application recorded. Their files are not taken
    /// over, so this is named separately rather than folded into the total.
    pub media_references: i64,
    /// Züge, die nicht angelegt werden konnten (#343).
    ///
    /// **Steigt heute praktisch nie**, und das steht hier, damit es niemand
    /// beim nächsten Lesen für kaputt hält: Zugnamen sind nicht eindeutig, und
    /// ein leerer Name wird durch „Übernommener Zug" ersetzt. Übrig bleibt der
    /// technische Fehlschlag — die Datenbank antwortet nicht.
    ///
    /// Er steht trotzdem da, weil die Alternative die schlechtere ist: ein
    /// Import, bei dem kein einziger Zug ankam, meldete vorher „0 Züge" und sah
    /// damit aus wie eine Altdatei ohne Züge. Der Nutzer räumt die alte Datei
    /// danach weg.
    #[serde(default)]
    pub skipped_trains: i64,

    /// Wagen, die ihrem Zug nicht zugeordnet werden konnten (#343).
    ///
    /// Der Zug steht dann da, aber leerer als früher. Wer das nicht erfährt,
    /// merkt es erst, wenn er den Zug öffnet — und dann ist die Altdatei weg.
    #[serde(default)]
    pub skipped_train_items: i64,

    /// Katalogwerte, die nicht ankamen (#343).
    #[serde(default)]
    pub skipped_value_list_entries: i64,

    /// Anhänge, die abgewiesen wurden, weil ihr Pfad aus dem Altordner
    /// hinausführte (#329).
    ///
    /// Getrennt gezählt und nicht verschwiegen: ein Import, der stillschweigend
    /// weniger übernimmt als die alte Datei kennt, sieht aus wie ein
    /// vollständiger. Bei [`LegacyImportService::inspect`] immer `0` — dort ist
    /// noch nichts übersprungen worden.
    #[serde(default)]
    pub skipped_attachments: i64,
    /// Anhänge, deren Datei fehlt oder die sich nicht übernehmen ließen — zu
    /// groß, falscher Typ, nicht lesbar.
    ///
    /// **Getrennt** von [`Self::skipped_attachments`], weil die Oberfläche daraus
    /// zwei verschiedene Sätze macht. Sie in eine Zahl zu werfen hieße, dem
    /// Nutzer bei einem schlicht gelöschten Bild einen Ausbruchsversuch zu
    /// unterstellen.
    ///
    /// Zusammen mit [`Self::media_references`] ergibt sich jede Anhangszeile der
    /// alten Datei — auch eine mit leerem Pfad. Ohne das fiel sie aus dem
    /// Bericht heraus, und die Zahlen stimmten nicht mehr mit `inspect()`.
    #[serde(default)]
    pub missing_attachments: i64,
}

/// Spellings the old application used before umlauts were normalised.
///
/// Left in the data of anyone who used an early version. Without translation
/// their records would end up in an area that no view shows.
const LEGACY_SPELLINGS: &[(&str, &str)] = &[
    ("Verkaeufe", "Verkäufe"),
    ("Gueterwagen", "Güterwagen"),
    ("Zubehoer", "Zubehör"),
    ("restaurierungsbeduerftig", "restaurierungsbedürftig"),
];

fn modernise(value: Option<String>) -> Option<String> {
    value.map(|text| {
        LEGACY_SPELLINGS
            .iter()
            .find(|(old, _)| *old == text)
            .map_or(text.clone(), |(_, new)| (*new).to_owned())
    })
}

#[derive(Debug)]
pub struct LegacyImportService<'a> {
    db: &'a Database,
}

impl<'a> LegacyImportService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Reads the old file and reports what could be taken over.
    pub fn inspect(&self, path: &Path) -> Result<LegacyReport, AppError> {
        let source = open_readonly(path)?;

        let count = |table: &'static str, sql: &'static str| -> i64 {
            source
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap_or_else(|_| {
                    tracing::debug!(table, "Tabelle in der Alt-Sammlung nicht lesbar");
                    0
                })
        };

        let items = count("items", "SELECT count(*) FROM items");
        if items == 0 && count("collections", "SELECT count(*) FROM collections") == 0 {
            return Err(AppError::new(&catalog::LEGACY_IMPORT_UNKNOWN)
                .with_detail("legacy_no_known_tables"));
        }

        Ok(LegacyReport {
            collections: count("collections", "SELECT count(*) FROM collections"),
            items,
            trains: count("trains", "SELECT count(*) FROM trains"),
            value_list_entries: count("value_lists", "SELECT count(*) FROM value_lists"),
            media_references: count(
                "item_images",
                "SELECT (SELECT count(*) FROM item_images) + (SELECT count(*) FROM item_documents)",
            ),
            // Vorschau: übersprungen wurde noch nichts.
            skipped_attachments: 0,
            missing_attachments: 0,
            skipped_trains: 0,
            skipped_train_items: 0,
            skipped_value_list_entries: 0,
        })
    }

    /// Adds the old collections and records alongside what is already there.
    ///
    /// Adds rather than replaces: someone who has already started entering
    /// records in the new application must not lose them by taking over the old
    /// file. Collections keep their names, suffixed if the name is taken.
    pub fn import(
        &self,
        path: &Path,
        media: &super::media::MediaService<'_>,
    ) -> Result<LegacyReport, AppError> {
        // **Nicht** `inspect()` als Ergebnis (#222): das ist die Zählung von
        // vorher. Wer „7 Züge, 412 Bilder" las, räumte die alte Datei weg und
        // stellte Wochen später fest, dass die Bilder fort sind. Gezählt wird,
        // was wirklich entstanden ist.
        let source = open_readonly(path)?;
        // Die Anhänge der Altanwendung liegen relativ zu ihrer Datenbankdatei.
        let alt_ordner = path.parent().unwrap_or(Path::new("."));
        let mut bericht = LegacyReport {
            collections: 0,
            items: 0,
            trains: 0,
            value_list_entries: 0,
            media_references: 0,
            skipped_attachments: 0,
            missing_attachments: 0,
            skipped_trains: 0,
            skipped_train_items: 0,
            skipped_value_list_entries: 0,
        };

        let collections = CollectionService::new(self.db);
        let items = ItemService::new(self.db);
        let mut taken_over = 0;
        // Alte Datensatzkennung → neue. Züge und Anhänge brauchen sie.
        let mut zuordnung: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();

        let mut statement = source
            .prepare("SELECT id, name, description FROM collections ORDER BY id")
            .map_err(|_| unreadable())?;
        let old_collections: Vec<(i64, String, Option<String>)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .and_then(std::iter::Iterator::collect)
            .map_err(|_| unreadable())?;

        for (old_id, name, description) in old_collections {
            let target = create_with_free_name(&collections, &name, description.as_deref())?;

            let mut rows = source
                .prepare(
                    "SELECT area, name, inventory_number, catalog_name, catalog_number, \
                     article_number, manufacturer, category, gattung, railway_administration, \
                     operating_number, axle_arrangement, year_built, scale, epoch, series, \
                     edition, digital_address, digital_system, drive_type, power_system, \
                     interface, coupling, train_class, storage_location, condition, color, \
                     geared, original_packaging, limited_edition, played, spring_buffer, \
                     traction_tires, interior_lighting, smoke_generator, sound, top_signal, \
                     length_mm, weight_g, model_description, prototype_description, notes, \
                     purchase_price, sale_price, collector_value, id \
                     FROM items WHERE collection_id = ?1 ORDER BY id",
                )
                .map_err(|_| unreadable())?;

            let records: Vec<(i64, String, ItemFields)> = rows
                .query_map([old_id], |row| {
                    Ok((
                        row.get(45)?,
                        row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        ItemFields {
                            name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                            inventory_number: row.get(2)?,
                            catalog_name: row.get(3)?,
                            catalog_number: row.get(4)?,
                            article_number: row.get(5)?,
                            manufacturer: row.get(6)?,
                            category: modernise(row.get(7)?),
                            gattung: row.get(8)?,
                            railway_administration: row.get(9)?,
                            operating_number: row.get(10)?,
                            axle_arrangement: row.get(11)?,
                            year_built: row.get(12)?,
                            scale: row.get(13)?,
                            epoch: row.get(14)?,
                            series: row.get(15)?,
                            edition: row.get(16)?,
                            digital_address: row.get(17)?,
                            digital_system: row.get(18)?,
                            drive_type: row.get(19)?,
                            power_system: row.get(20)?,
                            interface: row.get(21)?,
                            // Die Altanwendung kannte den Decoder nicht (#271).
                            decoder_manufacturer: None,
                            decoder_type: None,
                            decoder_cvs: None,
                            // Betriebsstunden führte die Altanwendung nicht (#273).
                            operating_hours: None,
                            // Eine Inventur führte die Altanwendung nicht (#264).
                            last_seen_at: None,
                            presence: None,
                            // Datum, Quelle und Versicherungswert kannte die
                            // Altanwendung nicht (#267).
                            value_date: None,
                            value_source: None,
                            insurance_value: None,
                            // Einen Handel führte die Altanwendung nicht (#266).
                            purchase_date: None,
                            seller: None,
                            sale_date: None,
                            buyer: None,
                            sale_status: None,
                            coupling: row.get(22)?,
                            train_class: row.get(23)?,
                            storage_location: row.get(24)?,
                            condition: modernise(row.get(25)?),
                            color: row.get(26)?,
                            geared: row.get(27)?,
                            original_packaging: row.get(28)?,
                            limited_edition: row.get(29)?,
                            played: row.get(30)?,
                            spring_buffer: row.get(31)?,
                            traction_tires: row.get(32)?,
                            interior_lighting: row.get(33)?,
                            smoke_generator: row.get(34)?,
                            sound: row.get(35)?,
                            top_signal: row.get(36)?,
                            length_mm: row.get(37)?,
                            weight_g: row.get(38)?,
                            model_description: row.get(39)?,
                            prototype_description: row.get(40)?,
                            notes: row.get(41)?,
                            purchase_price: row.get(42)?,
                            sale_price: row.get(43)?,
                            collector_value: row.get(44)?,
                            // Die Altanwendung kannte keine Gleiskennzahlen
                            // (#441); leer ist hier die ehrliche Antwort.
                            ..ItemFields::default()
                        },
                    ))
                })
                .and_then(std::iter::Iterator::collect)
                .map_err(|_| unreadable())?;

            bericht.collections += 1;

            for (alte_id, area, mut fields) in records {
                if fields.name.trim().is_empty() {
                    // The old schema allowed an empty name; the new one does
                    // not. Naming it beats dropping the record.
                    fields.name = "Ohne Bezeichnung".to_owned();
                }
                let area = modernise(Some(area))
                    .and_then(|value| Area::parse(&value).ok())
                    .unwrap_or(Area::Sammlung);

                let neuer = items.create(target, area, &fields)?;
                taken_over += 1;
                bericht.items += 1;
                zuordnung.insert(alte_id, neuer.id);

                // Die Anhänge, sofern ihre Dateien neben der alten Datenbank
                // liegen (#222). Über `attach`, damit Größengrenze, Pfadvergabe
                // und Prüfungen dieselben sind wie bei jedem anderen Anhang.
                let bilanz = uebernimm_anhaenge(&source, media, alt_ordner, alte_id, neuer.id)?;
                bericht.media_references += bilanz.uebernommen;
                bericht.skipped_attachments += bilanz.ausserhalb;
                bericht.missing_attachments += bilanz.fehlend;
            }

            // Die Züge dieser Sammlung, mit ihren Bestandteilen.
            let zuege = uebernimm_zuege(&source, self.db, old_id, target, &zuordnung)?;
            bericht.trains += zuege.uebernommen;
            bericht.skipped_trains += zuege.uebersprungen;
            bericht.skipped_train_items += zuege.teile_uebersprungen;
        }

        // Die Wertelisten als Katalogeinträge — dorthin sind sie mit #157
        // umgezogen.
        let (angekommen, ausgelassen) = uebernimm_wertelisten(&source, self.db)?;
        bericht.value_list_entries += angekommen;
        bericht.skipped_value_list_entries += ausgelassen;

        tracing::info!(
            records = taken_over,
            trains = bericht.trains,
            media = bericht.media_references,
            "Alt-Sammlung übernommen"
        );
        Ok(bericht)
    }
}

/// Wie viele Anhänge übernommen, abgewiesen und wie viele nicht auffindbar waren.
struct Anhangsbilanz {
    uebernommen: i64,
    ausserhalb: i64,
    fehlend: i64,
}

/// Übernimmt die Anhänge eines Datensatzes, sofern ihre Dateien da sind.
///
/// Über [`MediaService::attach`], nicht über ein eigenes Kopieren: Größengrenze,
/// Pfadvergabe und Prüfungen sollen dieselben sein wie bei jedem anderen Anhang.
/// Was nicht gefunden wird, wird übersprungen und nicht gezählt — der Bericht
/// soll sagen, was da ist (#222).
///
/// **Vor** dem Kopieren steht die Grenze des Altordners (#329). Der Pfad kommt
/// aus einer fremden Datei; `alt_ordner.join(pfad)` allein reicht nicht, denn
/// ein absoluter Pfad ersetzt den Altordner, `..` führt daraus hinaus und ein
/// Symlink zeigt, wohin er will. `MediaService::attach` prüft Typ und Größe,
/// aber nicht die Herkunft — und beides zusammen hieße sonst: eine präparierte
/// Altdatenbank kopiert beliebige lesbare Dateien in die Sammlung.
///
/// Abgewiesenes wird **gezählt**, nicht verschwiegen: ein Import, der leiser
/// ist als die alte Datei, sieht aus wie ein vollständiger.
fn uebernimm_anhaenge(
    source: &rusqlite::Connection,
    media: &super::media::MediaService<'_>,
    alt_ordner: &Path,
    alte_id: i64,
    neue_id: i64,
) -> Result<Anhangsbilanz, AppError> {
    let mut bilanz = Anhangsbilanz {
        uebernommen: 0,
        ausserhalb: 0,
        fehlend: 0,
    };

    for tabelle in ["item_images", "item_documents"] {
        let Ok(mut stmt) = source.prepare(&format!(
            "SELECT path FROM {tabelle} WHERE item_id = ?1 ORDER BY id"
        )) else {
            // Die Tabelle gibt es in dieser Altfassung nicht.
            continue;
        };
        let Ok(pfade) = stmt
            .query_map([alte_id], |row| row.get::<_, Option<String>>(0))
            .and_then(std::iter::Iterator::collect::<Result<Vec<_>, _>>)
        else {
            continue;
        };

        // `unwrap_or_default()` statt `flatten()`: eine Zeile mit leerem Pfad
        // fiel sonst aus jeder Zählung heraus, und der Bericht stimmte nicht
        // mehr mit dem überein, was `inspect()` zeigt.
        for pfad in pfade.into_iter().map(Option::unwrap_or_default) {
            let quelle = match super::media::contained_source(alt_ordner, &pfad) {
                Ok(quelle) => quelle,
                Err(super::media::Abweisung::Ausserhalb) => {
                    // Der Pfad selbst steht **nicht** im Log: er stammt aus einer
                    // Datei des Nutzers und gehört dort nicht hin.
                    tracing::warn!(
                        table = tabelle,
                        "Anhang der Altsammlung abgewiesen: Pfad führt aus dem Altordner hinaus"
                    );
                    bilanz.ausserhalb += 1;
                    continue;
                }
                Err(super::media::Abweisung::Fehlt) => {
                    tracing::debug!(table = tabelle, "Anhang der Altsammlung nicht gefunden");
                    bilanz.fehlend += 1;
                    continue;
                }
            };
            match media.attach(neue_id, &quelle) {
                Ok(_) => bilanz.uebernommen += 1,
                Err(fehler) => {
                    // Zu groß, falscher Typ, nicht lesbar — alles Gründe, aber
                    // nicht der Grund „lag außerhalb". Die Meldung darf ihn
                    // nicht behaupten.
                    tracing::warn!(error = %fehler, "Anhang der Altsammlung nicht übernommen");
                    bilanz.fehlend += 1;
                }
            }
        }
    }

    Ok(bilanz)
}

/// Was bei den Zügen ankam und was nicht (#343).
#[derive(Debug, Default)]
pub(crate) struct Zugbilanz {
    pub uebernommen: i64,
    pub uebersprungen: i64,
    pub teile_uebersprungen: i64,
}

/// Übernimmt die Züge einer Sammlung samt ihren Bestandteilen.
///
/// Gibt zurück, was ankam **und was nicht**. Vorher stand hier eine einzelne
/// Zahl, und jeder Fehlschlag verschwand in ihr: ein Import, bei dem kein
/// einziger Zug angelegt werden konnte, meldete „0 Züge" und sah damit aus wie
/// eine Altdatei ohne Züge. Der Nutzer räumt die alte Datei danach weg.
fn uebernimm_zuege(
    source: &rusqlite::Connection,
    db: &Database,
    alte_sammlung: i64,
    neue_sammlung: i64,
    zuordnung: &std::collections::HashMap<i64, i64>,
) -> Result<Zugbilanz, AppError> {
    let mut bilanz = Zugbilanz::default();

    // Kein `trains` in der Altdatei heißt: die Altfassung kannte keine Züge.
    // Das ist kein Fehlschlag und gehört nicht in den Bericht.
    if !tabelle_vorhanden(source, "trains") {
        return Ok(bilanz);
    }

    // Ab hier ist jeder Fehlschlag ein technischer, und der bricht ab, statt
    // sich als „nichts gefunden" auszugeben.
    let mut stmt = source
        .prepare("SELECT id, name FROM trains WHERE collection_id = ?1 ORDER BY id")
        .map_err(|_| unreadable())?;
    let zuege: Vec<(i64, Option<String>)> = stmt
        .query_map([alte_sammlung], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .and_then(std::iter::Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|_| unreadable())?;

    let dienst = super::train::TrainService::new(db);

    for (alte_id, name) in zuege {
        let name = name.unwrap_or_default();
        let name = if name.trim().is_empty() {
            "Übernommener Zug"
        } else {
            name.trim()
        };
        let Ok(zug) = dienst.create(neue_sammlung, name, None) else {
            // Ein Name, den es schon gibt, kostet den Zug — nicht den Import.
            // Aber er steht jetzt im Bericht, statt in einer Zahl zu
            // verschwinden.
            tracing::warn!("Zug der Altsammlung nicht übernommen");
            bilanz.uebersprungen += 1;
            continue;
        };
        bilanz.uebernommen += 1;

        // Die Bestandteile, sofern die Altfassung sie führte.
        let Ok(mut teile) =
            source.prepare("SELECT item_id FROM train_items WHERE train_id = ?1 ORDER BY id")
        else {
            continue;
        };
        let Ok(ids) = teile
            .query_map([alte_id], |row| row.get::<_, i64>(0))
            .and_then(std::iter::Iterator::collect::<Result<Vec<_>, _>>)
        else {
            continue;
        };
        for alte_item_id in ids {
            match zuordnung.get(&alte_item_id) {
                // Ein Wagen, dessen Datensatz es in der Altsammlung nicht mehr
                // gibt. Der Zug kommt an, aber leerer als früher — und wer das
                // nicht erfährt, merkt es erst, wenn die Altdatei weg ist.
                None => bilanz.teile_uebersprungen += 1,
                Some(neue) => {
                    if dienst.attach_item(zug.id, *neue).is_err() {
                        bilanz.teile_uebersprungen += 1;
                    }
                }
            }
        }
    }

    Ok(bilanz)
}

/// Ob die Altdatei diese Tabelle überhaupt kennt.
///
/// Der Unterschied, an dem vorher alles hing: eine Altfassung **ohne** Züge ist
/// kein Fehlschlag, ein Lesefehler **mit** Zügen schon. Beides sah gleich aus,
/// weil beides `Ok(0)` ergab.
fn tabelle_vorhanden(source: &rusqlite::Connection, name: &str) -> bool {
    source
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |_| Ok(()),
        )
        .is_ok()
}

/// Übernimmt die Wertelisten als Katalogeinträge.
///
/// Dorthin sind sie mit #157 umgezogen: „Was die Auswahlfelder anbieten, wird
/// jetzt unter ‚Kataloge‘ gepflegt."
fn uebernimm_wertelisten(
    source: &rusqlite::Connection,
    db: &Database,
) -> Result<(i64, i64), AppError> {
    // Keine `value_lists` heißt: die Altfassung führte keine. Kein Fehlschlag.
    if !tabelle_vorhanden(source, "value_lists") {
        return Ok((0, 0));
    }

    let mut stmt = source
        .prepare("SELECT list_name, value FROM value_lists ORDER BY id")
        .map_err(|_| unreadable())?;
    let werte: Vec<(Option<String>, Option<String>)> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
            ))
        })
        .and_then(std::iter::Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|_| unreadable())?;

    let kataloge = super::catalog::CatalogService::new(db);
    let mut uebernommen = 0;
    let mut uebersprungen = 0;

    for (liste, wert) in werte {
        let (Some(liste), Some(wert)) = (liste, wert) else {
            uebersprungen += 1;
            continue;
        };
        // Eine Liste, für die es hier kein Feld gibt — etwa „areas", das in
        // der neuen Anwendung eine Aufzählung ist und keine Eintragung. Der
        // Wert kommt nicht an, und das gehört in den Bericht.
        let Some(feld) = feld_der_liste(&liste) else {
            uebersprungen += 1;
            continue;
        };
        // Global, nicht je Sammlung: die Altanwendung führte sie ebenso.
        if kataloge
            .add(feld, super::catalog::CatalogTarget::Global, &wert)
            .is_ok()
        {
            uebernommen += 1;
        } else {
            // Meist eine Dublette. Kostet den Wert, nicht den Import — steht
            // aber im Bericht.
            uebersprungen += 1;
        }
    }

    Ok((uebernommen, uebersprungen))
}

/// Die Zuordnung der alten Listennamen auf die Felder der neuen Anwendung.
fn feld_der_liste(liste: &str) -> Option<&'static str> {
    match liste {
        "manufacturers" => Some("manufacturer"),
        "categories" => Some("category"),
        "scales" => Some("scale"),
        "epochs" => Some("epoch"),
        "conditions" => Some("condition"),
        // „areas" ist eine Aufzählung der Anwendung, keine Eintragung.
        _ => None,
    }
}

/// Finds a free collection name so an import never fails on a clash.
fn create_with_free_name(
    collections: &CollectionService<'_>,
    name: &str,
    description: Option<&str>,
) -> Result<i64, AppError> {
    let base = if name.trim().is_empty() {
        "Übernommene Sammlung"
    } else {
        name.trim()
    };

    if let Ok(created) = collections.create(base, description) {
        return Ok(created.id);
    }

    for suffix in 2..100 {
        let candidate = format!("{base} ({suffix})");
        if let Ok(created) = collections.create(&candidate, description) {
            return Ok(created.id);
        }
    }

    Err(AppError::new(&catalog::COLLECTION_NAME_TAKEN)
        .with_reason_en(
            format!("Für „{base}“ ließ sich kein freier Name finden."),
            format!("No free name could be found for “{base}”."),
        )
        .with_detail("legacy_name_exhausted"))
}

/// Opens the old file without ever writing to it.
fn open_readonly(path: &Path) -> Result<rusqlite::Connection, AppError> {
    use rusqlite::OpenFlags;

    if !path.exists() {
        return Err(AppError::new(&catalog::FILE_NOT_READABLE)
            .with_reason_en(
                "Die gewählte Datei wurde nicht gefunden.",
                "The chosen file was not found.",
            )
            .with_detail("legacy_missing"));
    }

    rusqlite::Connection::open_with_flags(
        path,
        // Read-only, and no journal is created next to the user's old file.
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|_| AppError::new(&catalog::LEGACY_IMPORT_UNKNOWN).with_detail("legacy_open_failed"))
}

fn unreadable() -> AppError {
    AppError::new(&catalog::LEGACY_IMPORT_UNKNOWN).with_detail("legacy_read_failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_spellings_become_the_current_ones() {
        // Without this, records from an early version end up in an area no view
        // shows, and the user concludes the import lost them.
        assert_eq!(
            modernise(Some("Verkaeufe".to_owned())),
            Some("Verkäufe".to_owned())
        );
        assert_eq!(
            modernise(Some("Gueterwagen".to_owned())),
            Some("Güterwagen".to_owned())
        );
        assert_eq!(
            modernise(Some("restaurierungsbeduerftig".to_owned())),
            Some("restaurierungsbedürftig".to_owned())
        );
    }

    #[test]
    fn the_source_connection_refuses_writes() {
        // Asserting on the file's bytes cannot tell a read-only handle from a
        // read-write one that simply never wrote. This can.
        let path = std::env::temp_dir().join(format!("ebv-ro-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let setup = rusqlite::Connection::open(&path).unwrap();
            setup
                .execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY); CREATE TABLE collections (id INTEGER PRIMARY KEY);")
                .unwrap();
        }

        let source = open_readonly(&path).unwrap();
        let attempt = source.execute("INSERT INTO items (id) VALUES (1)", []);

        assert!(
            attempt.is_err(),
            "Die Alt-Datei wurde beschreibbar geöffnet"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn current_spellings_and_unknown_values_pass_through() {
        assert_eq!(
            modernise(Some("Verkäufe".to_owned())),
            Some("Verkäufe".to_owned())
        );
        assert_eq!(
            modernise(Some("Eigene Kategorie".to_owned())),
            Some("Eigene Kategorie".to_owned())
        );
        assert_eq!(modernise(None), None);
    }
}
