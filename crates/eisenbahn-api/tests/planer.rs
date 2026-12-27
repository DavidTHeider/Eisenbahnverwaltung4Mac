//! The commands of the 1.6.0 planner, called for real (#593).
//!
//! What they do is tested in the core. Here it is about the way there: the
//! names of the arguments and the shape of the answers, which the Swift side
//! relies on and no compiler checks.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use serde_json::{json, Value};

struct Aufbau {
    host: eisenbahn_api::Kontext,
    ordner: std::path::PathBuf,
    anlage: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ordner);
    }
}

fn aufbau(name: &str) -> Aufbau {
    let ordner = std::env::temp_dir().join(format!("ebv-planer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ordner);
    std::fs::create_dir_all(&ordner).unwrap();
    let db = std::sync::Arc::new(
        eisenbahn_core::db::Database::open(&ordner.join("plan.db")).expect("Sammlung"),
    );
    let host = eisenbahn_api::Kontext {
        db,
        data_dir: ordner.clone(),
    };
    eisenbahn_api::dispatch(&host, "workspace", &json!({})).expect("Arbeitsbereich");
    let mut a = Aufbau {
        host,
        ordner,
        anlage: 0,
    };
    a.anlage = a.ruf(
        "layout_create",
        json!({ "collectionId": 1, "fields": { "name": "Kellerbahn", "gauge": "H0" } }),
    )["id"]
        .as_i64()
        .unwrap();
    a
}

impl Aufbau {
    fn versuch(&self, befehl: &str, mut argumente: Value) -> Result<Value, String> {
        argumente["layoutId"] = json!(self.anlage);
        eisenbahn_api::dispatch(&self.host, befehl, &argumente)
            .map_err(|fehler| fehler.to_user_error().code.to_owned())
    }

    fn ruf(&self, befehl: &str, argumente: Value) -> Value {
        self.versuch(befehl, argumente)
            .unwrap_or_else(|code| panic!("{befehl}: {code}"))
    }

    fn anzahl(&self) -> usize {
        self.ruf("plan_view", json!({}))["stuecke"]
            .as_array()
            .unwrap()
            .len()
    }
}

#[test]
fn die_gleisliste_bringt_alles_zum_zeichnen_mit() {
    let a = aufbau("liste");
    let liste = a.ruf("track_library", json!({}));
    let system = &liste[0];
    assert_eq!(system["kennung"], "maerklin-c");
    let weiche = system["stuecke"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stueck| stueck["artikel"] == "maerklin-c/24611")
        .unwrap();
    assert_eq!(weiche["name"], "Weiche links 24,3°");
    assert_eq!(weiche["linien"].as_array().unwrap().len(), 2);
    assert_eq!(weiche["enden"].as_array().unwrap().len(), 3);
}

#[test]
fn ein_plan_entsteht_ueber_die_befehle() {
    let a = aufbau("bauen");
    let ids = a.ruf(
        "plan_place",
        json!({ "pieces": [{ "artikel": "maerklin-c/24188" }, { "artikel": "maerklin-c/24130", "rechts": true }] }),
    );
    let ids: Vec<i64> = serde_json::from_value(ids).unwrap();
    let mehr = a.ruf(
        "plan_place",
        json!({
            "at": { "segment_id": ids[1], "nummer": 1 },
            "myEnd": 2,
            "pieces": [{ "artikel": "maerklin-c/24611" }],
        }),
    );
    let weiche = mehr[0].as_i64().unwrap();
    let ansicht = a.ruf("plan_view", json!({}));
    assert_eq!(ansicht["offene_enden"].as_array().unwrap().len(), 3);
    assert_eq!(ansicht["historie"]["zurueck"], 2);
    let erstes = &ansicht["stuecke"][0];
    for feld in [
        "id",
        "lage",
        "bauform",
        "hoehe",
        "linien",
        "enden",
        "steigung_prozent",
        "item_id",
        "name",
        "artikel",
        "label",
    ] {
        assert!(erstes.get(feld).is_some(), "{feld} fehlt");
    }

    a.ruf("plan_turn", json!({ "segmentId": weiche }));
    a.ruf("plan_mirror", json!({ "ids": ids }));
    let mitgegangen = a.ruf(
        "plan_exchange",
        json!({ "segmentId": ids[0], "piece": { "artikel": "maerklin-c/24172" } }),
    );
    assert_eq!(mitgegangen, 1);
    let kopie = a.ruf("plan_duplicate", json!({ "ids": ids, "objectIds": [] }));
    assert_eq!(kopie["ids"].as_array().unwrap().len(), 2);
    a.ruf(
        "plan_shift",
        json!({
            "ids": kopie["ids"],
            "objectIds": [],
            "movement": {
                "von": { "x_mm": 0, "y_mm": 0, "richtung_grad": 0 },
                "nach": { "x_mm": 0, "y_mm": -400, "richtung_grad": 0 },
            },
        }),
    );
    a.ruf(
        "plan_delete",
        json!({ "ids": kopie["ids"], "objectIds": [] }),
    );
    assert_eq!(a.anzahl(), 3);

    a.ruf(
        "plan_set_heights",
        json!({ "ids": ids, "from": 0, "to": 9 }),
    );
    let strecke = a.ruf("plan_path", json!({ "ids": ids }));
    assert_eq!(strecke["reihenfolge"], json!(ids));
    assert_eq!(strecke["ende"]["hoehe_mm"], 9.0);
    // Forgetting the height is not the same as asking for level zero.
    assert_eq!(
        a.versuch("plan_set_heights", json!({ "ids": ids, "from": 0 }))
            .unwrap_err(),
        "EBV-PLAN-0022"
    );
}

#[test]
fn einrasten_nennt_das_eigene_und_das_fremde_ende() {
    let a = aufbau("einrasten");
    let stueck = json!({ "pieces": [{ "artikel": "piko-a/55200" }] });
    let fest = a.ruf("plan_place", stueck.clone())[0].clone();
    let lose = a.ruf("plan_place", stueck)[0].clone();
    let ursprung = json!({ "x_mm": 0, "y_mm": 0, "richtung_grad": 0 });
    a.ruf(
        "plan_shift",
        json!({
            "ids": [lose],
            "objectIds": [],
            "movement": { "von": ursprung, "nach": ursprung },
            "snap": [{ "segment_id": lose, "nummer": 0 }, { "segment_id": fest, "nummer": 1 }],
        }),
    );
    let offen = a.ruf("plan_view", json!({}))["offene_enden"].clone();
    assert_eq!(offen.as_array().unwrap().len(), 2);
}

#[test]
fn vorlage_luecke_pruefung_teile() {
    let a = aufbau("rest");
    let ids = a.ruf(
        "plan_template",
        json!({ "system": "piko-a", "template": "ausweichgleis", "straights": 2 }),
    );
    assert_eq!(a.ruf("plan_check", json!({})), json!([]));
    a.ruf("plan_delete", json!({ "ids": [ids[1]], "objectIds": [] }));
    let befunde = a.ruf("plan_check", json!({}));
    assert_eq!(befunde[0]["art"], "offenes_ende");

    let offen = a.ruf("plan_view", json!({}))["offene_enden"].clone();
    let ende = |nummer: usize| json!({ "segment_id": offen[nummer]["segment_id"], "nummer": offen[nummer]["nummer"] });
    let wege = a.ruf(
        "plan_bridge",
        json!({ "system": "piko-a", "a": ende(0), "b": ende(1) }),
    );
    assert_eq!(wege[0]["stuecke"][0]["artikel"], "piko-a/55201");

    let teile = a.ruf("plan_parts", json!({}));
    let artikel = teile[0]["artikel"].clone();
    a.ruf(
        "plan_set_stock",
        json!({ "article": artikel, "quantity": 100 }),
    );
    assert_eq!(
        a.versuch("plan_set_stock", json!({ "article": artikel }))
            .unwrap_err(),
        "EBV-LAYOUT-0004"
    );
    let danach = a.ruf("plan_parts", json!({}));
    let zeile = danach
        .as_array()
        .unwrap()
        .iter()
        .find(|zeile| zeile["artikel"] == artikel)
        .unwrap();
    assert_eq!(
        (&zeile["vorhanden"], &zeile["fehlt"]),
        (&json!(100), &json!(0))
    );
    let bericht = a.ruf("plan_wish", json!({}));
    assert_eq!(
        bericht["angelegt"].as_u64().unwrap() as usize,
        teile.as_array().unwrap().len() - 1
    );
}

#[test]
fn gleise_der_sammlung_stehen_zum_verlegen_bereit() {
    let a = aufbau("sammlung");
    a.ruf(
        "item_create",
        json!({ "collectionId": 1, "area": "Sammlung", "fields": {
            "name": "Gerade 230", "track_kind": "Gerade", "track_length_mm": 230.0,
        }}),
    );
    let gleise = a.ruf("plan_collection_tracks", json!({}));
    assert_eq!(gleise[0]["name"], "Gerade 230");
    a.ruf(
        "plan_place",
        json!({ "pieces": [{ "bauform": gleise[0]["bauform"], "item_id": gleise[0]["item_id"] }] }),
    );
    assert_eq!(a.anzahl(), 1);
}

#[test]
fn ein_objekt_geht_hin_und_zurueck() {
    let a = aufbau("objekt");
    let mut objekt = a.ruf(
        "plan_save_object",
        json!({ "object": {
            "art": "gebaeude", "x_mm": 10, "y_mm": 20, "breite_mm": 200, "tiefe_mm": 100,
            "drehung_grad": 0, "text": "Lokschuppen",
        }}),
    );
    objekt["x_mm"] = json!(50.0);
    a.ruf("plan_save_object", json!({ "object": objekt }));
    let objekte = a.ruf("plan_view", json!({}))["objekte"].clone();
    assert_eq!(objekte.as_array().unwrap().len(), 1);
    assert_eq!(objekte[0]["x_mm"], 50.0);
    assert_eq!(objekte[0]["text"], "Lokschuppen");
}
