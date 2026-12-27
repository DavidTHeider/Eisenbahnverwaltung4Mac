//! Was sich mehrere Testdateien teilen.
//!
//! Rust übersetzt jede Datei unter `tests/` als eigenes Programm; ein `mod
//! common;` je Datei ist der Weg, den beiden dasselbe zu geben. Der Datensatz
//! hier wird von den Rundlauftests in `services_item.rs` **und**
//! `services_import_export.rs` gebraucht, und er darf nicht auseinanderlaufen:
//! sonst prüfte der eine Weg Felder, die der andere nicht kennt.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_core::services::ItemFields;

/// Ein Datensatz, in dem **jedes** Feld einen Wert trägt, den nur es hat.
///
/// Der Wächter in `services/item.rs` prüft, dass `SELECT_ITEM`, `INSERT_ITEM`,
/// `UPDATE_ITEM`, `field_values()` und `row_to_item()` in der **Anzahl**
/// übereinstimmen. Was er nicht prüft: ob die Werte auch an der richtigen
/// Stelle landen. Zwei benachbarte Spalten gleichen Typs zu vertauschen bliebe
/// unentdeckt, und der Kaufpreis stünde still im Verkaufspreis.
///
/// Dagegen hilft nur ein Wert je Feld, der zu keinem anderen passt. Deshalb
/// trägt jedes Textfeld seinen eigenen Namen, jede Zahl eine eigene Ziffer und
/// jedes Datum einen eigenen Tag.
///
/// Die drei **Messwerte** tragen mehr als zwei Nachkommastellen. Das ist kein
/// Zufall: der Export formatierte jede Zahl mit `{:.2}`, und ein Fixture aus
/// lauter Werten wie `1,5` hätte den Verlust systematisch verdeckt (#333). Geldbeträge behalten zwei Stellen — dort ist es richtig. Der vorhandene Rundlauf füllte elf von
/// achtundfünfzig Feldern; die übrigen waren `None`, und `None` gegen `None`
/// zu tauschen fällt nicht auf.
pub fn jedes_feld_eigen() -> ItemFields {
    ItemFields {
        name: "Wert für name".to_owned(),
        inventory_number: Some("Wert für inventory_number".to_owned()),
        catalog_name: Some("Wert für catalog_name".to_owned()),
        catalog_number: Some("Wert für catalog_number".to_owned()),
        article_number: Some("Wert für article_number".to_owned()),
        manufacturer: Some("Wert für manufacturer".to_owned()),
        category: Some("Wert für category".to_owned()),
        gattung: Some("Wert für gattung".to_owned()),
        railway_administration: Some("Wert für railway_administration".to_owned()),
        operating_number: Some("Wert für operating_number".to_owned()),
        axle_arrangement: Some("Wert für axle_arrangement".to_owned()),
        year_built: Some(1938),
        scale: Some("Wert für scale".to_owned()),
        epoch: Some("Wert für epoch".to_owned()),
        series: Some("Wert für series".to_owned()),
        edition: Some("Wert für edition".to_owned()),
        digital_address: Some("Wert für digital_address".to_owned()),
        digital_system: Some("Wert für digital_system".to_owned()),
        drive_type: Some("Wert für drive_type".to_owned()),
        power_system: Some("Wert für power_system".to_owned()),
        interface: Some("Wert für interface".to_owned()),
        decoder_manufacturer: Some("Wert für decoder_manufacturer".to_owned()),
        decoder_type: Some("Wert für decoder_type".to_owned()),
        decoder_cvs: Some("Wert für decoder_cvs".to_owned()),
        operating_hours: Some(1234.567),
        last_seen_at: Some("2026-01-01".to_owned()),
        presence: Some("Wert für presence".to_owned()),
        coupling: Some("Wert für coupling".to_owned()),
        train_class: Some("Wert für train_class".to_owned()),
        storage_location: Some("Wert für storage_location".to_owned()),
        condition: Some("Wert für condition".to_owned()),
        color: Some("Wert für color".to_owned()),
        geared: Some("Wert für geared".to_owned()),
        original_packaging: Some("Wert für original_packaging".to_owned()),
        limited_edition: Some("Wert für limited_edition".to_owned()),
        played: Some("Wert für played".to_owned()),
        spring_buffer: Some("Wert für spring_buffer".to_owned()),
        traction_tires: Some("Wert für traction_tires".to_owned()),
        interior_lighting: Some("Wert für interior_lighting".to_owned()),
        smoke_generator: Some("Wert für smoke_generator".to_owned()),
        sound: Some("Wert für sound".to_owned()),
        top_signal: Some("Wert für top_signal".to_owned()),
        length_mm: Some(210.375),
        weight_g: Some(412.125),
        model_description: Some("Wert für model_description".to_owned()),
        prototype_description: Some("Wert für prototype_description".to_owned()),
        notes: Some("Wert für notes".to_owned()),
        purchase_price: Some(4.5),
        sale_price: Some(5.5),
        collector_value: Some(6.5),
        value_date: Some("2026-02-02".to_owned()),
        value_source: Some("Wert für value_source".to_owned()),
        insurance_value: Some(7.5),
        purchase_date: Some("2026-03-03".to_owned()),
        seller: Some("Wert für seller".to_owned()),
        sale_date: Some("2026-04-04".to_owned()),
        buyer: Some("Wert für buyer".to_owned()),
        sale_status: Some("Wert für sale_status".to_owned()),
        // Die Gleiskennzahlen (#441). Zahlen mit Nachkommastellen, die sich
        // nicht auf zwei runden lassen: `437,5` überlebt `{:.2}`, `30,25`
        // nicht — und genau das soll der Rundlauf finden.
        track_kind: Some("Wert für track_kind".to_owned()),
        track_length_mm: Some(188.375),
        track_radius_mm: Some(437.5),
        track_angle_deg: Some(30.25),
    }
}
