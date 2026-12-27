//! Versioned schema changes.
//!
//! The schema version lives in SQLite's own `user_version` pragma rather than
//! in a table of our own: one less thing that can disagree with reality, and it
//! survives a `VACUUM`.
//!
//! Rules for adding a migration:
//!
//! * append, never edit — a released migration has already run on the user's
//!   machine and rewriting it makes two installations disagree about what
//!   version 3 means;
//! * number consecutively from 1, no gaps (enforced by test);
//! * every statement must be safe to abort — the runner wraps each migration in
//!   a transaction, but `PRAGMA` changes and `ALTER TABLE` in older SQLite do
//!   not always roll back cleanly, so prefer additive changes;
//! * from version 2 on, describe the way back in `down_sql` (enforced by test).
//!
//! ## Two different ways back
//!
//! The **safety net** is the copy the runner takes before it changes anything
//! (`backups/vor-migration-vN-<stamp>.db`). It is what makes a failed migration
//! survivable: the collection as it was, checkpointed, next to the database.
//! Note what it is not — a backup in the sense of the backup dialog. It carries
//! no media, it is not a ZIP, and `BackupService::list` does not show it.
//! Putting it back is a support step, not something the user does alone.
//!
//! `down_sql` is the way back **for development**: the statements that undo the
//! step, so a rollback can be written down, reviewed and tested rather than
//! reasoned about. Nothing in the running application executes it — the tests
//! do, and that is the point: „rückwärts getestet" is otherwise a claim with
//! nothing behind it.

/// One schema step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// Consecutive from 1. Becomes the database's `user_version`.
    pub version: u32,
    /// Short technical label; appears in the log, never in the interface.
    pub name: &'static str,
    /// Statements to run, separated by `;`.
    pub sql: &'static str,
    /// Statements that undo [`Self::sql`], separated by `;`.
    ///
    /// `None` only for version 1: undoing the initial schema means an empty
    /// file, and there is nothing to describe. Every later step needs one.
    pub down_sql: Option<&'static str>,
}

/// Every migration, in order.
pub fn all() -> &'static [Migration] {
    MIGRATIONS
}

/// Version a fully migrated database carries.
pub fn latest_version() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

static MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_schema",
        sql: INITIAL_SCHEMA,
        down_sql: None,
    },
    Migration {
        version: 2,
        name: "field_catalogues",
        sql: FIELD_CATALOGUES,
        down_sql: Some(FIELD_CATALOGUES_DOWN),
    },
    Migration {
        version: 3,
        name: "catalogues_take_over",
        sql: CATALOGUES_TAKE_OVER,
        down_sql: Some(CATALOGUES_TAKE_OVER_DOWN),
    },
    Migration {
        version: 4,
        name: "decoder_fields",
        sql: DECODER_FIELDS,
        down_sql: Some(DECODER_FIELDS_DOWN),
    },
    Migration {
        version: 5,
        name: "operating_hours",
        sql: OPERATING_HOURS,
        down_sql: Some(OPERATING_HOURS_DOWN),
    },
    Migration {
        version: 6,
        name: "inventory_check",
        sql: INVENTORY_CHECK,
        down_sql: Some(INVENTORY_CHECK_DOWN),
    },
    Migration {
        version: 7,
        name: "valuation",
        sql: VALUATION,
        down_sql: Some(VALUATION_DOWN),
    },
    Migration {
        version: 8,
        name: "trade",
        sql: TRADE,
        down_sql: Some(TRADE_DOWN),
    },
    Migration {
        version: 9,
        name: "layouts",
        sql: LAYOUTS,
        down_sql: Some(LAYOUTS_DOWN),
    },
    Migration {
        version: 10,
        name: "track_geometry",
        sql: TRACK_GEOMETRY,
        down_sql: Some(TRACK_GEOMETRY_DOWN),
    },
    Migration {
        version: 11,
        name: "track_plan",
        sql: TRACK_PLAN,
        down_sql: Some(TRACK_PLAN_DOWN),
    },
    Migration {
        version: 12,
        name: "plan_memory",
        sql: PLAN_MEMORY,
        down_sql: Some(PLAN_MEMORY_DOWN),
    },
    Migration {
        version: 13,
        name: "plan_editor",
        sql: PLAN_EDITOR,
        down_sql: Some(PLAN_EDITOR_DOWN),
    },
];

/// The complete domain from `docs/Architektur.md` § 3.
///
/// Design notes worth knowing before changing anything here:
///
/// * Every child row cascades from its parent. A collection that is gone must
///   not leave items behind that appear in no view and can never be reached.
/// * `items.deleted_at` implements the 30-day trash from Z-4. Deletion is a
///   timestamp, not a `DELETE`, so it stays reversible.
/// * Categories (steam, diesel, electric, …) are *values* in `items.category`,
///   not separate tables — otherwise search, import/export and printing would
///   each have to be written eight times (`docs/Architektur.md` § 3).
/// * Prices live on the item so list, price-table and print views need no join.
const INITIAL_SCHEMA: &str = r#"
CREATE TABLE collections (
    id           INTEGER PRIMARY KEY,
    name         TEXT    NOT NULL UNIQUE,
    description  TEXT,
    is_default   INTEGER NOT NULL DEFAULT 0,
    sort_order   INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at   TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE items (
    id                     INTEGER PRIMARY KEY,
    collection_id          INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    -- 'Sammlung' | 'Suchliste' | 'Verkaeufe'
    area                   TEXT    NOT NULL DEFAULT 'Sammlung',
    name                   TEXT    NOT NULL DEFAULT '',

    inventory_number       TEXT,
    catalog_name           TEXT,
    catalog_number         TEXT,
    article_number         TEXT,
    manufacturer           TEXT,
    category               TEXT,
    gattung                TEXT,
    railway_administration TEXT,
    operating_number       TEXT,
    axle_arrangement       TEXT,
    year_built             INTEGER,
    scale                  TEXT,
    epoch                  TEXT,
    series                 TEXT,
    edition                TEXT,

    digital_address        TEXT,
    digital_system         TEXT,
    drive_type             TEXT,
    power_system           TEXT,
    interface              TEXT,
    coupling               TEXT,
    train_class            TEXT,

    storage_location       TEXT,
    condition              TEXT,
    color                  TEXT,
    geared                 TEXT,
    original_packaging     TEXT,
    limited_edition        TEXT,
    played                 TEXT,
    spring_buffer          TEXT,
    traction_tires         TEXT,
    interior_lighting      TEXT,
    smoke_generator        TEXT,
    sound                  TEXT,
    top_signal             TEXT,

    length_mm              REAL,
    weight_g               REAL,

    model_description      TEXT,
    prototype_description  TEXT,
    notes                  TEXT,

    purchase_price         REAL,
    sale_price             REAL,
    collector_value        REAL,

    -- Z-4: deletion is reversible for 30 days, so it is a timestamp, not a row
    -- that disappears.
    deleted_at             TEXT,
    created_at             TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at             TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE item_images (
    id                INTEGER PRIMARY KEY,
    item_id           INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    -- Relative to the managed media folder, never an absolute path, so backup
    -- and restore stay location independent (docs/Architektur.md § 4).
    path              TEXT    NOT NULL,
    original_filename TEXT    NOT NULL,
    title             TEXT,
    sort_order        INTEGER NOT NULL DEFAULT 0,
    is_primary        INTEGER NOT NULL DEFAULT 0,
    created_at        TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE item_documents (
    id                INTEGER PRIMARY KEY,
    item_id           INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    path              TEXT    NOT NULL,
    original_filename TEXT    NOT NULL,
    title             TEXT,
    mime_type         TEXT,
    sort_order        INTEGER NOT NULL DEFAULT 0,
    created_at        TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE trains (
    id            INTEGER PRIMARY KEY,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    name          TEXT    NOT NULL,
    description   TEXT,
    created_at    TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at    TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE train_items (
    id         INTEGER PRIMARY KEY,
    train_id   INTEGER NOT NULL REFERENCES trains(id) ON DELETE CASCADE,
    item_id    INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    UNIQUE (train_id, item_id)
);

CREATE TABLE spare_parts (
    id           INTEGER PRIMARY KEY,
    item_id      INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    name         TEXT    NOT NULL,
    part_number  TEXT,
    manufacturer TEXT,
    quantity     INTEGER NOT NULL DEFAULT 1,
    notes        TEXT,
    created_at   TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE maintenance_events (
    id         INTEGER PRIMARY KEY,
    item_id    INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    event_type TEXT    NOT NULL,
    title      TEXT    NOT NULL,
    event_date TEXT,
    cost       REAL,
    notes      TEXT,
    created_at TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE value_lists (
    id         INTEGER PRIMARY KEY,
    list_name  TEXT    NOT NULL,
    value      TEXT    NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_system  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (list_name, value)
);

-- Display names only. The internal keys stay stable (docs/Architektur.md § 3).
CREATE TABLE field_labels (
    id         INTEGER PRIMARY KEY,
    field_name TEXT    NOT NULL UNIQUE,
    label      TEXT    NOT NULL
);

CREATE TABLE import_export_profiles (
    id               INTEGER PRIMARY KEY,
    name             TEXT    NOT NULL,
    kind             TEXT    NOT NULL,
    field_order_json TEXT,
    mapping_json     TEXT,
    created_at       TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE backup_metadata (
    id         INTEGER PRIMARY KEY,
    filename   TEXT    NOT NULL,
    kind       TEXT    NOT NULL DEFAULT 'manuell',
    item_count INTEGER,
    notes      TEXT,
    created_at TEXT    NOT NULL DEFAULT (datetime('now'))
);

-- Indexes for the fields quick search and sorting touch on every keystroke
-- (Z-2 caps that at 80 ms over 10 000 records).
CREATE INDEX idx_items_collection   ON items(collection_id);
CREATE INDEX idx_items_area         ON items(area);
CREATE INDEX idx_items_name         ON items(name);
CREATE INDEX idx_items_manufacturer ON items(manufacturer);
CREATE INDEX idx_items_category     ON items(category);
CREATE INDEX idx_items_deleted_at   ON items(deleted_at);
CREATE INDEX idx_images_item        ON item_images(item_id);
CREATE INDEX idx_documents_item     ON item_documents(item_id);
CREATE INDEX idx_train_items_train  ON train_items(train_id);
CREATE INDEX idx_train_items_item   ON train_items(item_id);
CREATE INDEX idx_spare_parts_item   ON spare_parts(item_id);
CREATE INDEX idx_maintenance_item   ON maintenance_events(item_id);
CREATE INDEX idx_value_lists_name   ON value_lists(list_name);
"#;

/// Field catalogues (#150).
///
/// Three tables and nothing else changed. The migration is deliberately
/// **additive**: it copies the existing pick lists in as global entries and
/// switches *nothing* on. A field the user could type into before can still be
/// typed into afterwards — turning a text field into a closed choice overnight
/// is not an upgrade, it is a surprise.
///
/// Design notes worth knowing before changing anything here:
///
/// * **`collection_id IS NULL` means „gilt überall".** SQLite treats NULLs in a
///   `UNIQUE` as distinct, so a plain `UNIQUE (field_name, collection_id, …)`
///   would allow any number of duplicate *global* entries — the ones that show
///   up everywhere. Hence two partial indexes per table instead.
/// * **`normalized` is written, not computed.** An application-defined function
///   cannot back a generated column, and an index over one would make the file
///   unreadable for anything that does not register it. The value is
///   `ebv_fold(trim(value))`, the same folding the search uses — anything else
///   would mean „Märklin" and „marklin" are one thing when searching and two
///   when picking.
/// * **`value_lists` stays untouched.** It is still what feeds the pick lists in
///   the form; emptying it here would leave the user with blank fields until the
///   interface has moved over. The cutover — and with it the removal of the
///   redundancy — belongs to the step that switches the interface (#157).
const FIELD_CATALOGUES: &str = r#"
-- Ob ein Feld einen Katalog benutzt, und aus welchen Quellen.
CREATE TABLE catalog_fields (
    id            INTEGER PRIMARY KEY,
    field_name    TEXT    NOT NULL,
    -- NULL: Voreinstellung für alle Sammlungen. Sonst: nur für diese.
    collection_id INTEGER REFERENCES collections(id) ON DELETE CASCADE,
    enabled       INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    scope         TEXT    NOT NULL DEFAULT 'combined'
                  CHECK (scope IN ('global', 'collection', 'combined')),
    created_at    TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at    TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE UNIQUE INDEX idx_catalog_fields_je_sammlung
    ON catalog_fields(field_name, collection_id) WHERE collection_id IS NOT NULL;
CREATE UNIQUE INDEX idx_catalog_fields_global
    ON catalog_fields(field_name) WHERE collection_id IS NULL;

-- Die Einträge selbst.
CREATE TABLE catalog_entries (
    id            INTEGER PRIMARY KEY,
    field_name    TEXT    NOT NULL,
    collection_id INTEGER REFERENCES collections(id) ON DELETE CASCADE,
    value         TEXT    NOT NULL,
    -- ebv_fold(trim(value)) — dieselbe Faltung wie die Suche.
    --
    -- Geschrieben, nicht berechnet: eine anwendungsdefinierte Funktion taugt
    -- weder für eine generierte Spalte noch für eine CHECK-Bedingung — die
    -- Datei wäre dann für alles unbrauchbar, was `ebv_fold` nicht anmeldet.
    -- Die Formel selbst hält der Kern ein (eine Schreibstelle, #151). Was hier
    -- geprüft werden **kann**, wird geprüft: leer und Rand-Leerzeichen sind
    -- der Fehler, den eine vergessene Faltung zuerst macht.
    normalized    TEXT    NOT NULL
                  CHECK (normalized <> '' AND normalized = trim(normalized)),
    sort_order    INTEGER NOT NULL DEFAULT 0,
    -- Deaktiviert statt gelöscht: der Wert steht weiter in Datensätzen.
    active        INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    is_system     INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    created_at    TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE UNIQUE INDEX idx_catalog_entries_je_sammlung
    ON catalog_entries(field_name, collection_id, normalized) WHERE collection_id IS NOT NULL;
CREATE UNIQUE INDEX idx_catalog_entries_global
    ON catalog_entries(field_name, normalized) WHERE collection_id IS NULL;
CREATE INDEX idx_catalog_entries_feld ON catalog_entries(field_name);

-- Ein globaler Eintrag, der in einer Sammlung nicht angeboten wird.
CREATE TABLE catalog_hidden (
    entry_id      INTEGER NOT NULL REFERENCES catalog_entries(id) ON DELETE CASCADE,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    PRIMARY KEY (entry_id, collection_id)
);

-- Die vorhandenen Wertelisten als globale Einträge übernehmen.
--
-- Zwei Werte, die sich nur in der Schreibweise unterscheiden — „Märklin" und
-- „MÄRKLIN" stehen beide in `value_lists`, deren Eindeutigkeit zeichengenau
-- vergleicht — fallen nach der Faltung zusammen. Ein Katalog **soll** sie
-- zusammenfallen lassen; die Frage ist nur, welche Schreibweise übrig bleibt.
--
-- `row_number()` entscheidet das ausdrücklich: die kleinste Anzeigeposition
-- gewinnt, bei Gleichstand die alphabetisch erste. Sich stattdessen darauf zu
-- verlassen, dass `INSERT … SELECT … ORDER BY` in Reihenfolge einfügt und
-- `OR IGNORE` den Rest verwirft, hieße, das Ergebnis dem Abfrageplaner zu
-- überlassen — der es nirgends zusagt. `OR IGNORE` bleibt trotzdem stehen: als
-- Netz, nicht als Regel.
--
-- Was dabei wegfällt, ist keine Eintragung des Nutzers: seine Datensätze
-- behalten ihre eigene Schreibweise, unangetastet. Es fällt eine Zeile aus
-- einer Vorschlagsliste weg, und `value_lists` behält sie ohnehin.
--
-- „areas" ist bewusst nicht dabei: die Bereiche sind eine Aufzählung der
-- Anwendung, keine Eintragung in einem Feld.
INSERT OR IGNORE INTO catalog_entries
    (field_name, collection_id, value, normalized, sort_order, is_system)
SELECT field_name, NULL, value, normalized, sort_order, is_system
FROM (
    SELECT
        CASE list_name
            WHEN 'manufacturers' THEN 'manufacturer'
            WHEN 'categories'    THEN 'category'
            WHEN 'scales'        THEN 'scale'
            WHEN 'epochs'        THEN 'epoch'
            WHEN 'conditions'    THEN 'condition'
        END                          AS field_name,
        value,
        ebv_fold(trim(value))        AS normalized,
        sort_order,
        is_system,
        row_number() OVER (
            PARTITION BY list_name, ebv_fold(trim(value))
            ORDER BY sort_order, value
        )                            AS rang
    FROM value_lists
    WHERE list_name IN ('manufacturers', 'categories', 'scales', 'epochs', 'conditions')
)
WHERE rang = 1;
"#;

/// The way back from [`FIELD_CATALOGUES`].
///
/// Short, because the step added and removed nothing else: the three tables go,
/// their indexes go with them, and `value_lists` is exactly where it was. That
/// is the whole argument for keeping the step additive.
const FIELD_CATALOGUES_DOWN: &str = r#"
DROP TABLE catalog_hidden;
DROP TABLE catalog_entries;
DROP TABLE catalog_fields;
"#;

/// The catalogues take over (#157).
///
/// Migration 2 left `value_lists` alone on purpose: it was still what filled
/// the pick lists in the form. Now the form asks the catalogue, so the old
/// table would be a second copy of the same knowledge — and „die Datenbank ist
/// die fachliche Wahrheit, kein zweiter Zustand" (`docs/Architektur.md` § 2) is not a
/// rule one keeps by accident.
///
/// Anything the user added between the two versions comes over first; only then
/// do the five lists go. `areas` stays: it is the application's enumeration of
/// the three working areas, not something entered into a field.
const CATALOGUES_TAKE_OVER: &str = r#"
INSERT OR IGNORE INTO catalog_entries
    (field_name, collection_id, value, normalized, sort_order, is_system)
SELECT field_name, NULL, value, normalized, sort_order, is_system
FROM (
    SELECT
        CASE list_name
            WHEN 'manufacturers' THEN 'manufacturer'
            WHEN 'categories'    THEN 'category'
            WHEN 'scales'        THEN 'scale'
            WHEN 'epochs'        THEN 'epoch'
            WHEN 'conditions'    THEN 'condition'
        END                          AS field_name,
        value,
        ebv_fold(trim(value))        AS normalized,
        sort_order,
        is_system,
        row_number() OVER (
            PARTITION BY list_name, ebv_fold(trim(value))
            ORDER BY sort_order, value
        )                            AS rang
    FROM value_lists
    WHERE list_name IN ('manufacturers', 'categories', 'scales', 'epochs', 'conditions')
)
WHERE rang = 1;

-- Gelöscht wird nur, was drüben angekommen ist.
--
-- Ohne die Kopplung entschiede `INSERT OR IGNORE` allein darüber, ob ein Wert
-- weiterlebt: was am Teilindex oder an der CHECK-Bedingung abprallt, wäre
-- danach in **keiner** der beiden Tabellen. Migration 2 durfte noch damit
-- argumentieren, dass „`value_lists` sie ohnehin behält" — ab hier gilt das
-- nicht mehr, und deshalb steht hier eine Bedingung statt eines Vertrauens.
--
-- Verglichen wird über die Faltung, nicht über den Wortlaut. Die unterlegene
-- Schreibweise einer Dublette („marklin" neben „Märklin") gilt damit als
-- angekommen und verschwindet — richtig so, denn der Wert **ist** drüben, nur
-- in einer Schreibweise. Wer die andere braucht, legt sie an.
DELETE FROM value_lists
WHERE list_name IN ('manufacturers', 'categories', 'scales', 'epochs', 'conditions')
  AND EXISTS (
      SELECT 1 FROM catalog_entries e
      WHERE e.collection_id IS NULL
        AND e.field_name = CASE value_lists.list_name
            WHEN 'manufacturers' THEN 'manufacturer'
            WHEN 'categories'    THEN 'category'
            WHEN 'scales'        THEN 'scale'
            WHEN 'epochs'        THEN 'epoch'
            WHEN 'conditions'    THEN 'condition'
        END
        AND e.normalized = ebv_fold(trim(value_lists.value))
  );
"#;

/// The way back from [`CATALOGUES_TAKE_OVER`].
///
/// Writes the five lists back out of the catalogue. What comes back is what the
/// catalogue holds — which is what went in, plus anything added since. That is
/// the honest inverse: pretending to restore a state nobody kept would be
/// worse than restoring the current one.
const CATALOGUES_TAKE_OVER_DOWN: &str = r#"
INSERT OR IGNORE INTO value_lists (list_name, value, sort_order, is_system)
SELECT
    CASE field_name
        WHEN 'manufacturer' THEN 'manufacturers'
        WHEN 'category'     THEN 'categories'
        WHEN 'scale'        THEN 'scales'
        WHEN 'epoch'        THEN 'epochs'
        WHEN 'condition'    THEN 'conditions'
    END,
    value, sort_order, is_system
FROM catalog_entries
WHERE collection_id IS NULL
  AND field_name IN ('manufacturer', 'category', 'scale', 'epoch', 'condition');
"#;

/// Drei Felder für den Decoder (#271).
///
/// Der Datensatz wusste, **dass** digital gefahren wird — System, Adresse,
/// Schnittstelle —, aber nicht, **womit**. Wer nach einem Reset die Lok wieder
/// so haben will wie vorher, braucht Hersteller und Typ des Decoders und die
/// CV-Werte, die von der Vorgabe abweichen.
///
/// Die CVs als Freitext und nicht als Tabelle: eine CV-Verwaltung mit 1024
/// Zeilen je Modell ist ein eigenes Programm, und wer sie braucht, hat sie
/// längst. Was hier zählt, ist die Notiz „CV3=8, CV4=12, CV29=34" neben dem
/// Modell statt auf einem Zettel im Karton.
const DECODER_FIELDS: &str = r#"
ALTER TABLE items ADD COLUMN decoder_manufacturer TEXT;
ALTER TABLE items ADD COLUMN decoder_type TEXT;
ALTER TABLE items ADD COLUMN decoder_cvs TEXT;
"#;

/// Zurück heißt hier: die drei Spalten fallen weg.
///
/// SQLite kann seit 3.35 `DROP COLUMN`, und die Fassung, die dieses Programm
/// mitbringt, ist neuer. Was in den Spalten stand, ist danach fort — das ist
/// bei einem Rückbau unvermeidlich und der Grund, warum vor jeder Migration
/// gesichert wird (Z-7).
const DECODER_FIELDS_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN decoder_manufacturer;
ALTER TABLE items DROP COLUMN decoder_type;
ALTER TABLE items DROP COLUMN decoder_cvs;
"#;

/// Betriebsstunden — am Modell und an jeder Wartung (#273).
///
/// Die Werkstatt führte Wartungen mit Datum. Was sie nicht wusste: ob die Lok
/// seither zehn Stunden oder zehn Minuten gelaufen ist. Genau daran hängt aber,
/// wann die nächste fällig ist — ein Getriebe verschleißt nach Stunden, nicht
/// nach Kalenderwochen.
///
/// Deshalb **zwei** Spalten: der heutige Stand am Datensatz und der Stand, den
/// das Modell **bei** einer Wartung hatte. Erst die Differenz beantwortet die
/// Frage; ein Stand allein sagt nichts.
const OPERATING_HOURS: &str = r#"
ALTER TABLE items ADD COLUMN operating_hours REAL;
ALTER TABLE maintenance_events ADD COLUMN operating_hours REAL;
"#;

/// Zurück heißt hier: beide Spalten fallen weg, und was darin stand, ist fort.
const OPERATING_HOURS_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN operating_hours;
ALTER TABLE maintenance_events DROP COLUMN operating_hours;
"#;

/// Zwei Felder für die Inventur (#264).
///
/// Eine Sammlung von einigen hundert Modellen verteilt sich über Vitrinen,
/// Kartons und Kellerregale. Wer wissen will, ob noch alles da ist, braucht ein
/// **Datum, wann ein Stück zuletzt gesehen wurde**, und einen Vermerk
/// **vorhanden / nicht auffindbar**. Der Lagerort war da, die Prüfung darauf
/// nicht.
///
/// Zwei Felder und kein eigenes Fachobjekt: eine Inventur als Vorgang —
/// angelegt, durchgeführt, abgeschlossen — wäre ehrlicher, aber sie verlangt
/// eine Antwort auf „was, wenn eine Inventur nie abgeschlossen wird", und
/// diese Antwort hat noch niemand gebraucht. Das Datum am Datensatz beantwortet
/// die Frage, die gestellt wird: **wann habe ich das zuletzt in der Hand
/// gehabt?**
const INVENTORY_CHECK: &str = r#"
ALTER TABLE items ADD COLUMN last_seen_at TEXT;
ALTER TABLE items ADD COLUMN presence TEXT;
"#;

/// Zurück heißt hier: beide Spalten fallen weg.
const INVENTORY_CHECK_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN last_seen_at;
ALTER TABLE items DROP COLUMN presence;
"#;

/// Woher der Sammlerwert stammt, wann er galt, und was er versichert ist (#267).
///
/// `collector_value` war eine Zahl. Für eine Versicherung — und für den Erben —
/// fehlte daran alles, was sie belastbar macht: **wann** dieser Wert galt und
/// **woher** er stammt. Ein Ausdruck von heute und einer von 2019 sahen gleich
/// aus.
///
/// Der **Versicherungswert** steht daneben und ist nicht derselbe: der
/// Sammlerwert ist, was ein Sammler zahlen würde; der Versicherungswert ist,
/// was der Ersatz kostet. Sie auseinanderzuhalten ist der Punkt.
const VALUATION: &str = r#"
ALTER TABLE items ADD COLUMN value_date TEXT;
ALTER TABLE items ADD COLUMN value_source TEXT;
ALTER TABLE items ADD COLUMN insurance_value REAL;
"#;

/// Zurück heißt hier: die drei Spalten fallen weg.
const VALUATION_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN value_date;
ALTER TABLE items DROP COLUMN value_source;
ALTER TABLE items DROP COLUMN insurance_value;
"#;

/// Wann, bei wem, an wen — und wie weit ein Verkauf gediehen ist (#266).
///
/// Der Datensatz führte Kaufpreis, Verkaufspreis und Sammlerwert. Was fehlte,
/// war alles, was einen Handel ausmacht: **wann** gekauft und **bei wem**,
/// **wann** verkauft und **an wen**, und der **Stand** — angeboten, reserviert,
/// verkauft, bezahlt, versandt. Der Bereich „Verkäufe" markierte, dass etwas
/// weg ist, mehr nicht. Wer regelmäßig kauft und verkauft, führte die Zahlen
/// deshalb daneben in einer Tabelle — und genau das sollte diese Anwendung
/// ersparen.
///
/// Fünf Felder und kein eigenes Fachobjekt: ein „Vorgang" wie die Wartungen
/// trüge eine **zweite** Geschichte am selben Modell, und ein Modell, das
/// zweimal durch dieselben Hände geht, ist der Ausnahmefall. Wo er eintritt,
/// steht das Frühere in den Bemerkungen — sichtbar, statt hinter einer
/// Fachlichkeit versteckt, die den Normalfall verteuert.
const TRADE: &str = r#"
ALTER TABLE items ADD COLUMN purchase_date TEXT;
ALTER TABLE items ADD COLUMN seller TEXT;
ALTER TABLE items ADD COLUMN sale_date TEXT;
ALTER TABLE items ADD COLUMN buyer TEXT;
ALTER TABLE items ADD COLUMN sale_status TEXT;
"#;

/// Zurück heißt hier: die fünf Spalten fallen weg.
const TRADE_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN purchase_date;
ALTER TABLE items DROP COLUMN seller;
ALTER TABLE items DROP COLUMN sale_date;
ALTER TABLE items DROP COLUMN buyer;
ALTER TABLE items DROP COLUMN sale_status;
"#;

/// Anlagen: welche Stücke stecken in welcher Anlage (#405).
///
/// Der Bauplan ist der der Züge, und das ist Absicht: dieselbe Gestalt,
/// dieselbe Bedienung, kein zweites Muster für dieselbe Sache. Ein Zug ist eine
/// benannte Gruppe von Modellen; eine Anlage ist eine benannte Gruppe von
/// Modellen mit einer **Rolle** darin.
///
/// Die Rolle ist der ganze Unterschied und der eigentliche Gewinn: „verbaut",
/// „vorgesehen", „fehlt noch". Ohne sie wäre eine Anlage nur eine zweite
/// Sammlung; mit ihr beantwortet sie die Frage, für die man sonst alles auf den
/// Tisch legt — *reicht das, was ich habe, für den nächsten Bauabschnitt?*
///
/// `spurweite` und `system` stehen als freier Text da und nicht als
/// Aufzählung. Wer H0 und N mischt, mischt sie; wer sein Gleissystem „Roco
/// Line mit Bettung" nennt, soll es so nennen dürfen. Eine Aufzählung hier
/// verspräche eine Vollständigkeit, die kein Hersteller einhält.
const LAYOUTS: &str = r#"
CREATE TABLE layouts (
    id            INTEGER PRIMARY KEY,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    name          TEXT    NOT NULL,
    description   TEXT,
    gauge         TEXT,
    track_system  TEXT,
    created_at    TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at    TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE layout_items (
    id         INTEGER PRIMARY KEY,
    layout_id  INTEGER NOT NULL REFERENCES layouts(id) ON DELETE CASCADE,
    item_id    INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    -- „verbaut", „vorgesehen" oder „fehlt". Als Text und nicht als Zahl: wer
    -- die Datenbank von Hand ansieht, soll lesen können, was dasteht.
    role       TEXT    NOT NULL DEFAULT 'verbaut',
    quantity   INTEGER NOT NULL DEFAULT 1,
    notes      TEXT,
    created_at TEXT    NOT NULL DEFAULT (datetime('now'))
);

-- Ein Stück zweimal in derselben Anlage mit derselben Rolle ist ein Versehen.
-- Mit einer anderen Rolle nicht: zwei verbaute Bögen und einer in Reserve ist
-- ein gewöhnlicher Fall.
CREATE UNIQUE INDEX idx_layout_items_unique
    ON layout_items(layout_id, item_id, role);

CREATE INDEX idx_layout_items_layout ON layout_items(layout_id);
CREATE INDEX idx_layout_items_item   ON layout_items(item_id);
CREATE INDEX idx_layouts_collection  ON layouts(collection_id);
"#;

/// Zurück heißt hier: beide Tabellen fallen weg.
const LAYOUTS_DOWN: &str = r#"
DROP INDEX IF EXISTS idx_layouts_collection;
DROP INDEX IF EXISTS idx_layout_items_item;
DROP INDEX IF EXISTS idx_layout_items_layout;
DROP INDEX IF EXISTS idx_layout_items_unique;
DROP TABLE IF EXISTS layout_items;
DROP TABLE IF EXISTS layouts;
"#;

/// Die Kennzahlen eines Gleisstücks: Bauform, Länge, Radius, Winkel (#441).
///
/// # Warum sie fehlten
///
/// Die Anlagen kamen ohne sie, und deshalb zählte `layout_parts` nach der **Gattung**: zwei Bögen derselben Gattung mit
/// verschiedenen Radien wurden zu einer Zeile verschmolzen. Auf die Frage „wie
/// viele Bögen R2 habe ich" antwortete die Stückliste mit „achtzehn Bögen".
///
/// # Warum nicht `length_mm`
///
/// Das ist die **Länge über Puffer** eines Fahrzeugs. Ein Feld für zwei
/// Bedeutungen wäre der Fehler, den diese Anwendung sonst nirgends macht — und
/// ein Gleis hat keine Puffer.
///
/// # Warum keine eigene Tabelle
///
/// Ein Gleisstück ist ein Datensatz wie jeder andere: es wird gekauft, hat
/// einen Preis, einen Lagerort und einen Zustand. Eine eigene Tabelle bräuchte
/// Suche, Import, Export und Druck ein zweites Mal (`docs/Architektur.md` § 3).
///
/// `track_kind` als Text und nicht als Zahl, aus demselben Grund wie überall
/// hier: wer die Datei von Hand ansieht, soll lesen können, was dasteht.
const TRACK_GEOMETRY: &str = r#"
ALTER TABLE items ADD COLUMN track_kind TEXT;
ALTER TABLE items ADD COLUMN track_length_mm REAL;
ALTER TABLE items ADD COLUMN track_radius_mm REAL;
ALTER TABLE items ADD COLUMN track_angle_deg REAL;
"#;

/// Zurück heißt hier: die vier Spalten fallen weg.
const TRACK_GEOMETRY_DOWN: &str = r#"
ALTER TABLE items DROP COLUMN track_kind;
ALTER TABLE items DROP COLUMN track_length_mm;
ALTER TABLE items DROP COLUMN track_radius_mm;
ALTER TABLE items DROP COLUMN track_angle_deg;
"#;

/// Der Gleisplan einer Anlage (#443).
///
/// # Ein Plan je Anlage, kein eigenes Objekt
///
/// Es gibt keine Tabelle `track_plans`. Die Zeichnung ist schlicht „der
/// Gleisplan **dieser** Anlage" — ein Begriff weniger, den der Nutzer lernen
/// muss. Wer Varianten vergleichen will, legt eine zweite Anlage an; das ist
/// dieselbe Handlung mit einem Wort, das er schon kennt.
///
/// # Warum die absolute Lage gespeichert wird und nicht die Kette
///
/// Eine Kette (`vorgaenger_id` und „welches Ende") ist schöner, bis eine Weiche
/// zwei Nachfolger hat und ein Kreis sich schließt — dann ist sie ein Graph.
/// Und ein Fehler ganz vorn verwürfe die ganze Zeichnung: wer das erste Stück
/// um einen Millimeter ändert, verschöbe alles danach.
///
/// Gespeichert wird deshalb das **Ergebnis** der Rechnung; gerechnet wird beim
/// Ansetzen. Der Preis ist, dass eine nachträgliche Änderung nicht durchreicht
/// — und das ist hier der bessere Tausch: eine Zeichnung, die sich beim
/// Bearbeiten eines Stücks in der Mitte umbaut, ist beim ersten Versehen
/// verloren.
///
/// # Warum eine eigene Tabelle und nicht `layout_items`
///
/// Jene zählt **Mengen**: „zwölf Bögen R2, verbaut". Der eindeutige Index über
/// (Anlage, Artikel, Rolle) lässt gar keine zwölf Positionen zu. Ein Plan legt
/// **Stücke**, jedes an seiner Stelle. Zwei Fragen, zwei Tabellen — und die
/// Verbindung zwischen ihnen ist genau der Bestandsabgleich, um dessentwillen
/// die Zeichnung überhaupt in dieser Anwendung liegt.
///
/// `item_id` mit `ON DELETE SET NULL` und nicht `CASCADE`: wer einen Datensatz
/// endgültig entfernt, soll nicht seine Zeichnung verlieren. Das Stück bleibt
/// liegen und steht danach ohne Datensatz da — sichtbar als solches.
const TRACK_PLAN: &str = r#"
CREATE TABLE track_segments (
    id           INTEGER PRIMARY KEY,
    layout_id    INTEGER NOT NULL REFERENCES layouts(id) ON DELETE CASCADE,
    item_id      INTEGER REFERENCES items(id) ON DELETE SET NULL,
    -- Die Bauform als Text, wie überall hier: wer die Datei von Hand ansieht,
    -- soll lesen können, was dasteht.
    kind         TEXT    NOT NULL,
    length_mm    REAL,
    radius_mm    REAL,
    angle_deg    REAL,
    -- Die gerechnete Lage. Millimeter und Grad, wie im Geometriekern.
    x_mm         REAL    NOT NULL,
    y_mm         REAL    NOT NULL,
    heading_deg  REAL    NOT NULL,
    label        TEXT,
    position     INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_track_segments_layout ON track_segments(layout_id, position);
CREATE INDEX idx_track_segments_item   ON track_segments(item_id);
"#;

/// Zurück heißt hier: die Tabelle fällt weg.
const TRACK_PLAN_DOWN: &str = r#"
DROP INDEX IF EXISTS idx_track_segments_item;
DROP INDEX IF EXISTS idx_track_segments_layout;
DROP TABLE IF EXISTS track_segments;
"#;

/// Das Gedächtnis des Gleisplans (#497).
///
/// # Warum überhaupt eine Tabelle
///
/// Für den Gleisplan gibt es keinen Papierkorb. `plan_clear` und `plan_import`
/// ersetzen die ganze Zeichnung in einem Zug und waren bis 1.5.0 unumkehrbar —
/// die Oberfläche kündigte das ausdrücklich an. Z-4 verlangt „kein
/// Datenverlust"; eine Stunde Arbeit, die ein Klick auslöscht, ist genau der
/// Fall, den das meint.
///
/// Ein Stapel im Speicher hätte gereicht, solange das Fenster offen ist — und
/// wäre gerade im gefährlichen Fall wertlos: wer den Plan leert und die
/// Anwendung schließt, hätte am nächsten Morgen nichts zurückzuholen. Das
/// Gedächtnis muss den Programmstart überleben, also gehört es in die Datei.
///
/// # Warum ganze Stände und keine Änderungsschritte
///
/// Ein Änderungsprotokoll („Stück 17 entfernt") ist sparsamer und rechnet den
/// Weg zurück aus. Es ist aber nur so gut wie seine Vollständigkeit: eine
/// Operation, die jemand einzutragen vergisst, macht das ganze Protokoll
/// falsch — und zwar unbemerkt, bis es gebraucht wird. Ein voller Stand ist
/// stumpf und stimmt immer. Ein Plan mit tausend Stücken wiegt als JSON etwa
/// hundert Kilobyte; zwanzig davon sind zwei Megabyte in einer Datei, die
/// ohnehin Bilder verwaltet.
///
/// # Warum zwei Stapel in einer Tabelle
///
/// `stack = 'zurueck'` ist, was sich zurücknehmen lässt, `stack = 'vor'`, was
/// sich wiederholen lässt. Zurücknehmen heißt: den obersten Stand von
/// „zurueck" holen, den **jetzigen** nach „vor" legen, jenen einspielen.
/// Wiederholen ist dasselbe andersherum. Eine neue Handlung räumt „vor" weg —
/// die alte Zukunft passt nicht mehr zur neuen Gegenwart.
///
/// Die Tiefe hält der Kern ein (`services::plan_gedaechtnis::TIEFE`) und nicht
/// das Schema: eine Grenze als `CHECK` wäre eine, die beim Überschreiten einen
/// Fehler wirft, statt den ältesten Stand zu vergessen.
const PLAN_MEMORY: &str = r#"
CREATE TABLE plan_snapshots (
    id         INTEGER PRIMARY KEY,
    layout_id  INTEGER NOT NULL REFERENCES layouts(id) ON DELETE CASCADE,
    -- 'zurueck': was sich zurücknehmen lässt. 'vor': was sich wiederholen
    -- lässt. Als Text und nicht als Zahl, wie überall hier: wer die Datei von
    -- Hand ansieht, soll lesen können, was dasteht.
    stack      TEXT    NOT NULL DEFAULT 'zurueck'
               CHECK (stack IN ('zurueck', 'vor')),
    -- Welche Handlung diesen Stand hinterlassen hat: 'ansetzen', 'entfernen',
    -- 'leeren', 'einlesen'. Ohne CHECK, aus demselben Grund wie bei `kind`:
    -- ein unbekannter Text darf die Zeichnung nicht sperren.
    step       TEXT    NOT NULL,
    -- Der ganze Plan, wie er vor der Handlung aussah.
    plan_json  TEXT    NOT NULL,
    -- Wie viele Stücke darin liegen. Nur zur Auskunft — die Wahrheit steht in
    -- `plan_json`, und zwei Quellen für dieselbe Zahl wären eine zu viel; hier
    -- erspart sie der Historie, zwanzig Stände zu entpacken.
    segments   INTEGER NOT NULL DEFAULT 0,
    created_at TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_plan_snapshots_layout ON plan_snapshots(layout_id, stack, id);
"#;

/// Zurück heißt hier: die Tabelle fällt weg.
///
/// Die Zeichnung bleibt unversehrt — sie steht in `track_segments`. Fort ist
/// allein die Möglichkeit, einen Schritt zurückzugehen.
const PLAN_MEMORY_DOWN: &str = r#"
DROP INDEX IF EXISTS idx_plan_snapshots_layout;
DROP TABLE IF EXISTS plan_snapshots;
"#;

/// What the track planner learned in 1.6.0 (#593).
///
/// `article` names a piece of a track system (`maerklin-c/24130`). It is not a
/// foreign key: the systems are part of the program, not of the collection, and
/// a plan must stay readable if a later version drops one.
///
/// Heights belong to the piece and not to the connection, because a piece can
/// be moved away from what it is connected to and still lies on its ramp.
///
/// `plan_objects` holds what is on a layout besides track: base plates,
/// platforms, buildings, tunnels, captions. A rectangle with a rotation and a
/// caption is enough for each of them.
const PLAN_EDITOR: &str = r#"
ALTER TABLE track_segments ADD COLUMN article TEXT;
ALTER TABLE track_segments ADD COLUMN height_start_mm REAL NOT NULL DEFAULT 0;
ALTER TABLE track_segments ADD COLUMN height_end_mm REAL NOT NULL DEFAULT 0;

CREATE TABLE plan_objects (
    id           INTEGER PRIMARY KEY,
    layout_id    INTEGER NOT NULL REFERENCES layouts(id) ON DELETE CASCADE,
    kind         TEXT    NOT NULL,
    -- The centre, so that turning an object leaves it where it is.
    x_mm         REAL    NOT NULL,
    y_mm         REAL    NOT NULL,
    width_mm     REAL    NOT NULL,
    depth_mm     REAL    NOT NULL,
    rotation_deg REAL    NOT NULL DEFAULT 0,
    label        TEXT,
    created_at   TEXT    NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX idx_plan_objects_layout ON plan_objects(layout_id, id);
"#;

/// Back again: the track stays where it is, but flat, without its article, and
/// the plates and buildings around it are gone.
const PLAN_EDITOR_DOWN: &str = r#"
DROP INDEX IF EXISTS idx_plan_objects_layout;
DROP TABLE IF EXISTS plan_objects;
ALTER TABLE track_segments DROP COLUMN height_end_mm;
ALTER TABLE track_segments DROP COLUMN height_start_mm;
ALTER TABLE track_segments DROP COLUMN article;
"#;
