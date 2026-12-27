//! Pick lists, field captions and defaults.
//!
//! Two rules from `docs/Architektur.md` § 3 shape this module:
//!
//! * custom captions change what is **shown**, never the database keys — a
//!   renamed field must not break import mappings or search;
//! * pick lists fill themselves from what the user actually types, so the
//!   twentieth locomotive is quicker to enter than the first.

use rusqlite::OptionalExtension;
use serde::Serialize;

use crate::db::Database;
use crate::error::{catalog, AppError};

/// Pick lists the application ships with.
///
/// Marked as system entries: the user may add to them and reorder them, but not
/// delete the values the rest of the application relies on. Taken from the old
/// application's `value_lists` table so nothing familiar disappears.
///
/// # Wo die Werte herkommen (#488)
///
/// Ab 1.5.1 ist das nicht mehr nur die Altanwendung, und weil ein
/// mitgelieferter Wert eine Behauptung über die Sache ist, steht neben jeder
/// Liste, worauf sie sich stützt:
///
/// * `track_kinds` — **erzwungen**. `services/gleis.rs` kennt sieben Bauformen
///   „und keine achte"; dieselben sieben stehen als Wortmarken im Dateiformat
///   des Gleisplans (`plan.rs`), im Planeditor und im Hilfetext am Feld
///   (`Fields.swift`). `tests/services_settings.rs` hält die Liste
///   gegen `enum Bauform`. Hier sind die Werte nicht bequem, sondern richtig
///   oder falsch.
/// * `power_systems`, `digital_systems`, `interfaces`,
///   `railway_administrations` — die Hilfetexte an den Feldern
///   (`Fields.swift`) nennen sie
///   ausdrücklich.
/// * `couplings` — der Hilfetext nennt ein Beispiel, die NEM-Norm den Rest.
/// * `manufacturers` — **eine offengelegte Annahme**: eine kurze, ausdrücklich
///   unvollständige Liste dessen, was im deutschsprachigen Raum im Regal liegt.
///
/// Kein Werkskatalog für `storage_location`: „Vitrine 2, Fach 3" ist
/// sammlungsspezifisch.
///
/// Keine dieser Listen schaltet einen Katalog **ein**. Die Werte stehen als
/// Vorschlag da, bis der Nutzer den Schalter umlegt (`docs/Feldkataloge.md`).
pub const SYSTEM_VALUE_LISTS: &[(&str, &[&str])] = &[
    ("areas", &["Sammlung", "Suchliste", "Verkäufe"]),
    (
        "categories",
        &[
            "Dampfloks",
            "Dieselloks",
            "Eloks",
            "Triebwagen",
            "Personenwagen",
            "Güterwagen",
            "Zubehör",
            "Zugsets",
        ],
    ),
    (
        "conditions",
        &[
            "neu",
            "neuwertig",
            "gut",
            "gebraucht",
            "restaurierungsbedürftig",
        ],
    ),
    (
        "couplings",
        &[
            "Bügelkupplung",
            "Klauenkupplung",
            "Kurzkupplung mit Kinematik",
            "Kupplungsschacht NEM 362",
            "ohne Kupplung",
        ],
    ),
    (
        "digital_systems",
        &["analog", "DCC", "mfx", "Motorola", "Selectrix"],
    ),
    ("epochs", &["I", "II", "III", "IV", "V", "VI"]),
    (
        "interfaces",
        &[
            "NEM 651",
            "NEM 652",
            "PluX",
            "Next18",
            "21MTC",
            "ohne Schnittstelle",
        ],
    ),
    // Fünfzehn Namen und keine Enzyklopädie. Ein Katalog, der alles nennt, ist
    // keine Hilfe beim Tippen, sondern eine Liste zum Durchblättern; wer mehr
    // sammelt, ergänzt ihn mit einem Handgriff. Alphabetisch, weil jede andere
    // Reihenfolge eine Rangfolge behauptete.
    (
        "manufacturers",
        &[
            "Arnold",
            "Brawa",
            "Busch",
            "ESU",
            "Faller",
            "Fleischmann",
            "LGB",
            "Liliput",
            "Märklin",
            "Noch",
            "Piko",
            "Roco",
            "Tillig",
            "Trix",
            "Viessmann",
        ],
    ),
    ("power_systems", &["Gleichstrom", "Wechselstrom", "Digital"]),
    (
        "railway_administrations",
        &["DRG", "DB", "DR", "DB AG", "ÖBB", "SBB", "Privatbahn"],
    ),
    ("scales", &["Z", "N", "TT", "H0", "0", "1"]),
    (
        "track_kinds",
        &[
            "Gerade",
            "Bogen",
            // Die einzige Bauform mit zwei Wörtern: das Vorzeichen des Winkels
            // unterscheidet links von rechts, und im Regal liegen sie getrennt.
            "Weiche links",
            "Weiche rechts",
            "Bogenweiche links",
            "Bogenweiche rechts",
            "Dreiwegweiche",
            "Kreuzung",
            "Doppelkreuzungsweiche",
            "Prellbock",
            "Flexgleis",
        ],
    ),
];

/// Which shipped pick list belongs to which field of a record.
///
/// The same mapping migration 2 uses to carry the lists over (#150). It has to
/// exist in both places for a reason: a migration is a frozen record of what
/// happened once and must never change afterwards, while this one moves with
/// the code. `areas` is deliberately absent — the three areas are an
/// enumeration of the application, not something entered into a field.
///
/// Dass sich die beiden seit #488 unterscheiden, ist genau der Zweck der
/// Doppelung: die sechs Listen unter dem Strich gab es zur Zeit von Migration 2
/// nicht. Eine Liste ohne Eintrag hier landete in `value_lists` — der Tabelle,
/// aus der die Anwendung seit #157 nichts mehr liest —, wäre also ausgeliefert
/// und unsichtbar zugleich. `tests/services_settings.rs` macht das rot.
pub const SYSTEM_LIST_FIELDS: &[(&str, &str)] = &[
    ("manufacturers", "manufacturer"),
    ("categories", "category"),
    ("scales", "scale"),
    ("epochs", "epoch"),
    ("conditions", "condition"),
    ("couplings", "coupling"),
    ("digital_systems", "digital_system"),
    ("interfaces", "interface"),
    ("power_systems", "power_system"),
    ("railway_administrations", "railway_administration"),
    ("track_kinds", "track_kind"),
];

/// Caption for every field the user sees, in both languages.
///
/// Two texts rather than a translation at runtime, exactly like the error
/// catalogue: the core knows nothing about the language the window is set to,
/// and should not. Both travel across the bridge and the interface picks.
///
/// The single place where a database column becomes a word on screen. Keeping
/// it here rather than in the interface means list headers, form labels, print
/// output and export columns cannot drift apart.
pub const DEFAULT_FIELD_LABELS: &[(&str, &str, &str)] = &[
    ("name", "Bezeichnung", "Name"),
    ("inventory_number", "Inventarnummer", "Inventory number"),
    ("catalog_name", "Katalog", "Catalogue"),
    ("catalog_number", "Katalognummer", "Catalogue number"),
    ("article_number", "Artikelnummer", "Article number"),
    ("manufacturer", "Hersteller", "Manufacturer"),
    ("category", "Kategorie", "Category"),
    ("gattung", "Gattung", "Class letters"),
    ("railway_administration", "Bahnverwaltung", "Railway"),
    ("operating_number", "Betriebsnummer", "Running number"),
    ("axle_arrangement", "Achsfolge", "Wheel arrangement"),
    ("year_built", "Baujahr", "Year built"),
    ("scale", "Nenngröße", "Scale"),
    ("epoch", "Epoche", "Epoch"),
    ("series", "Baureihe", "Class"),
    ("edition", "Ausführung", "Edition"),
    ("digital_address", "Digitaladresse", "Digital address"),
    ("digital_system", "Digitalsystem", "Digital system"),
    ("drive_type", "Antrieb", "Drive"),
    ("power_system", "Stromsystem", "Power system"),
    ("interface", "Schnittstelle", "Interface"),
    ("decoder_manufacturer", "Decoderhersteller", "Decoder make"),
    ("decoder_type", "Decodertyp", "Decoder type"),
    ("decoder_cvs", "CV-Werte", "CV values"),
    ("operating_hours", "Betriebsstunden", "Operating hours"),
    ("last_seen_at", "Zuletzt gesehen", "Last seen"),
    ("presence", "Auffindbar", "Presence"),
    ("coupling", "Kupplung", "Coupling"),
    ("train_class", "Wagenklasse", "Carriage class"),
    ("storage_location", "Lagerort", "Storage location"),
    ("condition", "Zustand", "Condition"),
    ("color", "Farbe", "Colour"),
    ("geared", "Getriebe", "Geared"),
    (
        "original_packaging",
        "Originalverpackung",
        "Original packaging",
    ),
    ("limited_edition", "Limitierte Auflage", "Limited edition"),
    ("played", "Bespielt", "Run in"),
    ("spring_buffer", "Federpuffer", "Sprung buffers"),
    ("traction_tires", "Haftreifen", "Traction tyres"),
    ("interior_lighting", "Innenbeleuchtung", "Interior lighting"),
    ("smoke_generator", "Rauchgenerator", "Smoke generator"),
    ("sound", "Sound", "Sound"),
    ("top_signal", "Spitzensignal", "Tail lamp"),
    ("length_mm", "Länge in mm", "Length in mm"),
    ("weight_g", "Gewicht in g", "Weight in g"),
    (
        "model_description",
        "Beschreibung Modell",
        "Model description",
    ),
    (
        "prototype_description",
        "Beschreibung Vorbild",
        "Prototype description",
    ),
    ("notes", "Bemerkungen", "Notes"),
    ("purchase_price", "Kaufpreis", "Purchase price"),
    ("sale_price", "Verkaufspreis", "Sale price"),
    ("collector_value", "Sammlerwert", "Collector value"),
    ("value_date", "Wert vom", "Value as of"),
    ("value_source", "Wertquelle", "Value source"),
    ("insurance_value", "Versicherungswert", "Insurance value"),
    ("purchase_date", "Gekauft am", "Bought on"),
    ("seller", "Gekauft bei", "Bought from"),
    ("sale_date", "Verkauft am", "Sold on"),
    ("buyer", "Verkauft an", "Sold to"),
    ("sale_status", "Stand des Verkaufs", "Sale status"),
    // Die Kennzahlen eines Gleisstücks (#441). „Gleislänge" und nicht „Länge":
    // darüber steht bereits die Länge über Puffer, und zwei Felder namens
    // „Länge" nebeneinander sind eine Falle.
    ("track_kind", "Bauform", "Track kind"),
    ("track_length_mm", "Gleislänge (mm)", "Track length (mm)"),
    ("track_radius_mm", "Radius (mm)", "Radius (mm)"),
    ("track_angle_deg", "Bogenwinkel (°)", "Arc angle (°)"),
    ("area", "Bereich", "Area"),
    ("created_at", "Angelegt am", "Created"),
    ("updated_at", "Geändert am", "Changed"),
];

/// What a field is called on screen, in both languages.
///
/// A caption the user chose themselves is their text and stands in both: it
/// would be presumptuous to translate „Vitrinenplatz“ into anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldLabel {
    pub field: String,
    pub label: String,
    pub label_en: String,
    /// Vom Nutzer gesetzt — nicht die mitgelieferte Vorgabe (#263).
    ///
    /// Nicht aus dem Wortlaut zu erraten: eine eigene Beschriftung darf
    /// zufällig genauso heißen wie die Vorgabe und ist trotzdem eine eigene,
    /// denn sie wird nicht übersetzt. Ohne dieses Merkmal kann die Oberfläche
    /// „zurücksetzen" nicht von „so lassen" unterscheiden.
    pub is_custom: bool,
}

/// One entry of a pick list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueEntry {
    pub value: String,
    pub sort_order: i64,
    /// System entries can be reordered but not deleted.
    pub is_system: bool,
}

#[derive(Debug)]
pub struct SettingsService<'a> {
    db: &'a Database,
}

impl<'a> SettingsService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Writes the shipped pick lists, leaving anything already there alone.
    ///
    /// Runs on every start: adding a value in a later version must reach users
    /// who already have a database, and re-running must not undo their order.
    ///
    /// Seeds **both** homes of the shipped values. Migration 2 carries an
    /// existing `value_lists` over into `catalog_entries`, which is exactly the
    /// wrong shape for a fresh installation: there the migration runs before
    /// anything has been seeded, finds an empty table and copies nothing. Two
    /// machines on the same version would then hold different catalogues — the
    /// upgraded one full, the new one empty for good (#150). Seeding here fixes
    /// both cases with one piece of code, and stays idempotent.
    ///
    /// # Drei Regeln, seit die Saat auch gefüllte Felder erreicht (#488)
    ///
    /// Solange nur `category`, `condition`, `epoch` und `scale` ausgeliefert
    /// wurden, traf die Saat fast immer auf ein leeres Feld. Mit `manufacturer`
    /// trifft sie auf einen Bestand, und aus einer Ergänzung wird ein Eingriff:
    ///
    /// * **Hinten anstellen.** Die Werkseinträge bekommen ihre Position hinter
    ///   allem, was für das Feld schon dasteht — dieselbe Rechnung wie in
    ///   [`crate::services::catalog::CatalogService::add`]. Vorher vergab die
    ///   Saat 0…n je Liste und der Dienst `max + 1` über das ganze Feld; beide
    ///   landeten auf denselben Zahlen, und die Werkseinträge schoben sich nach
    ///   `value COLLATE NOCASE` zwischen die des Nutzers.
    /// * **Nichts vereinnahmen.** Ein Eintrag, den der Nutzer angelegt hat,
    ///   bleibt seiner — auch wenn eine spätere Fassung denselben Wert
    ///   mitliefert. Bis 1.5.0 schob die Saat ein `UPDATE … SET is_system = 1`
    ///   nach; „Märklin" wurde damit über Nacht unlöschbar und unumbenennbar,
    ///   ohne dass irgendetwas darauf hinwies.
    /// * **Zurücknehmen können.** Was diese Fassung nicht mehr mitliefert,
    ///   verschwindet wieder — siehe [`nimm_entfallene_zurueck`].
    pub fn seed_system_values(&self) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (list_name, values) in SYSTEM_VALUE_LISTS {
                    // Nur noch, was **kein** Feldkatalog ist, geht in
                    // `value_lists`. Die Feldlisten leben seit Migration 3 in
                    // `catalog_entries`; sie hier weiter zu säen legte die
                    // gerade geleerte Tabelle beim nächsten Start wieder an
                    // (#157). Der Feldname geht dabei durch die Erlaubnisliste
                    // des Katalogs: was er dort nicht findet, könnte er unten
                    // ohnehin nicht als Spalte benennen (Z-9).
                    let field = SYSTEM_LIST_FIELDS
                        .iter()
                        .find(|(list, _)| list == list_name)
                        .and_then(|(_, field)| crate::services::catalog::catalogable_name(field));

                    let Some(field) = field else {
                        for (position, value) in values.iter().enumerate() {
                            tx.execute(
                                "INSERT INTO value_lists \
                                 (list_name, value, sort_order, is_system) \
                                 VALUES (?1, ?2, ?3, 1) \
                                 ON CONFLICT (list_name, value) DO UPDATE SET is_system = 1",
                                rusqlite::params![list_name, value, position as i64],
                            )?;
                        }
                        continue;
                    };

                    // Erst wegnehmen, dann anlegen: sonst zählte eine Position,
                    // die gleich frei wird, noch mit.
                    nimm_entfallene_zurueck(&tx, field, values)?;
                    saee_feld(&tx, field, values)?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Auswahllisten ließen sich nicht vorbereiten.",
                    "The lists of choices could not be prepared.",
                )
            })
    }

    /// Values of one pick list, in display order.
    ///
    /// **Die alte Welt.** Seit #157 pflegt der Nutzer Auswahlwerte als Kataloge;
    /// `value_lists` liest nur noch die Migration, und die Migrationstests
    /// brauchen diese drei Funktionen, um den Zustand *vor* der Migration
    /// herzustellen. Deshalb steht hier kein Befehl mehr darüber (#261):
    /// ein Weg, den keine Bedienfläche ruft, wäre sonst genau die Art von
    /// totem Pfad, an der die Altanwendung krankte.
    pub fn values(&self, list_name: &str) -> Result<Vec<ValueEntry>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT value, sort_order, is_system FROM value_lists \
                     WHERE list_name = ?1 ORDER BY sort_order, value COLLATE NOCASE",
                )?;
                let rows = stmt.query_map([list_name], |row| {
                    Ok(ValueEntry {
                        value: row.get(0)?,
                        sort_order: row.get(1)?,
                        is_system: row.get(2)?,
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Auswahlliste ließ sich nicht laden.",
                    "The list of choices could not be loaded.",
                )
            })
    }

    /// Adds a value, or does nothing if it is already there.
    ///
    /// Die alte Welt — siehe [`Self::values`].
    pub fn add_value(&self, list_name: &str, value: &str) -> Result<(), AppError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(AppError::new(&catalog::VALUE_LIST_ENTRY_EMPTY));
        }

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO value_lists (list_name, value, sort_order, is_system) \
                     VALUES (?1, ?2, \
                       (SELECT coalesce(max(sort_order), 0) + 1 FROM value_lists WHERE list_name = ?1), \
                       0) \
                     ON CONFLICT (list_name, value) DO NOTHING",
                    rusqlite::params![list_name, value],
                )
            })
            .map(|_| ())
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Der Eintrag ließ sich nicht speichern.",
                    "The entry could not be saved.",
                )
            })
    }

    /// Removes a user-added value. System values are refused.
    ///
    /// Die alte Welt — siehe [`Self::values`].
    pub fn remove_value(&self, list_name: &str, value: &str) -> Result<(), AppError> {
        let is_system: Option<bool> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT is_system FROM value_lists WHERE list_name = ?1 AND value = ?2",
                    rusqlite::params![list_name, value],
                    |row| row.get(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Der Eintrag ließ sich nicht prüfen.",
                    "The entry could not be checked.",
                )
            })?;

        match is_system {
            // Removing something that is not there is what the caller wanted.
            None => Ok(()),
            Some(true) => Err(AppError::new(&catalog::VALUE_LIST_SYSTEM_ENTRY)
                .with_reason_en(
                    format!("„{value}“ gehört zur Grundausstattung."),
                    format!("“{value}” is part of the shipped set."),
                )
                .with_detail("remove_system_value")),
            Some(false) => self
                .db
                .with_connection(|conn| {
                    conn.execute(
                        "DELETE FROM value_lists WHERE list_name = ?1 AND value = ?2",
                        rusqlite::params![list_name, value],
                    )
                })
                .map(|_| ())
                .map_err(|fehler| {
                    database_failure(
                        &fehler,
                        "Der Eintrag ließ sich nicht entfernen.",
                        "The entry could not be removed.",
                    )
                }),
        }
    }

    /// Applies a new order to one pick list.
    pub fn reorder(&self, list_name: &str, values_in_order: &[&str]) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (position, value) in values_in_order.iter().enumerate() {
                    tx.execute(
                        "UPDATE value_lists SET sort_order = ?1 \
                         WHERE list_name = ?2 AND value = ?3",
                        rusqlite::params![position as i64, list_name, value],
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

    /// Caption shown for a field: the user's own, or the shipped default.
    pub fn label(&self, field_name: &str) -> Result<String, AppError> {
        let custom: Option<String> = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT label FROM field_labels WHERE field_name = ?1",
                    [field_name],
                    |row| row.get(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Feldbeschriftung ließ sich nicht laden.",
                    "The field caption could not be loaded.",
                )
            })?;

        Ok(custom.unwrap_or_else(|| default_label(field_name).to_owned()))
    }

    /// Every caption at once — what the interface needs to render a form.
    pub fn all_labels(&self) -> Result<Vec<FieldLabel>, AppError> {
        let custom = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare("SELECT field_name, label FROM field_labels")?;
                let rows = stmt.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Feldbeschriftungen ließen sich nicht laden.",
                    "The field captions could not be loaded.",
                )
            })?;

        Ok(DEFAULT_FIELD_LABELS
            .iter()
            .map(|(field, german, english)| {
                // Eine eigene Beschriftung steht in beiden Sprachen: sie ist
                // der Text des Nutzers, und ihn zu übersetzen wäre anmaßend.
                match custom.iter().find(|(name, _)| name == field) {
                    Some((_, eigene)) => FieldLabel {
                        field: (*field).to_owned(),
                        label: eigene.clone(),
                        label_en: eigene.clone(),
                        is_custom: true,
                    },
                    None => FieldLabel {
                        field: (*field).to_owned(),
                        label: (*german).to_owned(),
                        label_en: (*english).to_owned(),
                        is_custom: false,
                    },
                }
            })
            .collect())
    }

    /// Renames a field for display only. The database key stays untouched.
    pub fn set_label(&self, field_name: &str, label: &str) -> Result<(), AppError> {
        let label = label.trim();
        if label.is_empty() {
            return self.reset_label(field_name);
        }

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO field_labels (field_name, label) VALUES (?1, ?2) \
                     ON CONFLICT (field_name) DO UPDATE SET label = excluded.label",
                    rusqlite::params![field_name, label],
                )
            })
            .map(|_| ())
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Feldbeschriftung ließ sich nicht speichern.",
                    "The field caption could not be saved.",
                )
            })
    }

    /// Back to the shipped caption.
    pub fn reset_label(&self, field_name: &str) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                conn.execute(
                    "DELETE FROM field_labels WHERE field_name = ?1",
                    [field_name],
                )
            })
            .map(|_| ())
            .map_err(|fehler| {
                database_failure(
                    &fehler,
                    "Die Feldbeschriftung ließ sich nicht zurücksetzen.",
                    "The field caption could not be reset.",
                )
            })
    }
}

/// Shipped caption, falling back to the raw key so an unknown field still shows
/// something recognisable rather than an empty label.
pub fn default_label(field_name: &str) -> &str {
    DEFAULT_FIELD_LABELS
        .iter()
        .find(|(name, _, _)| *name == field_name)
        .map_or(field_name, |(_, label, _)| label)
}

/// Die Feldliste für den Export, so wie beide Seiten sie brauchen (#481).
///
/// **Eine** Stelle, weil es zwei waren: Das Fenster baute sie aus
/// `IMPORTABLE_FIELDS` und den Vorgabebeschriftungen, die Verteilung nahm
/// stattdessen `all_labels()` — eine andere Liste, in einer anderen Form, und
/// das `english` las sie gar nicht. Ein Fremdprogramm bekam damit etwas
/// anderes als die Oberfläche, ohne dass irgendetwas darauf hinwies.
#[must_use]
pub fn field_labels(english: bool) -> Vec<(String, String)> {
    crate::services::import_export::IMPORTABLE_FIELDS
        .iter()
        .map(|field| {
            let label = if english {
                default_label_en(field)
            } else {
                default_label(field)
            };
            ((*field).to_owned(), label.to_owned())
        })
        .collect()
}

/// Dieselbe Vorgabe auf Englisch — für die Spaltenköpfe eines Exports (#162).
pub fn default_label_en(field_name: &str) -> &str {
    DEFAULT_FIELD_LABELS
        .iter()
        .find(|(name, _, _)| *name == field_name)
        .map_or(field_name, |(_, _, label)| label)
}

/// Legt an, was für dieses Feld fehlt — hinter allem, was schon dasteht.
///
/// Die Position wird **einmal** gelesen und dann hochgezählt, und zwar über das
/// ganze Feld statt je Geltungsbereich: dieselbe Rechnung wie in
/// [`crate::services::catalog::CatalogService::add`], denn zwei verschiedene
/// Rechnungen für dieselbe Liste ergeben dieselbe Zahl zweimal.
///
/// Hochgezählt wird nur nach einem tatsächlichen Einfügen. Sonst rissen Werte,
/// die schon da sind, Lücken in die Reihenfolge — sichtbar würde das erst beim
/// nächsten Umsortieren.
///
/// `OR IGNORE` statt Upsert: die Eindeutigkeit hängt an einem Teilindex, und ein
/// vorhandener Eintrag behält Position, Schreibweise **und Besitzer**. Ein Wert,
/// den der Nutzer selbst angelegt hat, wird hier nicht angefasst — auch nicht,
/// wenn er anders geschrieben ist als der mitgelieferte.
fn saee_feld(
    tx: &rusqlite::Transaction<'_>,
    field: &'static str,
    values: &[&str],
) -> Result<(), rusqlite::Error> {
    let mut position: i64 = tx.query_row(
        "SELECT coalesce(max(sort_order), -1) + 1 FROM catalog_entries WHERE field_name = ?1",
        [field],
        |row| row.get(0),
    )?;

    for value in values {
        let value = value.trim();
        let normalized = crate::services::catalog::normalize(value);
        let angelegt = tx.execute(
            "INSERT OR IGNORE INTO catalog_entries \
             (field_name, collection_id, value, normalized, sort_order, is_system) \
             VALUES (?1, NULL, ?2, ?3, ?4, 1)",
            rusqlite::params![field, value, normalized, position],
        )?;
        if angelegt > 0 {
            position += 1;
        }
    }
    Ok(())
}

/// Nimmt zurück, was eine frühere Fassung mitlieferte und diese nicht mehr.
///
/// Ohne diesen Schritt wäre eine Werksliste eine Einbahnstraße: die Saat
/// entfernte nichts, ein einmal gesäter Eintrag stünde für immer mit
/// `is_system = 1` da und wäre damit unlöschbar. Wer in 1.5.1 einen Hersteller
/// mitliefert, säße in 1.5.2 darauf fest.
///
/// **Drei Bedingungen, und alle drei sind Vorsicht vor fremder Entscheidung:**
///
/// * `is_system = 1` und `collection_id IS NULL` — nur, was die Saat selbst
///   angelegt haben kann. Was der Nutzer angelegt hat, geht sie nichts an.
/// * `active = 1` und nicht ausgeblendet — Abschalten und Ausblenden sind die
///   beiden Handgriffe, die an einem mitgelieferten Eintrag überhaupt möglich
///   sind (umbenennen und löschen weist der Dienst ab). Wer einen davon getan
///   hat, hat über diesen Eintrag entschieden, und eine neue Fassung entscheidet
///   das nicht für ihn um.
/// * kein Datensatz trägt den Wert — der Papierkorb eingeschlossen. Sonst stünde
///   nach dem Start ein Wert im Datensatz, den der Katalog nicht mehr kennt.
///
/// Gelöscht wird einzeln statt in einem Rutsch: die Bedingungen hängen an einer
/// Spalte, deren Name aus [`crate::services::catalog::CATALOGABLE_FIELDS`]
/// stammt und deshalb im Anweisungstext stehen **darf**; die Werte gehen als
/// Parameter (Z-9). Eine `IN`-Liste mit wechselnd vielen Platzhaltern wäre der
/// einzige andere Weg und der unübersichtlichere.
fn nimm_entfallene_zurueck(
    tx: &rusqlite::Transaction<'_>,
    field: &'static str,
    values: &[&str],
) -> Result<(), rusqlite::Error> {
    let mitgeliefert: std::collections::HashSet<String> = values
        .iter()
        .map(|value| crate::services::catalog::normalize(value))
        .collect();

    let kandidaten: Vec<(i64, String)> = {
        let mut stmt = tx.prepare(
            "SELECT id, normalized FROM catalog_entries \
             WHERE field_name = ?1 AND collection_id IS NULL \
               AND is_system = 1 AND active = 1",
        )?;
        let zeilen = stmt.query_map([field], |row| Ok((row.get(0)?, row.get(1)?)))?;
        zeilen.collect::<Result<Vec<_>, _>>()?
    };

    let sql = format!(
        "DELETE FROM catalog_entries WHERE id = ?1 \
           AND NOT EXISTS (SELECT 1 FROM catalog_hidden h WHERE h.entry_id = ?1) \
           AND NOT EXISTS ( \
               SELECT 1 FROM items i WHERE {FOLD}(coalesce(i.{field}, '')) = ?2 \
           )",
        FOLD = crate::services::search::FOLD_FUNCTION,
    );

    for (id, normalized) in kandidaten {
        if mitgeliefert.contains(&normalized) {
            continue;
        }
        let entfernt = tx.execute(&sql, rusqlite::params![id, normalized])?;
        if entfernt > 0 {
            tracing::info!(field = field, entry_id = id, "Werkseintrag zurückgenommen");
        }
    }
    Ok(())
}

fn database_failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("settings_query_failed")
}
