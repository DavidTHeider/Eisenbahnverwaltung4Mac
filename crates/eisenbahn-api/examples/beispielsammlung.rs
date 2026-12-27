//! Fills an empty folder with a collection to try things on: for screenshots,
//! for user tests and, with a number behind it, for measuring.
//!
//! `cargo run --release -p eisenbahn-api --example beispielsammlung -- <Ordner> <Bilder> [Anzahl]`
//!
//! Everything goes through the same commands the window uses, so the result is
//! exactly what a person could have entered.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eisenbahn_api::{dispatch, Kontext};
use eisenbahn_core::db::Database;
use serde_json::{json, Value};

struct Sample {
    host: Kontext,
    images: PathBuf,
    collection: i64,
}

impl Sample {
    fn call(&self, command: &str, args: Value) -> Value {
        dispatch(&self.host, command, &args)
            .unwrap_or_else(|error| panic!("{command} {args}: {error:?}"))
    }

    fn item(&self, area: &str, image: Option<&str>, fields: Value) -> i64 {
        let created = self.call(
            "item_create",
            json!({ "collectionId": self.collection, "area": area, "fields": fields }),
        );
        let id = created["id"].as_i64().expect("id");
        if let Some(name) = image {
            let path = self.images.join(format!("{name}.jpg"));
            self.call("media_attach", json!({ "itemId": id, "path": path }));
        }
        id
    }

    fn maintenance(&self, item: i64, kind: &str, title: &str, date: &str, cost: f64, hours: f64) {
        self.call(
            "maintenance_add",
            json!({ "itemId": item, "fields": {
                "event_type": kind, "title": title, "event_date": date, "cost": cost,
                "notes": null, "operating_hours": hours } }),
        );
    }

    fn part(&self, item: i64, name: &str, number: &str, maker: &str, quantity: i64) {
        self.call(
            "spare_part_add",
            json!({ "itemId": item, "fields": {
                "name": name, "part_number": number, "manufacturer": maker,
                "quantity": quantity, "notes": null } }),
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    // The application keeps the collection in `data` below the folder that
    // `EISENBAHN_DATA_DIR` names.
    let folder = PathBuf::from(args.next().expect("Ordner fehlt")).join("data");
    let images = PathBuf::from(args.next().expect("Ordner mit Bildern fehlt"));
    let extra: usize = args.next().map_or(0, |n| n.parse().expect("Anzahl"));

    std::fs::create_dir_all(&folder).expect("Ordner anlegen");
    let path = folder.join("eisenbahnverwaltung.db");
    assert!(
        !path.exists(),
        "In {} liegt schon eine Sammlung.",
        folder.display()
    );

    let db = Arc::new(Database::open(&path).expect("Sammlung anlegen"));
    let host = Kontext {
        db,
        data_dir: folder,
    };
    let workspace = dispatch(&host, "workspace", &json!({})).expect("workspace");
    let sample = Sample {
        host,
        images,
        collection: workspace["active_collection"].as_i64().expect("Sammlung"),
    };

    sample.call(
        "collection_rename",
        json!({ "id": sample.collection, "name": "Modellbahn H0" }),
    );
    sample.call(
        "collection_create",
        json!({ "name": "Spur N", "description": "Die kleine Anlage im Regal" }),
    );

    let vehicles = vehicles(&sample);
    trains(&sample, &vehicles);
    layout(&sample);
    many(&sample, extra);
    println!("✓ Beispielsammlung in {}", Path::new(&path).display());
}

fn vehicles(s: &Sample) -> Vec<i64> {
    let br01 = s.item("Sammlung", Some("br01"), json!({
        "name": "BR 01 1102", "inventory_number": "L-001", "manufacturer": "Märklin", "category": "Dampfloks",
        "article_number": "39004", "scale": "H0", "epoch": "III", "condition": "neuwertig",
        "storage_location": "Vitrine 1", "railway_administration": "DB", "series": "01.10",
        "operating_number": "01 1102", "axle_arrangement": "2’C1’ h3", "year_built": 1940, "color": "Schwarz/Rot",
        "drive_type": "Glockenankermotor", "power_system": "Wechselstrom", "digital_system": "mfx",
        "digital_address": "12", "sound": "ja", "smoke_generator": "nachrüstbar", "length_mm": 280, "weight_g": 612,
        "original_packaging": "ja", "purchase_price": 429.0, "collector_value": 480.0, "insurance_value": 520.0,
        "purchase_date": "2019-11-23", "seller": "Modellbahnbörse", "operating_hours": 34,
        "last_seen_at": "2026-10-04", "presence": "vorhanden",
        "model_description": "Schwere Schnellzuglokomotive mit Stromlinientender. Fahrwerk und Kessel aus Metall, Führerstandsbeleuchtung digital schaltbar.",
        "prototype_description": "Die Baureihe 01.10 fuhr bis 1975 vor den schwersten Schnellzügen der Bundesbahn.",
        "decoder_cvs": "CV1 = 12\nCV3 = 18\nCV4 = 14\nCV5 = 210" }));
    let br44 = s.item("Sammlung", Some("br44"), json!({
        "name": "BR 44 481", "inventory_number": "L-002", "manufacturer": "Roco", "category": "Dampfloks",
        "article_number": "72237", "scale": "H0", "epoch": "III", "condition": "gut", "storage_location": "Vitrine 1",
        "railway_administration": "DB", "series": "44", "axle_arrangement": "1’E h3", "year_built": 1941,
        "power_system": "Gleichstrom", "digital_system": "DCC", "digital_address": "44", "length_mm": 260,
        "purchase_price": 289.9, "collector_value": 260.0, "purchase_date": "2021-02-14", "operating_hours": 61 }));
    let br64 = s.item("Sammlung", Some("br64"), json!({
        "name": "BR 64 415", "inventory_number": "L-003", "manufacturer": "Fleischmann", "category": "Dampfloks",
        "article_number": "4064", "scale": "H0", "epoch": "III", "condition": "gebraucht",
        "storage_location": "Schrank, Fach 2", "railway_administration": "DB", "series": "64",
        "power_system": "Gleichstrom", "length_mm": 143, "purchase_price": 95.0, "collector_value": 110.0,
        "purchase_date": "2016-05-07", "seller": "Flohmarkt" }));
    let v200 = s.item("Sammlung", Some("v200"), json!({
        "name": "V 200 035", "inventory_number": "L-004", "manufacturer": "Märklin", "category": "Dieselloks",
        "article_number": "37806", "scale": "H0", "epoch": "III", "condition": "neuwertig",
        "storage_location": "Vitrine 2", "railway_administration": "DB", "series": "V 200", "axle_arrangement": "B’B’",
        "year_built": 1956, "power_system": "Wechselstrom", "digital_system": "mfx", "digital_address": "20",
        "sound": "ja", "length_mm": 212, "purchase_price": 319.0, "collector_value": 330.0,
        "purchase_date": "2022-12-18" }));
    let v100 = s.item("Sammlung", Some("v100"), json!({
        "name": "V 100 1023", "inventory_number": "L-005", "manufacturer": "ESU", "category": "Dieselloks",
        "article_number": "31234", "scale": "H0", "epoch": "III", "condition": "neuwertig",
        "storage_location": "Anlage", "railway_administration": "DB", "series": "V 100", "digital_system": "DCC",
        "digital_address": "10", "sound": "ja", "length_mm": 140, "purchase_price": 419.0, "collector_value": 410.0,
        "purchase_date": "2023-09-02", "operating_hours": 22 }));
    let e94 = s.item("Sammlung", Some("e94"), json!({
        "name": "E 94 056", "inventory_number": "L-006", "manufacturer": "Roco", "category": "Eloks",
        "article_number": "73362", "scale": "H0", "epoch": "III", "condition": "gut", "storage_location": "Vitrine 2",
        "railway_administration": "DB", "series": "E 94", "axle_arrangement": "Co’Co’", "digital_address": "12",
        "length_mm": 214, "purchase_price": 254.5, "collector_value": 240.0, "purchase_date": "2018-03-30" }));
    let br103 = s.item("Sammlung", Some("br103"), json!({
        "name": "103 113-7", "inventory_number": "L-007", "manufacturer": "Märklin", "category": "Eloks",
        "article_number": "39150", "scale": "H0", "epoch": "IV", "condition": "neuwertig",
        "storage_location": "Vitrine 2", "railway_administration": "DB", "series": "103", "axle_arrangement": "Co’Co’",
        "digital_system": "mfx", "digital_address": "3", "sound": "ja", "length_mm": 219, "purchase_price": 389.0,
        "collector_value": 450.0, "purchase_date": "2020-07-11" }));
    s.item("Sammlung", Some("br218"), json!({
        "name": "218 217-8", "inventory_number": "L-008", "manufacturer": "Fleischmann", "category": "Dieselloks",
        "article_number": "4236", "scale": "H0", "epoch": "IV", "condition": "gebraucht",
        "storage_location": "Schrank, Fach 1", "railway_administration": "DB", "series": "218", "length_mm": 188 }));

    let mut coaches = Vec::new();
    for (number, class) in [("W-101", "1."), ("W-102", "2."), ("W-103", "2.")] {
        coaches.push(s.item("Sammlung", Some("schnellzug"), json!({
            "name": format!("Schnellzugwagen {class} Klasse"), "inventory_number": number, "manufacturer": "Märklin",
            "category": "Personenwagen", "scale": "H0", "epoch": "III", "condition": "gut", "train_class": class,
            "gattung": "A4üm", "storage_location": "Schachtel 4", "railway_administration": "DB", "length_mm": 282,
            "purchase_price": 59.9, "collector_value": 50.0, "purchase_date": "2019-12-06" })));
    }
    let diner = s.item("Sammlung", Some("speise"), json!({
        "name": "Speisewagen DSG", "inventory_number": "W-104", "manufacturer": "Roco", "category": "Personenwagen",
        "scale": "H0", "epoch": "III", "condition": "neuwertig", "gattung": "WR4ü", "storage_location": "Schachtel 4",
        "railway_administration": "DSG", "length_mm": 270, "interior_lighting": "ja", "purchase_price": 68.0,
        "collector_value": 72.0 }));
    let tee = s.item("Sammlung", Some("tee"), json!({
        "name": "TEE-Abteilwagen", "inventory_number": "W-105", "manufacturer": "Märklin", "category": "Personenwagen",
        "scale": "H0", "epoch": "IV", "condition": "gut", "gattung": "Avmz 111", "storage_location": "Schachtel 5",
        "railway_administration": "DB", "length_mm": 282, "purchase_price": 64.95 }));
    let mut goods = Vec::new();
    for (name, image, number, class) in [
        ("Gedeckter Güterwagen", "gueter", "W-201", "Gms 54"),
        ("Kesselwagen", "kessel", "W-202", "ZZ"),
        ("Hochbordwagen mit Kohle", "hochbord", "W-203", "Omm 52"),
        ("Hochbordwagen mit Kohle", "hochbord", "W-204", "Omm 52"),
    ] {
        goods.push(s.item("Sammlung", Some(image), json!({
            "name": name, "inventory_number": number, "manufacturer": "Fleischmann", "category": "Güterwagen",
            "scale": "H0", "epoch": "III", "condition": "gebraucht", "gattung": class, "storage_location": "Schachtel 7",
            "railway_administration": "DB", "length_mm": 115, "purchase_price": 22.5, "collector_value": 18.0 })));
    }

    s.item("Suchliste", Some("schienenbus"), json!({
        "name": "Schienenbus VT 95", "manufacturer": "Märklin", "category": "Triebwagen", "scale": "H0", "epoch": "III",
        "railway_administration": "DB", "notes": "Nur mit Beiwagen. Bis 250 Euro." }));
    s.item("Suchliste", None, json!({ "name": "Drehscheibe", "manufacturer": "Fleischmann", "category": "Zubehör", "scale": "H0" }));
    s.item("Verkäufe", Some("v100"), json!({
        "name": "V 100, zweites Stück", "inventory_number": "V-001", "manufacturer": "Roco", "category": "Dieselloks",
        "scale": "H0", "purchase_price": 120.0, "sale_price": 135.0, "sale_status": "angeboten" }));

    s.maintenance(
        br01,
        "Wartung",
        "Getriebe geölt, Räder gereinigt",
        "2026-09-12",
        0.0,
        30.0,
    );
    s.maintenance(
        br01,
        "Reparatur",
        "Haftreifen gewechselt",
        "2025-03-02",
        12.4,
        18.0,
    );
    s.maintenance(br44, "Umbau", "Decoder eingebaut", "2021-04-10", 38.9, 2.0);
    s.part(br01, "Haftreifen", "7153", "Märklin", 8);
    s.part(br01, "Schleifer", "7164", "Märklin", 1);
    s.part(v200, "Haftreifen", "7153", "Märklin", 4);
    s.part(br64, "Kohlebürsten", "6518", "Fleischmann", 2);

    let mut all = vec![br01, br44, br64, v200, v100, e94, br103];
    all.extend(coaches);
    all.push(diner);
    all.push(tee);
    all.extend(goods);
    all
}

fn trains(s: &Sample, v: &[i64]) {
    for (name, description, members) in [
        (
            "D 142 „Rheinland“",
            "Schnellzug um 1960",
            vec![v[0], v[7], v[8], v[9], v[10]],
        ),
        (
            "Nahgüterzug",
            "Übergabe zum Kohlenhändler",
            vec![v[4], v[12], v[13], v[14], v[15]],
        ),
        ("TEE „Rheingold“", "", vec![v[6], v[11]]),
    ] {
        let train = s.call(
            "train_create",
            json!({
            "collectionId": s.collection, "name": name, "description": description }),
        );
        for item in members {
            s.call(
                "train_attach",
                json!({ "trainId": train["id"], "itemId": item }),
            );
        }
    }
}

/// A parade oval with a siding, as it would lie on a table top.
fn layout(s: &Sample) {
    let track = |name: &str,
                 number: &str,
                 kind: &str,
                 length: Option<f64>,
                 radius: Option<f64>,
                 angle: Option<f64>,
                 price: f64| {
        s.item("Sammlung", None, json!({
            "name": name, "manufacturer": "Märklin", "article_number": number, "category": "Zubehör", "scale": "H0",
            "track_kind": kind, "track_length_mm": length, "track_radius_mm": radius, "track_angle_deg": angle,
            "storage_location": "Gleiskiste", "purchase_price": price }))
    };
    let straight = track(
        "Gerades Gleis 188 mm",
        "24188",
        "Gerade",
        Some(188.3),
        None,
        None,
        3.5,
    );
    let curve = track(
        "Gebogenes Gleis R1",
        "24130",
        "Bogen",
        None,
        Some(360.0),
        Some(30.0),
        3.7,
    );
    let turnout = track(
        "Weiche links",
        "24611",
        "Weiche",
        Some(188.3),
        Some(437.5),
        Some(24.3),
        27.5,
    );
    let buffer = track("Prellbock", "24977", "Prellbock", None, None, None, 9.9);

    let layout = s.call(
        "layout_create",
        json!({ "collectionId": s.collection, "fields": {
        "name": "Kellerbahn", "description": "Paradestrecke mit Abstellgleis, 2,40 × 1,20 m",
        "gauge": "H0", "track_system": "C-Gleis" } }),
    );
    let id = layout["id"].as_i64().expect("Anlage");
    s.call("layout_create", json!({ "collectionId": s.collection, "fields": {
        "name": "Dachboden, Bauabschnitt 2", "description": null, "gauge": "H0", "track_system": "C-Gleis" } }));
    for (item, role, quantity) in [
        (straight, "Verbaut", 6),
        (curve, "Verbaut", 12),
        (turnout, "Vorgesehen", 1),
        (straight, "Fehlt", 4),
        (buffer, "Fehlt", 1),
    ] {
        s.call(
            "layout_add",
            json!({ "layoutId": id, "itemId": item, "role": role, "quantity": quantity }),
        );
    }

    plan(s, id);
}

/// A parade line with a passing loop, a siding, and what stands around it.
fn plan(s: &Sample, id: i64) {
    let ids =
        |value: &Value| -> Vec<i64> { serde_json::from_value(value.clone()).expect("Stücke") };
    let place = |segment: i64, end: u8, pieces: Value| -> Vec<i64> {
        ids(&s.call(
            "plan_place",
            json!({ "layoutId": id, "at": { "segment_id": segment, "nummer": end }, "pieces": pieces }),
        ))
    };
    s.call(
        "plan_template",
        json!({ "layoutId": id, "system": "maerklin-c", "template": "ausweichgleis", "straights": 4 }),
    );
    let view = s.call("plan_view", json!({ "layoutId": id }));
    let pieces = view["stuecke"].as_array().expect("Stücke").clone();
    let number = |piece: &Value, key: &str| piece["lage"][key].as_f64().unwrap_or_default();
    let lowest = pieces
        .iter()
        .map(|piece| number(piece, "y_mm"))
        .fold(f64::MAX, f64::min);
    let highest = pieces
        .iter()
        .map(|piece| number(piece, "y_mm"))
        .fold(f64::MIN, f64::max);
    let left = pieces
        .iter()
        .map(|piece| number(piece, "x_mm"))
        .fold(f64::MAX, f64::min);
    let right = pieces
        .iter()
        .map(|piece| number(piece, "x_mm"))
        .fold(f64::MIN, f64::max);
    let (middle_x, middle_y) = ((left + right) / 2.0, (lowest + highest) / 2.0);

    // The straights of the side without the loop, in the order they are run.
    let mut far: Vec<&Value> = pieces
        .iter()
        .filter(|piece| {
            piece["artikel"] == "maerklin-c/24188" && (number(piece, "y_mm") - highest).abs() < 1.0
        })
        .collect();
    far.sort_by(|a, b| number(b, "x_mm").total_cmp(&number(a, "x_mm")));
    if let Some(piece) = far.first().and_then(|piece| piece["id"].as_i64()) {
        s.call(
            "plan_exchange",
            json!({ "layoutId": id, "segmentId": piece, "piece": { "artikel": "maerklin-c/24611" } }),
        );
        let siding = place(
            piece,
            2,
            json!([
                { "artikel": "maerklin-c/24224", "rechts": true }, { "artikel": "maerklin-c/24188" },
                { "artikel": "maerklin-c/24188" }, { "artikel": "maerklin-c/24977" },
            ]),
        );
        s.call(
            "plan_set_label",
            json!({ "layoutId": id, "segmentId": siding[1], "label": "Abstellgleis" }),
        );
    }

    let object = |kind: &str, x: f64, y: f64, width: f64, depth: f64, text: Option<&str>| {
        s.call(
            "plan_save_object",
            json!({ "layoutId": id, "object": { "art": kind, "x_mm": x, "y_mm": y,
                "breite_mm": width, "tiefe_mm": depth, "text": text } }),
        );
    };
    object("platte", middle_x, middle_y, 2400.0, 1200.0, None);
    object(
        "bahnsteig",
        middle_x,
        lowest - 60.0,
        700.0,
        60.0,
        Some("Bahnsteig 1"),
    );
    object(
        "gebaeude",
        middle_x,
        lowest - 160.0,
        260.0,
        110.0,
        Some("Bahnhof"),
    );
    object(
        "flaeche",
        middle_x + 380.0,
        middle_y + 40.0,
        420.0,
        260.0,
        Some("Wald"),
    );
    object(
        "tunnel",
        left + 40.0,
        middle_y,
        260.0,
        420.0,
        Some("Tunnel"),
    );
    object(
        "text",
        middle_x - 260.0,
        middle_y + 20.0,
        300.0,
        50.0,
        Some("Kellerbahn"),
    );
}

/// Plain records in bulk, for measuring.
fn many(s: &Sample, count: usize) {
    const MAKERS: [&str; 6] = ["Märklin", "Roco", "Fleischmann", "Piko", "Brawa", "Liliput"];
    const KINDS: [&str; 6] = [
        "Dampfloks",
        "Dieselloks",
        "Eloks",
        "Personenwagen",
        "Güterwagen",
        "Zubehör",
    ];
    const EPOCHS: [&str; 5] = ["I", "II", "III", "IV", "V"];
    for i in 0..count {
        s.item("Sammlung", None, json!({
            "name": format!("{} Nr. {:05}", KINDS[i % 6], i + 1), "inventory_number": format!("M-{:05}", i + 1),
            "manufacturer": MAKERS[(i / 7) % 6], "category": KINDS[i % 6], "epoch": EPOCHS[(i / 11) % 5], "scale": "H0",
            "storage_location": format!("Regal {}, Fach {}", i % 12 + 1, i % 5 + 1),
            "purchase_price": f64::from(u32::try_from(i % 400).unwrap()) + 9.9 }));
    }
}
