//! Die beiden Feldnamenlisten laufen nicht auseinander (#507).
//!
//! Zwei Stellen zählen die Felder eines Datensatzes auf, und sie meinen
//! dieselben: `catalog.rs` teilt jede **Textspalte** in katalogfähig, Fließtext,
//! Bezeichner oder verwaltet ein; `import_export.rs` sagt, welche Felder ein
//! Import beschreiben und ein Export mitnehmen darf.
//!
//! Genau dort ist schon einmal etwas auseinandergelaufen. Mit 1.4.3 kamen
//! vierzehn Felder dazu, und keines stand in `IMPORTABLE_FIELDS` (#333): der
//! Export ließ Decoder, Inventur, Handel und Bewertung still liegen, und wer
//! ihn für eine Sicherung hielt, hatte keine. Der Kommentar an der Liste
//! erzählt das seither — erzählt es aber nur.
//!
//! # Warum die Datenbank den Ausschlag gibt und nicht die andere Liste
//!
//! Die beiden Listen unmittelbar gegeneinander zu halten ginge nicht auf, und
//! zwar aus einem sachlichen Grund: `import_export.rs` führt **auch Zahlen** —
//! `year_built`, `length_mm`, `operating_hours`, die Preise, die
//! Gleiskennzahlen. In `catalog.rs` haben sie nichts zu suchen, denn dort geht
//! es um die Frage, ob ein Feld eine Auswahlliste bekommen kann, und die stellt
//! sich bei einer Zahl nicht. Eine Ausnahmeliste, die das von Hand nachhält,
//! wäre die dritte Liste neben zweien, die schon auseinanderliefen.
//!
//! Deshalb ist hier die Spaltenliste von `items` der Schiedsrichter. Sie ist
//! die einzige Stelle, an der ein Feld wirklich entsteht, und sie weiß von
//! selbst, was Text ist und was eine Zahl. Eine neue Spalte macht diese Datei
//! rot, bis jemand beide Listen bedacht hat — und das ist der Punkt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeSet;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::catalog::{
    CATALOGABLE_FIELDS, FREE_TEXT_FIELDS, IDENTIFIER_FIELDS, MANAGED_FIELDS,
};
use eisenbahn_core::services::import_export::IMPORTABLE_FIELDS;

/// Was der Datensatz selbst ist und keinem Feld entspricht.
///
/// `id` und `collection_id` gehören der Datenbank, nicht dem Nutzer. Sie
/// stehen in keiner der beiden Listen und sollen es nicht.
const STRUKTUR: &[&str] = &["id", "collection_id"];

struct Aufbau {
    db: Database,
    dir: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau() -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-feldnamen-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Database::open(&dir.join("test.db")).unwrap();
    Aufbau { db, dir }
}

/// Die Spalten von `items`, jede mit ihrem Typ.
fn spalten() -> Vec<(String, String)> {
    let a = aufbau();
    a.db.with_connection(|conn| {
        let mut stmt = conn.prepare("SELECT name, type FROM pragma_table_info('items')")?;
        let zeilen = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(zeilen)
    })
    .unwrap()
}

fn menge(namen: &[&str]) -> BTreeSet<String> {
    namen.iter().map(|name| (*name).to_owned()).collect()
}

/// Was `catalog.rs` als Feld des Nutzers kennt — die drei Listen ohne die
/// verwalteten Spalten.
fn eingeteilt() -> BTreeSet<String> {
    CATALOGABLE_FIELDS
        .iter()
        .chain(FREE_TEXT_FIELDS)
        .chain(IDENTIFIER_FIELDS)
        .map(|name| (*name).to_owned())
        .collect()
}

/// Jedes Textfeld, das `catalog.rs` einteilt, steht in `IMPORTABLE_FIELDS` —
/// und umgekehrt.
///
/// Das ist der Vergleich, den es bisher nicht gab. Beide Listen hingen an der
/// Datenbank beziehungsweise an der Serialisierung, aber keine an der anderen.
#[test]
fn die_beiden_listen_meinen_dieselben_textfelder() {
    let text: BTreeSet<String> = spalten()
        .into_iter()
        .filter(|(_, typ)| typ == "TEXT")
        .map(|(name, _)| name)
        .collect();

    // Ohne diese Schranke wäre alles darunter grün, sobald die Abfrage ins
    // Leere greift: eine leere Menge deckt sich mit jeder anderen leeren.
    assert!(
        text.len() > 40 && text.contains("manufacturer"),
        "Aus `items` kamen nur {} Textspalten ({:?}). Vermutlich greift diese \
         Abfrage ins Leere.",
        text.len(),
        text
    );

    let importierbarer_text: BTreeSet<String> = menge(IMPORTABLE_FIELDS)
        .into_iter()
        .filter(|name| text.contains(name))
        .collect();

    assert_eq!(
        eingeteilt(),
        importierbarer_text,
        "\n`catalog.rs` und `import_export.rs` meinen nicht mehr dieselben Textfelder.\n\
         Nur in catalog.rs: {:?}\n\
         Nur in import_export.rs: {:?}\n\
         Genau so lief es bei #333 auseinander: der Export ließ vierzehn Felder \
         liegen, und niemand merkte es, weil beide Listen für sich stimmig aussahen.",
        eingeteilt()
            .difference(&importierbarer_text)
            .collect::<Vec<_>>(),
        importierbarer_text
            .difference(&eingeteilt())
            .collect::<Vec<_>>()
    );
}

/// Was der Nutzer nicht schreibt, lässt sich auch nicht importieren.
///
/// `area`, `deleted_at`, `created_at`, `updated_at` führt die Anwendung selbst.
/// Ein Import, der sie beschriebe, könnte einen Datensatz in den Papierkorb
/// legen oder sein Änderungsdatum fälschen — über eine Tabellenspalte, die
/// harmlos aussieht.
#[test]
fn verwaltete_felder_lassen_sich_nicht_importieren() {
    let verwaltet = menge(MANAGED_FIELDS);
    let importierbar = menge(IMPORTABLE_FIELDS);

    let durchgerutscht: Vec<&String> = verwaltet.intersection(&importierbar).collect();

    assert!(
        durchgerutscht.is_empty(),
        "Diese Felder führt die Anwendung selbst, stehen aber in IMPORTABLE_FIELDS: \
         {durchgerutscht:?}"
    );
}

/// Und jede Spalte ist genau einmal untergebracht.
///
/// Die Gegenrichtung zu allem darüber: `IMPORTABLE_FIELDS` wurde bisher nur
/// darauf geprüft, dass **kein Feld fehlt**. Ein Name, den es als Spalte nicht
/// gibt — ein Tippfehler, ein umbenanntes Feld —, fiel keinem Wächter auf. Er
/// wäre auch nicht harmlos: der Export schriebe eine leere Spalte, und der
/// Import böte sie zur Zuordnung an.
#[test]
fn jede_spalte_ist_importierbar_oder_ausdruecklich_keine() {
    let spalten: BTreeSet<String> = spalten().into_iter().map(|(name, _)| name).collect();
    let ausgenommen: BTreeSet<String> = menge(STRUKTUR)
        .union(&menge(MANAGED_FIELDS))
        .cloned()
        .collect();

    let erwartet: BTreeSet<String> = spalten.difference(&ausgenommen).cloned().collect();

    assert_eq!(
        erwartet,
        menge(IMPORTABLE_FIELDS),
        "\n`IMPORTABLE_FIELDS` deckt sich nicht mit den Spalten von `items`.\n\
         Spalte da, Eintrag fehlt: {:?}\n\
         Eintrag da, Spalte fehlt: {:?}",
        erwartet
            .difference(&menge(IMPORTABLE_FIELDS))
            .collect::<Vec<_>>(),
        menge(IMPORTABLE_FIELDS)
            .difference(&erwartet)
            .collect::<Vec<_>>()
    );
}
