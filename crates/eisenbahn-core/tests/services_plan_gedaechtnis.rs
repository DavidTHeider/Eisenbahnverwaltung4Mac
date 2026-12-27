//! Das Gedächtnis des Gleisplans (#497).
//!
//! Für den Gleisplan gibt es keinen Papierkorb. „Plan leeren" und „Plan
//! einlesen" ersetzen die ganze Zeichnung in einem Zug, und bis 1.5.0 kündigte
//! die Oberfläche beides als unumkehrbar an — zu Recht, denn es war so. Z-4
//! verlangt „kein Datenverlust"; eine Handlung, die eine Stunde Arbeit in einem
//! Klick auslöscht, ist genau der Fall, den das meint.
//!
//! Hier steht, was das Gedächtnis zusagt:
//!
//! * vor **jeder** verändernden Planoperation entsteht ein Stand,
//! * jeder Stand lässt sich zurücknehmen und wieder herstellen,
//! * das Gedächtnis ist auf [`TIEFE`] begrenzt und wächst nicht weiter,
//! * es überlebt den Programmstart — sonst wäre gerade der gefährliche Fall
//!   nicht abgedeckt: wer den Plan leert und die Anwendung schließt, hätte am
//!   nächsten Morgen nichts mehr zurückzuholen,
//! * es gehört zu **einer** Anlage und greift nie in eine andere.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use eisenbahn_core::db::{migrations, Database};
use eisenbahn_core::services::gleis::Bauform;
use eisenbahn_core::services::layout::{LayoutFields, LayoutService};
use eisenbahn_core::services::plan::PlanService;
use eisenbahn_core::services::plan_gedaechtnis::{Planschritt, TIEFE};
use eisenbahn_core::services::plan_objekte::{Objektart, Planobjekt};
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

fn ordner(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ebv-plangedaechtnis-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn anlage_anlegen(db: &Database, sammlung: i64, name: &str) -> i64 {
    LayoutService::new(db)
        .create(
            sammlung,
            &LayoutFields {
                name: name.to_owned(),
                description: None,
                gauge: Some("H0".to_owned()),
                track_system: None,
            },
        )
        .unwrap()
        .id
}

fn aufbau(label: &str) -> Aufbau {
    let dir = ordner(label);
    let db = Database::open(&dir.join("test.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    let anlage = anlage_anlegen(&db, sammlung, "Kellerbahn");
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

    fn gerade(&self) -> Bauform {
        Bauform::Gerade { laenge_mm: 188.0 }
    }

    fn bogen(&self) -> Bauform {
        Bauform::Bogen {
            radius_mm: 437.5,
            winkel_grad: 30.0,
        }
    }

    /// Ein Gleisstück in der Sammlung.
    fn gleisdatensatz(&self, name: &str) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.article_number = Some(format!("ART-{name}"));
        felder.manufacturer = Some("Roco".to_owned());
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }

    /// Wie viele Stände die Tabelle für diese Anlage führt.
    fn gemerkte_staende(&self) -> i64 {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT count(*) FROM plan_snapshots WHERE layout_id = ?1",
                    [self.anlage],
                    |row| row.get(0),
                )
            })
            .unwrap()
    }
}

fn code(fehler: &eisenbahn_core::error::AppError) -> String {
    fehler.to_user_error().code.to_owned()
}

// ---------------------------------------------------------------------------
// Ohne Handlung gibt es nichts zurückzunehmen
// ---------------------------------------------------------------------------

#[test]
fn ein_unberuehrter_plan_hat_nichts_zurueckzunehmen() {
    let a = aufbau("unberuehrt");
    let historie = a.plan().historie(a.anlage).unwrap();

    assert_eq!(historie.zurueck, 0);
    assert_eq!(historie.vor, 0);
    assert_eq!(
        historie.tiefe, TIEFE,
        "Die Historie muss die Tiefe nennen, die wirklich gilt — sonst zeigt die \
         Oberfläche eine Zahl, die niemand geprüft hat"
    );
    assert_eq!(historie.naechster_zurueck, None);
    assert_eq!(historie.naechster_vor, None);
}

#[test]
fn wer_nichts_getan_hat_bekommt_eine_verstaendliche_absage() {
    let a = aufbau("absage");

    let zurueck = a.plan().zuruecknehmen(a.anlage).unwrap_err();
    assert_eq!(code(&zurueck), "EBV-PLAN-0008");

    let vor = a.plan().wiederholen(a.anlage).unwrap_err();
    assert_eq!(code(&vor), "EBV-PLAN-0009");
}

// ---------------------------------------------------------------------------
// Jede verändernde Handlung
// ---------------------------------------------------------------------------

#[test]
fn ein_angesetztes_stueck_laesst_sich_zuruecknehmen() {
    let a = aufbau("ansetzen");
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(a.anlage, erstes.id, 1, &a.bogen(), None)
        .unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 2);

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Ansetzen);
    assert_eq!(bericht.segmente, 1);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].segment.bauform, a.gerade());
}

#[test]
fn ein_entferntes_stueck_kommt_zurueck() {
    let a = aufbau("entfernen");
    let stueck = a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();
    a.plan().entfernen(a.anlage, stueck.id).unwrap();
    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Entfernen);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].segment.bauform, a.bogen());
    assert!(
        (danach[0].segment.lage.x_mm - stueck.lage.x_mm).abs() < 0.001,
        "Das Stück kommt an einer anderen Stelle zurück, als es lag"
    );
}

#[test]
fn ein_geleerter_plan_kommt_ganz_zurueck() {
    // Der Fall, um dessentwillen es dieses Gedächtnis gibt: „Plan leeren" war
    // bis 1.5.0 unumkehrbar und wurde als solches angekündigt.
    let a = aufbau("leeren");
    let eins = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    let zwei = a
        .plan()
        .ansetzen_an_ende(a.anlage, eins.id, 1, &a.bogen(), None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(a.anlage, zwei.id, 1, &a.gerade(), None)
        .unwrap();

    assert_eq!(a.plan().leeren(a.anlage).unwrap(), 3);
    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Leeren);
    assert_eq!(bericht.segmente, 3);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 3);
    assert_eq!(
        danach
            .iter()
            .map(|stueck| stueck.segment.bauform)
            .collect::<Vec<_>>(),
        vec![a.gerade(), a.bogen(), a.gerade()],
        "Der Plan kommt in einer anderen Reihenfolge zurück, als er lag"
    );
}

#[test]
fn ein_eingelesener_plan_laesst_sich_zuruecknehmen() {
    // Der zweite unumkehrbare Fall: Einlesen **ersetzt** den ganzen Plan.
    let a = aufbau("einlesen");
    let eins = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(a.anlage, eins.id, 1, &a.bogen(), None)
        .unwrap();

    let datei = a.dir.join("plan.ebvgleis");
    assert_eq!(a.plan().ausschreiben(a.anlage, &datei).unwrap(), 2);

    a.plan().leeren(a.anlage).unwrap();
    a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);

    eisenbahn_core::services::plan_austausch::einlesen(&a.db, a.anlage, &datei).unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 2);

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.schritt, Planschritt::Einlesen);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].segment.bauform, a.bogen());
}

// ---------------------------------------------------------------------------
// Und wieder nach vorn
// ---------------------------------------------------------------------------

#[test]
fn was_zurueckgenommen_ist_laesst_sich_wiederholen() {
    let a = aufbau("wiederholen");
    a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();

    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());

    let historie = a.plan().historie(a.anlage).unwrap();
    assert_eq!(historie.zurueck, 0);
    assert_eq!(historie.vor, 1);
    assert_eq!(historie.naechster_vor, Some(Planschritt::Ansetzen));

    let bericht = a.plan().wiederholen(a.anlage).unwrap();
    assert_eq!(bericht.schritt, Planschritt::Ansetzen);
    assert_eq!(bericht.segmente, 1);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].segment.bauform, a.bogen());

    // Und danach lässt sich derselbe Schritt wieder zurücknehmen.
    assert_eq!(a.plan().historie(a.anlage).unwrap().zurueck, 1);
}

#[test]
fn eine_neue_handlung_verwirft_den_weg_nach_vorn() {
    // Sonst führte „zurück, etwas anderes tun, vor" auf einen Stand, den es nie
    // gegeben hat: die alte Zukunft passt nicht mehr zur neuen Gegenwart.
    let a = aufbau("gabelung");
    a.plan().ansetzen(a.anlage, None, &a.bogen(), None).unwrap();
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert_eq!(a.plan().historie(a.anlage).unwrap().vor, 1);

    a.plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();

    assert_eq!(
        a.plan().historie(a.anlage).unwrap().vor,
        0,
        "Der Weg nach vorn führt auf einen Stand, der zur neuen Zeichnung nicht passt"
    );
    assert_eq!(
        code(&a.plan().wiederholen(a.anlage).unwrap_err()),
        "EBV-PLAN-0009"
    );
}

// ---------------------------------------------------------------------------
// Begrenzt, dauerhaft, und je Anlage
// ---------------------------------------------------------------------------

#[test]
fn das_gedaechtnis_waechst_nicht_ueber_die_tiefe_hinaus() {
    let a = aufbau("tiefe");
    let mut letztes = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    for _ in 0..(TIEFE + 5) {
        letztes = a
            .plan()
            .ansetzen_an_ende(a.anlage, letztes.id, 1, &a.gerade(), None)
            .unwrap();
    }

    assert_eq!(
        a.gemerkte_staende(),
        i64::try_from(TIEFE).unwrap(),
        "Die Tabelle wächst weiter — bei einem Plan mit tausend Handgriffen \
         läge irgendwann mehr Gedächtnis als Zeichnung in der Sammlung"
    );
    assert_eq!(a.plan().historie(a.anlage).unwrap().zurueck, TIEFE);
}

#[test]
fn das_gedaechtnis_ueberlebt_den_programmstart() {
    // Der eigentliche Grund für eine Tabelle statt eines Stapels im Speicher:
    // wer den Plan leert und die Anwendung schließt, hätte sonst am nächsten
    // Morgen nichts mehr zurückzuholen — und genau das ist der gefährliche Fall.
    let dir = ordner("neustart");
    let datei = dir.join("test.db");

    let anlage = {
        let db = Database::open(&datei).unwrap();
        let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
        let anlage = anlage_anlegen(&db, sammlung, "Kellerbahn");
        let plan = PlanService::new(&db);
        plan.ansetzen(anlage, None, &Bauform::Gerade { laenge_mm: 188.0 }, None)
            .unwrap();
        plan.leeren(anlage).unwrap();
        db.close();
        anlage
    };

    let db = Database::open(&datei).unwrap();
    let plan = PlanService::new(&db);
    assert!(plan.segmente(anlage).unwrap().is_empty());

    let bericht = plan.zuruecknehmen(anlage).unwrap();
    assert_eq!(bericht.schritt, Planschritt::Leeren);
    assert_eq!(plan.segmente(anlage).unwrap().len(), 1);

    db.close();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn die_ruecknahme_greift_nie_in_eine_andere_anlage() {
    let a = aufbau("zwei-anlagen");
    let zweite = anlage_anlegen(&a.db, a.sammlung, "Dachbodenbahn");

    a.plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.plan().ansetzen(zweite, None, &a.bogen(), None).unwrap();

    a.plan().zuruecknehmen(a.anlage).unwrap();

    assert!(a.plan().segmente(a.anlage).unwrap().is_empty());
    assert_eq!(
        a.plan().segmente(zweite).unwrap().len(),
        1,
        "Die Rücknahme einer Anlage hat die Zeichnung einer anderen angefasst"
    );
    assert_eq!(a.plan().historie(zweite).unwrap().zurueck, 1);
}

// ---------------------------------------------------------------------------
// Was zwischendurch geschehen ist
// ---------------------------------------------------------------------------

/// Whoever has a piece selected and undoes a step must not have another piece
/// selected afterwards: the next ⌫ would remove the wrong one.
#[test]
fn was_zurueckkommt_ist_noch_dasselbe_stueck() {
    let a = aufbau("kennungen");
    let kennungen = |plan: PlanService<'_>| -> Vec<(i64, Bauform)> {
        plan.segmente(a.anlage)
            .unwrap()
            .iter()
            .map(|stueck| (stueck.segment.id, stueck.segment.bauform))
            .collect()
    };
    let erstes = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    let zweites = a
        .plan()
        .ansetzen_an_ende(a.anlage, erstes.id, 1, &a.bogen(), None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(a.anlage, zweites.id, 1, &a.gerade(), None)
        .unwrap();
    a.plan().entfernen(a.anlage, erstes.id).unwrap();
    let vorher = kennungen(a.plan());

    a.plan()
        .beschriften(a.anlage, zweites.id, Some("Nord"))
        .unwrap();
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert_eq!(kennungen(a.plan()), vorher);

    // The same for what stands beside the track.
    let haus = |plan: PlanService<'_>, breite_mm: f64, id: Option<i64>| {
        let haus = Planobjekt {
            id,
            art: Objektart::Gebaeude,
            x_mm: 0.0,
            y_mm: 0.0,
            breite_mm,
            tiefe_mm: 100.0,
            drehung_grad: 0.0,
            text: None,
        };
        plan.objekt_speichern(a.anlage, &haus).unwrap()
    };
    haus(a.plan(), 100.0, None);
    let zweites_haus = haus(a.plan(), 200.0, None);
    haus(a.plan(), 300.0, zweites_haus.id);
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert!(a.plan().objekte(a.anlage).unwrap().contains(&zweites_haus));

    // A number that another layout has taken since is not taken away from it.
    a.plan().leeren(a.anlage).unwrap();
    let andere = anlage_anlegen(&a.db, a.sammlung, "Dachboden");
    let fremdes = a.plan().ansetzen(andere, None, &a.bogen(), None).unwrap();
    a.plan().zuruecknehmen(a.anlage).unwrap();
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), vorher.len());
    assert_eq!(a.plan().segmente(andere).unwrap()[0].segment.id, fremdes.id);
}

#[test]
fn ein_stueck_kommt_auch_dann_zurueck_wenn_sein_datensatz_fort_ist() {
    // Ein Datensatz kann zwischen dem Merken und dem Zurücknehmen endgültig
    // gelöscht worden sein. Die Rücknahme darf daran nicht scheitern — sonst
    // kostete ein aufgeräumter Papierkorb den ganzen Weg zurück. Das Stück
    // kommt ohne Datensatz wieder, und das ist ein gewöhnlicher Zustand:
    // wer zeichnet, bevor er kauft, hat lauter solche Stücke.
    let a = aufbau("datensatz-fort");
    let item = a.gleisdatensatz("R2-Bogen");
    a.plan()
        .ansetzen(a.anlage, None, &a.bogen(), Some(item))
        .unwrap();
    a.plan().leeren(a.anlage).unwrap();

    a.db.with_connection(|conn| conn.execute("DELETE FROM items WHERE id = ?1", [item]))
        .unwrap();

    let bericht = a.plan().zuruecknehmen(a.anlage).unwrap();

    assert_eq!(bericht.segmente, 1);
    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].segment.bauform, a.bogen());
    assert!(
        danach[0].item.is_none(),
        "Das Stück kommt mit einem Datensatz zurück, den es nicht mehr gibt"
    );
}

#[test]
fn eine_handlung_die_an_der_pruefung_scheitert_hinterlaesst_keinen_stand() {
    // Der Fall, den `EBV-PLAN-0001` selbst beschreibt: Die Zeichnung im Fenster
    // ist nicht mehr aktuell, der Nutzer klickt auf ein Stück, das es nicht mehr
    // gibt. Entstünde dabei ein Stand, hätte er danach ein Rückgängig im Ärmel,
    // das sichtbar **nichts** tut — und einem Rückgängig, das nichts tut, glaubt
    // beim nächsten Mal niemand mehr.
    let a = aufbau("fehlschlag-pruefung");
    a.plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    let vorher = a.plan().historie(a.anlage).unwrap().zurueck;

    let fehler = a.plan().entfernen(a.anlage, 9999).unwrap_err();
    assert_eq!(code(&fehler), "EBV-PLAN-0001");

    assert_eq!(
        a.plan().historie(a.anlage).unwrap().zurueck,
        vorher,
        "Ein gescheitertes Entfernen hat trotzdem einen Stand hinterlassen"
    );
}

#[test]
fn eine_handlung_die_beim_schreiben_scheitert_hinterlaesst_keinen_stand() {
    // Der Test darüber erzeugt seinen Fehler bei der Suche nach Segment 9999 —
    // also **bevor** überhaupt gemerkt wird. Er prüft damit nur, dass die
    // Reihenfolge „erst nachsehen, dann merken" steht, und nicht, was sein Name
    // verspricht (Nachlese zu #497).
    //
    // Hier scheitert das Schreiben selbst, nach der Prüfung und nach dem
    // Merken. Nur so wird sichtbar, dass der Schnappschuss **in derselben
    // Transaktion** entsteht wie die Änderung: Rollt die Änderung zurück, rollt
    // er mit zurück — und der Weg nach vorn, den das Merken wegräumt, kommt
    // ebenfalls wieder.
    let a = aufbau("fehlschlag-schreiben");
    let stueck = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.plan()
        .ansetzen_an_ende(a.anlage, stueck.id, 1, &a.bogen(), None)
        .unwrap();
    // Ein Weg nach vorn, den die gescheiterte Handlung nicht kosten darf.
    a.plan().zuruecknehmen(a.anlage).unwrap();
    let vorhandenes = a.plan().segmente(a.anlage).unwrap()[0].segment.id;
    let vorher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(vorher.vor, 1, "Der Aufbau des Tests stimmt nicht mehr");

    a.db.with_connection(|conn| {
        conn.execute_batch(
            "CREATE TRIGGER stolperdraht BEFORE DELETE ON track_segments \
             BEGIN SELECT RAISE(ABORT, 'Stolperdraht'); END;",
        )
    })
    .unwrap();
    let ergebnis = a.plan().entfernen(a.anlage, vorhandenes);
    a.db.with_connection(|conn| conn.execute_batch("DROP TRIGGER stolperdraht;"))
        .unwrap();

    assert!(
        ergebnis.is_err(),
        "Der Auslöser muss das Entfernen anhalten"
    );
    assert_eq!(a.plan().segmente(a.anlage).unwrap().len(), 1);

    let nachher = a.plan().historie(a.anlage).unwrap();
    assert_eq!(
        nachher.zurueck, vorher.zurueck,
        "Ein gescheitertes Entfernen hat trotzdem einen Stand hinterlassen"
    );
    assert_eq!(
        nachher.vor, vorher.vor,
        "Ein gescheitertes Entfernen hat den Weg nach vorn weggeräumt — \
         verloren ist er, obwohl gar nichts geschehen ist"
    );
}

#[test]
fn ein_unlesbarer_stand_blockiert_das_gedaechtnis_nicht_dauerhaft() {
    // Der Fall entsteht nur, wenn jemand von Hand in die Datei geschrieben hat
    // oder eine Zeile verdorben ist. Er darf trotzdem nicht dazu führen, dass
    // ein Plan **nie wieder** zurückgedreht werden kann: Der unlesbare Stand
    // fällt weg, der darunter bleibt erreichbar.
    let a = aufbau("unlesbar");
    a.plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.plan().leeren(a.anlage).unwrap();
    assert_eq!(a.plan().historie(a.anlage).unwrap().zurueck, 2);

    a.db.with_connection(|conn| {
        conn.execute(
            "UPDATE plan_snapshots SET plan_json = '{kein json' \
             WHERE id = (SELECT max(id) FROM plan_snapshots WHERE layout_id = ?1)",
            [a.anlage],
        )
    })
    .unwrap();

    let fehler = a.plan().zuruecknehmen(a.anlage).unwrap_err();
    assert_eq!(code(&fehler), "EBV-PLAN-0010");

    // Und der Schritt darunter geht weiterhin.
    assert_eq!(a.plan().historie(a.anlage).unwrap().zurueck, 1);
    assert_eq!(
        a.plan().zuruecknehmen(a.anlage).unwrap().schritt,
        Planschritt::Ansetzen,
        "Der verdorbene Stand steht immer noch im Weg — dann ist das Gedächtnis \
         dieser Anlage dauerhaft blockiert statt um einen Schritt ärmer"
    );
}

#[test]
fn die_beschriftung_eines_stuecks_ueberlebt_die_ruecknahme() {
    let a = aufbau("beschriftung");
    let stueck = a
        .plan()
        .ansetzen(a.anlage, None, &a.gerade(), None)
        .unwrap();
    a.db.with_connection(|conn| {
        conn.execute(
            "UPDATE track_segments SET label = ?2 WHERE id = ?1",
            rusqlite::params![stueck.id, "Einfahrt Bw"],
        )
    })
    .unwrap();

    a.plan().leeren(a.anlage).unwrap();
    a.plan().zuruecknehmen(a.anlage).unwrap();

    let danach = a.plan().segmente(a.anlage).unwrap();
    assert_eq!(danach.len(), 1);
    assert_eq!(danach[0].label.as_deref(), Some("Einfahrt Bw"));
}

// ---------------------------------------------------------------------------
// Der Altbestand
// ---------------------------------------------------------------------------

/// Ein Plan aus 1.5.0 wandert und ist danach umkehrbar (#497).
///
/// Der Weg, den ein Nutzer wirklich geht: er hat mit 1.5.0 gezeichnet, seine
/// Datei steht auf Datenstand 11, und er startet 1.5.1 zum ersten Mal. Danach
/// muss die Zeichnung unversehrt dastehen **und** ein Rückgängig haben, das es
/// vorher nicht gab.
#[test]
fn ein_plan_aus_1_5_0_wandert_und_ist_danach_umkehrbar() {
    let dir = ordner("altbestand");
    let datei = dir.join("eisenbahnverwaltung.db");
    let sicherungen = dir.join("backups");

    let alle = migrations::all();
    let bis_1_5_0 = &alle[..11];
    assert_eq!(bis_1_5_0.last().unwrap().version, 11);

    // Der Stand von 1.5.0, von Hand gefüllt: eine Anlage mit drei Stücken —
    // und zwar **verschiedenen**. Eine Zeichnung aus drei gleichen Geraden ohne
    // Beschriftung und ohne Datensatz überstünde auch eine Wanderung, die die
    // halben Spalten fallen lässt.
    {
        let db = Database::open_with(&datei, bis_1_5_0, Some(&sicherungen)).unwrap();
        db.with_connection(|conn| {
            conn.execute_batch(
                "INSERT INTO collections (id, name) VALUES (1, 'Kellerbahn');
                 INSERT INTO items (id, collection_id, area, name)
                 VALUES (7, 1, 'sammlung', 'Bogen R2');
                 INSERT INTO layouts (id, collection_id, name) VALUES (1, 1, 'Ebene 1');
                 INSERT INTO track_segments
                     (id, layout_id, item_id, kind, length_mm, radius_mm, angle_deg,
                      x_mm, y_mm, heading_deg, label, position)
                 VALUES (1, 1, NULL, 'gerade',   188.0,  NULL, NULL,
                           0.0,   0.0,  0.0, 'Bahnhof Nord', 0),
                        (2, 1,    7, 'bogen',     NULL, 437.5, 30.0,
                         188.0,   0.0,  0.0, NULL,           1),
                        (3, 1, NULL, 'prellbock', NULL,  NULL, NULL,
                         406.75, 58.614, 30.0, 'Stumpf',     2);",
            )
        })
        .unwrap();
        db.close();
    }

    let vorher = std::fs::read_dir(&sicherungen)
        .map(std::iter::Iterator::count)
        .unwrap_or(0);

    // Und jetzt der erste Start mit der Fassung von heute.
    let db = Database::open_with(&datei, alle, Some(&sicherungen)).unwrap();
    assert_eq!(db.schema_version(), migrations::latest_version());

    // Z-7: vor der Migration ist gesichert worden.
    let nachher = std::fs::read_dir(&sicherungen)
        .map(std::iter::Iterator::count)
        .unwrap_or(0);
    assert!(
        nachher > vorher,
        "Vor der Migration auf Stand 12 wurde nicht gesichert"
    );

    let plan = PlanService::new(&db);
    let gewandert = plan.segmente(1).unwrap();
    assert_eq!(
        beschreibung(&gewandert),
        erwarteter_altbestand(),
        "Der Plan aus 1.5.0 ist bei der Wanderung nicht unversehrt angekommen"
    );
    assert_eq!(
        plan.historie(1).unwrap().zurueck,
        0,
        "Eine gewanderte Sammlung bringt ein Gedächtnis mit, das sie nie hatte"
    );

    // Und das, was 1.5.0 nicht konnte.
    plan.leeren(1).unwrap();
    plan.zuruecknehmen(1).unwrap();
    assert_eq!(
        beschreibung(&plan.segmente(1).unwrap()),
        erwarteter_altbestand(),
        "Die Rücknahme bringt den gewanderten Plan verändert zurück — geprüft \
         wird alles, was in der Zeile stand: Bauform, Lage, Beschriftung und \
         Datensatz"
    );

    db.close();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Was der Altbestand nach der Wanderung und nach der Rücknahme sein muss.
fn erwarteter_altbestand() -> Vec<String> {
    vec![
        "gerade 188 @ 0/0/0 · „Bahnhof Nord“ · ohne Datensatz".to_owned(),
        "bogen 437,5/30 @ 188/0/0 · ohne Schild · Datensatz 7".to_owned(),
        "prellbock @ 406,75/58,614/30 · „Stumpf“ · ohne Datensatz".to_owned(),
    ]
}

/// Ein Stück in einer Zeile — Bauform, Lage, Schild, Datensatz.
///
/// Als Text und nicht als Feldvergleich: Ein `assert_eq!` über die ganze Liste
/// nennt beim Fehlschlag genau die Zeile, die abweicht, und nicht nur „false".
fn beschreibung(stuecke: &[eisenbahn_core::services::plan::Planstueck]) -> Vec<String> {
    stuecke
        .iter()
        .map(|stueck| {
            let form = match &stueck.segment.bauform {
                Bauform::Gerade { laenge_mm } => format!("gerade {laenge_mm}"),
                Bauform::Bogen {
                    radius_mm,
                    winkel_grad,
                } => format!("bogen {radius_mm}/{winkel_grad}"),
                Bauform::Weiche {
                    laenge_mm,
                    radius_mm,
                    winkel_grad,
                } => format!("weiche {laenge_mm}/{radius_mm}/{winkel_grad}"),
                andere @ (Bauform::Kreuzung { .. }
                | Bauform::Kreuzungsweiche { .. }
                | Bauform::Dreiwegweiche { .. }
                | Bauform::Bogenweiche { .. }) => format!("{:?}", andere.teile()),
                Bauform::Prellbock => "prellbock".to_owned(),
                Bauform::Flex {
                    laenge_mm,
                    radius_mm,
                } => format!("flex {laenge_mm}/{radius_mm}"),
            };
            let lage = &stueck.segment.lage;
            let schild = stueck
                .label
                .as_deref()
                .map_or_else(|| "ohne Schild".to_owned(), |text| format!("„{text}“"));
            let datensatz = stueck.item.as_ref().map_or_else(
                || "ohne Datensatz".to_owned(),
                |item| format!("Datensatz {}", item.id),
            );
            format!(
                "{form} @ {}/{}/{} · {schild} · {datensatz}",
                lage.x_mm, lage.y_mm, lage.richtung_grad
            )
            .replace('.', ",")
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Der Wächter über die Vollständigkeit
// ---------------------------------------------------------------------------

/// Jede Stelle, die den Plan verändert, merkt sich vorher den Stand (#497).
///
/// Der Wächter, ohne den das Abnahmekriterium „vor **jeder** verändernden
/// Planoperation" beim nächsten neuen Befehl still ungültig wird. Die
/// Prüfung ist grob — Text statt Bäume —, und das ist die richtige Richtung:
/// sie meldet lieber einmal zu viel als einmal zu wenig.
///
/// `plan_gedaechtnis.rs` selbst ist ausgenommen und muss es sein: das
/// Zurückschreiben eines gemerkten Standes schreibt ebenfalls in
/// `track_segments` und darf sich dabei nicht selbst merken.
///
/// Since 1.6.0 the writing itself sits in a few small functions that take the
/// caller's transaction. They are exempt by name; whoever calls one of them has
/// to remember the plan first, in the same transaction: with `merken(&tx, …)`
/// or by running inside `in_einem_schritt`, which does nothing else.
#[test]
fn jede_veraendernde_planoperation_merkt_sich_vorher_den_stand() {
    const HANDWERKER: [&str; 4] = ["einfuegen", "schreiben", "lage_schreiben", "einspielen"];
    const SCHREIBT: [&str; 11] = [
        "INSERT INTO track_segments",
        "DELETE FROM track_segments",
        "UPDATE track_segments",
        "INSERT INTO plan_objects",
        "DELETE FROM plan_objects",
        "UPDATE plan_objects",
        "einfuegen(",
        "schreiben(tx",
        "schreiben(&tx",
        "lage_schreiben(",
        "einspielen(",
    ];

    let mut geprueft: Vec<String> = Vec::new();
    let mut ohne_gedaechtnis: Vec<String> = Vec::new();
    for datei in [
        "plan.rs",
        "plan_bau.rs",
        "plan_objekte.rs",
        "plan_vorlagen.rs",
        "plan_teile.rs",
    ] {
        let pfad = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/services")
            .join(datei);
        let quelle = std::fs::read_to_string(&pfad)
            .unwrap_or_else(|_| panic!("{} muss lesbar sein", pfad.display()));
        for (name, rumpf) in funktionen(&quelle) {
            if HANDWERKER.contains(&name.as_str())
                || !SCHREIBT.iter().any(|spur| rumpf.contains(spur))
            {
                continue;
            }
            let selbst = rumpf.contains("merken(&tx,") && rumpf.contains("unchecked_transaction()");
            let geliehen =
                rumpf.contains("self.in_einem_schritt(") || rumpf.contains("self.alle_einfuegen(");
            if !selbst && !geliehen {
                ohne_gedaechtnis.push(format!("{datei}: {name}"));
            }
            geprueft.push(name);
        }
    }

    // An empty set satisfies every claim. If the reading above grasps at
    // nothing, these names are missing.
    for pflicht in [
        "ansetzen_intern",
        "entfernen",
        "leeren",
        "alles_ersetzen",
        "verschieben",
        "umbauen_in",
        "beschriften",
        "schliessen",
        "legen",
        "alle_einfuegen",
        "schieben",
        "alle_entfernen",
        "spiegeln",
        "wenden",
        "hoehen_setzen",
        "objekt_speichern",
    ] {
        assert!(
            geprueft.iter().any(|name| name == pflicht),
            "„{pflicht}“ wurde gar nicht als schreibend erkannt — dann prüft \
             dieser Wächter etwas anderes als gedacht"
        );
    }
    assert!(
        ohne_gedaechtnis.is_empty(),
        "Diese Planoperationen verändern die Zeichnung, ohne den Stand vorher zu \
         merken:\n  {}\n\
         Für den Gleisplan gibt es keinen Papierkorb — was hier ohne Gedächtnis \
         geschieht, ist fort.",
        ohne_gedaechtnis.join("\n  ")
    );
}

/// The step every other module borrows does remember.
#[test]
fn der_geliehene_schritt_merkt_sich_den_stand() {
    let quelle = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/services/plan_objekte.rs"),
    )
    .unwrap();
    let (_, rumpf) = funktionen(&quelle)
        .into_iter()
        .find(|(name, _)| name == "in_einem_schritt")
        .expect("in_einem_schritt");
    assert!(rumpf.contains("merken(&tx,") && rumpf.contains("unchecked_transaction()"));
}

/// Zerlegt eine Quelldatei grob in ihre Funktionen: Name und Rumpf.
fn funktionen(quelle: &str) -> Vec<(String, String)> {
    let mut raus: Vec<(String, String)> = Vec::new();
    let mut name: Option<String> = None;
    let mut rumpf = String::new();

    for zeile in quelle.lines() {
        let getrimmt = zeile.trim_start();
        let ist_kopf = getrimmt.starts_with("fn ")
            || getrimmt.starts_with("pub fn ")
            || getrimmt.starts_with("pub(crate) fn ");
        if ist_kopf {
            if let Some(vorheriger) = name.take() {
                raus.push((vorheriger, std::mem::take(&mut rumpf)));
            }
            name = getrimmt
                .split("fn ")
                .nth(1)
                .and_then(|rest| rest.split(['(', '<']).next())
                .map(str::to_owned);
        }
        rumpf.push_str(zeile);
        rumpf.push('\n');
    }
    if let Some(letzter) = name {
        raus.push((letzter, rumpf));
    }
    raus
}

/// Der Pfad zur Quelle steht hier und nirgends sonst — damit ein Umzug der
/// Datei diesen Wächter rot macht statt still blind.
#[test]
fn der_waechter_findet_die_quelle_ueberhaupt() {
    let pfad = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/services/plan.rs");
    assert!(pfad.is_file(), "{} gibt es nicht mehr", pfad.display());
}

/// Die Tiefe im Verzeichnis ist die Tiefe im Code (#497).
///
/// Das Abnahmekriterium verlangt „begrenzt **und dokumentiert**". Eine
/// dokumentierte Zahl, die niemand nachzählt, ist genau der Fall, den
/// `funktionen.rs` beschreibt: Der README sprach jahrelang von „44 Feldern",
/// während es achtundfünfzig waren. Hier kostet das Nachzählen zwei Zeilen.
#[test]
fn die_dokumentierte_tiefe_ist_die_wirkliche() {
    let verzeichnis = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/Funktionen.md"),
    )
    .expect("docs/Funktionen.md muss lesbar sein");

    assert!(
        verzeichnis.contains(&format!("{TIEFE} Schritte")),
        "docs/Funktionen.md nennt nicht, wie weit das Gedächtnis des Gleisplans \
         zurückreicht. Es sind {TIEFE} Schritte."
    );
}
