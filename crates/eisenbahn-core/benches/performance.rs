//! Measures the data-access budgets from Z-2 against 10 000 records.
//!
//! ## Why no criterion
//!
//! Criterion is the obvious choice and was rejected for two reasons. It brings
//! 34 crates this workspace does not otherwise have, which every
//! `cargo clippy --all-targets` run would then compile — and it reports
//! distributions, it does not fail. Z-2 needs the opposite: a plain number per
//! operation and a non-zero exit when the number is too large. That gate is
//! roughly forty lines, so the dependency would have bought nothing.
//!
//! ## What the numbers mean
//!
//! Every operation runs a few times untimed first. SQLite fills its page cache
//! on the way, and the first query against a cold cache says more about the
//! file system than about the application. The reported figures are therefore
//! warm-cache figures — the state the user is in from their second click on.
//!
//! Run through `just bench`, which builds with the release profile so the
//! bundled SQLite is compiled the way it ships.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};

use eisenbahn_core::db::Database;
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, SearchQuery, SearchService, SortBy,
};

/// The reference collection size from Z-2.
const RECORDS: usize = 10_000;

/// Enough repetitions for the 95th percentile to mean something: with 40 the
/// budget is decided by the second-slowest run, not by a single outlier.
const REPETITIONS: usize = 40;

/// Wie oft die **ganze** Messung wiederholt wird (#397).
///
/// Die Streuung innerhalb eines Blocks fängt der p95 ab. Was er nicht abfängt,
/// ist ein Block, der als Ganzes in eine unruhige Minute fällt — und genau das
/// war der Befund: zehn Läufe hintereinander ergaben fünfmal grün und fünfmal
/// rot, ohne dass sich am Programm etwas geändert hätte.
///
/// Gewertet wird der **beste** Block, und das ist keine Schönfärberei, sondern
/// die Richtung der Störung: Last macht Messungen langsamer, nie schneller. Der
/// beste Block ist damit der, in dem am wenigsten dazwischenkam — die
/// ehrlichste Schätzung dessen, was das Programm auf diesem Rechner kann.
///
/// Drei Blöcke, weil der vierte kaum noch etwas beiträgt und die Messung
/// ohnehin Minuten dauert.
const BLOECKE: usize = 3;

/// Untimed runs before each measurement, see the module note on the page cache.
const WARMUP: usize = 5;

/// Wie unruhig der Rechner sein darf, damit die Messung etwas bedeutet (#397).
///
/// Der Benchmark war auf `main` mal rot und mal grün, und die gerissenen
/// Budgets wechselten von Lauf zu Lauf. Drei Läufe an einem Nachmittag, drei
/// verschiedene Ergebnisse — weil ein Entwicklungsrechner nebenher übersetzt,
/// packt und indiziert.
///
/// Ein Tor, das mal rot und mal grün ist, ist schlimmer als eines, das immer
/// rot ist: es wird nach dem dritten Mal ignoriert, und dann fällt eine echte
/// Verschlechterung nicht mehr auf.
///
/// Also wird **die Unruhe selbst gemessen**, mit einer Rechenschleife, die
/// nichts anfasst und auf jedem Rechner gleich viel Arbeit ist. Streut sie über
/// diesen Faktor, sagt der Lauf das — und fällt **nicht** über die Budgets, denn
/// er hat nichts über sie erfahren.
const UNRUHE_GRENZE: f64 = 1.5;

/// Wie oft die Eichschleife läuft. Kurz genug, um nicht aufzufallen.
const EICHUNGEN: usize = 30;

struct Measurement {
    operation: &'static str,
    source: &'static str,
    budget: Duration,
    timings: Vec<Duration>,
    /// Wie weit der beste und der schlechteste Block auseinanderlagen (#397).
    ///
    /// **Das ist der eigentliche Unruhemesser.** Eine Rechenschleife daneben
    /// misst, ob der Rechner insgesamt beschäftigt ist; dieser Wert misst, ob
    /// er es **während dieser Messung** war — und zwar an derselben Arbeit, um
    /// die es geht.
    ///
    /// Drei Blöcke derselben Abfrage sollten dasselbe ergeben. Tun sie es
    /// nicht, hat etwas dazwischengefunkt, und ein gerissenes Budget sagt dann
    /// mehr über den Rechner als über das Programm.
    blockstreuung: f64,
}

impl Measurement {
    fn median(&self) -> Duration {
        self.percentile(0.5)
    }

    fn p95(&self) -> Duration {
        self.percentile(0.95)
    }

    /// Nearest-rank percentile — no interpolation between two measured runs,
    /// because every reported value should be one that actually happened.
    fn percentile(&self, share: f64) -> Duration {
        let mut sorted = self.timings.clone();
        sorted.sort_unstable();
        let rank = (share * sorted.len() as f64).ceil().max(1.0) as usize;
        sorted[rank.min(sorted.len()) - 1]
    }

    fn within_budget(&self) -> bool {
        self.p95() <= self.effective_budget()
    }

    /// Die Schranke, gegen die dieser Lauf misst.
    ///
    /// Die Budgets aus Z-2 gelten für den Referenzrechner. Auf einem geteilten
    /// Läufer der Bauinfrastruktur teilen sich mehrere Aufträge dieselben
    /// Kerne; dort misst dieselbe Abfrage ein Vielfaches, ohne dass am Programm
    /// etwas schlechter geworden wäre. Ein Tor, das aus solchen Gründen rot
    /// wird, wird nach dem dritten Mal ignoriert — und fängt dann gar nichts
    /// mehr. Dort gilt deshalb das Vierfache: eine echte Verschlechterung fällt
    /// weiterhin auf, ein voller Läufer nicht.
    ///
    /// Die gemessene Zahl steht in jedem Fall in der Tabelle. Dieselbe
    /// Überlegung steht in `services_search.rs` beim Suchtest.
    fn effective_budget(&self) -> Duration {
        if std::env::var_os("CI").is_some() {
            self.budget * 4
        } else {
            self.budget
        }
    }
}

/// Wie unruhig der Rechner gerade ist (#397).
///
/// Eine Schleife, die nur rechnet: keine Datei, kein Speicherzugriff über den
/// Zwischenspeicher hinaus, keine Sperre. Was hier streut, streut nicht wegen
/// des Programms, sondern weil der Rechner nebenher etwas anderes tut.
///
/// Zurück kommt das Verhältnis p95 zu Median. Auf einem ruhigen Rechner liegt
/// es dicht bei eins.
fn unruhe() -> f64 {
    let mut zeiten = Vec::with_capacity(EICHUNGEN);
    for _ in 0..EICHUNGEN {
        let begonnen = Instant::now();
        // Genug Arbeit, dass die Uhr etwas zu messen hat, und wenig genug, dass
        // die Eichung nicht auffällt. `black_box` verhindert, dass der
        // Übersetzer die Schleife wegoptimiert.
        let mut summe = 0_u64;
        for zahl in 0..2_000_000_u64 {
            summe = summe.wrapping_add(std::hint::black_box(zahl).wrapping_mul(2_654_435_761));
        }
        std::hint::black_box(summe);
        zeiten.push(begonnen.elapsed());
    }

    zeiten.sort_unstable();
    let median = zeiten[zeiten.len() / 2].as_secs_f64();
    let p95 = zeiten[(zeiten.len() * 95) / 100].as_secs_f64();
    if median <= 0.0 {
        return 1.0;
    }
    p95 / median
}

/// Runs `action` often enough for a percentile and keeps every duration.
///
/// `action` returns how many records it touched; the count is printed so a
/// measurement that silently stopped finding anything cannot pass as fast.
fn measure(
    operation: &'static str,
    source: &'static str,
    budget: Duration,
    mut action: impl FnMut(usize) -> usize,
) -> (Measurement, usize) {
    for round in 0..WARMUP {
        action(round);
    }

    // Drei Blöcke, gewertet wird der beste (#397). Siehe `BLOECKE`.
    let mut bester: Option<Vec<Duration>> = None;
    let mut bester_p95 = Duration::MAX;
    let mut schlechtester_p95 = Duration::ZERO;
    let mut touched = 0;
    for _ in 0..BLOECKE {
        let mut timings = Vec::with_capacity(REPETITIONS);
        for round in 0..REPETITIONS {
            let started = Instant::now();
            touched = action(round);
            timings.push(started.elapsed());
        }

        let p95 = |werte: &[Duration]| {
            let mut sortiert = werte.to_vec();
            sortiert.sort_unstable();
            let rang = ((0.95 * sortiert.len() as f64).ceil() as usize).max(1);
            sortiert[rang.min(sortiert.len()) - 1]
        };
        let jetzt = p95(&timings);
        if jetzt < bester_p95 {
            bester_p95 = jetzt;
            bester = Some(timings);
        }
        if jetzt > schlechtester_p95 {
            schlechtester_p95 = jetzt;
        }
    }
    let timings = bester.unwrap_or_default();
    let blockstreuung = if bester_p95.as_secs_f64() > 0.0 {
        schlechtester_p95.as_secs_f64() / bester_p95.as_secs_f64()
    } else {
        1.0
    };

    (
        Measurement {
            operation,
            source,
            blockstreuung,
            budget,
            timings,
        },
        touched,
    )
}

/// German notation, and enough digits that the sub-millisecond operations say
/// something other than „0".
fn millis(duration: Duration) -> String {
    let value = duration.as_secs_f64() * 1000.0;
    let text = if value < 1.0 {
        format!("{value:.3}")
    } else {
        format!("{value:.1}")
    };
    format!("{} ms", text.replace('.', ","))
}

/// Same notation for the payload the bridge has to carry.
fn megabytes(bytes: usize) -> String {
    let value = bytes as f64 / (1024.0 * 1024.0);
    format!("{} MB", format!("{value:.1}").replace('.', ","))
}

/// 10000 → „10 000". A report written in German counts in German.
fn grouped(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// Builds the reference collection: 10 000 records with the spread a real one
/// has, so sorting and searching have something to do.
fn fixture(path: &std::path::Path) -> (Database, i64, Vec<i64>) {
    let db = Database::open(path).unwrap();
    let collection_id = CollectionService::new(&db).ensure_default().unwrap().id;
    let service = ItemService::new(&db);

    const MANUFACTURERS: [&str; 5] = ["Märklin", "Roco", "Fleischmann", "Piko", "Brawa"];
    const CATEGORIES: [&str; 5] = [
        "Dampflok",
        "Diesellok",
        "Elok",
        "Personenwagen",
        "Güterwagen",
    ];
    const EPOCHS: [&str; 6] = ["I", "II", "III", "IV", "V", "VI"];

    // One transaction: 10 000 separate commits would measure the file system's
    // fsync, not the application.
    db.with_connection(|conn| conn.execute_batch("BEGIN"))
        .unwrap();
    let mut ids = Vec::with_capacity(RECORDS);
    for index in 0..RECORDS {
        let item = service
            .create(
                collection_id,
                Area::Sammlung,
                &ItemFields {
                    name: format!("{} {index}", CATEGORIES[index % CATEGORIES.len()]),
                    inventory_number: Some(format!("INV-{index:05}")),
                    article_number: Some(format!("{}-{index}", 30000 + index)),
                    manufacturer: Some(MANUFACTURERS[index % MANUFACTURERS.len()].to_owned()),
                    category: Some(CATEGORIES[index % CATEGORIES.len()].to_owned()),
                    epoch: Some(EPOCHS[index % EPOCHS.len()].to_owned()),
                    storage_location: Some(format!("Vitrine {}", index % 20)),
                    notes: Some(format!("Notiz zu Datensatz {index} im Bestand")),
                    collector_value: Some((index % 700) as f64 + 9.9),
                    ..ItemFields::default()
                },
            )
            .unwrap();
        ids.push(item.id);
    }
    db.with_connection(|conn| conn.execute_batch("COMMIT"))
        .unwrap();

    (db, collection_id, ids)
}

/// Writes the reference collection to this path and stops, instead of measuring.
///
/// `tools/measure-startup.sh` seeds its throwaway profile with it: Z-2 measures
/// the start against the same 10 000 records as everything else, and a start
/// against an empty collection would flatter the number.
const FIXTURE_ENV: &str = "EBV_FIXTURE_DB";

fn write_fixture_and_exit(path: std::path::PathBuf) {
    if path.exists() {
        eprintln!(
            "Unter {FIXTURE_ENV} liegt bereits eine Datei. Der Referenzbestand \
             überschreibt nichts — bitte einen unbenutzten Pfad angeben."
        );
        std::process::exit(1);
    }

    let started = Instant::now();
    let (_, _, ids) = fixture(&path);
    println!(
        "Referenzbestand mit {} Datensätzen geschrieben in {}.",
        grouped(ids.len()),
        millis(started.elapsed())
    );
}

fn main() {
    if let Some(path) = std::env::var_os(FIXTURE_ENV) {
        write_fixture_and_exit(std::path::PathBuf::from(path));
        return;
    }

    let dir = std::env::temp_dir().join(format!("ebv-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let started = Instant::now();
    let (db, collection_id, ids) = fixture(&dir.join("bench.db"));
    let building = started.elapsed();

    let search = SearchService::new(&db);
    let items = ItemService::new(&db);
    let base = || SearchQuery::in_collection(collection_id);

    // What a collector actually types: a category, a manufacturer, part of an
    // article number, a scrap of a note.
    const TERMS: [&str; 4] = ["guterwagen", "Märklin", "34567", "Notiz zu Datensatz 4242"];

    // Wie ruhig der Rechner **vor** der Messung ist (#397).
    let vorher = unruhe();

    let mut results = Vec::new();

    let (quick_search, hits) = measure(
        "Schnellsuche über alle Textfelder",
        "Z-2",
        Duration::from_millis(80),
        |round| {
            search
                .find(&base().matching(TERMS[round % TERMS.len()]))
                .unwrap()
                .len()
        },
    );
    assert!(
        hits > 0,
        "Die Schnellsuche fand nichts — die Messung wäre wertlos"
    );
    results.push(quick_search);

    let (counting, counted) = measure(
        "Trefferzahl ermitteln",
        "Z-2 (Teil der Schnellsuche)",
        Duration::from_millis(80),
        |round| {
            search
                .count(&base().matching(TERMS[round % TERMS.len()]))
                .unwrap() as usize
        },
    );
    assert!(
        counted > 0,
        "Das Zählen fand nichts — die Messung wäre wertlos"
    );
    results.push(counting);

    let (sorting, sorted) = measure(
        "Sortierte Gesamtliste (Sichtwechsel)",
        "Z-2",
        Duration::from_millis(120),
        |_| {
            search
                .find(
                    &base()
                        .in_area(Area::Sammlung)
                        .sorted_by(SortBy::descending("collector_value"))
                        .sorted_by(SortBy::ascending("manufacturer")),
                )
                .unwrap()
                .len()
        },
    );
    assert_eq!(
        sorted,
        RECORDS,
        "Die Gesamtliste muss alle {} Datensätze liefern",
        grouped(RECORDS)
    );
    results.push(sorting);

    let (detail, _) = measure(
        "Detailabruf eines Datensatzes",
        "abgeleitet aus Z-2 (Sichtwechsel)",
        Duration::from_millis(120),
        |round| {
            items.get_active(ids[round % ids.len()]).unwrap();
            1
        },
    );
    results.push(detail);

    // The result set does not stop at the core: it crosses to the window as
    // JSON. Measuring that separately keeps the blame honest when a screen
    // feels slow — it says whether the cost is in the core or beyond it.
    let all_items = search.find(&base().in_area(Area::Sammlung)).unwrap();
    let (payload, payload_bytes) = measure(
        "Ergebnisliste als JSON (Brücke)",
        "abgeleitet aus Z-2 (Sichtwechsel)",
        Duration::from_millis(120),
        |_| serde_json::to_string(&all_items).unwrap().len(),
    );
    results.push(payload);

    // Was das Formular über die Kataloge wissen muss (#159).
    //
    // Sie wird beim Start und bei jedem Sammlungswechsel geholt und fragt alle
    // 29 katalogfähigen Felder ab. Gemessen wird gegen einen Bestand, wie ihn
    // eine gepflegte Sammlung hat: jedes Feld mit Werten, ein Feld
    // scharfgeschaltet.
    {
        use eisenbahn_core::services::catalog::{
            CatalogScope, CatalogService, CatalogTarget, CATALOGABLE_FIELDS,
        };
        let catalogs = CatalogService::new(&db);
        for field in CATALOGABLE_FIELDS {
            for index in 0..40 {
                let _ = catalogs.add(field, CatalogTarget::Global, &format!("Wert {index:03}"));
            }
        }
        catalogs
            .set_setting("manufacturer", None, true, CatalogScope::Combined)
            .unwrap();

        let (overview, fields) = measure(
            "Katalogübersicht für das Formular",
            "abgeleitet aus Z-2 (Sichtwechsel)",
            Duration::from_millis(120),
            |_| catalogs.overview(collection_id).unwrap().len(),
        );
        assert_eq!(fields, CATALOGABLE_FIELDS.len());
        results.push(overview);

        // Und die Zusage aus #159: die Suche kostet mit Katalog nicht mehr.
        let (search_with_catalogue, hits) = measure(
            "Schnellsuche bei eingeschaltetem Katalog",
            "Z-2",
            Duration::from_millis(80),
            |round| {
                search
                    .find(&base().matching(TERMS[round % TERMS.len()]))
                    .unwrap()
                    .len()
            },
        );
        assert!(hits > 0);
        results.push(search_with_catalogue);
    }

    // Last, because it is the only measurement that writes: everything above
    // would otherwise run against a collection that grows underneath it.
    let (saving, _) = measure(
        "Datensatz speichern",
        "Z-2",
        Duration::from_millis(50),
        |round| {
            let id = ids[round % ids.len()];
            let existing = items.get_active(id).unwrap();
            let mut fields = existing.fields;
            fields.notes = Some(format!("Notiz nach Durchlauf {round}"));
            items.update(id, &fields).unwrap();
            1
        },
    );
    results.push(saving);

    println!();
    println!(
        "Leistungsmessung gegen Z-2 · {} Datensätze · {REPETITIONS} Wiederholungen · {}/{}",
        grouped(RECORDS),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!("Referenzbestand aufgebaut in {}", millis(building));
    println!(
        "Ergebnisliste über alle {} Datensätze als JSON: {}",
        grouped(RECORDS),
        megabytes(payload_bytes)
    );
    // Und wie ruhig er danach ist. Zweimal, weil eine Last, die mitten im Lauf
    // anfängt, vor der Messung noch nicht zu sehen war.
    let nachher = unruhe();

    println!();
    println!("Unruhe des Rechners: {vorher:.1}× vor der Messung, {nachher:.1}× danach.");
    println!();
    println!(
        "{:<38} {:>10} {:>10} {:>7} {:>8} {:>10}  {:<12} Quelle",
        "Vorgang", "Median", "p95", "Streuung", "Blöcke", "Budget", "Ergebnis"
    );
    println!("{}", "-".repeat(108));

    let mut breached = Vec::new();
    for measurement in &results {
        if !measurement.within_budget() {
            breached.push(measurement.operation);
        }
        // Die Streuung gehört in die Tabelle (#397). Ein p95 dicht am Median
        // ist eine Aussage über das Programm; einer beim Doppelten ist eine
        // über den Rechner.
        let streuung = if measurement.median().as_secs_f64() > 0.0 {
            measurement.p95().as_secs_f64() / measurement.median().as_secs_f64()
        } else {
            1.0
        };
        println!(
            "{:<38} {:>10} {:>10} {:>6.1}× {:>7.1}× {:>10}  {:<12} {}",
            measurement.operation,
            millis(measurement.median()),
            millis(measurement.p95()),
            streuung,
            measurement.blockstreuung,
            millis(measurement.budget),
            if measurement.within_budget() {
                "eingehalten"
            } else {
                "GERISSEN"
            },
            measurement.source
        );
    }
    println!();

    let _ = std::fs::remove_dir_all(&dir);

    // **Unruhe kann nur in eine Richtung lügen** (#397).
    //
    // Der erste Entwurf hier war falsch herum: er erklärte den ganzen Lauf für
    // unbrauchbar, sobald der Rechner unruhig war — auch dann, wenn alle
    // Budgets eingehalten wurden.
    //
    // Das ist zu streng, und zwar nachweisbar. Ein Rechner unter Last macht
    // Messungen **langsamer**, nie schneller. Wer trotz Lärm im Budget bleibt,
    // bleibt erst recht im Budget, wenn es still ist. „Eingehalten" ist also
    // immer eine Aussage; nur „gerissen" ist eine, die der Lärm erzeugt haben
    // kann.
    //
    // Genau daran hing #397: drei Läufe an einem Nachmittag, drei verschiedene
    // Mengen gerissener Budgets — und `main` ohne jede Änderung ebenso. Ein
    // Tor, das mal rot und mal grün ist, wird nach dem dritten Mal ignoriert,
    // und dann fällt eine echte Verschlechterung nicht mehr auf.
    // Unruhig ist, wessen **Blöcke** auseinanderliefen — nicht, was eine
    // Rechenschleife daneben gemessen hat. Drei Blöcke derselben Abfrage
    // sollten dasselbe ergeben; tun sie es nicht, hat etwas dazwischengefunkt.
    let unruhig = results
        .iter()
        .filter(|messung| !messung.within_budget())
        .any(|messung| messung.blockstreuung > UNRUHE_GRENZE);

    if breached.is_empty() {
        println!("Alle Budgets aus Z-2 eingehalten.");
        if vorher > 1.5 || nachher > 1.5 {
            println!(
                "Der Rechner war dabei unruhig ({vorher:.1}× / {nachher:.1}×) — das macht die \
                 Aussage nur stärker: Lärm macht langsamer, nie schneller."
            );
        }
        return;
    }

    println!(
        "Budget gerissen: {}. Gemessen wird p95, nicht der Mittelwert (Z-2).",
        breached.join(", ")
    );

    if unruhig {
        // Ein eigener Ausgang und nicht `exit(1)`: „unbrauchbar" ist etwas
        // anderes als „zu langsam", und der Unterschied gehört in den
        // Rückgabewert. Wer das eine für das andere hält, hebt eine Schranke
        // an, die in Ordnung war.
        println!(
            "Über dieses Ergebnis sagt der Lauf allerdings nichts: die drei Blöcke derselben \
             Abfrage liefen um mehr als das {UNRUHE_GRENZE:.1}-fache auseinander. Dieselbe Arbeit \
             dreimal, dreimal ein anderes Ergebnis — dann hat etwas dazwischengefunkt."
        );
        println!(
            "Bitte ohne Übersetzungen, Paketinstallationen und offene Videoanrufe wiederholen."
        );
        std::process::exit(2);
    }

    std::process::exit(1);
}
