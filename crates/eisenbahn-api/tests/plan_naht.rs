//! Die neuen Planbefehle gehen wirklich durch die Verteilung (#494, #496).
//!
//! # Warum das nicht schon abgedeckt ist
//!
//! `vollstaendigkeit.rs` hält fest, dass es zu jedem angemeldeten Befehl einen
//! Arm gibt. `gestalt.rs` hält fest, dass Fenster und Verteilung dieselben
//! **Namen** entgegennehmen. Beide lesen Quelltext; keiner führt etwas aus.
//!
//! Genau dazwischen liegt der Fehler, den niemand sieht: ein Arm, der
//! `withChain` liest, während der Aufrufer `with_chain` schickt, oder einer,
//! der ein `Endkennung`-Objekt aus einer Zahl entpacken will. Er meldet sich
//! nicht beim Übersetzen und nicht bei den Wächtern, sondern beim ersten
//! Fremdprogramm, das ihn ruft.
//!
//! Diese Strecke ruft die vier Befehle deshalb **wirklich** — gegen eine echte
//! Sammlung, über dieselbe Verteilung, die auch die Schnittstelle benutzt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    // Ein fehlgreifender Index ist hier selbst der Befund: Wer eine Kette aus
    // drei Stücken legt und zwei zurückbekommt, soll rot sehen und nicht in
    // einer `.get()`-Kette verschwinden.
    clippy::indexing_slicing
)]

use serde_json::{json, Value};

struct Aufbau {
    host: eisenbahn_api::Kontext,
    ordner: std::path::PathBuf,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ordner);
    }
}

fn aufbau(name: &str) -> Aufbau {
    let ordner = std::env::temp_dir().join(format!(
        "ebv-plannaht-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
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
    Aufbau { host, ordner }
}

impl Aufbau {
    fn ruf(&self, befehl: &str, argumente: &Value) -> Value {
        eisenbahn_api::dispatch(&self.host, befehl, argumente)
            .unwrap_or_else(|fehler| panic!("{befehl}: {}", fehler.to_user_error().code))
    }

    /// Eine Anlage und eine Kette aus `n` Geraden zu 100 mm.
    fn kette(&self, n: usize) -> (i64, Vec<i64>) {
        let anlage = self.ruf(
            "layout_create",
            &json!({ "collectionId": 1, "fields": { "name": "Kellerbahn" } }),
        )["id"]
            .as_i64()
            .expect("Anlage");

        let mut ids = Vec::with_capacity(n);
        let mut vorheriges: Option<i64> = None;
        for _ in 0..n {
            let gelegt = self.ruf(
                "plan_append",
                &json!({
                    "layoutId": anlage,
                    "at": vorheriges,
                    "atEnd": 1,
                    "shape": { "Gerade": { "laenge_mm": 100.0 } },
                }),
            );
            let id = gelegt["id"].as_i64().expect("Kennung des Stücks");
            vorheriges = Some(id);
            ids.push(id);
        }
        (anlage, ids)
    }

    fn stuecke(&self, anlage: i64) -> Vec<Value> {
        self.ruf("plan_segments", &json!({ "layoutId": anlage }))
            .as_array()
            .expect("Stückliste")
            .clone()
    }
}

#[test]
fn beschriften_geht_durch_die_verteilung() {
    let a = aufbau("beschriften");
    let (anlage, ids) = a.kette(1);

    a.ruf(
        "plan_set_label",
        &json!({ "layoutId": anlage, "segmentId": ids[0], "label": "Bahnhof Nord" }),
    );

    assert_eq!(a.stuecke(anlage)[0]["label"], json!("Bahnhof Nord"));

    // Und ohne `label` fällt sie wieder weg.
    a.ruf(
        "plan_set_label",
        &json!({ "layoutId": anlage, "segmentId": ids[0] }),
    );
    assert_eq!(a.stuecke(anlage)[0]["label"], Value::Null);
}

#[test]
fn der_anhang_geht_durch_die_verteilung() {
    let a = aufbau("anhang");
    let (anlage, ids) = a.kette(4);

    let auskunft = a.ruf(
        "plan_chain",
        &json!({ "layoutId": anlage, "segmentId": ids[1] }),
    );

    assert_eq!(auskunft["mitgehende"], json!(2));
    assert_eq!(auskunft["im_kreis"], json!(false));
}

#[test]
fn verschieben_geht_durch_die_verteilung() {
    // Die Angabe des Ziels ist ein **Objekt** und keine Zahl. Wer das im Arm
    // falsch entpackt, merkt es an keinem Wächter.
    let a = aufbau("verschieben");
    let (anlage, ids) = a.kette(3);

    let bericht = a.ruf(
        "plan_move",
        &json!({
            "layoutId": anlage,
            "segmentId": ids[1],
            "toEnd": { "segment_id": ids[0], "nummer": 0 },
            // Die Zusage nennt die Stücke, die `plan_chain` genannt hat — kein
            // bloßes `true` mehr (#496, Nachlese).
            "withChain": [ids[2]],
        }),
    );

    assert_eq!(bericht["mitgegangen"], json!(1));
    let stuecke = a.stuecke(anlage);
    assert_eq!(stuecke[1]["lage"]["richtung_grad"], json!(180.0));
}

#[test]
fn umbauen_geht_durch_die_verteilung() {
    let a = aufbau("umbauen");
    let (anlage, ids) = a.kette(2);

    let bericht = a.ruf(
        "plan_update_shape",
        &json!({
            "layoutId": anlage,
            "segmentId": ids[0],
            "shape": { "Gerade": { "laenge_mm": 150.0 } },
            "withChain": [ids[1]],
        }),
    );

    assert_eq!(bericht["mitgegangen"], json!(1));
    assert_eq!(a.stuecke(anlage)[1]["lage"]["x_mm"], json!(150.0));
}

#[test]
fn eine_absage_kommt_als_typisierter_fehler_heraus() {
    // Ohne `withChain` wird abgewiesen, sobald etwas hängt — und zwar mit dem
    // Code, den die Oberfläche kennt, nicht als roher Datenbankfehler.
    let a = aufbau("absage");
    let (anlage, ids) = a.kette(3);

    let fehler = eisenbahn_api::dispatch(
        &a.host,
        "plan_move",
        &json!({
            "layoutId": anlage,
            "segmentId": ids[0],
            "toEnd": { "segment_id": ids[2], "nummer": 1 },
            "withChain": null,
        }),
    )
    .expect_err("Ein Ziel im eigenen Anhang muss abgewiesen werden");

    assert_eq!(fehler.to_user_error().code, "EBV-PLAN-0017");
}

#[test]
fn eine_veraltete_zusage_kommt_auch_durch_die_verteilung_als_absage() {
    // Der Arm liest `withChain` seit #496 (Nachlese) als **Liste** und nicht
    // mehr als Ja/Nein. Wer sie falsch entpackt, merkt es an keinem Wächter —
    // die Zusage ginge dann als „keine" durch, und der Nutzer bekäme
    // `EBV-PLAN-0016` statt seines Verschiebens.
    let a = aufbau("zusage");
    let (anlage, ids) = a.kette(3);

    // Die Zusage stimmt: das Verschieben geht durch.
    let bericht = a.ruf(
        "plan_move",
        &json!({
            "layoutId": anlage,
            "segmentId": ids[1],
            "toEnd": { "segment_id": ids[0], "nummer": 0 },
            "withChain": [ids[2]],
        }),
    );
    assert_eq!(bericht["mitgegangen"], json!(1));

    // Und eine, die die Zeichnung nicht mehr trifft, wird abgewiesen.
    let fehler = eisenbahn_api::dispatch(
        &a.host,
        "plan_move",
        &json!({
            "layoutId": anlage,
            "segmentId": ids[1],
            "toEnd": { "segment_id": ids[0], "nummer": 1 },
            "withChain": [],
        }),
    )
    .expect_err("Eine Zusage, die den Anhang nicht mehr nennt, muss abgewiesen werden");

    assert_eq!(fehler.to_user_error().code, "EBV-PLAN-0020");
}
