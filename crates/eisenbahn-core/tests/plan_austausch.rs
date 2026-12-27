//! Einen Gleisplan aus- und einlesen (#445).
//!
//! Drei Wege hinaus, einer herein — und der eine herein mit Vorschau, wie jeder
//! Import in diesem Programm.
//!
//! **Fremde** Formate bleiben ausgeschlossen: ein halb gelesenes Fremdformat verspricht mehr, als es
//! hält, und der Nutzer merkt es erst, wenn seine Weichen falsch liegen.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::gleis::{Bauform, Hoehe, Lage};
use eisenbahn_core::services::layout::{LayoutFields, LayoutService};
use eisenbahn_core::services::plan::{Einzulegendes, PlanService};
use eisenbahn_core::services::plan_austausch::{
    einlesen, vorschau, PlanDatei, FASSUNG, MAX_PLAN_BYTES,
};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Aufbau {
    db: Database,
    dir: PathBuf,
    sammlung: i64,
    anlage: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-austausch-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let anlage = LayoutService::new(&db)
        .create(
            sammlung,
            &LayoutFields {
                name: "Kellerbahn".to_owned(),
                description: None,
                gauge: Some("H0".to_owned()),
                track_system: Some("Roco Line".to_owned()),
            },
        )
        .unwrap()
        .id;
    Aufbau {
        db,
        dir,
        sammlung,
        anlage,
    }
}

impl Aufbau {
    fn plan(&self) -> PlanService<'_> {
        PlanService::new(&self.db)
    }

    fn gleis(&self, name: &str, artikelnummer: &str) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.article_number = Some(artikelnummer.to_owned());
        felder.manufacturer = Some("Roco".to_owned());
        felder.track_kind = Some("Bogen".to_owned());
        felder.track_radius_mm = Some(437.5);
        felder.track_angle_deg = Some(30.0);
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }

    fn bogen(&self) -> Bauform {
        Bauform::Bogen {
            radius_mm: 437.5,
            winkel_grad: 30.0,
        }
    }

    /// Ein Kreis aus zwölf Bögen, jeder mit demselben Datensatz.
    fn kreis(&self, item: Option<i64>) {
        let mut vorher: Option<i64> = None;
        for _ in 0..12 {
            vorher = Some(
                self.plan()
                    .ansetzen(self.anlage, vorher, &self.bogen(), item)
                    .unwrap()
                    .id,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Hinaus
// ---------------------------------------------------------------------------

#[test]
fn der_plan_geht_als_eigene_datei_hinaus() {
    let a = aufbau("json");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));

    let ziel = a.dir.join("kellerbahn.ebvgleis");
    let anzahl = a.plan().ausschreiben(a.anlage, &ziel).unwrap();

    assert_eq!(anzahl, 12);
    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    let datei: PlanDatei = serde_json::from_str(&inhalt).unwrap();

    // Die Fassung steht im Kopf. Ohne sie ist eine Datei, die in zwei Jahren
    // anders aussieht, nicht von einer verdorbenen zu unterscheiden.
    assert_eq!(datei.fassung, 2);
    assert_eq!(datei.anlage.name, "Kellerbahn");
    assert_eq!(datei.segmente.len(), 12);
}

#[test]
fn ein_stueck_traegt_seine_artikelnummer_und_nicht_seine_kennung() {
    // Die Kennung eines Datensatzes gilt nur in **dieser** Sammlung. Eine Datei,
    // die sie trüge, verknüpfte beim Einlesen irgendetwas — vermutlich eine Lok.
    let a = aufbau("artikelnummer");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));

    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();
    let datei: PlanDatei = serde_json::from_str(&std::fs::read_to_string(&ziel).unwrap()).unwrap();

    let erstes = &datei.segmente[0];
    assert_eq!(erstes.artikelnummer.as_deref(), Some("42522"));
    assert_eq!(erstes.hersteller.as_deref(), Some("Roco"));
    let roh = std::fs::read_to_string(&ziel).unwrap();
    assert!(
        !roh.contains("item_id"),
        "Eine Kennung dieser Sammlung gehört nicht in eine Datei, die woanders gelesen wird"
    );
}

#[test]
fn der_plan_geht_auch_als_svg_hinaus() {
    // Der ehrliche Austausch: SVG zeigt jedem, was gemeint ist, und behauptet
    // nicht, wieder einlesbar zu sein.
    let a = aufbau("svg");
    a.kreis(None);

    let ziel = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(inhalt.starts_with("<?xml") || inhalt.starts_with("<svg"));
    assert!(inhalt.contains("viewBox"));
    // Zwölf Bögen, jeder als Kreisbogen und nicht als Sehne.
    assert_eq!(inhalt.matches(" A ").count(), 12);
    assert!(!inhalt.contains("NaN"));
    // Der Maßstab gehört dazu — ein Ausdruck ohne ihn ist ein Bild.
    assert!(inhalt.contains("mm"));
}

#[test]
fn die_stueckliste_geht_als_csv_hinaus() {
    let a = aufbau("csv");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));

    let ziel = a.dir.join("liste.csv");
    a.plan().stueckliste_csv(a.anlage, &ziel).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(inhalt.contains("42522"), "{inhalt}");
    assert!(inhalt.contains("12"), "{inhalt}");
}

// ---------------------------------------------------------------------------
// Herein
// ---------------------------------------------------------------------------

#[test]
fn ein_ausgelesener_plan_kommt_unveraendert_zurueck() {
    // Der Rundlauf: was hinausgeht, muss wieder hereinkommen. Sonst ist der
    // Export ein Bild und kein Austausch.
    let a = aufbau("rundlauf");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));
    let vorher = a.plan().segmente(a.anlage).unwrap();

    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();
    a.plan().leeren(a.anlage).unwrap();
    let bericht = einlesen(&a.db, a.anlage, &ziel).unwrap();

    assert_eq!(bericht.gelegt, 12);
    assert_eq!(bericht.ohne_datensatz, 0);
    let nachher = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(nachher.len(), vorher.len());
    for (alt, neu) in vorher.iter().zip(nachher.iter()) {
        assert!((alt.segment.lage.x_mm - neu.segment.lage.x_mm).abs() < 0.01);
        assert!((alt.segment.lage.y_mm - neu.segment.lage.y_mm).abs() < 0.01);
        assert_eq!(alt.segment.bauform, neu.segment.bauform);
        assert_eq!(
            alt.item.as_ref().map(|i| i.id),
            neu.item.as_ref().map(|i| i.id)
        );
    }
}

#[test]
fn ein_unbekannter_artikel_laesst_das_stueck_ohne_datensatz_liegen() {
    // Ein Import, der stillschweigend die falsche Lok verknüpft, ist schlimmer
    // als einer, der eine Lücke lässt.
    let a = aufbau("fremder-artikel");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));
    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();

    // Eine zweite Sammlung, die den Artikel nicht kennt.
    let zweite = CollectionService::new(&a.db).create("Fremd", None).unwrap();
    let fremde_anlage = LayoutService::new(&a.db)
        .create(
            zweite.id,
            &LayoutFields {
                name: "Andere".to_owned(),
                ..LayoutFields::default()
            },
        )
        .unwrap()
        .id;

    let bericht = einlesen(&a.db, fremde_anlage, &ziel).unwrap();

    assert_eq!(bericht.gelegt, 12);
    assert_eq!(bericht.ohne_datensatz, 12);
    let segmente = a.plan().segmente(fremde_anlage).unwrap();
    assert!(segmente.iter().all(|stueck| stueck.item.is_none()));
    // Die Maße sind trotzdem da — die Zeichnung stimmt.
    assert_eq!(segmente.len(), 12);
}

#[test]
fn die_vorschau_sagt_was_geschehen_wuerde_und_tut_es_nicht() {
    let a = aufbau("vorschau");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));
    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();
    a.plan().leeren(a.anlage).unwrap();

    let schau = vorschau(&a.db, a.anlage, &ziel).unwrap();

    assert_eq!(schau.segmente, 12);
    assert_eq!(schau.zuzuordnen, 12);
    assert_eq!(schau.ohne_datensatz, 0);
    assert_eq!(schau.anlage_in_datei, "Kellerbahn");
    assert!(
        a.plan().segmente(a.anlage).unwrap().is_empty(),
        "Eine Vorschau darf nichts tun"
    );
}

#[test]
fn einlesen_ersetzt_den_plan_und_haengt_nicht_an() {
    // Sonst läge nach zweimal Einlesen alles doppelt übereinander — und das
    // sähe genauso aus wie einmal.
    let a = aufbau("ersetzen");
    a.kreis(None);
    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();

    einlesen(&a.db, a.anlage, &ziel).unwrap();
    einlesen(&a.db, a.anlage, &ziel).unwrap();

    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 12);
}

// ---------------------------------------------------------------------------
// Was schiefgehen kann
// ---------------------------------------------------------------------------

#[test]
fn eine_verdorbene_datei_sagt_es_verstaendlich() {
    let a = aufbau("verdorben");
    let ziel = a.dir.join("kaputt.ebvgleis");
    std::fs::write(&ziel, "{ das ist kein JSON").unwrap();

    let shown = einlesen(&a.db, a.anlage, &ziel)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0003");
    assert!(!shown.message.contains("JSON"), "{shown:?}");
    assert!(!shown.message.contains("expected"), "{shown:?}");
    assert!(!shown.remedy.is_empty());
}

#[test]
fn eine_datei_aus_einer_kuenftigen_fassung_wird_abgewiesen() {
    // Sie halb zu lesen wäre der schlechtere Tausch: der Nutzer sähe einen
    // Plan, der anders aussieht als der, den er weggeschrieben hat.
    let a = aufbau("fassung");
    let ziel = a.dir.join("neu.ebvgleis");
    std::fs::write(
        &ziel,
        r#"{"fassung":99,"anlage":{"name":"X","spurweite":null,"gleissystem":null},"segmente":[]}"#,
    )
    .unwrap();

    let shown = einlesen(&a.db, a.anlage, &ziel)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0004");
    // Die Meldung sagt, **warum**; die Empfehlung sagt, **was zu tun ist**
    // (Z-5). Beides zusammen, nicht eines von beiden.
    assert!(shown.message.contains("neueren Fassung"), "{shown:?}");
    assert!(
        shown.remedy.to_lowercase().contains("aktualisieren"),
        "{shown:?}"
    );
}

#[test]
fn eine_uebergrosse_datei_wird_gar_nicht_erst_gelesen() {
    // Z-9: nicht erst einlesen und dann feststellen, dass es zu viel war.
    let a = aufbau("zu-gross");
    let ziel = a.dir.join("riesig.ebvgleis");
    // Eine Datei knapp über der Schranke, ohne sie wirklich zu füllen.
    let datei = std::fs::File::create(&ziel).unwrap();
    datei.set_len(MAX_PLAN_BYTES + 1).unwrap();
    drop(datei);

    let shown = einlesen(&a.db, a.anlage, &ziel)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-PLAN-0005");
}

#[test]
fn eine_datei_die_es_nicht_gibt_sagt_das() {
    let a = aufbau("fehlt");
    let shown = einlesen(&a.db, a.anlage, &a.dir.join("gibtsnicht.ebvgleis"))
        .unwrap_err()
        .to_user_error();

    assert!(shown.code.starts_with("EBV-"));
    assert!(!shown.message.is_empty());
}

// ---------------------------------------------------------------------------
// Nachlese (#462, #467)
// ---------------------------------------------------------------------------

#[test]
fn ein_fehlschlag_mitten_im_ersetzen_laesst_den_alten_plan_stehen() {
    // `einlesen` leerte erst und legte dann Stück für Stück einzeln. Scheiterte
    // eines mittendrin, war der alte Plan unwiederbringlich fort und der neue
    // halb da — bei einer Handlung, die der Nutzer gerade bestätigt hat, und
    // ohne Papierkorb dahinter (#462).
    //
    // Der Abbruch wird **deterministisch** erzwungen: das letzte Stück zeigt
    // auf einen Datensatz, den es nicht gibt. `track_segments.item_id` ist ein
    // Fremdschlüssel, und Fremdschlüssel sind auf jeder Verbindung an.
    let a = aufbau("abbruch");
    a.kreis(None);
    let vorher = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(vorher.len(), 12);

    let stapel = vec![
        Einzulegendes {
            lage: Lage {
                x_mm: 0.0,
                y_mm: 0.0,
                richtung_grad: 0.0,
            },
            bauform: Bauform::Gerade { laenge_mm: 100.0 },
            item_id: None,
            label: None,
            hoehe: Hoehe::default(),
            artikel: None,
        },
        Einzulegendes {
            lage: Lage {
                x_mm: 100.0,
                y_mm: 0.0,
                richtung_grad: 0.0,
            },
            bauform: Bauform::Gerade { laenge_mm: 100.0 },
            // Diesen Datensatz gibt es nicht.
            item_id: Some(999_999),
            label: None,
            hoehe: Hoehe::default(),
            artikel: None,
        },
    ];

    let ergebnis = a.plan().ersetzen(a.anlage, &stapel);

    assert!(ergebnis.is_err(), "Ein toter Fremdschlüssel muss auffallen");
    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        12,
        "Der alte Plan muss stehen bleiben, wenn das Ersetzen abbricht"
    );
}

#[test]
fn ein_gegluecktes_ersetzen_tauscht_den_ganzen_plan() {
    let a = aufbau("ersetzen-ganz");
    a.kreis(None);

    let stapel = vec![Einzulegendes {
        lage: Lage {
            x_mm: 0.0,
            y_mm: 0.0,
            richtung_grad: 0.0,
        },
        bauform: Bauform::Gerade { laenge_mm: 100.0 },
        item_id: None,
        label: None,
        hoehe: Hoehe::default(),
        artikel: None,
    }];
    a.plan().ersetzen(a.anlage, &stapel).unwrap();

    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);
}

#[test]
fn die_vorschau_laesst_einen_vorhandenen_plan_stehen() {
    // Der Test dieses Namens leerte den Plan **vor** der Vorschau — die
    // Zusicherung „danach ist er leer" war damit tautologisch und konnte für
    // ihren eigenen Befund nicht rot werden (#467).
    let a = aufbau("vorschau-mit-plan");
    let bogen = a.gleis("Bogen R2", "42522");
    a.kreis(Some(bogen));
    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();

    // Der Plan steht — und soll stehen bleiben.
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 12);

    let schau = vorschau(&a.db, a.anlage, &ziel).unwrap();

    assert_eq!(schau.segmente, 12);
    assert_eq!(
        a.plan().segmente(a.anlage).unwrap().len(),
        12,
        "Eine Vorschau darf nichts tun — auch nicht an einem vollen Plan"
    );
}

// ---------------------------------------------------------------------------
// Die Beschriftung in der Datei (#494)
// ---------------------------------------------------------------------------

#[test]
fn die_beschriftung_geht_mit_hinaus_und_kommt_zurueck() {
    // Die Spalte `label` gab es seit 1.5.0, das Dateiformat kannte sie nicht.
    // Ein Plan, der beschriftet ausgeschrieben und unbeschriftet eingelesen
    // wird, verliert genau das, was ihn zum Plan macht.
    let a = aufbau("beschriftung-rundlauf");
    a.kreis(None);
    let ids: Vec<i64> = a
        .plan()
        .segmente(a.anlage)
        .unwrap()
        .into_iter()
        .map(|stueck| stueck.segment.id)
        .collect();
    a.plan()
        .beschriften(a.anlage, ids[0], Some("Bahnhof Nord"))
        .unwrap();

    let ziel = a.dir.join("plan.ebvgleis");
    a.plan().ausschreiben(a.anlage, &ziel).unwrap();
    let datei: PlanDatei = serde_json::from_str(&std::fs::read_to_string(&ziel).unwrap()).unwrap();
    assert_eq!(datei.segmente[0].label.as_deref(), Some("Bahnhof Nord"));

    einlesen(&a.db, a.anlage, &ziel).unwrap();
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach[0].label.as_deref(), Some("Bahnhof Nord"));
}

#[test]
fn eine_datei_aus_1_5_0_ohne_beschriftung_liest_sich_unveraendert() {
    // Der Weg, den ein Nutzer wirklich geht: seine Datei stammt aus 1.5.0 und
    // kennt das Feld nicht. Sie muss sich lesen lassen, als wäre nichts.
    let a = aufbau("beschriftung-alt");
    let text = r#"{
      "fassung": 1,
      "anlage": { "name": "Kellerbahn", "spurweite": "H0", "gleissystem": null },
      "segmente": [
        {
          "bauform": "gerade", "laenge_mm": 188.0, "radius_mm": null, "winkel_grad": null,
          "x_mm": 0.0, "y_mm": 0.0, "richtung_grad": 0.0,
          "artikelnummer": null, "hersteller": null, "bezeichnung": null
        }
      ]
    }"#;
    let quelle = a.dir.join("alt.ebvgleis");
    std::fs::write(&quelle, text).unwrap();

    let bericht = einlesen(&a.db, a.anlage, &quelle).unwrap();

    assert_eq!(bericht.gelegt, 1);
    assert_eq!(a.plan().segmente(a.anlage).unwrap()[0].label, None);
}

/// Eine Datei mit **einem** Stück und der gegebenen Beschriftung.
fn datei_mit_beschriftung(a: &Aufbau, roh_json_label: &str, name: &str) -> PathBuf {
    let text = format!(
        r#"{{
      "fassung": 1,
      "anlage": {{ "name": "Kellerbahn", "spurweite": "H0", "gleissystem": null }},
      "segmente": [
        {{
          "bauform": "gerade", "laenge_mm": 188.0, "radius_mm": null, "winkel_grad": null,
          "x_mm": 0.0, "y_mm": 0.0, "richtung_grad": 0.0,
          "artikelnummer": null, "hersteller": null, "bezeichnung": null,
          "label": {roh_json_label}
        }}
      ]
    }}"#
    );
    let quelle = a.dir.join(name);
    std::fs::write(&quelle, text).unwrap();
    quelle
}

#[test]
fn eine_beschriftung_aus_der_datei_geht_durch_dieselbe_pruefung() {
    // `plan_set_label` prüft Länge und Steuerzeichen — die Datei ging bis zur
    // Nachlese von #494 daran vorbei. Ein Zeilenumbruch oder ein Nullbyte kam
    // so in die Zeichnung und von dort in den SVG-Export, wo es die Datei für
    // jedes Programm unlesbar machte.
    //
    // Abgewiesen und nicht still beschnitten, wie überall bei Nutzereingaben:
    // Das Einlesen ersetzt den ganzen Plan in **einer** Transaktion, es geht
    // dabei also nichts verloren.
    let a = aufbau("beschriftung-import-pruefung");
    a.kreis(None);

    // Als JSON-Fluchtfolge und nicht als rohes Zeichen: ein rohes Steuerzeichen
    // in einer Zeichenkette wäre schon kein gültiges JSON, und die Datei
    // scheiterte vorher am Leser statt an der Prüfung.
    let steuerzeichen = datei_mit_beschriftung(&a, r#""Bahnhof\u0007Nord""#, "steuer.ebvgleis");
    let fehler = einlesen(&a.db, a.anlage, &steuerzeichen).unwrap_err();
    assert_eq!(fehler.to_user_error().code, "EBV-PLAN-0015");

    let zu_lang = format!("\"{}\"", "x".repeat(61));
    let lang = datei_mit_beschriftung(&a, &zu_lang, "lang.ebvgleis");
    let fehler = einlesen(&a.db, a.anlage, &lang).unwrap_err();
    assert_eq!(fehler.to_user_error().code, "EBV-PLAN-0014");

    // Und der vorhandene Plan steht unversehrt da.
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 12);
}

#[test]
fn eine_beschriftung_aus_der_datei_wird_beschnitten() {
    // Dieselbe Regel wie im Fenster: Leer heißt „keine Beschriftung" und nicht
    // „drei Leerzeichen".
    let a = aufbau("beschriftung-import-beschnitten");
    let quelle = datei_mit_beschriftung(&a, r#""  Bahnhof Nord  ""#, "raum.ebvgleis");

    einlesen(&a.db, a.anlage, &quelle).unwrap();

    assert_eq!(
        a.plan().segmente(a.anlage).unwrap()[0].label.as_deref(),
        Some("Bahnhof Nord")
    );
}

#[test]
fn ein_steuerzeichen_im_altbestand_macht_das_svg_nicht_unlesbar() {
    // **Zweifach abgesichert, und das mit Absicht.** Die Prüfung beim Einlesen
    // deckt nur, was ab jetzt hereinkommt; eine Zeichnung, die vor der Nachlese
    // von #494 entstanden ist oder in der jemand von Hand in der Datei
    // geschrieben hat, hat sie nie durchlaufen.
    //
    // `xml()` maskierte die fünf Syntaxzeichen und ließ unzulässige
    // Steuerzeichen stehen. Ein SVG mit `\u{7}` darin ist **kein wohlgeformtes
    // XML** — kein Betrachter öffnet es, und der Nutzer sieht nur, dass „die
    // Datei kaputt ist".
    let a = aufbau("svg-steuerzeichen");
    a.kreis(None);
    let erstes = a.plan().segmente(a.anlage).unwrap()[0].segment.id;
    a.db.with_connection(|conn| {
        conn.execute(
            "UPDATE track_segments SET label = ?2 WHERE id = ?1",
            rusqlite::params![erstes, "Bahnhof\u{7}Nord\u{1}"],
        )
    })
    .unwrap();

    let ziel = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();
    let inhalt = std::fs::read_to_string(&ziel).unwrap();

    assert!(
        !inhalt
            .chars()
            .any(|zeichen| { (zeichen as u32) < 0x20 && !matches!(zeichen, '\t' | '\n' | '\r') }),
        "Im SVG steht ein Steuerzeichen, das XML nicht erlaubt — die Datei ist \
         für jeden Betrachter unlesbar:\n{inhalt}"
    );
    assert!(
        inhalt.contains("BahnhofNord"),
        "Der lesbare Teil der Beschriftung fehlt:\n{inhalt}"
    );
}

// ---------------------------------------------------------------------------
// Der Titel des SVG (#494)
// ---------------------------------------------------------------------------

#[test]
fn der_svg_export_traegt_den_anlagennamen() {
    // Bisher stand dort nur „Gleisplan, B × H" — obwohl der Name zur Hand war.
    // Wer drei Ebenen ausschreibt, hat danach drei Dateien mit demselben Titel.
    let a = aufbau("svg-titel");
    a.kreis(None);

    let ziel = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(
        inhalt.contains("<title>Kellerbahn"),
        "Der Anlagenname steht nicht im Titel:\n{inhalt}"
    );
}

#[test]
fn ein_spitzes_zeichen_im_namen_zerbricht_das_svg_nicht() {
    // Der Anlagenname ist eine Nutzereingabe, und ein SVG ist XML. Ein „&" oder
    // ein „<" darin macht die Datei unlesbar — für jedes Programm, das sie
    // öffnen soll.
    let a = aufbau("svg-zeichen");
    a.kreis(None);
    LayoutService::new(&a.db)
        .update(
            a.anlage,
            &LayoutFields {
                name: "Keller & <Dach>".to_owned(),
                description: None,
                gauge: Some("H0".to_owned()),
                track_system: None,
            },
        )
        .unwrap();

    let ziel = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(
        inhalt.contains("Keller &amp; &lt;Dach&gt;"),
        "Der Name ist nicht als XML geschützt:\n{inhalt}"
    );
    assert!(!inhalt.contains("<Dach>"));
}

#[test]
fn die_beschriftung_steht_auch_im_svg() {
    // Eine Beschriftung, die es nur im Fenster gibt, fehlt genau dort, wo der
    // Plan gebraucht wird: auf dem Papier neben der Anlage.
    let a = aufbau("svg-beschriftung");
    a.kreis(None);
    let erstes = a.plan().segmente(a.anlage).unwrap()[0].segment.id;
    a.plan()
        .beschriften(a.anlage, erstes, Some("Bahnhof Nord"))
        .unwrap();

    let ziel = a.dir.join("plan.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();

    let inhalt = std::fs::read_to_string(&ziel).unwrap();
    assert!(
        inhalt.contains(">Bahnhof Nord</text>"),
        "Die Beschriftung steht nicht als Text in der Zeichnung:\n{inhalt}"
    );
}

// ---------------------------------------------------------------------------
// Der Maßstabsbalken im Export (#498)
// ---------------------------------------------------------------------------

/// Zieht die Zahlen aus `<line x1=… x2=…>` des Maßstabsbalkens.
fn balken(svg: &str) -> (f64, f64) {
    let zeile = svg
        .lines()
        .find(|zeile| zeile.contains("data-rolle=\"massstab\""))
        .expect("kein Maßstabsbalken im Export");
    let hole = |name: &str| -> f64 {
        let ab = zeile.split(&format!("{name}=\"")).nth(1).expect(name);
        ab.split('"').next().expect(name).parse().expect(name)
    };
    (hole("x1"), hole("x2"))
}

/// **Der Balken ist so lang, wie er behauptet.**
///
/// Der Export ist 1 : 1 bemaßt (`width="…mm"` bei einer `viewBox` in
/// Millimetern), der Balken liegt also im selben Maß wie das Gleis. Ein Balken,
/// dessen gezeichnete Länge nicht zu seiner Beschriftung passt, wäre schlimmer
/// als keiner: Wer nachmisst, misst dann falsch und glaubt es.
#[test]
fn der_massstabsbalken_ist_so_lang_wie_seine_beschriftung() {
    let a = aufbau("svg-massstab");
    a.plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 1000.0 }, None)
        .unwrap();

    let ziel = a.dir.join("massstab.svg");
    a.plan().als_svg(a.anlage, &ziel).unwrap();
    let svg = std::fs::read_to_string(&ziel).unwrap();
    let (x1, x2) = balken(&svg);
    let gezeichnet = x2 - x1;

    let beschriftet: f64 = svg
        .lines()
        .find(|zeile| zeile.contains("data-rolle=\"massstabstext\""))
        .and_then(|zeile| zeile.split('>').nth(1))
        .and_then(|text| text.split(' ').next())
        .and_then(|zahl| zahl.replace(',', ".").parse().ok())
        .expect("keine Beschriftung am Maßstabsbalken");

    assert!(
        (gezeichnet - beschriftet).abs() < 0.001,
        "gezeichnet {gezeichnet} mm, beschriftet {beschriftet} mm"
    );
}

/// Und die Länge ist eine runde Zahl, keine krumme.
///
/// „247 mm" auf einem Maßstabsbalken zwingt zum Kopfrechnen. Erlaubt sind
/// dieselben Stufen wie am Bildschirm: 1, 2 oder 5 mal eine Zehnerpotenz.
#[test]
fn die_laenge_des_balkens_ist_eine_runde_zahl() {
    for laenge in [120.0_f64, 1000.0, 7500.0] {
        let a = aufbau(&format!("svg-rund-{}", laenge as i64));
        a.plan()
            .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: laenge }, None)
            .unwrap();

        let ziel = a.dir.join("rund.svg");
        a.plan().als_svg(a.anlage, &ziel).unwrap();
        let svg = std::fs::read_to_string(&ziel).unwrap();
        let (x1, x2) = balken(&svg);
        let mm = x2 - x1;

        let stelle = 10f64.powf(mm.log10().floor());
        let ziffer = mm / stelle;
        assert!(
            (ziffer - 1.0).abs() < 0.001
                || (ziffer - 2.0).abs() < 0.001
                || (ziffer - 5.0).abs() < 0.001,
            "{mm} mm ist keine runde Länge (Plan {laenge} mm)"
        );
    }
}

// ---------------------------------------------------------------------------
// `docs/Gleisplan-Dateiformat.md` gegen den Code (#506)
// ---------------------------------------------------------------------------
//
// Die Formatfassung und der Fehlercode standen dort schon richtig — nur ohne
// Wächter. Fremdprogramme richten sich nach genau diesem Dokument; eine
// Formatfassung, die sich vom Code löst, fällt niemandem auf, bis eine Datei
// aus einer neueren Fassung „unlesbar" statt „aus einer neueren Fassung"
// meldet.

fn dateiformat_dokument() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/Gleisplan-Dateiformat.md"
    ))
    .expect("docs/Gleisplan-Dateiformat.md muss lesbar sein")
}

#[test]
fn die_formatfassung_im_dokument_ist_die_echte() {
    let text = dateiformat_dokument();
    assert!(
        text.contains(&format!("Fassung {FASSUNG} ")),
        "docs/Gleisplan-Dateiformat.md nennt nicht mehr Fassung {FASSUNG} — \
         Kopfzeile prüfen"
    );
    assert!(
        text.contains(&format!("\"fassung\": {FASSUNG},")),
        "das Kopf-Beispiel im Dokument zeigt nicht mehr `\"fassung\": {FASSUNG}`"
    );
}

#[test]
fn der_fehlercode_bei_zu_neuer_fassung_ist_der_echte() {
    let text = dateiformat_dokument();
    assert!(
        text.contains(eisenbahn_core::error::catalog::PLAN_FILE_VERSION.code),
        "docs/Gleisplan-Dateiformat.md nennt nicht mehr den Fehlercode \
         {}, den eine zu neue Fassung wirklich auslöst",
        eisenbahn_core::error::catalog::PLAN_FILE_VERSION.code
    );
}

// ---------------------------------------------------------------------------
// Unmögliche Maße (#593)
// ---------------------------------------------------------------------------

/// Eine Datei mit Maßen, die es nicht gibt, wird ganz abgewiesen — in der
/// Vorschau schon, und der vorhandene Plan bleibt. Bis dahin kam sie herein,
/// und die Zeichenfläche rechnete sich an einem Bogen mit 1e18 Grad fest.
#[test]
fn unmoegliche_masse_werden_abgewiesen() {
    let a = aufbau("unmoeglich");
    a.plan()
        .ansetzen(a.anlage, None, &Bauform::Gerade { laenge_mm: 188.0 }, None)
        .unwrap();
    let kopf = r#""fassung":2,"anlage":{"name":"X","spurweite":null,"gleissystem":null}"#;
    let stueck = |felder: &str| {
        format!(
            r#"{{"bauform":"bogen","laenge_mm":null,"radius_mm":437.5,"winkel_grad":30.0,"x_mm":0.0,"y_mm":0.0,"richtung_grad":0.0,"artikelnummer":null,"hersteller":null,"bezeichnung":null{felder}}}"#
        )
    };
    let faelle = [
        stueck("").replace("30.0", "1e18"),
        stueck("").replace("437.5", "1e12"),
        stueck("").replace("437.5", "-5.0"),
        stueck("").replace(r#""x_mm":0.0"#, r#""x_mm":1e300"#),
        stueck("").replace(r#""richtung_grad":0.0"#, r#""richtung_grad":1e300"#),
        stueck(r#","hoehe_anfang_mm":1e9"#),
        stueck("").replace(
            r#""bogen","laenge_mm":null"#,
            r#""gerade","laenge_mm":1e15"#,
        ),
    ];
    for (nummer, fall) in faelle.iter().enumerate() {
        let quelle = a.dir.join(format!("fall-{nummer}.ebvgleis"));
        std::fs::write(
            &quelle,
            format!(r#"{{{kopf},"segmente":[{fall}],"objekte":[]}}"#),
        )
        .unwrap();
        let blick = vorschau(&a.db, a.anlage, &quelle);
        assert!(blick.is_err(), "Vorschau nahm Fall {nummer} an: {fall}");
        let lesen = einlesen(&a.db, a.anlage, &quelle);
        assert!(lesen.is_err(), "Einlesen nahm Fall {nummer} an: {fall}");
        assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);
    }

    // Die Gegenprobe: der unveränderte Bogen kommt herein.
    let quelle = a.dir.join("gut.ebvgleis");
    std::fs::write(
        &quelle,
        format!(r#"{{{kopf},"segmente":[{}],"objekte":[]}}"#, stueck("")),
    )
    .unwrap();
    assert_eq!(einlesen(&a.db, a.anlage, &quelle).unwrap().gelegt, 1);
}

/// Dasselbe von Hand: ein Stück von tausend Kilometern gibt es nicht.
#[test]
fn unmoegliche_masse_lassen_sich_auch_nicht_legen() {
    let a = aufbau("unmoeglich-legen");
    for bauform in [
        Bauform::Gerade { laenge_mm: 1e9 },
        Bauform::Gerade { laenge_mm: -10.0 },
        Bauform::Bogen {
            radius_mm: 1e9,
            winkel_grad: 30.0,
        },
        Bauform::Gerade {
            laenge_mm: f64::NAN,
        },
    ] {
        let fehler = a.plan().ansetzen(a.anlage, None, &bauform, None);
        assert_eq!(fehler.unwrap_err().code(), "EBV-PLAN-0022", "{bauform:?}");
    }
}
