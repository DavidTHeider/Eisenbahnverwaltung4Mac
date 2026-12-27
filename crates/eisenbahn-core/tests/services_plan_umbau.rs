//! Ein gelegtes Gleisstück beschriften, verschieben, umbauen (#494, #496).
//!
//! Bis 1.5.0 gab es im ganzen Repository kein `UPDATE track_segments`. Wer sich
//! im dreißigsten Stück vertan hatte, konnte es nur entfernen und neu ansetzen
//! — und verlor dabei alles, was daran hing, weil die Nachfolger absolut liegen.
//! Und die Spalte `label` wurde angelegt, gelesen, bis in den TypeScript-Typ
//! durchgereicht und nie geschrieben.
//!
//! # Was hier zugesagt wird
//!
//! * Eine Beschriftung ist eine **Nutzereingabe**: sie wird beschnitten, in der
//!   Länge begrenzt und auf Steuerzeichen geprüft.
//! * Verschoben wird an ein **anderes offenes Ende**; die Lage folgt weiter aus
//!   der Rechnung und nicht aus der Mausgenauigkeit.
//! * Was an einem Stück hängt, geht **geschlossen** mit — als eine starre
//!   Bewegung, die die Zeichnung nicht verzieht.
//! * Und wenn etwas hängt, sagt die Anwendung es **vorher**. Ein Verschieben,
//!   das die Kette zerreißt, ohne es zu sagen, wäre schlimmer als keines.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::gleis::{Bauform, Lage, Segment};
use eisenbahn_core::services::layout::{LayoutFields, LayoutService};
use eisenbahn_core::services::plan::{Anhangzusage, Endkennung, PlanService};
use eisenbahn_core::services::plan_gedaechtnis::Planschritt;
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

// ---------------------------------------------------------------------------
// Aufbau
// ---------------------------------------------------------------------------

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

fn aufbau(name: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-planumbau-{name}-{}-{:?}",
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
                track_system: None,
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

    fn gerade(&self, laenge_mm: f64) -> Bauform {
        Bauform::Gerade { laenge_mm }
    }

    fn bogen(&self) -> Bauform {
        Bauform::Bogen {
            radius_mm: 437.5,
            winkel_grad: 30.0,
        }
    }

    /// Eine Weiche — das einzige Stück mit **zwei** vorderen Enden.
    fn weiche(&self) -> Bauform {
        Bauform::Weiche {
            laenge_mm: 100.0,
            radius_mm: 437.5,
            winkel_grad: 30.0,
        }
    }

    /// Ein Datensatz in der Sammlung dieser Anlage.
    fn gleisdatensatz(&self, name: &str) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.article_number = Some(format!("ART-{name}"));
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }

    /// Eine Kette aus `n` Geraden zu 100 mm, von links nach rechts.
    fn kette(&self, n: usize) -> Vec<i64> {
        let mut ids = Vec::with_capacity(n);
        let mut vorheriges: Option<i64> = None;
        for _ in 0..n {
            let gelegt = self
                .plan()
                .ansetzen(self.anlage, vorheriges, &self.gerade(100.0), None)
                .unwrap();
            vorheriges = Some(gelegt.id);
            ids.push(gelegt.id);
        }
        ids
    }

    /// Ein geschlossener Kreis aus zwölf Bögen zu 30 Grad.
    fn kreis(&self) -> Vec<i64> {
        let mut ids = Vec::with_capacity(12);
        let mut vorheriges: Option<i64> = None;
        for _ in 0..12 {
            let gelegt = self
                .plan()
                .ansetzen(self.anlage, vorheriges, &self.bogen(), None)
                .unwrap();
            vorheriges = Some(gelegt.id);
            ids.push(gelegt.id);
        }
        ids
    }

    fn segment(&self, id: i64) -> Segment {
        self.plan()
            .segmente(self.anlage)
            .unwrap()
            .into_iter()
            .find(|stueck| stueck.segment.id == id)
            .map(|stueck| stueck.segment)
            .unwrap_or_else(|| panic!("Segment {id} gibt es nicht mehr"))
    }

    /// Die Kennungen aller Stücke, in der Reihenfolge, in der sie liegen.
    ///
    /// Nach einer Rücknahme sind es **andere** als vorher: `einspielen` legt
    /// die Zeilen neu an und übernimmt die alten Kennungen bewusst nicht.
    fn ids(&self) -> Vec<i64> {
        self.plan()
            .segmente(self.anlage)
            .unwrap()
            .into_iter()
            .map(|stueck| stueck.segment.id)
            .collect()
    }

    /// Die Zusage, wie die Oberfläche sie stellt: genau das, was in der
    /// Rückfrage stünde.
    fn zusage(&self, id: i64) -> Anhangzusage {
        Anhangzusage::Genau(self.plan().anhang(self.anlage, id).unwrap().segmente)
    }

    fn beschriftung(&self, id: i64) -> Option<String> {
        self.plan()
            .segmente(self.anlage)
            .unwrap()
            .into_iter()
            .find(|stueck| stueck.segment.id == id)
            .and_then(|stueck| stueck.label)
    }
}

fn code(fehler: &eisenbahn_core::error::AppError) -> String {
    fehler.to_user_error().code.to_owned()
}

/// Zwei Lagen sind für das bloße Auge dieselbe.
fn gleich(eine: Lage, andere: Lage) {
    assert!(
        (eine.x_mm - andere.x_mm).abs() < 0.001
            && (eine.y_mm - andere.y_mm).abs() < 0.001
            && ((eine.richtung_grad - andere.richtung_grad).rem_euclid(360.0) < 0.001
                || (360.0 - (eine.richtung_grad - andere.richtung_grad).rem_euclid(360.0)) < 0.001),
        "erwartet {andere:?}, bekommen {eine:?}"
    );
}

fn lage(x_mm: f64, y_mm: f64, richtung_grad: f64) -> Lage {
    Lage {
        x_mm,
        y_mm,
        richtung_grad,
    }
}

// ---------------------------------------------------------------------------
// Die Beschriftung (#494)
// ---------------------------------------------------------------------------

#[test]
fn eine_beschriftung_steht_am_stueck() {
    // Die Spalte `label` wurde angelegt, gelesen und bis in den TypeScript-Typ
    // durchgereicht — und nie geschrieben. Sie ist der Unterschied zwischen
    // einer Zeichnung und einem Plan: „Bahnhof Nord", „Abstellgruppe".
    let a = aufbau("beschriften");
    let ids = a.kette(1);

    a.plan()
        .beschriften(a.anlage, ids[0], Some("Bahnhof Nord"))
        .unwrap();

    assert_eq!(a.beschriftung(ids[0]).as_deref(), Some("Bahnhof Nord"));
}

#[test]
fn eine_beschriftung_wird_beschnitten() {
    // Leere Eingabe heißt „nichts angegeben" und nicht „drei Leerzeichen" —
    // dieselbe Regel wie bei den Anlagen.
    let a = aufbau("beschnitten");
    let ids = a.kette(1);

    a.plan()
        .beschriften(a.anlage, ids[0], Some("  Bahnhof Nord  "))
        .unwrap();

    assert_eq!(a.beschriftung(ids[0]).as_deref(), Some("Bahnhof Nord"));
}

#[test]
fn eine_leere_beschriftung_nimmt_sie_wieder_weg() {
    let a = aufbau("leer");
    let ids = a.kette(1);
    a.plan()
        .beschriften(a.anlage, ids[0], Some("Bahnhof Nord"))
        .unwrap();

    a.plan().beschriften(a.anlage, ids[0], Some("   ")).unwrap();
    assert_eq!(a.beschriftung(ids[0]), None);

    a.plan()
        .beschriften(a.anlage, ids[0], Some("Wieder da"))
        .unwrap();
    a.plan().beschriften(a.anlage, ids[0], None).unwrap();
    assert_eq!(a.beschriftung(ids[0]), None);
}

#[test]
fn eine_zu_lange_beschriftung_wird_abgewiesen() {
    // Eine Beschriftung ist eine Nutzereingabe und landet später als Text in
    // der Zeichnung. Ohne Schranke schriebe jemand einen Roman über den Plan.
    let a = aufbau("zu-lang");
    let ids = a.kette(1);

    let fehler = a
        .plan()
        .beschriften(a.anlage, ids[0], Some(&"x".repeat(61)))
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0014");
    assert_eq!(a.beschriftung(ids[0]), None);
}

#[test]
fn eine_beschriftung_mit_steuerzeichen_wird_abgewiesen() {
    // Zeilenumbrüche und Nullbytes gehören nicht in eine Beschriftung: In der
    // Zeichnung stünden sie als Kästchen, in der CSV-Ausgabe zerrissen sie die
    // Zeile.
    let a = aufbau("steuerzeichen");
    let ids = a.kette(1);

    for eingabe in ["Bahnhof\nNord", "Bahnhof\u{0}Nord", "Bahnhof\tNord"] {
        let fehler = a
            .plan()
            .beschriften(a.anlage, ids[0], Some(eingabe))
            .unwrap_err();
        assert_eq!(
            code(&fehler),
            "EBV-PLAN-0015",
            "„{}“ ist durchgegangen",
            eingabe.escape_debug()
        );
    }
    assert_eq!(a.beschriftung(ids[0]), None);
}

#[test]
fn ein_stueck_das_es_nicht_gibt_laesst_sich_nicht_beschriften() {
    let a = aufbau("beschriften-fehlt");
    a.kette(1);

    let fehler = a
        .plan()
        .beschriften(a.anlage, 9999, Some("Bahnhof Nord"))
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0001");
}

#[test]
fn eine_beschriftung_laesst_sich_zuruecknehmen() {
    // Vor **jeder** verändernden Planoperation entsteht ein Stand (#497).
    let a = aufbau("beschriften-zurueck");
    let ids = a.kette(1);
    a.plan()
        .beschriften(a.anlage, ids[0], Some("Bahnhof Nord"))
        .unwrap();

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Beschriften);
    assert_eq!(a.beschriftung(ids[0]), None);
}

// ---------------------------------------------------------------------------
// Was an einem Stück hängt (#496)
// ---------------------------------------------------------------------------

#[test]
fn an_einem_letzten_stueck_haengt_nichts() {
    let a = aufbau("anhang-letztes");
    let ids = a.kette(3);

    let auskunft = a.plan().anhang(a.anlage, ids[2]).unwrap();

    assert_eq!(auskunft.mitgehende, 0);
    assert!(auskunft.segmente.is_empty());
    assert!(!auskunft.im_kreis);
}

#[test]
fn an_einem_mittleren_stueck_haengt_der_rest_der_kette() {
    // Die Zahl, die die Rückfrage vor dem Verschieben nennt.
    let a = aufbau("anhang-mitte");
    let ids = a.kette(5);

    let auskunft = a.plan().anhang(a.anlage, ids[2]).unwrap();

    assert_eq!(auskunft.mitgehende, 2);
    assert_eq!(auskunft.segmente, vec![ids[3], ids[4]]);
}

#[test]
fn an_einer_weiche_haengen_beide_zweige() {
    // Das Versprechen aus `gleis::anhang`: „der Rest der Kette, **jeder
    // Abzweig**, jede Abstellgruppe."
    //
    // Die übrigen Anhangtests laufen alle über eine einzige Kette — Ende,
    // Mitte, Kreis. Eine Rechnung, die von jedem Stück nur *einem* Ausgang
    // folgte, käme durch sie alle hindurch und ließe beim Verschieben die halbe
    // Abstellgruppe stehen.
    let a = aufbau("anhang-weiche");
    let stamm = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(100.0), None)
        .unwrap();
    let weiche = a
        .plan()
        .ansetzen_an_ende(a.anlage, stamm.id, 1, &a.weiche(), None)
        .unwrap();
    let geradeaus = a
        .plan()
        .ansetzen_an_ende(a.anlage, weiche.id, 1, &a.gerade(100.0), None)
        .unwrap();
    let abzweig = a
        .plan()
        .ansetzen_an_ende(a.anlage, weiche.id, 2, &a.gerade(100.0), None)
        .unwrap();

    let auskunft = a.plan().anhang(a.anlage, weiche.id).unwrap();

    assert_eq!(
        auskunft.segmente,
        vec![geradeaus.id, abzweig.id],
        "An einer Weiche hängen beide Zweige — hier fehlt einer von beiden"
    );
    assert_eq!(auskunft.mitgehende, 2);
    assert!(!auskunft.im_kreis);
}

#[test]
fn eine_weiche_nimmt_beide_zweige_mit() {
    // Und die Zahl aus der Rückfrage ist auch die, die wirklich mitgeht: Beide
    // Zweige liegen danach starr zur Weiche, wie vorher.
    let a = aufbau("verschieben-weiche");
    let stamm = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(100.0), None)
        .unwrap();
    let weiche = a
        .plan()
        .ansetzen_an_ende(a.anlage, stamm.id, 1, &a.weiche(), None)
        .unwrap();
    let geradeaus = a
        .plan()
        .ansetzen_an_ende(a.anlage, weiche.id, 1, &a.gerade(100.0), None)
        .unwrap();
    let abzweig = a
        .plan()
        .ansetzen_an_ende(a.anlage, weiche.id, 2, &a.gerade(100.0), None)
        .unwrap();

    // An das Ende 0 des ersten Stücks: dieselbe Stelle, um 180 Grad gedreht.
    let bericht = a
        .plan()
        .verschieben(
            a.anlage,
            weiche.id,
            Endkennung {
                segment_id: stamm.id,
                nummer: 0,
            },
            &a.zusage(weiche.id),
        )
        .unwrap();

    assert_eq!(bericht.mitgegangen, 2);
    gleich(a.segment(weiche.id).lage, lage(0.0, 0.0, 180.0));
    // Der gerade Zweig hängt jetzt 100 mm links vom Ursprung …
    gleich(a.segment(geradeaus.id).lage, lage(-100.0, 0.0, 180.0));
    // … und der Abzweig um dieselben 180 Grad gedreht. Vorher lag sein Anfang
    // bei (318,75 | 58,614) unter 30 Grad — das Ende des Weichenbogens.
    gleich(
        a.segment(abzweig.id).lage,
        lage(-218.75, -58.613_886, 210.0),
    );
}

#[test]
fn ein_stueck_im_kreis_sagt_dass_es_im_kreis_liegt() {
    let a = aufbau("anhang-kreis");
    let ids = a.kreis();

    let auskunft = a.plan().anhang(a.anlage, ids[3]).unwrap();

    assert!(
        auskunft.im_kreis,
        "Ein Stück in einem geschlossenen Kreis muss sich als solches melden"
    );
}

// ---------------------------------------------------------------------------
// Verschieben (#496)
// ---------------------------------------------------------------------------

#[test]
fn ein_letztes_stueck_geht_an_ein_anderes_offenes_ende() {
    // Der häufigste Fall: das zuletzt gelegte Stück sitzt am falschen Ende
    // einer Weiche. Bis 1.5.0 half nur entfernen und neu ansetzen.
    let a = aufbau("verschieben-letztes");
    let ids = a.kette(2);
    // Ende 0 des ersten Stücks: dieselbe Stelle, um 180 Grad gedreht.

    let bericht = a
        .plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &Anhangzusage::Keine,
        )
        .unwrap();

    assert_eq!(bericht.mitgegangen, 0);
    gleich(a.segment(ids[1]).lage, lage(0.0, 0.0, 180.0));
    gleich(a.segment(ids[0]).lage, lage(0.0, 0.0, 0.0));
}

#[test]
fn eine_kette_von_fuenf_stuecken_geht_geschlossen_mit() {
    // Das Abnahmekriterium: die Kette wird mitgeführt und dabei nicht verzogen.
    // Verschoben wird als **starre Bewegung** — die Stücke untereinander liegen
    // danach genau so wie vorher.
    let a = aufbau("verschieben-kette");
    let ids = a.kette(5);

    let bericht = a
        .plan()
        .verschieben(
            a.anlage,
            ids[2],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &a.zusage(ids[2]),
        )
        .unwrap();

    assert_eq!(bericht.mitgegangen, 2);
    // Die beiden vorderen bleiben liegen …
    gleich(a.segment(ids[0]).lage, lage(0.0, 0.0, 0.0));
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
    // … und die drei hinteren hängen jetzt nach links am Anfang.
    gleich(a.segment(ids[2]).lage, lage(0.0, 0.0, 180.0));
    gleich(a.segment(ids[3]).lage, lage(-100.0, 0.0, 180.0));
    gleich(a.segment(ids[4]).lage, lage(-200.0, 0.0, 180.0));
}

#[test]
fn ein_verschieben_ohne_anhang_wird_abgewiesen_wenn_etwas_haengt() {
    // Ein Verschieben, das die Kette zerreißt, ohne es zu sagen, ist schlimmer
    // als kein Verschieben.
    let a = aufbau("verschieben-ohne-anhang");
    let ids = a.kette(5);

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[2],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0016");
    gleich(a.segment(ids[2]).lage, lage(200.0, 0.0, 0.0));
}

#[test]
fn ein_belegtes_ziel_wird_abgewiesen() {
    let a = aufbau("verschieben-belegt");
    let ids = a.kette(3);

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[2],
            Endkennung {
                segment_id: ids[0],
                nummer: 1,
            },
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0011");
}

#[test]
fn ein_ziel_das_es_nicht_gibt_wird_abgewiesen() {
    let a = aufbau("verschieben-kein-ende");
    let ids = a.kette(2);

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[0],
                nummer: 2,
            },
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0006");
}

#[test]
fn ein_ziel_im_eigenen_anhang_wird_abgewiesen() {
    // Sonst zöge das Stück sein eigenes Ziel hinter sich her.
    let a = aufbau("verschieben-in-sich");
    let ids = a.kette(4);

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[3],
                nummer: 1,
            },
            &a.zusage(ids[1]),
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0017");
}

#[test]
fn ein_stueck_im_geschlossenen_kreis_laesst_sich_nicht_verschieben() {
    // Ein Kreis hat kein loses Ende, an dem er hinge. Nähme man ein Stück
    // heraus und legte es woanders hin, bliebe es zugleich an seinem alten
    // Nachbarn hängen — zwei Stücke lägen übereinander.
    let a = aufbau("verschieben-kreis");
    let ids = a.kreis();
    // Ein zweites, unverbundenes Stück weit ab vom Kreis: das Ziel.
    let einzeln = a
        .plan()
        .legen(a.anlage, lage(2000.0, 2000.0, 0.0), &a.gerade(100.0), None)
        .unwrap();

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[3],
            Endkennung {
                segment_id: einzeln,
                nummer: 1,
            },
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0018");
}

#[test]
fn ein_abbruch_mitten_in_der_kette_laesst_den_plan_unveraendert() {
    // Entweder alles oder nichts. Der Abbruch wird deterministisch erzwungen:
    // ein Auslöser, der beim vierten Stück abbricht — mitten in der Kette, also
    // nachdem schon geschrieben wurde.
    //
    // **Und das Gedächtnis gehört dazu** (Nachlese zu #496/#497). Bis dahin
    // stand hier nur, dass die Geometrie zurückrollt. Der Schnappschuss entstand
    // aber in einer *eigenen*, schon abgeschlossenen Transaktion: Nach dem
    // Abbruch blieb ein gemerkter Stand zu einer Änderung liegen, die nie
    // stattgefunden hat — und der Weg nach vorn war dabei mitgelöscht.
    let a = aufbau("verschieben-abbruch");
    a.kette(6);
    // Ein Weg nach vorn, den die gescheiterte Handlung nicht kosten darf.
    a.plan().zuruecknehmen(a.anlage).unwrap();
    // Nach der Rücknahme sind die Kennungen neue — `einspielen` legt die Zeilen
    // neu an.
    let ids = a.ids();
    let vorher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(ids.len(), 5);
    assert_eq!(vorher.vor, 1, "Der Aufbau des Tests stimmt nicht mehr");

    a.db.with_connection(|conn| {
        conn.execute_batch(&format!(
            "CREATE TRIGGER stolperdraht BEFORE UPDATE ON track_segments \
             WHEN NEW.id = {} \
             BEGIN SELECT RAISE(ABORT, 'Stolperdraht'); END;",
            ids[3]
        ))
    })
    .unwrap();

    let zusage = a.zusage(ids[2]);
    let ergebnis = a.plan().verschieben(
        a.anlage,
        ids[2],
        Endkennung {
            segment_id: ids[0],
            nummer: 0,
        },
        &zusage,
    );

    assert!(ergebnis.is_err(), "Der Auslöser muss den Vorgang anhalten");
    a.db.with_connection(|conn| conn.execute_batch("DROP TRIGGER stolperdraht;"))
        .unwrap();
    gleich(a.segment(ids[2]).lage, lage(200.0, 0.0, 0.0));
    gleich(a.segment(ids[3]).lage, lage(300.0, 0.0, 0.0));
    gleich(a.segment(ids[4]).lage, lage(400.0, 0.0, 0.0));

    let nachher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(
        nachher.zurueck, vorher.zurueck,
        "Ein gescheitertes Verschieben hat trotzdem einen Stand hinterlassen — \
         ein Rückgängig, das sichtbar nichts tut"
    );
    assert_eq!(
        nachher.vor, vorher.vor,
        "Ein gescheitertes Verschieben hat den Weg nach vorn weggeräumt — \
         verloren ist er, obwohl gar nichts geschehen ist"
    );
}

#[test]
fn ein_verschobenes_stueck_laesst_sich_zuruecknehmen() {
    let a = aufbau("verschieben-zurueck");
    let ids = a.kette(3);

    a.plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &a.zusage(ids[1]),
        )
        .unwrap();
    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Verschieben);

    // **Die Lagen und nicht die Anzahl.** Bis zur Nachlese von #496 stand hier
    // nur „drei Stücke sind es noch"; eine Rücknahme, die dieselben drei Stücke
    // an ihren *verschobenen* Stellen wieder einspielt, wäre damit grün gewesen
    // — und hätte gerade das nicht getan, wofür es sie gibt. Die Kennungen
    // wechseln bei der Rücknahme (siehe `einspielen`), deshalb wird über die
    // Reihenfolge gelesen und nicht über `ids`.
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 3);
    gleich(danach[0].segment.lage, lage(0.0, 0.0, 0.0));
    gleich(danach[1].segment.lage, lage(100.0, 0.0, 0.0));
    gleich(danach[2].segment.lage, lage(200.0, 0.0, 0.0));
}

// ---------------------------------------------------------------------------
// Die Zusage gilt für das, was der Nutzer gesehen hat (#496, Nachlese)
// ---------------------------------------------------------------------------

#[test]
fn eine_zusage_die_nicht_mehr_stimmt_wird_abgewiesen() {
    // Erst sehen, dann tun — und zwar **dasselbe**. Die Rückfrage nennt die
    // Stücke, die mitgehen, und hebt sie in der Zeichnung hervor. Verlängert
    // ein anderer Schreiber die Kette dazwischen — die lokale Schnittstelle
    // geht am Formular vorbei —, bewegte ein bloßes „ja, mit Anhang" auch die
    // neu hinzugekommenen.
    let a = aufbau("zusage-veraltet");
    let ids = a.kette(3);
    let gesehen = a.zusage(ids[1]);
    assert_eq!(gesehen, Anhangzusage::Genau(vec![ids[2]]));

    // Und jetzt wächst die Kette — zwischen Rückfrage und Bestätigung.
    let viertes = a
        .plan()
        .ansetzen_an_ende(a.anlage, ids[2], 1, &a.gerade(100.0), None)
        .unwrap();

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &gesehen,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0020");
    // Und nichts hat sich bewegt.
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
    gleich(a.segment(ids[2]).lage, lage(200.0, 0.0, 0.0));
    gleich(a.segment(viertes.id).lage, lage(300.0, 0.0, 0.0));
}

#[test]
fn eine_zusage_die_nicht_mehr_stimmt_wird_auch_beim_umbau_abgewiesen() {
    let a = aufbau("zusage-veraltet-umbau");
    let ids = a.kette(2);
    let gesehen = a.zusage(ids[0]);

    a.plan()
        .ansetzen_an_ende(a.anlage, ids[1], 1, &a.gerade(100.0), None)
        .unwrap();

    let fehler = a
        .plan()
        .umbauen(a.anlage, ids[0], &a.gerade(150.0), None, &gesehen)
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0020");
    assert_eq!(a.segment(ids[0]).bauform, a.gerade(100.0));
}

#[test]
fn eine_zusage_gilt_auch_dann_nicht_mehr_wenn_der_anhang_kuerzer_wird() {
    // Beide Richtungen, denn beide sind eine geänderte Zeichnung. Wer „3 Stücke
    // gehen mit" gelesen hat und zwei verschiebt, ist genauso überrascht.
    let a = aufbau("zusage-kuerzer");
    let ids = a.kette(4);
    let gesehen = a.zusage(ids[1]);
    assert_eq!(gesehen, Anhangzusage::Genau(vec![ids[2], ids[3]]));

    a.plan().entfernen(a.anlage, ids[3]).unwrap();

    let fehler = a
        .plan()
        .verschieben(
            a.anlage,
            ids[1],
            Endkennung {
                segment_id: ids[0],
                nummer: 0,
            },
            &gesehen,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0020");
}

#[test]
fn eine_zusage_darf_die_stuecke_in_beliebiger_reihenfolge_nennen() {
    // Verglichen wird als **Menge**. Eine Absage, weil zwei Zahlen vertauscht
    // sind, wäre eine Absage ohne Sache.
    let a = aufbau("zusage-reihenfolge");
    let ids = a.kette(3);
    // Ein unverbundenes Stück weit ab: das Ziel. Jedes offene Ende der Kette
    // gehört sonst zu ihr selbst.
    let einzeln = a
        .plan()
        .legen(a.anlage, lage(2000.0, 2000.0, 0.0), &a.gerade(100.0), None)
        .unwrap();

    let bericht = a
        .plan()
        .verschieben(
            a.anlage,
            ids[0],
            Endkennung {
                segment_id: einzeln,
                nummer: 1,
            },
            // Verdreht und mit einer Wiederholung — beides ändert die Menge nicht.
            &Anhangzusage::Genau(vec![ids[2], ids[1], ids[2]]),
        )
        .unwrap();

    assert_eq!(bericht.mitgegangen, 2);
}

// ---------------------------------------------------------------------------
// Umbauen (#496)
// ---------------------------------------------------------------------------

#[test]
fn die_bauform_eines_gelegten_stuecks_laesst_sich_aendern() {
    let a = aufbau("umbau-bauform");
    let ids = a.kette(1);

    let bericht = a
        .plan()
        .umbauen(a.anlage, ids[0], &a.bogen(), None, &Anhangzusage::Keine)
        .unwrap();

    assert_eq!(bericht.segment.bauform, a.bogen());
    assert_eq!(a.segment(ids[0]).bauform, a.bogen());
}

#[test]
fn die_kette_rueckt_nach_wenn_das_stueck_laenger_wird() {
    // Der Preis des Entwurfsgrundsatzes „nur das Ergebnis speichern": die
    // Nachfolger liegen absolut und müssen mitgerechnet werden.
    let a = aufbau("umbau-nachruecken");
    let ids = a.kette(3);
    let zusage = a.zusage(ids[0]);

    let bericht = a
        .plan()
        .umbauen(a.anlage, ids[0], &a.gerade(150.0), None, &zusage)
        .unwrap();

    assert_eq!(bericht.mitgegangen, 2);
    gleich(a.segment(ids[0]).lage, lage(0.0, 0.0, 0.0));
    gleich(a.segment(ids[1]).lage, lage(150.0, 0.0, 0.0));
    gleich(a.segment(ids[2]).lage, lage(250.0, 0.0, 0.0));
}

#[test]
fn ein_umbau_ohne_anhang_wird_abgewiesen_wenn_sich_etwas_bewegt() {
    let a = aufbau("umbau-ohne-anhang");
    let ids = a.kette(3);

    let fehler = a
        .plan()
        .umbauen(
            a.anlage,
            ids[0],
            &a.gerade(150.0),
            None,
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0016");
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
}

#[test]
fn ein_umbau_der_nichts_bewegt_braucht_keinen_anhang() {
    // Nur den Datensatz zu wechseln rührt kein einziges Ende an — dafür eine
    // Rückfrage zu stellen wäre eine Warnung, die man wegklickt.
    let a = aufbau("umbau-nur-datensatz");
    let ids = a.kette(3);
    let datensatz = a.gleisdatensatz("Gerade 100");

    let bericht = a
        .plan()
        .umbauen(
            a.anlage,
            ids[0],
            &a.gerade(100.0),
            Some(datensatz),
            &Anhangzusage::Keine,
        )
        .unwrap();

    assert_eq!(bericht.mitgegangen, 0);
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
    let stuecke = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(
        stuecke[0].item.as_ref().map(|item| item.id),
        Some(datensatz)
    );
}

#[test]
fn ein_ende_das_die_neue_bauform_nicht_hat_wird_abgewiesen() {
    // Ein Prellbock hat kein Ende 1 — dort hört das Gleis auf, dafür ist er da.
    // Wer eine belegte Gerade zum Prellbock macht, ließe das Stück dahinter
    // ohne Anschluss stehen.
    let a = aufbau("umbau-ende-weg");
    let ids = a.kette(2);

    let fehler = a
        .plan()
        .umbauen(
            a.anlage,
            ids[0],
            &Bauform::Prellbock,
            None,
            &a.zusage(ids[0]),
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0019");
    assert_eq!(a.segment(ids[0]).bauform, a.gerade(100.0));
}

#[test]
fn ein_bogen_ueber_den_vollen_kreis_wird_auch_beim_umbau_abgewiesen() {
    let a = aufbau("umbau-winkel");
    let ids = a.kette(1);

    let fehler = a
        .plan()
        .umbauen(
            a.anlage,
            ids[0],
            &Bauform::Bogen {
                radius_mm: 437.5,
                winkel_grad: 400.0,
            },
            None,
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0007");
}

#[test]
fn ein_datensatz_aus_einer_fremden_sammlung_wird_auch_beim_umbau_abgewiesen() {
    let a = aufbau("umbau-fremd");
    let ids = a.kette(1);
    let fremde = CollectionService::new(&a.db)
        .create("Dachbahn", None)
        .unwrap();
    let fremder = ItemService::new(&a.db)
        .create(fremde.id, Area::Sammlung, &ItemFields::named("Gerade"))
        .unwrap()
        .id;

    let fehler = a
        .plan()
        .umbauen(
            a.anlage,
            ids[0],
            &a.gerade(100.0),
            Some(fremder),
            &Anhangzusage::Keine,
        )
        .unwrap_err();

    assert_eq!(code(&fehler), "EBV-PLAN-0002");
}

#[test]
fn ein_umgebautes_stueck_laesst_sich_zuruecknehmen() {
    let a = aufbau("umbau-zurueck");
    let ids = a.kette(3);

    a.plan()
        .umbauen(a.anlage, ids[0], &a.gerade(150.0), None, &a.zusage(ids[0]))
        .unwrap();
    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Umbauen);
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
}

#[test]
fn ein_abbruch_beim_umbau_laesst_den_plan_unveraendert() {
    // Dasselbe wie beim Verschieben, und aus demselben Grund auch für das
    // Gedächtnis: Der Schnappschuss gehört in die Transaktion der Änderung.
    let a = aufbau("umbau-abbruch");
    a.kette(4);
    a.plan().zuruecknehmen(a.anlage).unwrap();
    let ids = a.ids();
    let vorher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(ids.len(), 3);
    assert_eq!(vorher.vor, 1, "Der Aufbau des Tests stimmt nicht mehr");
    let zusage = a.zusage(ids[0]);

    a.db.with_connection(|conn| {
        conn.execute_batch(&format!(
            "CREATE TRIGGER stolperdraht BEFORE UPDATE ON track_segments \
             WHEN NEW.id = {} \
             BEGIN SELECT RAISE(ABORT, 'Stolperdraht'); END;",
            ids[2]
        ))
    })
    .unwrap();

    let ergebnis = a
        .plan()
        .umbauen(a.anlage, ids[0], &a.gerade(150.0), None, &zusage);

    assert!(ergebnis.is_err(), "Der Auslöser muss den Vorgang anhalten");
    a.db.with_connection(|conn| conn.execute_batch("DROP TRIGGER stolperdraht;"))
        .unwrap();
    assert_eq!(a.segment(ids[0]).bauform, a.gerade(100.0));
    gleich(a.segment(ids[1]).lage, lage(100.0, 0.0, 0.0));
    gleich(a.segment(ids[2]).lage, lage(200.0, 0.0, 0.0));

    let nachher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(
        nachher.zurueck, vorher.zurueck,
        "Ein gescheiterter Umbau hat trotzdem einen Stand hinterlassen"
    );
    assert_eq!(
        nachher.vor, vorher.vor,
        "Ein gescheiterter Umbau hat den Weg nach vorn weggeräumt"
    );
}

#[test]
fn ein_stueck_das_es_nicht_gibt_laesst_sich_weder_verschieben_noch_umbauen() {
    let a = aufbau("umbau-fehlt");
    let ids = a.kette(1);

    let verschoben = a
        .plan()
        .verschieben(
            a.anlage,
            9999,
            Endkennung {
                segment_id: ids[0],
                nummer: 1,
            },
            &Anhangzusage::Keine,
        )
        .unwrap_err();
    let umgebaut = a
        .plan()
        .umbauen(a.anlage, 9999, &a.gerade(100.0), None, &Anhangzusage::Keine)
        .unwrap_err();

    assert_eq!(code(&verschoben), "EBV-PLAN-0001");
    assert_eq!(code(&umgebaut), "EBV-PLAN-0001");
}
