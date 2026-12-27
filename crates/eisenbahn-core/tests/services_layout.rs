//! Anlagen: welche Stücke stecken in welcher Anlage (#405).
//!
//! Eine Anlage ist hier das, was sie für
//! den Sammler wirklich ist: eine benannte Gruppe von Stücken mit einer
//! **Rolle** darin — verbaut, vorgesehen, fehlt noch.
//!
//! Die Rolle ist der ganze Unterschied zu den Zügen und der eigentliche
//! Gewinn. Ohne sie wäre eine Anlage nur eine zweite Sammlung; mit ihr
//! beantwortet sie die Frage, für die man sonst alles auf den Tisch legt:
//! *reicht das, was ich habe, für den nächsten Bauabschnitt?*
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Indizierung in Testdaten: ein Absturz ist hier der Befund.
#![allow(clippy::indexing_slicing)]

use std::path::PathBuf;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::layout::{LayoutFields, LayoutService, Rolle, OHNE_ANGABE};
use eisenbahn_core::services::{Area, CollectionService, ItemFields, ItemService};

struct Aufbau {
    db: Database,
    dir: PathBuf,
    sammlung: i64,
}

impl Drop for Aufbau {
    fn drop(&mut self) {
        self.db.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn aufbau(label: &str) -> Aufbau {
    let dir = std::env::temp_dir().join(format!(
        "ebv-anlage-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Database::open(&dir.join("test.db")).unwrap();
    let sammlung = CollectionService::new(&db).ensure_default().unwrap().id;
    Aufbau { db, dir, sammlung }
}

impl Aufbau {
    fn anlagen(&self) -> LayoutService<'_> {
        LayoutService::new(&self.db)
    }

    fn stueck(&self, name: &str) -> i64 {
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &ItemFields::named(name))
            .unwrap()
            .id
    }

    /// Ein Stück mit einer Gattung — die Größe, über die gerechnet wird.
    fn stueck_mit_gattung(&self, name: &str, gattung: &str) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.gattung = Some(gattung.to_owned());
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }

    fn neue_anlage(&self, name: &str) -> i64 {
        self.anlagen()
            .create(
                self.sammlung,
                &LayoutFields {
                    name: name.to_owned(),
                    description: None,
                    gauge: Some("H0".to_owned()),
                    track_system: Some("Roco Line mit Bettung".to_owned()),
                },
            )
            .unwrap()
            .id
    }
}

// ---------------------------------------------------------------------------
// Anlegen und verwalten
// ---------------------------------------------------------------------------

#[test]
fn eine_anlage_traegt_namen_spurweite_und_system() {
    // Spurweite und System als freier Text: wer sein Gleissystem „Roco Line mit
    // Bettung" nennt, soll es so nennen dürfen. Eine Aufzählung verspräche eine
    // Vollständigkeit, die kein Hersteller einhält.
    let a = aufbau("anlegen");
    let id = a.neue_anlage("Kellerbahn");

    let anlage = a.anlagen().get(id).unwrap();
    assert_eq!(anlage.name, "Kellerbahn");
    assert_eq!(anlage.gauge.as_deref(), Some("H0"));
    assert_eq!(
        anlage.track_system.as_deref(),
        Some("Roco Line mit Bettung")
    );
}

#[test]
fn eine_anlage_ohne_namen_wird_abgewiesen() {
    let a = aufbau("ohne-namen");
    let fehler = a
        .anlagen()
        .create(
            a.sammlung,
            &LayoutFields {
                name: "   ".to_owned(),
                description: None,
                gauge: None,
                track_system: None,
            },
        )
        .unwrap_err();
    assert!(fehler.code().starts_with("EBV-"));
}

#[test]
fn eine_geloeschte_anlage_laesst_die_stuecke_unberuehrt() {
    // Die wichtigste Zusage: eine Anlage besitzt die Stücke nicht, sie ordnet
    // sie. Wer eine Anlage aufgibt, verliert keine Modelle.
    let a = aufbau("loeschen");
    let anlage = a.neue_anlage("Kellerbahn");
    let lok = a.stueck("BR 01");
    a.anlagen()
        .zuordnen(anlage, lok, Rolle::Verbaut, 1, None)
        .unwrap();

    a.anlagen().delete(anlage).unwrap();

    assert!(ItemService::new(&a.db).get_active(lok).is_ok());
}

// ---------------------------------------------------------------------------
// Die Rolle
// ---------------------------------------------------------------------------

#[test]
fn dasselbe_stueck_kann_verbaut_und_vorgesehen_sein() {
    // Zwei verbaute Bögen und einer in Reserve ist ein gewöhnlicher Fall — und
    // etwas anderes als derselbe Bogen zweimal in derselben Rolle.
    let a = aufbau("rollen");
    let anlage = a.neue_anlage("Kellerbahn");
    let bogen = a.stueck("Bogen R2");

    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Vorgesehen, 4, None)
        .unwrap();

    let inhalt = a.anlagen().inhalt(anlage).unwrap();
    assert_eq!(inhalt.len(), 2);
}

#[test]
fn dasselbe_stueck_in_derselben_rolle_wird_zusammengezaehlt() {
    // Zweimal dieselbe Zuordnung ist ein Versehen — oder ein Nachtragen. Beides
    // ist mit „jetzt sind es sechzehn" besser bedient als mit einem Fehler.
    let a = aufbau("zusammenzaehlen");
    let anlage = a.neue_anlage("Kellerbahn");
    let bogen = a.stueck("Bogen R2");

    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Verbaut, 4, None)
        .unwrap();

    let inhalt = a.anlagen().inhalt(anlage).unwrap();
    assert_eq!(inhalt.len(), 1);
    assert_eq!(inhalt[0].quantity, 16);
}

#[test]
fn die_uebersicht_zaehlt_je_rolle() {
    // Die Frage, für die es die Anlagen gibt: was ist verbaut, was liegt
    // bereit, was fehlt noch.
    let a = aufbau("uebersicht");
    let anlage = a.neue_anlage("Kellerbahn");

    a.anlagen()
        .zuordnen(anlage, a.stueck("Bogen"), Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, a.stueck("Weiche links"), Rolle::Vorgesehen, 2, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, a.stueck("Signal"), Rolle::Fehlt, 3, None)
        .unwrap();

    let uebersicht = a.anlagen().uebersicht(anlage).unwrap();
    assert_eq!(uebersicht.verbaut, 12);
    assert_eq!(uebersicht.vorgesehen, 2);
    assert_eq!(uebersicht.fehlt, 3);
}

// ---------------------------------------------------------------------------
// Der Papierkorb
// ---------------------------------------------------------------------------

#[test]
fn ein_stueck_im_papierkorb_faellt_aus_der_anlage_und_kommt_zurueck() {
    // Dieselbe Zusage wie bei den Zügen: Löschen ist dreißig Tage lang
    // rückgängig zu machen (Z-4). Eine Wiederherstellung, die den Datensatz in
    // die Sammlung zurückholt, aber nicht in seine Anlage, wäre ein stiller
    // Verlust.
    let a = aufbau("papierkorb");
    let anlage = a.neue_anlage("Kellerbahn");
    let lok = a.stueck("BR 01");
    a.anlagen()
        .zuordnen(anlage, lok, Rolle::Verbaut, 1, None)
        .unwrap();

    ItemService::new(&a.db).delete(lok).unwrap();
    assert!(a.anlagen().inhalt(anlage).unwrap().is_empty());

    ItemService::new(&a.db).restore(lok).unwrap();
    assert_eq!(a.anlagen().inhalt(anlage).unwrap().len(), 1);
}

// ---------------------------------------------------------------------------
// Die Grenze der Sammlung
// ---------------------------------------------------------------------------

#[test]
fn eine_anlage_bleibt_in_ihrer_sammlung() {
    // Eine Anlage, die Stücke aus einer anderen Sammlung zeigt, bricht in dem
    // Augenblick, in dem jemand die andere Sammlung löscht.
    let a = aufbau("grenze");
    let anlage = a.neue_anlage("Kellerbahn");

    let zweite = CollectionService::new(&a.db)
        .create("Zweite Sammlung", None)
        .unwrap();
    let fremd = ItemService::new(&a.db)
        .create(zweite.id, Area::Sammlung, &ItemFields::named("Fremd"))
        .unwrap()
        .id;

    let fehler = a
        .anlagen()
        .zuordnen(anlage, fremd, Rolle::Verbaut, 1, None)
        .unwrap_err();
    assert!(fehler.code().starts_with("EBV-"));
}

#[test]
fn am_stueck_steht_in_welchen_anlagen_es_steckt() {
    // Wie bei den Zügen: wer ein Modell ansieht, soll sehen, wo es verbaut ist
    // — sonst baut er es zweimal ein.
    let a = aufbau("rueckweg");
    let eine = a.neue_anlage("Kellerbahn");
    let andere = a.neue_anlage("Dachbodenbahn");
    let lok = a.stueck("BR 01");

    a.anlagen()
        .zuordnen(eine, lok, Rolle::Verbaut, 1, None)
        .unwrap();
    a.anlagen()
        .zuordnen(andere, lok, Rolle::Vorgesehen, 1, None)
        .unwrap();

    let namen: Vec<String> = a
        .anlagen()
        .anlagen_von(lok)
        .unwrap()
        .into_iter()
        .map(|eintrag| eintrag.layout.name)
        .collect();
    assert_eq!(namen.len(), 2);
    assert!(namen.contains(&"Kellerbahn".to_owned()));
}

#[test]
fn eine_zuordnung_laesst_sich_wieder_loesen() {
    let a = aufbau("loesen");
    let anlage = a.neue_anlage("Kellerbahn");
    let lok = a.stueck("BR 01");
    a.anlagen()
        .zuordnen(anlage, lok, Rolle::Verbaut, 1, None)
        .unwrap();

    a.anlagen().loesen(anlage, lok, Rolle::Verbaut).unwrap();

    assert!(a.anlagen().inhalt(anlage).unwrap().is_empty());
    // Und das Stück ist immer noch da.
    assert!(ItemService::new(&a.db).get_active(lok).is_ok());
}

// ---------------------------------------------------------------------------
// Der Gleisbestand (#406)
// ---------------------------------------------------------------------------

#[test]
fn die_stueckliste_zaehlt_je_bauart_zusammen() {
    // Die Frage, für die man sonst alles auf den Tisch legt: *wie viele Bögen
    // welchen Radius habe ich, und reicht das für den Kreis?*
    //
    // Gerechnet wird über die Gattung — das Feld, in dem „Bogen R2" oder
    // „Weiche links" steht. Nicht über den Namen: der ist frei, und zwei
    // Stücke desselben Artikels heißen bei zwei Menschen zweimal anders.
    let a = aufbau("stueckliste");
    let anlage = a.neue_anlage("Kellerbahn");

    let bogen = a.stueck_mit_gattung("Bogen R2, 30°", "Bogen");
    let weiche = a.stueck_mit_gattung("Weiche links", "Weiche");
    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Vorgesehen, 4, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, weiche, Rolle::Verbaut, 2, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();

    let boegen = liste.iter().find(|z| z.gattung == "Bogen").unwrap();
    assert_eq!(boegen.verbaut, 12);
    assert_eq!(boegen.vorgesehen, 4);
    assert_eq!(boegen.fehlt, 0);

    let weichen = liste.iter().find(|z| z.gattung == "Weiche").unwrap();
    assert_eq!(weichen.verbaut, 2);
}

#[test]
fn ein_stueck_ohne_gattung_steht_als_ohne_angabe_da() {
    // Und fehlt nicht. Eine Stückliste, die Stücke stillschweigend auslässt,
    // beantwortet die Frage falsch — und zwar in die gefährliche Richtung: sie
    // sagt „das reicht", wo etwas fehlt.
    let a = aufbau("ohne-gattung");
    let anlage = a.neue_anlage("Kellerbahn");
    let namenlos = a.stueck("Irgendwas");
    a.anlagen()
        .zuordnen(anlage, namenlos, Rolle::Verbaut, 3, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].gattung, "ohne Angabe");
    assert_eq!(liste[0].verbaut, 3);
}

#[test]
fn die_stueckliste_einer_leeren_anlage_ist_leer() {
    let a = aufbau("stueckliste-leer");
    let anlage = a.neue_anlage("Kellerbahn");
    assert!(a.anlagen().stueckliste(anlage).unwrap().is_empty());
}

#[test]
fn die_stueckliste_steht_in_fester_reihenfolge() {
    // Zwei Aufrufe hintereinander sollen dasselbe ergeben — sonst springt die
    // Anzeige, und niemand traut ihr.
    let a = aufbau("stueckliste-ordnung");
    let anlage = a.neue_anlage("Kellerbahn");
    for (name, gattung) in [("W", "Weiche"), ("B", "Bogen"), ("G", "Gerade")] {
        let id = a.stueck_mit_gattung(name, gattung);
        a.anlagen()
            .zuordnen(anlage, id, Rolle::Verbaut, 1, None)
            .unwrap();
    }

    let einmal: Vec<String> = a
        .anlagen()
        .stueckliste(anlage)
        .unwrap()
        .into_iter()
        .map(|z| z.gattung)
        .collect();
    let nochmal: Vec<String> = a
        .anlagen()
        .stueckliste(anlage)
        .unwrap()
        .into_iter()
        .map(|z| z.gattung)
        .collect();

    assert_eq!(einmal, nochmal);
    assert_eq!(einmal, vec!["Bogen", "Gerade", "Weiche"]);
}

// ---------------------------------------------------------------------------
// Eigene Fehler und eigene Grenzen
// ---------------------------------------------------------------------------

#[test]
fn eine_anlage_meldet_anlagenfehler_und_keine_zugfehler() {
    // Bis 1.4.6 borgte sich `layout.rs` die Codes der Züge. Wer eine Anlage
    // öffnete, die es nicht mehr gab, las: „EBV-TRAIN-0001 — Der Zug wurde
    // nicht gefunden. Bitte wählen Sie einen anderen Zug aus der Zugliste."
    // Er hatte keinen Zug angefasst (#434).
    let a = aufbau("eigene-fehler");

    let verschwunden = a.anlagen().get(4711).unwrap_err().to_user_error();
    assert_eq!(verschwunden.code, "EBV-LAYOUT-0001");
    assert!(
        !verschwunden.message.contains("Zug") && !verschwunden.remedy.contains("Zug"),
        "Eine Anlage ist kein Zug: {verschwunden:?}"
    );
    assert!(verschwunden.message.contains("Anlage"));

    let namenlos = a
        .anlagen()
        .create(a.sammlung, &LayoutFields::default())
        .unwrap_err()
        .to_user_error();
    assert_eq!(namenlos.code, "EBV-LAYOUT-0002");
    assert!(!namenlos.remedy.contains("Zug"), "{namenlos:?}");
}

#[test]
fn ein_stueck_aus_einer_fremden_sammlung_bekommt_seinen_eigenen_code() {
    let a = aufbau("fremde-sammlung");
    let anlage = a.neue_anlage("Kellerbahn");
    let zweite = CollectionService::new(&a.db)
        .create("Zweite Sammlung", None)
        .unwrap();
    let fremd = ItemService::new(&a.db)
        .create(zweite.id, Area::Sammlung, &ItemFields::named("Fremd"))
        .unwrap()
        .id;

    let shown = a
        .anlagen()
        .zuordnen(anlage, fremd, Rolle::Verbaut, 1, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-LAYOUT-0003");
    assert!(shown.message.contains("Sammlung"));
}

#[test]
fn eine_menge_unter_eins_wird_abgewiesen_statt_gehoben() {
    // `menge.max(1)` machte aus 0 und aus jeder negativen Zahl kommentarlos
    // eine 1. Über die Schnittstelle ist das der einzige Weg hinein, und ein
    // Aufrufer, der 0 schickt, bekam 1 gebucht, ohne es zu erfahren (#435).
    let a = aufbau("menge-null");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");

    for falsch in [0, -3] {
        let shown = a
            .anlagen()
            .zuordnen(anlage, stueck, Rolle::Verbaut, falsch, None)
            .unwrap_err()
            .to_user_error();
        assert_eq!(shown.code, "EBV-LAYOUT-0004", "Menge {falsch}");
    }

    assert!(
        a.anlagen().inhalt(anlage).unwrap().is_empty(),
        "Eine abgewiesene Zuordnung darf nichts gebucht haben"
    );
}

#[test]
fn ein_sammlungswechsel_loest_die_anlagenzuordnung() {
    // `change_collection` löste die Zugzuordnungen und zählte sie sogar (#258).
    // Die Anlagen blieben stehen — und die Anlage der alten Sammlung zeigte
    // fortan ein Modell, das dort nicht mehr ist. Genau der Zustand, den
    // `zuordnen` beim Anhängen ausdrücklich verhindert (#433).
    let a = aufbau("sammlungswechsel");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");
    a.anlagen()
        .zuordnen(anlage, stueck, Rolle::Verbaut, 12, None)
        .unwrap();

    let zweite = CollectionService::new(&a.db)
        .create("Zweite Sammlung", None)
        .unwrap();
    let umzug = ItemService::new(&a.db)
        .change_collection(stueck, zweite.id)
        .unwrap();

    assert_eq!(
        umzug.detached_from_layouts, 1,
        "Der Nutzer muss erfahren, was mit seiner Anlage geschah"
    );
    assert!(
        a.anlagen().inhalt(anlage).unwrap().is_empty(),
        "Die Anlage zeigt weiterhin ein Stück aus einer anderen Sammlung"
    );
    assert!(a.anlagen().anlagen_von(stueck).unwrap().is_empty());
}

#[test]
fn eine_menge_laesst_sich_berichtigen_ohne_die_zeile_zu_verlieren() {
    // `zuordnen` addiert, und beim Nachtragen ist das richtig. Beim
    // **Berichtigen** ist es falsch: wer zwölf gebucht hat und zehn meint,
    // musste die Zeile samt Notiz löschen und neu anlegen (#437).
    let a = aufbau("menge-setzen");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");
    a.anlagen()
        .zuordnen(
            anlage,
            stueck,
            Rolle::Verbaut,
            12,
            Some("aus der blauen Kiste"),
        )
        .unwrap();

    a.anlagen()
        .setzen(anlage, stueck, Rolle::Verbaut, 10, None)
        .unwrap();

    let inhalt = a.anlagen().inhalt(anlage).unwrap();
    assert_eq!(inhalt.len(), 1, "Es darf keine zweite Zeile entstehen");
    assert_eq!(inhalt[0].quantity, 10, "Gesetzt, nicht addiert");
    assert_eq!(
        inhalt[0].notes.as_deref(),
        Some("aus der blauen Kiste"),
        "Wer nur die Menge berichtigt, verliert seine Notiz nicht"
    );
}

#[test]
fn eine_notiz_laesst_sich_aendern_und_wieder_leeren() {
    let a = aufbau("notiz-setzen");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Weiche links");
    a.anlagen()
        .zuordnen(
            anlage,
            stueck,
            Rolle::Fehlt,
            2,
            Some("beim Händler bestellt"),
        )
        .unwrap();

    a.anlagen()
        .setzen(anlage, stueck, Rolle::Fehlt, 2, Some("  "))
        .unwrap();

    assert_eq!(
        a.anlagen().inhalt(anlage).unwrap()[0].notes,
        None,
        "Drei Leerzeichen sind keine Notiz"
    );
}

#[test]
fn eine_menge_setzen_weist_null_ebenso_ab() {
    let a = aufbau("setzen-null");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");
    a.anlagen()
        .zuordnen(anlage, stueck, Rolle::Verbaut, 4, None)
        .unwrap();

    let shown = a
        .anlagen()
        .setzen(anlage, stueck, Rolle::Verbaut, 0, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-LAYOUT-0004");
    assert_eq!(
        a.anlagen().inhalt(anlage).unwrap()[0].quantity,
        4,
        "Der abgewiesene Versuch darf nichts geändert haben"
    );
}

#[test]
fn eine_zeile_setzen_die_es_nicht_gibt_sagt_das() {
    // Sonst legte ein Tippfehler in der Rolle stillschweigend eine neue Zeile
    // an, und der Nutzer sähe zwei, wo er eine berichtigen wollte.
    let a = aufbau("setzen-fehlt");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");

    let shown = a
        .anlagen()
        .setzen(anlage, stueck, Rolle::Vorgesehen, 3, None)
        .unwrap_err()
        .to_user_error();

    assert_eq!(shown.code, "EBV-LAYOUT-0005");
    assert!(a.anlagen().inhalt(anlage).unwrap().is_empty());
}

#[test]
fn ein_wechsel_in_dieselbe_sammlung_kostet_keine_zuordnung() {
    // `change_collection` löst Zug- und Anlagenzuordnungen, bevor sie den
    // Datensatz verschiebt. Zeigt das Ziel auf die Sammlung, in der er schon
    // liegt, löscht sie also alles und verschiebt nichts (#454).
    //
    // Über den Dialog kommt man nicht dorthin — er bietet die eigene Sammlung
    // nicht an. Über den Befehl unmittelbar und über die Schnittstelle im
    // Schreibumfang schon, und für eine Schnittstelle mit Paritätszusage ist
    // „der Dialog ruft es nicht so auf" keine Zusage.
    let a = aufbau("wechsel-in-sich");
    let anlage = a.neue_anlage("Kellerbahn");
    let stueck = a.stueck("Bogen R2");
    a.anlagen()
        .zuordnen(anlage, stueck, Rolle::Verbaut, 12, Some("blaue Kiste"))
        .unwrap();

    let umzug = ItemService::new(&a.db)
        .change_collection(stueck, a.sammlung)
        .unwrap();

    assert_eq!(umzug.detached_from_layouts, 0);
    assert_eq!(umzug.detached_from_trains, 0);
    let inhalt = a.anlagen().inhalt(anlage).unwrap();
    assert_eq!(inhalt.len(), 1, "Die Zuordnung wurde gelöst");
    assert_eq!(inhalt[0].quantity, 12);
    assert_eq!(inhalt[0].notes.as_deref(), Some("blaue Kiste"));
}

// ---------------------------------------------------------------------------
// Gleiskennzahlen und die Stückliste, die sie braucht (#441)
// ---------------------------------------------------------------------------

impl Aufbau {
    /// Ein Gleisstück mit seinen Kennzahlen.
    fn gleis(
        &self,
        name: &str,
        bauform: &str,
        laenge: Option<f64>,
        radius: Option<f64>,
        winkel: Option<f64>,
    ) -> i64 {
        let mut felder = ItemFields::named(name);
        felder.gattung = Some("Gleis".to_owned());
        felder.track_kind = Some(bauform.to_owned());
        felder.track_length_mm = laenge;
        felder.track_radius_mm = radius;
        felder.track_angle_deg = winkel;
        ItemService::new(&self.db)
            .create(self.sammlung, Area::Sammlung, &felder)
            .unwrap()
            .id
    }
}

#[test]
fn zwei_radien_derselben_gattung_ergeben_zwei_zeilen() {
    // Die Frage lautet „wie viele Bögen R2 habe ich", nicht „wie viele Bögen".
    // Bis 1.4.6 zählte die Stückliste nach der **Gattung** und verschmolz
    // deshalb R1 und R2 zu einer Zeile — sie antwortete auf eine andere Frage
    // (#441).
    let a = aufbau("stueckliste-radien");
    let anlage = a.neue_anlage("Kellerbahn");
    let r1 = a.gleis("Bogen R1", "Bogen", None, Some(360.0), Some(30.0));
    let r2 = a.gleis("Bogen R2", "Bogen", None, Some(437.5), Some(30.0));

    a.anlagen()
        .zuordnen(anlage, r1, Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, r2, Rolle::Verbaut, 8, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();

    assert_eq!(liste.len(), 2, "Zwei Radien sind zwei Zeilen: {liste:?}");
    let beschriftungen: Vec<&str> = liste.iter().map(|z| z.gattung.as_str()).collect();
    assert!(
        beschriftungen.iter().any(|b| b.contains("360")),
        "Der Radius gehört in die Zeile: {beschriftungen:?}"
    );
    assert!(beschriftungen
        .iter()
        .any(|b| b.contains("437,5") || b.contains("437.5")));
}

#[test]
fn zwei_gerade_verschiedener_laenge_bleiben_getrennt() {
    let a = aufbau("stueckliste-laengen");
    let anlage = a.neue_anlage("Kellerbahn");
    let kurz = a.gleis("Gerade kurz", "Gerade", Some(94.2), None, None);
    let lang = a.gleis("Gerade lang", "Gerade", Some(188.3), None, None);

    a.anlagen()
        .zuordnen(anlage, kurz, Rolle::Verbaut, 4, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, lang, Rolle::Vorgesehen, 6, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();

    assert_eq!(liste.len(), 2, "{liste:?}");
    let summe: i64 = liste.iter().map(|z| z.verbaut + z.vorgesehen).sum();
    assert_eq!(summe, 10);
}

#[test]
fn dasselbe_gleis_zweimal_zugeordnet_bleibt_eine_zeile() {
    // Verbaut und vorgesehen sind zwei Zuordnungen desselben Artikels — in der
    // Stückliste gehören sie nebeneinander in **eine** Zeile.
    let a = aufbau("stueckliste-eine-zeile");
    let anlage = a.neue_anlage("Kellerbahn");
    let bogen = a.gleis("Bogen R2", "Bogen", None, Some(437.5), Some(30.0));

    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Verbaut, 12, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, bogen, Rolle::Fehlt, 4, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();

    assert_eq!(liste.len(), 1, "{liste:?}");
    assert_eq!(liste[0].verbaut, 12);
    assert_eq!(liste[0].fehlt, 4);
}

#[test]
fn ein_stueck_ohne_kennzahlen_faellt_auf_die_gattung_zurueck() {
    // Nicht jedes Stück ist ein Gleis, und nicht jedes Gleis ist gepflegt. Eine
    // Lok hat weder Radius noch Bogenwinkel — sie gehört trotzdem in die Liste,
    // unter ihrer Gattung. Eine Stückliste, die stillschweigend etwas weglässt,
    // antwortet in die gefährliche Richtung falsch.
    let a = aufbau("stueckliste-rueckfall");
    let anlage = a.neue_anlage("Kellerbahn");
    let lok = a.stueck_mit_gattung("BR 01", "Dampflok");
    let namenlos = a.stueck("Irgendwas");

    a.anlagen()
        .zuordnen(anlage, lok, Rolle::Verbaut, 1, None)
        .unwrap();
    a.anlagen()
        .zuordnen(anlage, namenlos, Rolle::Verbaut, 1, None)
        .unwrap();

    let liste = a.anlagen().stueckliste(anlage).unwrap();

    let beschriftungen: Vec<&str> = liste.iter().map(|z| z.gattung.as_str()).collect();
    assert!(beschriftungen.contains(&"Dampflok"), "{beschriftungen:?}");
    assert!(beschriftungen.contains(&OHNE_ANGABE), "{beschriftungen:?}");
}
