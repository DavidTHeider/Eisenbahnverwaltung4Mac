//! Dass ein **gefüllter** Altbestand wandert — von jedem Stand aus (#500).
//!
//! `migrationen.rs` prüft seit #120, dass jeder Zwischenstand am selben Schema
//! herauskommt wie ein Bau von Null. Die Datei, die dabei wandert, enthält
//! **keine einzige Zeile Nutzdaten**: verglichen wird `sqlite_master`, und
//! `sqlite_master` weiß nichts über Inhalt.
//!
//! Das ist die teure Lücke. Eine Migration, die auf leerem Schema läuft und auf
//! gefülltem stolpert — an einer `CHECK`-Bedingung, an einem Teilindex, an einem
//! Fremdschlüssel —, fiele dort nicht auf. Und das ist kein gedachter Fall:
//! Migration 2 trägt eine ausdrückliche `row_number()`-Entscheidung für
//! Faltungskollisionen (`db/migrations.rs`), weil echte Werte kollidieren und
//! leere nicht.
//!
//! Mit Inhalt belegt waren bis hierher die Startstände 1, 2 und 9
//! (`migration_kataloge.rs`, `services_backup_migration.rs`). Nicht belegt: 3
//! bis 8 und 10 — also der Stand der Fassungen 1.4.0–1.4.2 und jeder
//! Zwischenstand, den 1.4.3 durchlaufen hat. Welche Fassung welchen Datenstand
//! hinterlässt, steht in `docs/Architektur.md`; hier steht, dass jeder von
//! ihnen wandert.
//!
//! # Wie
//!
//! Eine Tabelle [`STUFEN`], eine Zeile je Migration. Jede Zeile bringt die
//! Nutzlast mit, die **auf ihrem Stand** schreibbar ist, und sagt, was der
//! Rückweg dieser Migration kostet.
//!
//! Die Nutzlast wird von Hand mit `INSERT` und `UPDATE` geschrieben, nicht über
//! die Dienste. Die Dienste schreiben immer das **heutige** Schema; ein
//! Testaufbau, der die neue Anwendung benutzt, um den alten Zustand
//! herzustellen, prüft am Ende nur sich selbst
//! (`services_backup_migration.rs` begründet dasselbe für seinen einen Fall).
//!
//! Geprüft wird nicht gegen eine abgeschriebene Erwartung, sondern gegen einen
//! **Abzug der Datei von vorher**: Tabellen, Spalten, Zeilenzahlen und die
//! Musterzeile jeder Tabelle. Was danach fehlt, sich verändert oder aus dem
//! Nichts auftaucht, ist der Befund. Damit wächst die Prüfung mit dem Schema
//! mit, statt bei jeder Migration nachgetragen werden zu müssen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use eisenbahn_core::db::{migrations, Database};
use rusqlite::Connection;

// ---------------------------------------------------------------------------
// Die Tabelle
// ---------------------------------------------------------------------------

/// Was der Rückweg einer Migration kostet.
///
/// Bis hierher stand das als Prosa an den `*_DOWN`-Konstanten: „zurück heißt
/// hier: die drei Spalten fallen weg". Das ist eine Zusage, und eine Zusage
/// gehört geprüft — sonst fällt beim nächsten Umbau eine vierte Spalte mit, und
/// der Satz stimmt weiter nur ungefähr.
#[derive(Debug)]
struct Rueckweg {
    /// Was er kostet, in einem Satz. Steht in der Fehlermeldung, wenn die
    /// Wirklichkeit davon abweicht.
    kosten: &'static str,
    /// Tabellen, die er fallen lässt — mit allem, was darin stand.
    tabellen: &'static [&'static str],
    /// Spalten, die er fallen lässt — mit allem, was darin stand.
    spalten: &'static [(&'static str, &'static str)],
    /// Tabellen, deren Zeilenzahl er verändert, ohne Bestand zu verlieren.
    umschreibt: &'static [&'static str],
}

/// Ein Datenstand: seine Nutzlast, was sein Hinweg an Bestand anfasst, und was
/// sein Rückweg kostet.
#[derive(Debug)]
struct Stufe {
    /// Die Migration, zu der diese Zeile gehört.
    stand: u32,
    /// Nutzlast, geschrieben mit den Spalten **dieses** Standes.
    ///
    /// Läuft auf einer Datei, die genau auf diesem Stand steht — nie auf einer
    /// weiter migrierten.
    fuellen: &'static str,
    /// Tabellen, deren vorhandene Zeilen der **Hinweg** dieser Migration
    /// verändert.
    ///
    /// Leer bei acht von elf, und dass es so ist, prüft dieser Test mit: eine
    /// Migration, die unangekündigt an den Bestand geht, ist der Fall, vor dem
    /// Z-4 schützt.
    hinweg_aendert: &'static [&'static str],
    rueckweg: Rueckweg,
}

/// Spalten, die leer bleiben dürfen — mit Grund.
///
/// Sonst gilt: was die Nutzlast nicht füllt, ist ein Loch im Beweis. Kommt eine
/// Migration mit einer neuen Spalte, ohne dass die Nutzlast wächst, schlägt
/// [`die_nutzlast_laesst_kein_feld_des_heutigen_schemas_leer`] an.
const LEER_ERLAUBT: &[(&str, &str)] = &[
    // Z-4: ein Datensatz im Papierkorb trägt hier einen Zeitpunkt. Der
    // Musterdatensatz ist keiner — ihn zu löschen, um eine Spalte zu füllen,
    // hieße den Beweis auf einen Sonderfall zu stellen.
    ("items", "deleted_at"),
    // `NULL` ist hier kein fehlender Wert, sondern **der** Wert: „gilt überall"
    // (`db/migrations.rs`). Die Musterzeile ist der erste Eintrag, den
    // Migration 2 aus den Wertelisten übernimmt, und der ist global.
    ("catalog_entries", "collection_id"),
];

static STUFEN: &[Stufe] = &[
    Stufe {
        stand: 1,
        fuellen: NUTZLAST_1,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "kein Rückweg — „zurück“ hieße hier: keine Datenbank",
            tabellen: &[],
            spalten: &[],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 2,
        fuellen: NUTZLAST_2,
        // Die Übernahme der fünf Wertelisten in den Katalog.
        hinweg_aendert: &["catalog_entries"],
        rueckweg: Rueckweg {
            kosten: "die drei Katalogtabellen fallen weg; `value_lists` steht \
                     unverändert da, weil Migration 2 sie nicht angefasst hat",
            tabellen: &["catalog_fields", "catalog_entries", "catalog_hidden"],
            spalten: &[],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 3,
        fuellen: NUTZLAST_3,
        // Sie räumt die fünf Listen ab — aber nur, was drüben angekommen ist.
        hinweg_aendert: &["catalog_entries", "value_lists"],
        rueckweg: Rueckweg {
            kosten: "nichts geht verloren: die fünf Listen werden aus dem \
                     Katalog zurückgeschrieben, der Katalog bleibt stehen",
            tabellen: &[],
            spalten: &[],
            umschreibt: &["value_lists"],
        },
    },
    Stufe {
        stand: 4,
        fuellen: NUTZLAST_4,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die drei Decoderspalten fallen weg — Hersteller, Typ und \
                     die CV-Werte sind danach fort",
            tabellen: &[],
            spalten: &[
                ("items", "decoder_manufacturer"),
                ("items", "decoder_type"),
                ("items", "decoder_cvs"),
            ],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 5,
        fuellen: NUTZLAST_5,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "beide Betriebsstundenspalten fallen weg — am Datensatz und \
                     an der Wartung",
            tabellen: &[],
            spalten: &[
                ("items", "operating_hours"),
                ("maintenance_events", "operating_hours"),
            ],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 6,
        fuellen: NUTZLAST_6,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die beiden Inventurspalten fallen weg — wann zuletzt \
                     gesehen und ob vorhanden",
            tabellen: &[],
            spalten: &[("items", "last_seen_at"), ("items", "presence")],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 7,
        fuellen: NUTZLAST_7,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die drei Bewertungsspalten fallen weg; `collector_value` \
                     bleibt — aber ohne Datum und Quelle",
            tabellen: &[],
            spalten: &[
                ("items", "value_date"),
                ("items", "value_source"),
                ("items", "insurance_value"),
            ],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 8,
        fuellen: NUTZLAST_8,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die fünf Handelsspalten fallen weg — Kauf, Verkauf und der \
                     Stand dazwischen",
            tabellen: &[],
            spalten: &[
                ("items", "purchase_date"),
                ("items", "seller"),
                ("items", "sale_date"),
                ("items", "buyer"),
                ("items", "sale_status"),
            ],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 9,
        fuellen: NUTZLAST_9,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "beide Anlagentabellen fallen weg; die Datensätze selbst \
                     bleiben, nur ihre Rolle in der Anlage ist fort",
            tabellen: &["layout_items", "layouts"],
            spalten: &[],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 10,
        fuellen: NUTZLAST_10,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die vier Gleiskennzahlen fallen weg — die Stückliste zählt \
                     danach wieder nach der Gattung",
            tabellen: &[],
            spalten: &[
                ("items", "track_kind"),
                ("items", "track_length_mm"),
                ("items", "track_radius_mm"),
                ("items", "track_angle_deg"),
            ],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 11,
        fuellen: NUTZLAST_11,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die Tabelle des Gleisplans fällt weg — die Zeichnung ist \
                     danach fort, die Anlage bleibt",
            tabellen: &["track_segments"],
            spalten: &[],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 12,
        fuellen: NUTZLAST_12,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "die Tabelle des Gedächtnisses fällt weg — die Zeichnung \
                     bleibt unversehrt, nur der Weg zurück ist fort",
            tabellen: &["plan_snapshots"],
            spalten: &[],
            umschreibt: &[],
        },
    },
    Stufe {
        stand: 13,
        fuellen: NUTZLAST_13,
        hinweg_aendert: &[],
        rueckweg: Rueckweg {
            kosten: "Höhen, Gleissystem-Artikel und alles, was neben den Gleisen \
                     gezeichnet ist, fallen weg — die Gleise bleiben liegen",
            tabellen: &["plan_objects"],
            spalten: &[
                ("track_segments", "article"),
                ("track_segments", "height_start_mm"),
                ("track_segments", "height_end_mm"),
            ],
            umschreibt: &[],
        },
    },
];

// ---------------------------------------------------------------------------
// Die Nutzlast, Stand für Stand
// ---------------------------------------------------------------------------

/// Datenstand 1 — was eine Sammlung bis 1.3.4 enthielt.
///
/// Jede Spalte, die es auf diesem Stand gibt, ist gefüllt. Ein Datensatz mit
/// drei ausgefüllten Feldern bewiese nur, dass drei Felder wandern.
const NUTZLAST_1: &str = r#"
INSERT INTO collections (id, name, description, is_default, sort_order)
VALUES (1, 'Kellerbahn', 'Alles, was seit 1998 dazugekommen ist', 1, 0);

INSERT INTO items (
    id, collection_id, area, name,
    inventory_number, catalog_name, catalog_number, article_number,
    manufacturer, category, gattung, railway_administration,
    operating_number, axle_arrangement, year_built, scale, epoch,
    series, edition,
    digital_address, digital_system, drive_type, power_system,
    interface, coupling, train_class,
    storage_location, condition, color, geared, original_packaging,
    limited_edition, played, spring_buffer, traction_tires,
    interior_lighting, smoke_generator, sound, top_signal,
    length_mm, weight_g,
    model_description, prototype_description, notes,
    purchase_price, sale_price, collector_value
) VALUES (
    1, 1, 'Sammlung', 'BR 01 1102',
    'EBV-00001', 'Märklin Hauptkatalog 1998', 'K-1998-37912', '37912',
    'Märklin', 'Dampflokomotive', 'BR 01.10', 'DB',
    '01 1102-4', '2''C1''', 1940, 'H0', 'III',
    'Insider', 'Jahreswagen 1998',
    '12', 'mfx', 'Getriebe', 'Wechselstrom',
    'NEM 652', 'Kurzkupplung', 'Schnellzug',
    'Vitrine 2, Fach 3', 'sehr gut', 'schwarz', 'ja', 'ja',
    'nein', 'nein', 'ja', 'ja',
    'ja', 'ja', 'ja', 'nein',
    285.5, 512.5,
    'Vollmetallgehäuse, Rauchsatz ab Werk',
    'Baureihe 01.10 der DB, Bw Hagen-Eckesey',
    'Vom Vater übernommen',
    249.5, 310.5, 400.5
);

INSERT INTO item_images (id, item_id, path, original_filename, title, sort_order, is_primary)
VALUES (1, 1, 'bilder/br01-1102-links.jpg', 'IMG_0042.JPG', 'Linke Seite', 0, 1);

INSERT INTO item_documents (id, item_id, path, original_filename, title, mime_type, sort_order)
VALUES (1, 1, 'dokumente/br01-1102.pdf', 'Rechnung.pdf', 'Kaufbeleg', 'application/pdf', 0);

INSERT INTO trains (id, collection_id, name, description)
VALUES (1, 1, 'F-Zug Rheingold', 'Sechs Wagen und die 01.10 davor');

INSERT INTO train_items (id, train_id, item_id, sort_order) VALUES (1, 1, 1, 0);

INSERT INTO spare_parts (id, item_id, name, part_number, manufacturer, quantity, notes)
VALUES (1, 1, 'Haftreifen', '7154', 'Märklin', 4, 'Packung liegt im Karton');

INSERT INTO maintenance_events (id, item_id, event_type, title, event_date, cost, notes)
VALUES (1, 1, 'Wartung', 'Getriebe gefettet', '2024-03-01', 12.5, 'Ohne Befund');

-- „areas“ zuerst: Migration 3 räumt die fünf Feldlisten ab, und die Musterzeile
-- dieser Tabelle soll eine sein, die den ganzen Weg mitgeht.
INSERT INTO value_lists (id, list_name, value, sort_order, is_system) VALUES
    (1, 'areas',         'Sammlung', 0, 1),
    (2, 'manufacturers', 'Roco',     0, 0);

INSERT INTO field_labels (id, field_name, label) VALUES (1, 'gattung', 'Gattung');

INSERT INTO import_export_profiles (id, name, kind, field_order_json, mapping_json)
VALUES (1, 'Vollständig', 'export', '["name","manufacturer"]', '{"Name":"name"}');

INSERT INTO backup_metadata (id, filename, kind, item_count, notes)
VALUES (1, 'sicherung-20260101-120000-000.zip', 'manuell', 1, 'vor dem Umzug');
"#;

/// Datenstand 2 — die Katalogtabellen stehen, `value_lists` gilt noch.
///
/// `catalog_entries` bekommt hier **keine** eigene `id`: Migration 2 hat die
/// Tabelle beim Anlegen schon aus den Wertelisten gefüllt, und die Musterzeile
/// dieser Tabelle ist genau der übernommene Eintrag.
const NUTZLAST_2: &str = r#"
INSERT INTO catalog_fields (id, field_name, collection_id, enabled, scope)
VALUES (1, 'manufacturer', 1, 1, 'collection');

INSERT INTO catalog_entries
    (field_name, collection_id, value, normalized, sort_order, active, is_system)
VALUES ('manufacturer', 1, 'Piko', ebv_fold(trim('Piko')), 3, 1, 0);

-- Ein globaler Eintrag, der in dieser Sammlung nicht angeboten wird.
INSERT INTO catalog_hidden (entry_id, collection_id)
SELECT id, 1 FROM catalog_entries WHERE collection_id IS NULL AND value = 'Roco';
"#;

/// Datenstand 3 — die Kataloge haben die Hoheit.
///
/// Kein neues Schema, aber ein eigener Stand: von hier an legt der Nutzer Werte
/// **im Katalog** an und nicht mehr in der Werteliste. Genau dieser Eintrag ist
/// der, den es vorher nicht geben konnte.
const NUTZLAST_3: &str = r#"
INSERT INTO catalog_entries
    (field_name, collection_id, value, normalized, sort_order, active, is_system)
VALUES ('manufacturer', NULL, 'Fleischmann', ebv_fold(trim('Fleischmann')), 4, 1, 0);
"#;

/// Datenstand 4 — der Decoder am Datensatz.
const NUTZLAST_4: &str = r#"
UPDATE items SET
    decoder_manufacturer = 'ESU',
    decoder_type         = 'LokSound 5',
    decoder_cvs          = 'CV3=8, CV4=12, CV29=34'
WHERE id = 1;
"#;

/// Datenstand 5 — Betriebsstunden, am Modell und an der Wartung.
const NUTZLAST_5: &str = r#"
UPDATE items              SET operating_hours = 42.5 WHERE id = 1;
UPDATE maintenance_events SET operating_hours = 40.5 WHERE id = 1;
"#;

/// Datenstand 6 — die Inventur.
const NUTZLAST_6: &str = r#"
UPDATE items SET last_seen_at = '2026-01-15', presence = 'vorhanden' WHERE id = 1;
"#;

/// Datenstand 7 — woher der Wert stammt und wann er galt.
const NUTZLAST_7: &str = r#"
UPDATE items SET
    value_date      = '2025-11-30',
    value_source    = 'Koll-Katalog 2025',
    insurance_value = 520.5
WHERE id = 1;
"#;

/// Datenstand 8 — Kauf, Verkauf und der Stand dazwischen.
const NUTZLAST_8: &str = r#"
UPDATE items SET
    purchase_date = '1998-12-06',
    seller        = 'Modellbahn Schmitt',
    sale_date     = '2026-02-14',
    buyer         = 'Sammlerkreis Nord',
    sale_status   = 'reserviert'
WHERE id = 1;
"#;

/// Datenstand 9 — die Anlagen. Der Stand von 1.4.4 bis 1.4.6.
const NUTZLAST_9: &str = r#"
INSERT INTO layouts (id, collection_id, name, description, gauge, track_system)
VALUES (1, 1, 'Kellerbahn Ebene 1', 'Hauptstrecke mit Bw', 'H0', 'Roco Line mit Bettung');

INSERT INTO layout_items (id, layout_id, item_id, role, quantity, notes)
VALUES (1, 1, 1, 'verbaut', 12, 'im Bw abgestellt');
"#;

/// Datenstand 10 — die Kennzahlen eines Gleisstücks.
const NUTZLAST_10: &str = r#"
UPDATE items SET
    track_kind      = 'Bogen',
    track_length_mm = 188.5,
    track_radius_mm = 437.5,
    track_angle_deg = 30.5
WHERE id = 1;
"#;

/// Datenstand 11 — der Gleisplan. Der Stand von 1.5.0.
const NUTZLAST_11: &str = r#"
INSERT INTO track_segments
    (id, layout_id, item_id, kind, length_mm, radius_mm, angle_deg,
     x_mm, y_mm, heading_deg, label, position)
VALUES (1, 1, 1, 'Bogen', 188.5, 437.5, 30.5, 120.5, 40.5, 30.5, 'Einfahrt Bw', 0);
"#;

/// Datenstand 12 — das Gedächtnis des Gleisplans (#497).
///
/// Ein gemerkter Stand, der genau das Segment aus Stand 11 enthält: so steht in
/// der Musterzeile ein Text, den der Kern auch wirklich zurücklesen kann, und
/// nicht bloß eine geschweifte Klammer.
const NUTZLAST_12: &str = r#"
INSERT INTO plan_snapshots (id, layout_id, stack, step, plan_json, segments)
VALUES (
    1, 1, 'zurueck', 'leeren',
    '[{"kind":"bogen","length_mm":188.5,"radius_mm":437.5,"angle_deg":30.5,' ||
    '"x_mm":120.5,"y_mm":40.5,"heading_deg":30.5,"item_id":1,' ||
    '"label":"Einfahrt Bw","position":0}]',
    1
);
"#;

/// Datenstand 13 — was der Gleisplaner seit 1.6.0 kann (#593).
const NUTZLAST_13: &str = r#"
UPDATE track_segments
SET article = 'maerklin-c/24230', height_start_mm = 12.5, height_end_mm = 20.5
WHERE id = 1;

INSERT INTO plan_objects
    (id, layout_id, kind, x_mm, y_mm, width_mm, depth_mm, rotation_deg, label)
VALUES (1, 1, 'bahnsteig', 400.5, 90.5, 800.5, 60.5, 12.5, 'Bahnsteig 1');
"#;

// ---------------------------------------------------------------------------
// Der Abzug einer Datei
// ---------------------------------------------------------------------------

/// Tabelle → Spalten, Zeilenzahl und Musterzeile.
#[derive(Debug, Default)]
struct Abzug {
    spalten: BTreeMap<String, Vec<String>>,
    zeilen: BTreeMap<String, i64>,
    /// Die Zeile mit `id = 1`, Spalte für Spalte. Fehlt bei Tabellen ohne `id`.
    muster: BTreeMap<String, BTreeMap<String, Option<String>>>,
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-nutzlast-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Wie SQLite den Wert einer Zelle als Text sieht.
fn als_text(wert: rusqlite::types::ValueRef<'_>) -> Option<String> {
    use rusqlite::types::ValueRef;
    match wert {
        ValueRef::Null => None,
        ValueRef::Integer(zahl) => Some(zahl.to_string()),
        ValueRef::Real(zahl) => Some(zahl.to_string()),
        ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) => Some(format!("blob:{}", bytes.len())),
    }
}

fn abzug(datei: &Path) -> Abzug {
    let conn = Connection::open(datei).unwrap();
    let mut ergebnis = Abzug::default();

    let tabellen: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' \
                 AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };

    for tabelle in tabellen {
        let spalten: Vec<String> = {
            let mut stmt = conn
                .prepare(&format!("PRAGMA table_info(\"{tabelle}\")"))
                .unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };

        let anzahl: i64 = conn
            .query_row(&format!("SELECT count(*) FROM \"{tabelle}\""), [], |row| {
                row.get(0)
            })
            .unwrap();

        if spalten.iter().any(|name| name == "id") {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM \"{tabelle}\" WHERE id = 1"))
                .unwrap();
            let zeile = stmt
                .query_row([], |row| {
                    let mut werte = BTreeMap::new();
                    for (index, name) in spalten.iter().enumerate() {
                        werte.insert(name.clone(), als_text(row.get_ref(index)?));
                    }
                    Ok(werte)
                })
                .ok();
            if let Some(zeile) = zeile {
                ergebnis.muster.insert(tabelle.clone(), zeile);
            }
        }

        ergebnis.spalten.insert(tabelle.clone(), spalten);
        ergebnis.zeilen.insert(tabelle, anzahl);
    }

    ergebnis
}

/// Baut eine Datei, die über die Fassungen gewachsen ist: Stand für Stand
/// geöffnet, Stand für Stand gefüllt.
///
/// Der Umweg über die Stände ist der Punkt. Alles auf einmal in eine Datei zu
/// schreiben, die schon auf Stand 9 steht, hieße die Nutzlast mit dem heutigen
/// Schema zu schreiben — und genau das soll hier nicht passieren.
///
/// Der Sicherungsordner ist keine Zierde: seit #501 wird ein **vorhandener**
/// Bestand ohne ihn überhaupt nicht migriert (Z-7).
fn gewachsen_bis(datei: &Path, sicherungen: &Path, stand: usize) {
    let alle = migrations::all();
    for bis in 1..=stand {
        let db = Database::open_with(datei, &alle[..bis], Some(sicherungen))
            .unwrap_or_else(|e| panic!("Stand {bis} ließ sich nicht herstellen: {e}"));
        assert_eq!(db.schema_version(), alle[bis - 1].version);
        db.with_connection(|conn| conn.execute_batch(STUFEN[bis - 1].fuellen))
            .unwrap_or_else(|e| {
                panic!("Die Nutzlast für Stand {bis} ließ sich nicht schreiben: {e}")
            });
        db.close();
    }
}

// ---------------------------------------------------------------------------
// Die Tabelle bleibt vollständig
// ---------------------------------------------------------------------------

#[test]
fn die_nutzlast_kennt_jede_migration() {
    // Der Wächter über den Wächter. Kommt eine Migration dazu, ohne dass die
    // Nutzlast wächst, prüfte alles Folgende einen Stand weniger — und niemand
    // sähe es, weil alle Tests weiter grün wären.
    let alle = migrations::all();
    assert_eq!(
        STUFEN.len(),
        alle.len(),
        "Es gibt {} Migrationen, aber {} Zeilen in der Nutzlasttabelle.\n\
         Jede Migration braucht eine Zeile: die Nutzlast ihres Standes und das, \
         was ihr Rückweg kostet.",
        alle.len(),
        STUFEN.len()
    );

    for (stufe, migration) in STUFEN.iter().zip(alle) {
        assert_eq!(
            stufe.stand, migration.version,
            "Die Nutzlasttabelle ist gegen die Migrationen verrutscht"
        );
    }
}

#[test]
fn jede_migration_ab_zwei_sagt_was_ihr_rueckweg_kostet() {
    // „Die drei Spalten fallen weg" stand bis hierher als Prosa an der
    // Konstanten. Ein Satz, der nicht geprüft wird, stimmt irgendwann nur noch
    // ungefähr.
    for stufe in STUFEN.iter().filter(|s| s.stand > 1) {
        assert!(
            !stufe.rueckweg.kosten.is_empty(),
            "Migration {} sagt nicht, was ihr Rückweg kostet",
            stufe.stand
        );
        assert!(
            !stufe.rueckweg.tabellen.is_empty()
                || !stufe.rueckweg.spalten.is_empty()
                || !stufe.rueckweg.umschreibt.is_empty(),
            "Migration {} behauptet, ihr Rückweg koste nichts und schreibe nichts um. \
             Dann hätte der Hinweg nichts getan.",
            stufe.stand
        );
    }
}

// ---------------------------------------------------------------------------
// Der Hinweg, von jedem Stand aus, mit Inhalt
// ---------------------------------------------------------------------------

#[test]
fn jeder_altbestand_wandert_vollstaendig_von_jedem_stand_aus() {
    let alle = migrations::all();

    // Jeder Stand, den es beim Nutzer geben kann — bis zum vorletzten. Vom
    // letzten aus gibt es nichts mehr zu wandern.
    for start in 1..alle.len() {
        let dir = temp_dir(&format!("ab-{start}"));
        let datei = dir.join("eisenbahnverwaltung.db");
        // Zwei Ordner: was beim Heranwachsen anfällt, gehört nicht in die
        // Zählung darunter — dort geht es um die Sicherung vor **dieser**
        // Aktualisierung.
        let vorlauf = dir.join("vorlauf");
        let sicherungen = dir.join("backups");

        gewachsen_bis(&datei, &vorlauf, start);
        let vorher = abzug(&datei);

        // Und jetzt der erste Start mit der Fassung von heute.
        let db = Database::open_with(&datei, alle, Some(&sicherungen))
            .unwrap_or_else(|e| panic!("Von Stand {start} aus scheitert die Aktualisierung: {e}"));
        assert_eq!(db.schema_version(), migrations::latest_version());
        db.close();

        let nachher = abzug(&datei);

        // Was die gelaufenen Migrationen am Bestand ändern **dürfen**.
        let erlaubt: BTreeSet<&str> = STUFEN
            .iter()
            .filter(|stufe| usize::try_from(stufe.stand).unwrap() > start)
            .flat_map(|stufe| stufe.hinweg_aendert.iter().copied())
            .collect();

        for (tabelle, spalten) in &vorher.spalten {
            let jetzt = nachher.spalten.get(tabelle).unwrap_or_else(|| {
                panic!("Von Stand {start} aus verschwindet die Tabelle „{tabelle}“")
            });
            for spalte in spalten {
                assert!(
                    jetzt.contains(spalte),
                    "Von Stand {start} aus verschwindet „{tabelle}.{spalte}“"
                );
            }

            let vorher_zeilen = vorher.zeilen[tabelle];
            let nachher_zeilen = nachher.zeilen[tabelle];
            if !erlaubt.contains(tabelle.as_str()) {
                assert_eq!(
                    nachher_zeilen, vorher_zeilen,
                    "Von Stand {start} aus ändert sich die Zeilenzahl von „{tabelle}“ \
                     von {vorher_zeilen} auf {nachher_zeilen}, ohne dass eine \
                     Migration das ankündigt"
                );
            }
        }

        // Neue Tabellen kommen leer zur Welt — es sei denn, ihre Migration sagt
        // ausdrücklich, dass sie etwas übernimmt.
        for (tabelle, anzahl) in &nachher.zeilen {
            if vorher.spalten.contains_key(tabelle) || erlaubt.contains(tabelle.as_str()) {
                continue;
            }
            assert_eq!(
                *anzahl, 0,
                "Von Stand {start} aus füllt eine Migration die neue Tabelle \
                 „{tabelle}“ mit {anzahl} Zeilen, ohne es anzukündigen"
            );
        }

        // Und die Musterzeile jeder Tabelle: alte Spalten wertgleich, neue leer.
        for (tabelle, vorher_zeile) in &vorher.muster {
            let nachher_zeile = nachher.muster.get(tabelle).unwrap_or_else(|| {
                panic!("Von Stand {start} aus verliert „{tabelle}“ ihre Zeile mit id = 1")
            });
            for (spalte, wert) in vorher_zeile {
                assert_eq!(
                    nachher_zeile.get(spalte),
                    Some(wert),
                    "Von Stand {start} aus ändert sich „{tabelle}.{spalte}“"
                );
            }
            for (spalte, wert) in nachher_zeile {
                if vorher_zeile.contains_key(spalte) {
                    continue;
                }
                // Height 0 is not a claim about the layout. It is the level all
                // heights are measured from, and a flat plan lies on it.
                if tabelle == "track_segments"
                    && ["height_start_mm", "height_end_mm"].contains(&spalte.as_str())
                {
                    assert_eq!(wert.as_deref(), Some("0"));
                    continue;
                }
                assert_eq!(
                    wert.as_deref(),
                    None,
                    "Von Stand {start} aus füllt eine Migration die neue Spalte \
                     „{tabelle}.{spalte}“ — sie erfindet einen Wert, den nie \
                     jemand eingetragen hat"
                );
            }
        }

        // Das ausdrückliche Nachzählen: eine Sammlung, ein Datensatz, ein Zug,
        // ein Wartungseintrag — von jedem Stand aus dieselben.
        for (tabelle, soll) in [
            ("collections", 1),
            ("items", 1),
            ("trains", 1),
            ("train_items", 1),
            ("maintenance_events", 1),
            ("spare_parts", 1),
            ("item_images", 1),
            ("item_documents", 1),
        ] {
            assert_eq!(
                nachher.zeilen.get(tabelle),
                Some(&soll),
                "Von Stand {start} aus stehen nach der Aktualisierung nicht mehr \
                 {soll} Zeilen in „{tabelle}“"
            );
        }

        // Z-7: nie ohne Weg zurück. Die Sicherung vor der Migration muss da sein.
        let gesichert = std::fs::read_dir(&sicherungen)
            .map(|eintraege| eintraege.count())
            .unwrap_or(0);
        assert!(
            gesichert > 0,
            "Von Stand {start} aus wurde ohne Sicherung migriert"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn der_wert_aus_der_werteliste_kommt_im_katalog_an() {
    // Der eine Fall, den ein Abzug nicht sieht: Migration 2 und 3 bewegen einen
    // Wert von einer Tabelle in eine andere. „Zeilenzahl unverändert" wäre hier
    // die falsche Prüfung — gefragt ist, ob **derselbe Wert** drüben ankommt.
    let dir = temp_dir("wanderung");
    let datei = dir.join("eisenbahnverwaltung.db");

    gewachsen_bis(&datei, &dir.join("backups"), 1);
    let db = Database::open(&datei).unwrap();

    let (im_katalog, in_der_liste): (i64, i64) = db
        .with_connection(|conn| {
            let katalog = conn.query_row(
                "SELECT count(*) FROM catalog_entries \
                 WHERE field_name = 'manufacturer' AND collection_id IS NULL AND value = 'Roco'",
                [],
                |row| row.get(0),
            )?;
            let liste = conn.query_row(
                "SELECT count(*) FROM value_lists WHERE list_name = 'manufacturers'",
                [],
                |row| row.get(0),
            )?;
            Ok((katalog, liste))
        })
        .unwrap();
    db.close();

    assert_eq!(
        im_katalog, 1,
        "„Roco“ stand in der Werteliste und ist im Katalog nicht angekommen"
    );
    assert_eq!(
        in_der_liste, 0,
        "Migration 3 hat die Herstellerliste stehen lassen — dann gibt es die \
         Auskunft zweimal, und docs/Architektur.md § 2 gilt nicht mehr"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn die_nutzlast_laesst_kein_feld_des_heutigen_schemas_leer() {
    // Der Wächter, der die Nutzlast mit dem Schema wachsen lässt. Eine neue
    // Spalte oder eine neue Tabelle, für die niemand eine Nutzlast schreibt,
    // wäre ein Loch mitten im Beweis — und eines, das man ihm nicht ansieht.
    let dir = temp_dir("vollstaendig");
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");
    gewachsen_bis(&datei, &sicherungen, STUFEN.len());

    // Und dann noch einmal mit **allen** Migrationen. Solange die Tabelle
    // vollständig ist, ist das ein Leerlauf. Fehlt einer Migration ihre Zeile,
    // legt sie hier eine Tabelle oder eine Spalte an, die niemand füllt — und
    // genau das findet der Test darunter.
    Database::open_with(&datei, migrations::all(), Some(&sicherungen))
        .expect("Die Datei muss sich auf den heutigen Stand bringen lassen")
        .close();

    let stand = abzug(&datei);
    let erlaubt: BTreeSet<(&str, &str)> = LEER_ERLAUBT.iter().copied().collect();

    for (tabelle, anzahl) in &stand.zeilen {
        assert!(
            *anzahl > 0,
            "Die Tabelle „{tabelle}“ bleibt leer. Ohne Nutzlast beweist keine \
             Migration über sie irgendetwas."
        );
    }

    for (tabelle, zeile) in &stand.muster {
        for (spalte, wert) in zeile {
            if erlaubt.contains(&(tabelle.as_str(), spalte.as_str())) {
                continue;
            }
            assert!(
                wert.is_some(),
                "„{tabelle}.{spalte}“ ist in der Nutzlast leer.\n\
                 Entweder die Nutzlast des Standes wächst um dieses Feld, oder \
                 das Feld gehört mit Begründung in LEER_ERLAUBT."
            );
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Der Rückweg, auf einer gefüllten Datei und mit Fremdschlüsseln
// ---------------------------------------------------------------------------

/// Führt einen Rückweg aus wie den Hinweg: Fremdschlüssel an, eine Transaktion,
/// Schema und Datenstand gemeinsam.
///
/// `foreign_keys` **vor** `BEGIN`: innerhalb einer Transaktion ist das Pragma
/// wirkungslos, und der Rückweg liefe dann wieder ohne die Prüfung, um die es
/// hier geht.
fn zurueck(datei: &Path, migration: &migrations::Migration) {
    let conn = Connection::open(datei).unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    eisenbahn_core::db::register_fold_function(&conn).unwrap();

    let an: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(an, 1, "Die Fremdschlüsselprüfung ist aus");

    let down = migration
        .down_sql
        .unwrap_or_else(|| panic!("Migration {} hat keinen Rückweg", migration.version));
    conn.execute_batch(&format!(
        "BEGIN; {} PRAGMA user_version = {}; COMMIT;",
        down,
        migration.version - 1
    ))
    .unwrap_or_else(|e| {
        panic!(
            "Rückweg von {} scheitert auf einer gefüllten Datenbank: {e}",
            migration.version
        )
    });
}

fn datenstand(datei: &Path) -> u32 {
    let conn = Connection::open(datei).unwrap();
    let stand: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    u32::try_from(stand).unwrap()
}

#[test]
fn jeder_rueckweg_laeuft_auf_einer_gefuellten_datenbank_und_kostet_genau_das_angesagte() {
    // Bis hierher lief `back_and_forth_ends_at_the_same_schema` auf einer
    // **leeren** Datei und ohne Fremdschlüssel. Der Kommentar in
    // `migration_kataloge.rs` benennt die Falle selbst: „sonst prüft er nur, ob
    // `DROP TABLE` auf leeren Tabellen läuft".
    let dir = temp_dir("rueckweg");
    let datei = dir.join("eisenbahnverwaltung.db");
    gewachsen_bis(&datei, &dir.join("backups"), STUFEN.len());

    let alle = migrations::all();
    for stufe in STUFEN.iter().rev().filter(|s| s.stand > 1) {
        let migration = alle
            .iter()
            .find(|m| m.version == stufe.stand)
            .expect("Die Tabelle ist gegen die Migrationen geprüft");
        let vorher = abzug(&datei);

        // Was gleich wegfällt, muss vorher Inhalt getragen haben — sonst
        // beweist der Rückweg nichts über den Verlust, den er kostet.
        for (tabelle, spalte) in stufe.rueckweg.spalten {
            let wert = vorher
                .muster
                .get(*tabelle)
                .and_then(|zeile| zeile.get(*spalte))
                .unwrap_or_else(|| {
                    panic!(
                        "„{tabelle}.{spalte}“ gibt es vor dem Rückweg von {} nicht",
                        stufe.stand
                    )
                });
            assert!(
                wert.is_some(),
                "„{tabelle}.{spalte}“ steht leer da — dann prüft der Rückweg von {} \
                 nur, ob `DROP COLUMN` auf leeren Spalten läuft",
                stufe.stand
            );
        }
        for tabelle in stufe.rueckweg.tabellen {
            let anzahl = vorher.zeilen.get(*tabelle).copied().unwrap_or(0);
            assert!(
                anzahl > 0,
                "„{tabelle}“ ist vor dem Rückweg von {} leer — dann prüft er nur, \
                 ob `DROP TABLE` auf leeren Tabellen läuft",
                stufe.stand
            );
        }

        zurueck(&datei, migration);

        assert_eq!(
            datenstand(&datei),
            stufe.stand - 1,
            "Der Datenstand geht beim Rückweg von {} nicht mit zurück",
            stufe.stand
        );

        let nachher = abzug(&datei);

        // Genau das Angesagte ist fort — nicht mehr und nicht weniger.
        let tabellen_fort: BTreeSet<&str> = vorher
            .spalten
            .keys()
            .filter(|name| !nachher.spalten.contains_key(*name))
            .map(String::as_str)
            .collect();
        let tabellen_angesagt: BTreeSet<&str> = stufe.rueckweg.tabellen.iter().copied().collect();
        assert_eq!(
            tabellen_fort, tabellen_angesagt,
            "Der Rückweg von {} sagt zu: {}.\n\
             Fort sind aber diese Tabellen: {tabellen_fort:?}",
            stufe.stand, stufe.rueckweg.kosten
        );

        let mut spalten_fort: BTreeSet<(&str, &str)> = BTreeSet::new();
        for (tabelle, spalten) in &vorher.spalten {
            let Some(jetzt) = nachher.spalten.get(tabelle) else {
                continue; // Die ganze Tabelle ist fort, oben schon gezählt.
            };
            for spalte in spalten {
                if !jetzt.contains(spalte) {
                    spalten_fort.insert((tabelle.as_str(), spalte.as_str()));
                }
            }
        }
        let spalten_angesagt: BTreeSet<(&str, &str)> =
            stufe.rueckweg.spalten.iter().copied().collect();
        assert_eq!(
            spalten_fort, spalten_angesagt,
            "Der Rückweg von {} sagt zu: {}.\n\
             Fort sind aber diese Spalten: {spalten_fort:?}",
            stufe.stand, stufe.rueckweg.kosten
        );

        // Und was bleibt, bleibt vollständig.
        let umschreibt: BTreeSet<&str> = stufe.rueckweg.umschreibt.iter().copied().collect();
        for (tabelle, anzahl) in &vorher.zeilen {
            if tabellen_angesagt.contains(tabelle.as_str()) || umschreibt.contains(tabelle.as_str())
            {
                continue;
            }
            assert_eq!(
                nachher.zeilen.get(tabelle),
                Some(anzahl),
                "Der Rückweg von {} ändert die Zeilenzahl von „{tabelle}“, ohne \
                 es anzusagen. Er kostet: {}",
                stufe.stand,
                stufe.rueckweg.kosten
            );
        }

        for (tabelle, vorher_zeile) in &vorher.muster {
            if tabellen_angesagt.contains(tabelle.as_str()) {
                continue;
            }
            let nachher_zeile = nachher.muster.get(tabelle).unwrap_or_else(|| {
                panic!(
                    "Der Rückweg von {} verliert die Zeile mit id = 1 aus „{tabelle}“",
                    stufe.stand
                )
            });
            for (spalte, wert) in vorher_zeile {
                if spalten_angesagt.contains(&(tabelle.as_str(), spalte.as_str())) {
                    continue;
                }
                assert_eq!(
                    nachher_zeile.get(spalte),
                    Some(wert),
                    "Der Rückweg von {} ändert „{tabelle}.{spalte}“, ohne es anzusagen",
                    stufe.stand
                );
            }
        }
    }

    // Ganz unten angekommen: der Bestand von 1.3.4 steht unversehrt da.
    assert_eq!(datenstand(&datei), 1);
    let unten = abzug(&datei);
    let item = unten
        .muster
        .get("items")
        .expect("Der Datensatz muss den ganzen Weg zurück überstanden haben");
    assert_eq!(item.get("name"), Some(&Some("BR 01 1102".to_owned())));
    assert_eq!(
        item.get("inventory_number"),
        Some(&Some("EBV-00001".to_owned()))
    );
    assert_eq!(item.get("purchase_price"), Some(&Some("249.5".to_owned())));
    for tabelle in [
        "collections",
        "items",
        "trains",
        "train_items",
        "maintenance_events",
    ] {
        assert_eq!(
            unten.zeilen.get(tabelle),
            Some(&1),
            "Nach dem ganzen Weg zurück fehlt der Bestand in „{tabelle}“"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
