//! The business operations of the Eisenbahnverwaltung.
//!
//! Every service takes a `&Database` and returns domain types or an
//! [`crate::error::AppError`]. None of them knows about windows, commands or
//! JSON — that is the job of `eisenbahn-api` and the bridge, and it is what lets
//! all of this be tested with a plain `cargo test`.

pub mod backup;
pub mod catalog;
pub mod collection;
/// Die Geometrie der Gleisführung — reine Rechnung, ohne Datenbank (#442).
pub mod gleis;
/// Track systems with the dimensions of their pieces.
pub mod gleissysteme;
pub mod import_export;
pub mod item;
pub mod layout;
pub mod legacy;
pub mod maintenance;
pub mod media;
pub mod mfa;
/// Der Gleisplan einer Anlage — Zeichnung und Abgleich gegen den Bestand (#443).
pub mod plan;
/// Einen Gleisplan aus- und einlesen (#445).
pub mod plan_austausch;
/// Laying, moving, turning and mirroring several pieces at once.
pub mod plan_bau;
/// Das Gedächtnis des Gleisplans: Rückgängig und Wiederholen (#497).
pub mod plan_gedaechtnis;
/// What stands on a layout besides track: plates, platforms, buildings.
pub mod plan_objekte;
/// What is wrong with a plan, and where.
pub mod plan_pruefung;
/// What a plan needs, what is there and what has to be bought.
pub mod plan_teile;
/// Ready-made track figures and pieces that close a gap.
pub mod plan_vorlagen;
pub mod profile;
/// Eine Sicherung zurückspielen — alles oder nichts.
pub mod restore;
pub mod schluesselbund;
pub mod search;
pub mod settings;
pub mod train;
pub mod tresor;

pub use backup::{BackupContents, BackupFile, BackupKind, BackupService};
pub use catalog::{
    CatalogEntry, CatalogForField, CatalogOrigin, CatalogScope, CatalogService, CatalogSetting,
    CatalogTarget, CatalogUsage, ForeignValue, ValueProposal,
};
pub use collection::{Collection, CollectionContents, CollectionService, DeleteMode};
pub use import_export::{ImportExportService, ImportPreview, ImportReport};
pub use item::{
    AddressConflict, Area, DuplicateGroup, DuplicateItem, DuplicateKind, Item, ItemFields,
    ItemService, ItemSummary, MoveKind,
};
pub use legacy::{LegacyImportService, LegacyReport};
pub use maintenance::{
    EventType, MaintenanceEvent, MaintenanceFields, MaintenanceService, SparePart, SparePartFields,
};
pub use media::{MediaEntry, MediaKind, MediaService};
pub use profile::{Profile, ProfileService};
pub use search::{Direction, Filter, SearchQuery, SearchService, SortBy, StatField, StatGroup};
pub use settings::{SettingsService, ValueEntry};
pub use train::{Train, TrainOverview, TrainService};
