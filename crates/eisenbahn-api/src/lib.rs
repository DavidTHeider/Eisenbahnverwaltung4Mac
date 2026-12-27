//! The one place where a command name becomes a service call (#375).
//!
//! The window and the local interface share it, so parity between them is not
//! asserted by a test but given by construction.
//!
//! No business logic here: every arm takes arguments, delegates to a service in
//! `eisenbahn-core` and maps the result back (docs/Architektur.md § 2).

pub mod mcp;
pub mod server;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eisenbahn_core::db::Database;
use eisenbahn_core::error::{catalog, AppError};
use eisenbahn_core::services::backup::{BackupKind, BackupService};
use eisenbahn_core::services::catalog::{
    CatalogScope, CatalogService, CatalogTarget, CATALOGABLE_FIELDS,
};
use eisenbahn_core::services::plan::PlanService;
use eisenbahn_core::services::profile::ProfileService;
use eisenbahn_core::services::{
    Area, CollectionService, DeleteMode, EventType, ImportExportService, ItemFields, ItemService,
    LegacyImportService, MaintenanceFields, MaintenanceService, MediaKind, MediaService, MoveKind,
    SearchQuery, SearchService, SettingsService, SparePartFields, TrainService,
};
use serde_json::{json, Value};

/// Jeder Befehl, den die Verteilung kennt.
///
/// Als Liste, damit die Schnittstelle einen unbekannten Aufruf abweisen kann,
/// **bevor** sie ihn an die Verteilung gibt — und ohne dass dabei ein
/// Fehlertext entsteht, der etwas über die Anwendung verrät.
///
/// Sie wird nicht von Hand gepflegt, sondern von `vollstaendigkeit.rs` gegen
/// den Rumpf von [`dispatch`] gehalten: eine zweite Liste, die jemand vergisst,
/// ist genau das, was diese Kiste abschaffen sollte.
pub const BEFEHLE: &[&str] = &[
    "app_info",
    "backup_bring_in",
    "backup_copy_to",
    "backup_create",
    "backup_inspect",
    "backup_list",
    "backup_restore",
    "catalog_add",
    "catalog_adopt",
    "catalog_all_entries",
    "catalog_clear_setting",
    "catalog_delete",
    "catalog_existing_values",
    "catalog_export",
    "catalog_fields",
    "catalog_foreign_values",
    "catalog_import",
    "catalog_import_preview",
    "catalog_map_value",
    "catalog_overview",
    "catalog_rename",
    "catalog_reorder",
    "catalog_set_active",
    "catalog_set_hidden",
    "catalog_set_setting",
    "catalog_setting",
    "catalog_usage",
    "collection_contents",
    "collection_create",
    "collection_delete",
    "collection_list",
    "collection_rename",
    "collection_reorder",
    "collection_set_description",
    "collection_summary",
    "export_diagnostics",
    "export_fields",
    "export_run",
    "import_preview",
    "import_run",
    "item_address_conflicts",
    "item_change_area",
    "item_change_collection",
    "item_create",
    "item_delete",
    "item_detail",
    "item_duplicate",
    "item_duplicates",
    "item_purge",
    "item_restore",
    "item_search",
    "item_trash",
    "item_update",
    "layout_add",
    "layout_contents",
    "layout_create",
    "layout_delete",
    "layout_list",
    "layout_parts",
    "layout_remove",
    "layout_set_entry",
    "track_library",
    "plan_view",
    "plan_path",
    "plan_check",
    "plan_parts",
    "plan_bridge",
    "plan_place",
    "plan_shift",
    "plan_delete",
    "plan_duplicate",
    "plan_mirror",
    "plan_turn",
    "plan_exchange",
    "plan_collection_tracks",
    "plan_set_heights",
    "plan_save_object",
    "plan_template",
    "plan_set_stock",
    "plan_wish",
    "plan_adopt",
    "plan_export",
    "plan_export_csv",
    "plan_export_svg",
    "plan_import",
    "plan_import_preview",
    "plan_adopt_preview",
    "plan_append",
    "plan_chain",
    "plan_clear",
    "plan_close",
    "plan_close_preview",
    "plan_history",
    "plan_move",
    "plan_redo",
    "plan_remove",
    "plan_segments",
    "plan_set_label",
    "plan_stock",
    "plan_summary",
    "plan_undo",
    "plan_update_shape",
    "layout_update",
    "layouts_of_item",
    "legacy_import",
    "legacy_inspect",
    "maintenance_add",
    "maintenance_intervals",
    "maintenance_kinds",
    "maintenance_remove",
    "maintenance_update",
    "media_attach",
    "media_path",
    "media_primary_images",
    "media_remove",
    "media_reorder",
    "media_set_primary",
    "media_set_title",
    "profile_create",
    "profile_folder",
    "profile_leave",
    "profile_mfa_disable",
    "profile_mfa_enable",
    "profile_mfa_prepare",
    "profile_open",
    "profile_remove",
    "profile_rename",
    "profile_state",
    "profile_unlock",
    "search_statistics",
    "search_values",
    "settings_labels",
    "settings_set_label",
    "spare_part_add",
    "spare_part_remove",
    "spare_part_stock",
    "spare_part_update",
    "train_attach",
    "train_create",
    "train_delete",
    "train_detach",
    "train_items",
    "train_list",
    "train_overview",
    "train_rename",
    "train_set_description",
    "train_reorder",
    "trains_of_item",
    "workspace",
];

/// Woran die Verteilung arbeitet.
#[derive(Debug)]
pub struct Kontext {
    /// Ein geteilter Griff und kein eigener. Die Anwendung hält die Datenbank
    /// und tauscht sie beim Profilwechsel aus; wer hier eine eigene öffnete,
    /// bediente nach dem Wechsel die vorige Sammlung.
    pub db: Arc<Database>,
    pub data_dir: PathBuf,
}

/// Reads a named argument, accepting both camelCase and snake_case.
pub fn arg<'a>(args: &'a Value, name: &str) -> &'a Value {
    let snake: String = name
        .chars()
        .flat_map(|c| {
            if c.is_uppercase() {
                vec!['_', c.to_ascii_lowercase()]
            } else {
                vec![c]
            }
        })
        .collect();

    args.get(name)
        .or_else(|| args.get(&snake))
        .unwrap_or(&Value::Null)
}

fn as_i64(value: &Value) -> i64 {
    value.as_i64().unwrap_or_default()
}

/// Was `withChain` über den Anhang zusagt (#496, Nachlese).
///
/// Eine **Liste von Segmentkennungen** und kein `true` mehr: Die Zusage ist an
/// die Stücke gebunden, die der Aufrufer vorher mit `plan_chain` gesehen hat.
/// Alles andere — fehlend, `null`, `false`, und auch das alte `true` — gilt als
/// keine Zusage. Das ist die vorsichtige Richtung: Ein Aufrufer aus der Zeit
/// davor bekommt `EBV-PLAN-0016` mit einer Handlungsempfehlung, statt still ein
/// Verschieben auszulösen, das mehr mitnimmt, als er gesehen hat.
fn anhangzusage(value: &Value) -> eisenbahn_core::services::plan::Anhangzusage {
    use eisenbahn_core::services::plan::Anhangzusage;
    match value.as_array() {
        Some(liste) => Anhangzusage::Genau(liste.iter().filter_map(Value::as_i64).collect()),
        None => Anhangzusage::Keine,
    }
}

/// A missing or mistyped height is not zero: zero is a height. The core turns
/// this down with a message.
fn as_millimetres(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn as_str(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// „Keine Sammlung" heißt „gilt überall".
fn catalog_target(collection_id: Option<i64>) -> CatalogTarget {
    match collection_id {
        Some(id) => CatalogTarget::Collection(id),
        None => CatalogTarget::Global,
    }
}

/// An unknown scope is an error. Falling back to one would switch a catalogue
/// to something nobody asked for.
fn catalog_scope(value: &str) -> Result<CatalogScope, AppError> {
    match value {
        "global" => Ok(CatalogScope::Global),
        "collection" => Ok(CatalogScope::Collection),
        "combined" => Ok(CatalogScope::Combined),
        _ => Err(AppError::new(&catalog::APP_UNEXPECTED)
            .with_reason_en(
                "Dieser Geltungsbereich ist der Anwendung nicht bekannt.",
                "The application does not know this scope.",
            )
            .with_detail("catalog_scope_unknown")),
    }
}

fn as_bool(value: &Value) -> bool {
    value.as_bool().unwrap_or_default()
}

/// Eine Sammlungsnummer, die auch fehlen darf — „gilt überall".
fn opt_i64(value: &Value) -> Option<i64> {
    value.as_i64()
}

fn strings(args: &Value, name: &str) -> Vec<String> {
    args.get(name)
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn ids(args: &Value, name: &str) -> Vec<i64> {
    args.get(name)
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

/// Der feste Name des Diagnosepakets.
///
/// Derselbe wie im Fenster: Ein zweiter Export ersetzt den ersten, statt den
/// Ordner mit Archiven zu füllen, unter denen der Nutzer dann wählen muss.
const DIAGNOSEPAKET: &str = "Eisenbahnverwaltung-Diagnose.zip";

/// Turns the string the interface sends into the kind the service expects.
fn media_kind(value: &str) -> Result<MediaKind, AppError> {
    match value {
        "image" => Ok(MediaKind::Image),
        "document" => Ok(MediaKind::Document),
        _ => Err(AppError::new(&catalog::MEDIA_TYPE_UNSUPPORTED)),
    }
}

/// `serde_json::to_value` on our own types, with the error mapped.
///
/// Serialisation never fails for our own types, but the compiler does not
/// know that; mapping it keeps the response shape identical on every path.
fn to_json<T: serde::Serialize>(value: T) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|error| {
        AppError::new(&catalog::APP_UNEXPECTED)
            .with_detail(format!("json {}", error.classify() as u8))
    })
}

/// Maps a command name to the service call behind it.
///
/// The window and the local interface both end up here, so they cannot drift
/// apart. `tests/vollstaendigkeit.rs` holds the list of names against what is
/// really answered.
#[allow(clippy::too_many_lines)]
pub fn dispatch(host: &Kontext, command: &str, args: &Value) -> Result<Value, AppError> {
    fn wrap(error: serde_json::Error) -> AppError {
        AppError::new(&catalog::APP_UNEXPECTED)
            .with_detail(format!("json {}", error.classify() as u8))
    }

    if let Some(value) = without_collection(&host.data_dir, command, args)? {
        return Ok(value);
    }

    let db = &host.db;
    let media = || MediaService::new(db, &host.data_dir);

    let value = match command {
        "workspace" => {
            let collections = CollectionService::new(db);
            let active = collections.ensure_default()?;
            SettingsService::new(db).seed_system_values()?;
            json!({
                "collections": collections.list()?,
                "active_collection": active.id,
                "counts": ItemService::new(db)
                    .counts_by_area(active.id)?
                    .into_iter()
                    .map(|(area, count)| json!([area.as_str(), count]))
                    .collect::<Vec<_>>(),
                "labels": SettingsService::new(db).all_labels()?,
            })
        }
        "collection_list" => to_json(CollectionService::new(db).list()?)?,
        "collection_create" => to_json(CollectionService::new(db).create(
            &as_str(arg(args, "name")),
            arg(args, "description").as_str(),
        )?)?,
        "item_search" => {
            let query: SearchQuery =
                serde_json::from_value(arg(args, "query").clone()).map_err(wrap)?;
            let offset = args.get("offset").and_then(Value::as_i64).unwrap_or(0);
            let limit = args.get("limit").and_then(Value::as_i64).unwrap_or(0);
            let search = SearchService::new(db);
            json!({
                "items": search.summaries(&query, offset, limit)?,
                "total": search.count(&query)?,
            })
        }
        "item_detail" => {
            let id = as_i64(arg(args, "id"));
            let maintenance = MaintenanceService::new(db);
            json!({
                "item": ItemService::new(db).get_active(id)?,
                "images": media().images(id)?,
                "documents": media().documents(id)?,
                "spare_parts": maintenance.spare_parts(id)?,
                "maintenance": maintenance.events(id)?,
                "maintenance_cost": maintenance.total_cost(id)?,
                "missing_files": media().missing_files(id)?,
            })
        }
        "item_create" => {
            let fields: ItemFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(ItemService::new(db).create(
                as_i64(arg(args, "collectionId")),
                Area::parse(&as_str(arg(args, "area")))?,
                &fields,
            )?)?
        }
        "item_update" => {
            // Was nicht dabeisteht, bleibt stehen; geleert wird mit `null`
            // (#593). Ein Aufruf, der nur den Lagerort nennt, leerte sonst den
            // ganzen übrigen Datensatz — über MCP gegen die ausdrückliche
            // Zusage in der Werkzeugbeschreibung.
            let items = ItemService::new(db);
            let id = as_i64(arg(args, "id"));
            let mut fields = serde_json::to_value(items.get_active(id)?.fields).map_err(wrap)?;
            if let (Some(alle), Some(neue)) =
                (fields.as_object_mut(), arg(args, "fields").as_object())
            {
                alle.extend(neue.clone());
            }
            let fields: ItemFields = serde_json::from_value(fields).map_err(wrap)?;
            to_json(items.update(id, &fields)?)?
        }
        "item_delete" => {
            ItemService::new(db).delete(as_i64(arg(args, "id")))?;
            Value::Null
        }
        "item_restore" => to_json(ItemService::new(db).restore(as_i64(arg(args, "id")))?)?,
        "item_trash" => to_json(ItemService::new(db).trash(as_i64(arg(args, "collectionId")))?)?,
        "item_duplicate" => {
            let (item, anhaenge) =
                ItemService::new(db).duplicate(as_i64(arg(args, "id")), &media())?;
            let mut wert = serde_json::to_value(item).map_err(wrap)?;
            if let Some(objekt) = wert.as_object_mut() {
                objekt.insert("missing_attachments".into(), anhaenge.missing.into());
            }
            wert
        }
        "item_change_area" => {
            let change = arg(args, "change");
            let kind = if change.get("copy").and_then(Value::as_bool).unwrap_or(false) {
                MoveKind::Copy
            } else {
                MoveKind::Move
            };
            {
                let (item, anhaenge) = ItemService::new(db).change_area(
                    as_i64(arg(args, "id")),
                    Area::parse(&as_str(&change["area"]))?,
                    kind,
                    &media(),
                )?;
                let mut wert = serde_json::to_value(item).map_err(wrap)?;
                if let Some(objekt) = wert.as_object_mut() {
                    objekt.insert("missing_attachments".into(), anhaenge.missing.into());
                }
                wert
            }
        }
        // Anlagen (#405) — derselbe Bauplan wie die Züge.
        "layout_list" => to_json(
            eisenbahn_core::services::layout::LayoutService::new(db)
                .uebersichten(as_i64(arg(args, "collectionId")))?,
        )?,
        "layout_create" => {
            let felder: eisenbahn_core::services::layout::LayoutFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(
                eisenbahn_core::services::layout::LayoutService::new(db)
                    .create(as_i64(arg(args, "collectionId")), &felder)?,
            )?
        }
        "layout_update" => {
            let felder: eisenbahn_core::services::layout::LayoutFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(
                eisenbahn_core::services::layout::LayoutService::new(db)
                    .update(as_i64(arg(args, "id")), &felder)?,
            )?
        }
        "layout_delete" => {
            eisenbahn_core::services::layout::LayoutService::new(db)
                .delete(as_i64(arg(args, "id")))?;
            Value::Null
        }
        "layout_contents" => to_json(
            eisenbahn_core::services::layout::LayoutService::new(db)
                .inhalt(as_i64(arg(args, "id")))?,
        )?,
        // Die Rolle über Serde und nicht über `Rolle::aus` (#417). Jene
        // Umwandlung gehört zur Datenbank: sie macht alles Unbekannte still zu
        // `Verbaut`, damit eine von Hand verdorbene Zeile nicht die ganze
        // Anlage sperrt. Hereinkommende Werte sind das Gegenteil eines
        // Fundstücks — hier ist Unbekanntes ein Fehler.
        //
        // Vorher fiel jede Zuordnung in den Auffangzweig, weil von außen die
        // Serde-Schreibweise kommt: `Vorgesehen`, groß. „vorgesehen" und
        // „fehlt noch" waren damit über diesen Weg gar nicht erreichbar, und
        // gemeldet wurde nichts.
        "layout_add" => {
            eisenbahn_core::services::layout::LayoutService::new(db).zuordnen(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "itemId")),
                serde_json::from_value(arg(args, "role").clone()).map_err(wrap)?,
                as_i64(arg(args, "quantity")),
                args.get("notes").and_then(Value::as_str),
            )?;
            Value::Null
        }
        "layout_set_entry" => {
            eisenbahn_core::services::layout::LayoutService::new(db).setzen(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "itemId")),
                serde_json::from_value(arg(args, "role").clone()).map_err(wrap)?,
                as_i64(arg(args, "quantity")),
                args.get("notes").and_then(Value::as_str),
            )?;
            Value::Null
        }
        "layout_remove" => {
            eisenbahn_core::services::layout::LayoutService::new(db).loesen(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "itemId")),
                serde_json::from_value(arg(args, "role").clone()).map_err(wrap)?,
            )?;
            Value::Null
        }
        "layout_parts" => to_json(
            eisenbahn_core::services::layout::LayoutService::new(db)
                .stueckliste(as_i64(arg(args, "id")))?,
        )?,
        "layouts_of_item" => to_json(
            eisenbahn_core::services::layout::LayoutService::new(db)
                .anlagen_von(as_i64(arg(args, "itemId")))?,
        )?,
        // Der Gleisplan (#443). Wie überall benutzt die Schnittstelle dieselbe
        // Verteilung wie das Fenster — sie kann deshalb gar nicht dahinter
        // zurückfallen.
        "plan_segments" => to_json(PlanService::new(db).segmente(as_i64(arg(args, "layoutId")))?)?,
        // The planner of 1.6.0 (#593): several pieces in one step, and one
        // answer that holds everything a drawing needs.
        "track_library" => to_json(eisenbahn_core::services::gleissysteme::bibliothek())?,
        "plan_view" => to_json(PlanService::new(db).ansicht(as_i64(arg(args, "layoutId")))?)?,
        "plan_path" => to_json(
            PlanService::new(db).strecke(as_i64(arg(args, "layoutId")), &ids(args, "ids"))?,
        )?,
        "plan_check" => to_json(PlanService::new(db).pruefen(as_i64(arg(args, "layoutId")))?)?,
        "plan_parts" => to_json(PlanService::new(db).teileliste(as_i64(arg(args, "layoutId")))?)?,
        "plan_bridge" => to_json(PlanService::new(db).lueckenfueller(
            as_i64(arg(args, "layoutId")),
            &as_str(arg(args, "system")),
            serde_json::from_value(arg(args, "a").clone()).map_err(wrap)?,
            serde_json::from_value(arg(args, "b").clone()).map_err(wrap)?,
        )?)?,
        "plan_place" => {
            let ort = eisenbahn_core::services::plan_bau::Legeort {
                an: serde_json::from_value(arg(args, "at").clone()).map_err(wrap)?,
                lage: serde_json::from_value(arg(args, "pose").clone()).map_err(wrap)?,
                mit_ende: arg(args, "myEnd")
                    .as_u64()
                    .and_then(|ende| u8::try_from(ende).ok())
                    .unwrap_or(0),
            };
            let neue: Vec<eisenbahn_core::services::plan_bau::Neustueck> =
                serde_json::from_value(arg(args, "pieces").clone()).map_err(wrap)?;
            to_json(PlanService::new(db).verlegen(as_i64(arg(args, "layoutId")), ort, &neue)?)?
        }
        "plan_shift" => {
            PlanService::new(db).schieben(
                as_i64(arg(args, "layoutId")),
                &ids(args, "ids"),
                &ids(args, "objectIds"),
                serde_json::from_value(arg(args, "movement").clone()).map_err(wrap)?,
                serde_json::from_value(arg(args, "snap").clone()).map_err(wrap)?,
            )?;
            Value::Null
        }
        "plan_delete" => {
            PlanService::new(db).alle_entfernen(
                as_i64(arg(args, "layoutId")),
                &ids(args, "ids"),
                &ids(args, "objectIds"),
            )?;
            Value::Null
        }
        "plan_duplicate" => {
            let (stuecke, objekte) = PlanService::new(db).verdoppeln(
                as_i64(arg(args, "layoutId")),
                &ids(args, "ids"),
                &ids(args, "objectIds"),
            )?;
            serde_json::json!({ "ids": stuecke, "objectIds": objekte })
        }
        "plan_mirror" => {
            PlanService::new(db).spiegeln(as_i64(arg(args, "layoutId")), &ids(args, "ids"))?;
            Value::Null
        }
        "plan_turn" => {
            PlanService::new(db).wenden(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "segmentId")),
            )?;
            Value::Null
        }
        "plan_exchange" => to_json(PlanService::new(db).austauschen(
            as_i64(arg(args, "layoutId")),
            as_i64(arg(args, "segmentId")),
            &serde_json::from_value(arg(args, "piece").clone()).map_err(wrap)?,
        )?)?,
        "plan_collection_tracks" => {
            to_json(PlanService::new(db).sammlungsgleise(as_i64(arg(args, "layoutId")))?)?
        }
        "plan_set_heights" => {
            PlanService::new(db).hoehen_setzen(
                as_i64(arg(args, "layoutId")),
                &ids(args, "ids"),
                as_millimetres(arg(args, "from")),
                as_millimetres(arg(args, "to")),
            )?;
            Value::Null
        }
        "plan_save_object" => to_json(PlanService::new(db).objekt_speichern(
            as_i64(arg(args, "layoutId")),
            &serde_json::from_value(arg(args, "object").clone()).map_err(wrap)?,
        )?)?,
        "plan_template" => to_json(
            PlanService::new(db).vorlage_legen(
                as_i64(arg(args, "layoutId")),
                &as_str(arg(args, "system")),
                serde_json::from_value(arg(args, "template").clone()).map_err(wrap)?,
                arg(args, "straights")
                    .as_u64()
                    .and_then(|anzahl| usize::try_from(anzahl).ok())
                    .unwrap_or(1),
            )?,
        )?,
        "plan_set_stock" => {
            PlanService::new(db).bestand_setzen(
                as_i64(arg(args, "layoutId")),
                arg(args, "article").as_str(),
                arg(args, "itemId").as_i64(),
                // Zero empties the box. A missing number must not.
                arg(args, "quantity").as_i64().unwrap_or(-1),
            )?;
            Value::Null
        }
        "plan_wish" => to_json(PlanService::new(db).wuenschen(as_i64(arg(args, "layoutId")))?)?,
        "plan_append" => {
            let dienst = PlanService::new(db);
            let bauform = serde_json::from_value(arg(args, "shape").clone()).map_err(wrap)?;
            let item = args.get("itemId").and_then(Value::as_i64);
            let anlage = as_i64(arg(args, "layoutId"));
            to_json(match args.get("at").and_then(Value::as_i64) {
                Some(id) => dienst.ansetzen_an_ende(
                    anlage,
                    id,
                    // Voreingestellt das Ende; 2 ist der Abzweig (#466).
                    args.get("atEnd").and_then(Value::as_u64).unwrap_or(1) as u8,
                    &bauform,
                    item,
                )?,
                None => dienst.ansetzen(anlage, None, &bauform, item)?,
            })?
        }
        // Der Schleifenschluss (#495). Er steht **nicht** in `NIE`: Er legt ein
        // Stück dazu und nimmt keines weg, er nimmt keinen Dateipfad entgegen,
        // und seit #497 ist er umkehrbar wie jedes andere Ansetzen. Was `NIE`
        // sperrt, ist das Unumkehrbare — nicht das Folgenreiche.
        "plan_close_preview" => to_json(PlanService::new(db).schluss_vorschau(
            as_i64(arg(args, "layoutId")),
            serde_json::from_value(arg(args, "a").clone()).map_err(wrap)?,
            serde_json::from_value(arg(args, "b").clone()).map_err(wrap)?,
        )?)?,
        "plan_close" => to_json(PlanService::new(db).schliessen(
            as_i64(arg(args, "layoutId")),
            serde_json::from_value(arg(args, "a").clone()).map_err(wrap)?,
            serde_json::from_value(arg(args, "b").clone()).map_err(wrap)?,
        )?)?,
        "plan_remove" => {
            PlanService::new(db).entfernen(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "segmentId")),
            )?;
            Value::Null
        }
        // Beschriften, Verschieben, Umbauen (#494, #496). Keiner der drei steht
        // in `NIE`, und das ist keine Nachlässigkeit: `NIE` sperrt, was sich
        // nicht rückgängig machen lässt. Diese drei ändern eine Zeile, die
        // danach immer noch da ist — kein Stück verschwindet, kein Datensatz
        // wird gelöscht, und seit #497 hängt jede der drei am Gedächtnis.
        "plan_set_label" => {
            PlanService::new(db).beschriften(
                as_i64(arg(args, "layoutId")),
                as_i64(arg(args, "segmentId")),
                args.get("label").and_then(Value::as_str),
            )?;
            Value::Null
        }
        "plan_chain" => to_json(PlanService::new(db).anhang(
            as_i64(arg(args, "layoutId")),
            as_i64(arg(args, "segmentId")),
        )?)?,
        "plan_move" => to_json(PlanService::new(db).verschieben(
            as_i64(arg(args, "layoutId")),
            as_i64(arg(args, "segmentId")),
            serde_json::from_value(arg(args, "toEnd").clone()).map_err(wrap)?,
            &anhangzusage(arg(args, "withChain")),
        )?)?,
        "plan_update_shape" => to_json(PlanService::new(db).umbauen(
            as_i64(arg(args, "layoutId")),
            as_i64(arg(args, "segmentId")),
            &serde_json::from_value(arg(args, "shape").clone()).map_err(wrap)?,
            args.get("itemId").and_then(Value::as_i64),
            &anhangzusage(arg(args, "withChain")),
        )?)?,
        "plan_clear" => to_json(PlanService::new(db).leeren(as_i64(arg(args, "layoutId")))?)?,
        "plan_summary" => to_json(PlanService::new(db).auskunft(as_i64(arg(args, "layoutId")))?)?,
        "plan_stock" => {
            to_json(PlanService::new(db).bestandsabgleich(as_i64(arg(args, "layoutId")))?)?
        }
        "plan_adopt_preview" => {
            to_json(PlanService::new(db).uebernahme_vorschau(as_i64(arg(args, "layoutId")))?)?
        }
        "plan_adopt" => to_json(PlanService::new(db).uebernehmen(
            as_i64(arg(args, "layoutId")),
            serde_json::from_value(arg(args, "mode").clone()).map_err(wrap)?,
        )?)?,
        // Das Gedächtnis des Gleisplans (#497).
        //
        // `plan_undo` und `plan_redo` stehen in `NIE` — die Begründung steht
        // dort und ist die Kompositionslogik von `plan_remove`: Zurücknehmen ist
        // für sich genommen umkehrbar, über die Leitung setzt es sich mit einer
        // erlaubten Planänderung aber zu einem unwiederbringlichen `plan_clear`
        // zusammen. Beantwortet werden sie hier trotzdem, aus demselben Grund
        // wie die Pfadbefehle darunter: die Verteilung ist die eine Stelle, an
        // der ein Befehl ausgeführt wird.
        //
        // `plan_history` ändert nichts und bleibt lesend.
        "plan_undo" => to_json(PlanService::new(db).zuruecknehmen(as_i64(arg(args, "layoutId")))?)?,
        "plan_redo" => to_json(PlanService::new(db).wiederholen(as_i64(arg(args, "layoutId")))?)?,
        "plan_history" => to_json(PlanService::new(db).historie(as_i64(arg(args, "layoutId")))?)?,
        // Die Pfadbefehle des Gleisplans (#445). Sie stehen in `NIE` und werden
        // **vor** der Verteilung abgewiesen — genau wie `export_run` und
        // `import_run`. Beantwortet werden sie hier trotzdem, aus demselben
        // Grund wie jene: die Verteilung ist die eine Stelle, an der ein Befehl
        // ausgeführt wird, und ein Befehl, den sie nicht kennt, wäre eine Lücke
        // und keine Antwort.
        "plan_export" => to_json(PlanService::new(db).ausschreiben(
            as_i64(arg(args, "layoutId")),
            std::path::Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "plan_export_svg" => to_json(PlanService::new(db).als_svg(
            as_i64(arg(args, "layoutId")),
            std::path::Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "plan_export_csv" => to_json(PlanService::new(db).stueckliste_csv(
            as_i64(arg(args, "layoutId")),
            std::path::Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "plan_import_preview" => to_json(eisenbahn_core::services::plan_austausch::vorschau(
            db,
            as_i64(arg(args, "layoutId")),
            std::path::Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "plan_import" => to_json(eisenbahn_core::services::plan_austausch::einlesen(
            db,
            as_i64(arg(args, "layoutId")),
            std::path::Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "train_list" => to_json(TrainService::new(db).list(as_i64(arg(args, "collectionId")))?)?,
        "train_items" => to_json(TrainService::new(db).items(as_i64(arg(args, "id")))?)?,
        "train_overview" => to_json(TrainService::new(db).overview(as_i64(arg(args, "id")))?)?,
        "trains_of_item" => {
            to_json(TrainService::new(db).trains_of_item(as_i64(arg(args, "itemId")))?)?
        }
        "train_create" => to_json(TrainService::new(db).create(
            as_i64(arg(args, "collectionId")),
            &as_str(arg(args, "name")),
            arg(args, "description").as_str(),
        )?)?,
        "train_set_description" => to_json(TrainService::new(db).set_description(
            as_i64(arg(args, "id")),
            args.get("description").and_then(Value::as_str),
        )?)?,
        "train_rename" => to_json(
            TrainService::new(db).rename(as_i64(arg(args, "id")), &as_str(arg(args, "name")))?,
        )?,
        "train_delete" => {
            TrainService::new(db).delete(as_i64(arg(args, "id")))?;
            Value::Null
        }
        "train_attach" => {
            TrainService::new(db)
                .attach_item(as_i64(arg(args, "trainId")), as_i64(arg(args, "itemId")))?;
            Value::Null
        }
        "train_detach" => {
            TrainService::new(db)
                .detach_item(as_i64(arg(args, "trainId")), as_i64(arg(args, "itemId")))?;
            Value::Null
        }
        "spare_part_add" => {
            let fields: SparePartFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(
                MaintenanceService::new(db).add_spare_part(as_i64(arg(args, "itemId")), &fields)?,
            )?
        }
        "spare_part_update" => {
            let fields: SparePartFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(MaintenanceService::new(db).update_spare_part(
                as_i64(arg(args, "itemId")),
                as_i64(arg(args, "id")),
                &fields,
            )?)?
        }
        "spare_part_remove" => {
            MaintenanceService::new(db)
                .delete_spare_part(as_i64(arg(args, "itemId")), as_i64(arg(args, "id")))?;
            Value::Null
        }
        "maintenance_add" => {
            let fields: MaintenanceFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(MaintenanceService::new(db).add_event(as_i64(arg(args, "itemId")), &fields)?)?
        }
        "maintenance_update" => {
            let fields: MaintenanceFields =
                serde_json::from_value(arg(args, "fields").clone()).map_err(wrap)?;
            to_json(MaintenanceService::new(db).update_event(
                as_i64(arg(args, "itemId")),
                as_i64(arg(args, "id")),
                &fields,
            )?)?
        }
        "maintenance_remove" => {
            MaintenanceService::new(db)
                .delete_event(as_i64(arg(args, "itemId")), as_i64(arg(args, "id")))?;
            Value::Null
        }
        "search_values" => to_json(SearchService::new(db).distinct_values(
            as_i64(arg(args, "collectionId")),
            &as_str(arg(args, "field")),
        )?)?,
        "settings_labels" => to_json(SettingsService::new(db).all_labels()?)?,
        "backup_create" => {
            // Das Kennwort kommt mit — bis 1.5.0 nicht (#481). Wer über die
            // Schnittstelle eines mitschickte, bekam eine **unverschlüsselte**
            // Sicherung und keinen Hinweis darauf. Eine Sicherheitszusage, die
            // still gebrochen wird, ist schlimmer als eine, die es nicht gibt.
            let dienst = BackupService::new(&host.data_dir);
            let kennwort = args
                .get("password")
                .and_then(Value::as_str)
                .filter(|wert| !wert.trim().is_empty());
            to_json(match kennwort {
                Some(kennwort) => dienst.create_verschluesselt(db, BackupKind::Manual, kennwort)?,
                // Ohne Kennwort bleibt alles, wie es war — dieselbe Zusage wie
                // im Fenster.
                None => dienst.create(db, BackupKind::Manual)?,
            })?
        }
        "collection_rename" => to_json(
            CollectionService::new(db)
                .rename(as_i64(arg(args, "id")), &as_str(arg(args, "name")))?,
        )?,
        "collection_set_description" => to_json(CollectionService::new(db).set_description(
            as_i64(arg(args, "id")),
            args.get("description").and_then(Value::as_str),
        )?)?,
        "collection_contents" => {
            to_json(CollectionService::new(db).contents(as_i64(arg(args, "id")))?)?
        }
        "collection_delete" => {
            let mode = if args
                .get("includingContents")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                DeleteMode::IncludingContents
            } else {
                DeleteMode::OnlyIfEmpty
            };
            CollectionService::new(db).delete(as_i64(arg(args, "id")), mode)?;
            Value::Null
        }
        "media_attach" => to_json(media().attach(
            as_i64(arg(args, "itemId")),
            Path::new(&as_str(arg(args, "path"))),
        )?)?,
        "media_remove" => {
            media().remove(
                media_kind(&as_str(arg(args, "kind")))?,
                as_i64(arg(args, "id")),
            )?;
            Value::Null
        }
        "media_set_primary" => {
            media().set_primary_image(as_i64(arg(args, "id")))?;
            Value::Null
        }
        "media_set_title" => {
            media().set_title(
                media_kind(&as_str(arg(args, "kind")))?,
                as_i64(arg(args, "id")),
                args.get("title").and_then(Value::as_str),
            )?;
            Value::Null
        }
        "media_path" => {
            let service = media();
            let entry = service.get(
                media_kind(&as_str(arg(args, "kind")))?,
                as_i64(arg(args, "id")),
            )?;
            Value::String(service.resolve(&entry)?.to_string_lossy().into_owned())
        }
        "media_primary_images" => {
            to_json(media().primary_images(as_i64(arg(args, "collectionId")))?)?
        }
        "media_reorder" => {
            let ids: Vec<i64> = arg(args, "ids")
                .as_array()
                .map(|values| values.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default();
            media().reorder(media_kind(&as_str(arg(args, "kind")))?, &ids)?;
            Value::Null
        }
        "item_purge" => {
            ItemService::new(db).purge(as_i64(arg(args, "id")), &media())?;
            Value::Null
        }
        // Über die **ganze** Datenbank, wie im Fenster (#481).
        //
        // Hier stand `in_collection(1)` und `TrainService::list(1)`. Wer mehr
        // als eine Sammlung führt, bekam über die Schnittstelle **und über
        // MCP** falsche Zahlen — und zwar ohne Fehler, also unbemerkt. Ein
        // Sprachmodell rechnet damit weiter.
        "collection_summary" => {
            let zaehle = |abfrage: &'static str| -> Result<i64, AppError> {
                db.with_connection(|conn| conn.query_row(abfrage, [], |row| row.get(0)))
                    .map_err(|error| {
                        AppError::new(eisenbahn_core::db::failure_spec(&error))
                            .with_reason_en(
                                "Der Bestand Ihrer Sammlung ließ sich nicht ermitteln.",
                                "The stock of your collection could not be determined.",
                            )
                            .with_detail("count_failed")
                    })
            };
            json!({
                "schema_version": db.schema_version(),
                "collections": zaehle("SELECT count(*) FROM collections")?,
                "items": zaehle("SELECT count(*) FROM items WHERE deleted_at IS NULL")?,
                "trains": zaehle("SELECT count(*) FROM trains")?,
            })
        }
        "collection_reorder" => {
            CollectionService::new(db).reorder(&ids(args, "ids"))?;
            Value::Null
        }
        "item_change_collection" => to_json(
            ItemService::new(db)
                .change_collection(as_i64(arg(args, "id")), as_i64(arg(args, "collectionId")))?,
        )?,
        "spare_part_stock" => {
            to_json(MaintenanceService::new(db).stock(as_i64(arg(args, "collectionId")))?)?
        }
        "maintenance_intervals" => {
            to_json(MaintenanceService::new(db).intervals(as_i64(arg(args, "itemId")))?)?
        }
        "search_statistics" => {
            let query: SearchQuery =
                serde_json::from_value(arg(args, "query").clone()).map_err(wrap)?;
            to_json(SearchService::new(db).statistics(&query)?)?
        }
        "item_duplicates" => {
            to_json(ItemService::new(db).duplicates(as_i64(arg(args, "collectionId")))?)?
        }
        "item_address_conflicts" => {
            to_json(ItemService::new(db).address_conflicts(as_i64(arg(args, "collectionId")))?)?
        }
        "train_reorder" => {
            TrainService::new(db).reorder(as_i64(arg(args, "trainId")), &ids(args, "itemIds"))?;
            Value::Null
        }
        "catalog_overview" => {
            to_json(CatalogService::new(db).overview(as_i64(arg(args, "collectionId")))?)?
        }
        "catalog_setting" => to_json(CatalogService::new(db).setting(
            &as_str(arg(args, "field")),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_all_entries" => to_json(CatalogService::new(db).all_entries(
            &as_str(arg(args, "field")),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_add" => to_json(CatalogService::new(db).add(
            &as_str(arg(args, "field")),
            catalog_target(opt_i64(arg(args, "collectionId"))),
            &as_str(arg(args, "value")),
        )?)?,
        "catalog_rename" => to_json(
            CatalogService::new(db)
                .rename(as_i64(arg(args, "entryId")), &as_str(arg(args, "value")))?,
        )?,
        "catalog_reorder" => {
            CatalogService::new(db).reorder(
                &as_str(arg(args, "field")),
                as_i64(arg(args, "collectionId")),
                &ids(args, "entryIds"),
            )?;
            Value::Null
        }
        "catalog_usage" => to_json(CatalogService::new(db).usage(as_i64(arg(args, "entryId")))?)?,
        "catalog_delete" => {
            let ersatz = arg(args, "replacement").as_str().map(str::to_owned);
            to_json(
                CatalogService::new(db).delete(as_i64(arg(args, "entryId")), ersatz.as_deref())?,
            )?
        }
        "catalog_set_active" => {
            CatalogService::new(db)
                .set_active(as_i64(arg(args, "entryId")), as_bool(arg(args, "active")))?;
            Value::Null
        }
        "catalog_set_hidden" => {
            CatalogService::new(db).set_hidden(
                as_i64(arg(args, "entryId")),
                as_i64(arg(args, "collectionId")),
                as_bool(arg(args, "hidden")),
            )?;
            Value::Null
        }
        "catalog_set_setting" => {
            CatalogService::new(db).set_setting(
                &as_str(arg(args, "field")),
                opt_i64(arg(args, "collectionId")),
                as_bool(arg(args, "enabled")),
                catalog_scope(&as_str(arg(args, "scope")))?,
            )?;
            Value::Null
        }
        "catalog_clear_setting" => {
            CatalogService::new(db).clear_setting(
                &as_str(arg(args, "field")),
                as_i64(arg(args, "collectionId")),
            )?;
            Value::Null
        }
        "catalog_existing_values" => to_json(CatalogService::new(db).existing_values(
            &as_str(arg(args, "field")),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_adopt" => {
            let werte = strings(args, "values");
            let geliehen: Vec<&str> = werte.iter().map(String::as_str).collect();
            to_json(CatalogService::new(db).adopt(
                &as_str(arg(args, "field")),
                catalog_target(opt_i64(arg(args, "collectionId"))),
                &geliehen,
            )?)?
        }
        "catalog_foreign_values" => to_json(CatalogService::new(db).foreign_values(
            &as_str(arg(args, "field")),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_map_value" => to_json(CatalogService::new(db).map_value(
            &as_str(arg(args, "field")),
            as_i64(arg(args, "collectionId")),
            &as_str(arg(args, "from")),
            &as_str(arg(args, "to")),
        )?)?,
        "catalog_export" => to_json(CatalogService::new(db).export(
            std::path::Path::new(&as_str(arg(args, "path"))),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_import_preview" => to_json(CatalogService::new(db).import_preview(
            std::path::Path::new(&as_str(arg(args, "path"))),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "catalog_import" => to_json(CatalogService::new(db).import(
            std::path::Path::new(&as_str(arg(args, "path"))),
            as_i64(arg(args, "collectionId")),
        )?)?,
        "settings_set_label" => {
            SettingsService::new(db)
                .set_label(&as_str(arg(args, "field")), &as_str(arg(args, "label")))?;
            Value::Null
        }
        "import_preview" => {
            to_json(ImportExportService::new(db).preview(Path::new(&as_str(arg(args, "path"))))?)?
        }
        "import_run" => {
            let mapping = arg(args, "mapping")
                .as_object()
                .map(|map| {
                    map.iter()
                        .filter_map(|(column, field)| {
                            field.as_str().map(|f| (column.clone(), f.to_owned()))
                        })
                        .collect::<std::collections::BTreeMap<_, _>>()
                })
                .unwrap_or_default();
            to_json(ImportExportService::new(db).import(
                Path::new(&as_str(arg(args, "path"))),
                as_i64(arg(args, "collectionId")),
                Area::parse(&as_str(arg(args, "area")))?,
                &mapping,
            )?)?
        }
        "export_run" => {
            let query: SearchQuery =
                serde_json::from_value(arg(args, "query").clone()).map_err(wrap)?;
            let fields: Vec<String> = arg(args, "fields")
                .as_array()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            to_json(ImportExportService::new(db).export(
                Path::new(&as_str(arg(args, "path"))),
                &query,
                &fields,
                as_bool(arg(args, "english")),
            )?)?
        }
        "legacy_inspect" => {
            to_json(LegacyImportService::new(db).inspect(Path::new(&as_str(arg(args, "path"))))?)?
        }
        "legacy_import" => to_json(
            LegacyImportService::new(db).import(Path::new(&as_str(arg(args, "path"))), &media())?,
        )?,

        // Loud, not silent: a `null` here would look like an empty answer.
        _ => {
            return Err(AppError::new(&catalog::API_UNKNOWN_COMMAND)
                .with_detail("dispatch_unknown_command"))
        }
    };

    Ok(value)
}

/// The commands that need no open collection.
///
/// They have to work while it is locked, damaged or not chosen yet — that is
/// exactly when the user reaches for the list of backups, the diagnostics or
/// another profile. `None` means: not one of these.
pub fn without_collection(
    data_dir: &Path,
    command: &str,
    args: &Value,
) -> Result<Option<Value>, AppError> {
    let value = match command {
        "app_info" => json!({
            "name": eisenbahn_core::APP_NAME,
            "identifier": eisenbahn_core::APP_IDENTIFIER,
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        }),
        "maintenance_kinds" => to_json(
            EventType::offered()
                .into_iter()
                .map(|kind| kind.as_str().to_owned())
                .collect::<Vec<_>>(),
        )?,
        "catalog_fields" => to_json(CATALOGABLE_FIELDS)?,
        "export_fields" => {
            let englisch = args
                .get("english")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            to_json(eisenbahn_core::services::settings::field_labels(englisch))?
        }
        "export_diagnostics" => {
            let log_dir = eisenbahn_core::paths::log_dir()?;
            let ziel = data_dir.join("diagnose");
            let pfad = eisenbahn_core::diagnostics::write_bundle(&log_dir, &ziel, DIAGNOSEPAKET)?;
            Value::String(pfad.to_string_lossy().into_owned())
        }
        "backup_list" => to_json(BackupService::new(data_dir).list()?)?,
        "backup_inspect" => {
            let service = BackupService::new(data_dir);
            to_json(service.inspect_named(&as_str(arg(args, "filename")))?)?
        }
        "backup_bring_in" => to_json(
            BackupService::new(data_dir)
                .bring_in(std::path::Path::new(&as_str(arg(args, "path"))))?,
        )?,
        "backup_copy_to" => {
            BackupService::new(data_dir).copy_to(
                &as_str(arg(args, "filename")),
                std::path::Path::new(&as_str(arg(args, "target"))),
            )?;
            Value::Null
        }
        // Profile (#361).
        "profile_state" => json!({
            "profiles": ProfileService::list()?,
            "mfa": ProfileService::list()?
                .into_iter()
                .filter(|p| ProfileService::verlangt_mfa(&p.slug).unwrap_or(true))
                .map(|p| p.slug)
                .collect::<Vec<_>>(),
            "choose": ProfileService::wird_gewaehlt()?,
            "last": ProfileService::last_opened()?,
            "active": eisenbahn_core::paths::active_profile(),
            // Dieselbe Auskunft wie im Fenster und aus derselben Quelle: dem
            // Gedächtnis des Starts (#489). **Nicht** `startbefund()` — der
            // stellte den Datenordner des laufenden Prozesses um, und zwar
            // ausgelöst von einem Aufruf über die Leitung.
            "befund": ProfileService::gemerkter_befund()
                .stoerung()
                .map(|fehler| fehler.to_user_error()),
        }),
        "profile_create" => to_json(ProfileService::create(&as_str(arg(args, "name")))?)?,
        "profile_rename" => {
            ProfileService::rename(&as_str(arg(args, "slug")), &as_str(arg(args, "name")))?;
            Value::Null
        }
        "profile_remove" => {
            ProfileService::remove(&as_str(arg(args, "slug")))?;
            Value::Null
        }
        "profile_folder" => Value::String(
            ProfileService::folder(&as_str(arg(args, "slug")))?
                .to_string_lossy()
                .into_owned(),
        ),
        // Der zweite Faktor (#362).
        "profile_mfa_prepare" => {
            to_json(ProfileService::mfa_vorbereiten(&as_str(arg(args, "slug")))?)?
        }
        "profile_mfa_enable" => to_json(ProfileService::mfa_einschalten(
            &as_str(arg(args, "slug")),
            &as_str(arg(args, "secret")),
            &as_str(arg(args, "code")),
        )?)?,
        "profile_mfa_disable" => {
            ProfileService::mfa_ausschalten(
                &as_str(arg(args, "slug")),
                &as_str(arg(args, "code")),
            )?;
            Value::Null
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}
