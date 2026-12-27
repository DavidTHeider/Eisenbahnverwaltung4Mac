//! What a support request may carry — checked by content, not by file name (Z-9).
//!
//! The other diagnostics tests read the list of entries in the archive. That
//! catches a file included wholesale, but not a record name that travelled
//! inside a log line — and every log line ends up in the bundle by design.
//!
//! So this test does the whole round trip: it hangs a log sink into `tracing`
//! at the real log location, works through the services the way a collector
//! would, exports the bundle, and then reads every byte that comes back out.
//! Nothing the user typed may be in there.
//!
//! Runs in its own test binary because it sets a process-wide environment
//! variable, and Rust runs the tests inside one binary in parallel.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use eisenbahn_core::db::Database;
use eisenbahn_core::logging::RotatingFileWriter;
use eisenbahn_core::services::backup::{BackupKind, BackupService};
use eisenbahn_core::services::maintenance::{
    EventType, MaintenanceFields, MaintenanceService, SparePartFields,
};
use eisenbahn_core::services::{
    Area, CollectionService, ItemFields, ItemService, MediaService, TrainService,
};
use eisenbahn_core::{diagnostics, paths};

/// Strings that appear nowhere in the application, so finding one in the
/// archive can only mean it came out of the user's own collection.
const MARKERS: &[&str] = &[
    "Zangenschraube-Kennwort",     // record name
    "Erbstueck-Vermerk",           // free-text note
    "Schrankschluessel-Ablage",    // storage location
    "Wohnzimmervitrine-Zugname",   // train name
    "Bruchstelle-Ersatzteil",      // spare part
    "Steuerberater-Wartungstitel", // maintenance entry
    "Kaufbeleg-Steuernummer",      // document contents
    "Bildinhalt-Hauswand",         // picture contents
];

/// A `tracing` sink that writes to the same rotating file the application uses.
///
/// Written by hand rather than pulled from `tracing-subscriber`: the core ships
/// without that crate, and a test that guards what reaches the log should not
/// need a dependency the guarded code does not have.
struct FileSink(Arc<Mutex<RotatingFileWriter>>);

impl tracing::Subscriber for FileSink {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = String::new();
        event.record(&mut FieldCollector(&mut line));
        if let Ok(mut writer) = self.0.lock() {
            let _ = writeln!(writer, "{line}");
        }
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

/// Renders every field of an event, message included, the way a text sink would.
struct FieldCollector<'a>(&'a mut String);

impl tracing::field::Visit for FieldCollector<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!("{}={:?} ", field.name(), value));
    }
}

#[test]
fn nothing_the_user_typed_travels_inside_the_bundle() {
    let root = std::env::temp_dir().join(format!("ebv-diag-privat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::env::set_var(paths::DATA_DIR_ENV, &root);

    let data_dir = paths::data_dir().unwrap();
    let log_dir = paths::log_dir().unwrap();
    let sink = Arc::new(Mutex::new(
        RotatingFileWriter::at_default_location().unwrap(),
    ));

    tracing::subscriber::with_default(FileSink(Arc::clone(&sink)), || {
        work_through_a_marked_collection(&data_dir, &root);
    });

    if let Ok(mut writer) = sink.lock() {
        writer.flush().unwrap();
    }
    drop(sink);

    let path = diagnostics::write_bundle(
        &log_dir,
        &data_dir.join("diagnose"),
        "Eisenbahnverwaltung-Diagnose.zip",
    )
    .unwrap();

    let found = markers_inside(&path);

    std::env::remove_var(paths::DATA_DIR_ENV);
    let _ = std::fs::remove_dir_all(&root);

    assert!(
        found.is_empty(),
        "Das Diagnosepaket enthält Inhalte der Sammlung: {found:?}"
    );
}

/// One pass over the services a collector touches in an afternoon, with a
/// marker in every field they would fill in themselves.
fn work_through_a_marked_collection(data_dir: &std::path::Path, scratch: &std::path::Path) {
    let db = Database::open(&paths::database_file().unwrap()).unwrap();
    let collection_id = CollectionService::new(&db)
        .create("Wohnzimmervitrine-Zugname", Some("Erbstueck-Vermerk"))
        .unwrap()
        .id;

    let mut fields = ItemFields::named("Zangenschraube-Kennwort");
    fields.notes = Some("Erbstueck-Vermerk".to_owned());
    fields.storage_location = Some("Schrankschluessel-Ablage".to_owned());
    let items = ItemService::new(&db);
    let item_id = items
        .create(collection_id, Area::Sammlung, &fields)
        .unwrap()
        .id;
    items.update(item_id, &fields).unwrap();

    let media = MediaService::new(&db, data_dir);
    let picture = scratch.join("Bildinhalt-Hauswand.jpg");
    std::fs::write(&picture, b"\xff\xd8\xff\xe0Bildinhalt-Hauswand").unwrap();
    media.attach(item_id, &picture).unwrap();
    let document = scratch.join("Kaufbeleg-Steuernummer.pdf");
    std::fs::write(&document, b"%PDF-1.7 Kaufbeleg-Steuernummer").unwrap();
    media.attach(item_id, &document).unwrap();

    let train_id = TrainService::new(&db)
        .create(collection_id, "Wohnzimmervitrine-Zugname", None)
        .unwrap()
        .id;
    TrainService::new(&db)
        .attach_item(train_id, item_id)
        .unwrap();

    let maintenance = MaintenanceService::new(&db);
    maintenance
        .add_spare_part(item_id, &SparePartFields::named("Bruchstelle-Ersatzteil"))
        .unwrap();
    maintenance
        .add_event(
            item_id,
            &MaintenanceFields::new(EventType::Reparatur, "Steuerberater-Wartungstitel"),
        )
        .unwrap();

    // A record on its way out still gets logged, and so does the failure that
    // follows when something asks for it afterwards.
    items.delete(item_id).unwrap();
    let _ = items.get_active(item_id);

    BackupService::new(data_dir)
        .create(&db, BackupKind::Manual)
        .unwrap();
}

/// Every marker found in the decompressed contents of the archive, with the
/// entry it sat in, so a failure names the leak instead of only reporting one.
fn markers_inside(archive_path: &std::path::Path) -> Vec<String> {
    let bytes = std::fs::read(archive_path).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();

    let mut found = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();

        for marker in MARKERS {
            if content
                .windows(marker.len())
                .any(|window| window == marker.as_bytes())
            {
                found.push(format!("{marker} in {name}"));
            }
        }
    }
    found
}
