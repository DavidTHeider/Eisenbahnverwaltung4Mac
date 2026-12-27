//! Die Geometrie der Gleisführung (#442).
//!
//! Der eine Teil dieser Fassung, den ein Test wirklich prüfen kann: reine
//! Rechnung, ohne Datenbank, ohne Fenster. Ein Kreis aus zwölf 30°-Bögen
//! schließt sich, oder er schließt sich nicht — dazwischen gibt es nichts zu
//! diskutieren.
//!
//! Alle Maße in Millimetern, alle Winkel in Grad. Millimeter, weil die
//! Hersteller so beschriften; Grad, weil der Nutzer so denkt. Bogenmaß bleibt
//! im Inneren der Rechnung.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::indexing_slicing)]

use eisenbahn_core::services::gleis::{
    abzweig, anschluesse, ausdehnung, ende, gesamtlaenge, offene_enden, Bauform, Hoehe, Lage,
    Segment, TOLERANZ_GRAD, TOLERANZ_MM,
};

/// Zwei Lagen sind gleich, wenn sie es in der Toleranz sind.
fn gleich(a: Lage, b: Lage) {
    assert!(
        (a.x_mm - b.x_mm).abs() < TOLERANZ_MM && (a.y_mm - b.y_mm).abs() < TOLERANZ_MM,
        "Ort weicht ab: {a:?} gegen {b:?}"
    );
    let winkel =
        ((a.richtung_grad - b.richtung_grad).rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0;
    assert!(
        winkel.abs() < TOLERANZ_GRAD,
        "Richtung weicht ab: {a:?} gegen {b:?}"
    );
}

fn anfang() -> Lage {
    Lage {
        x_mm: 0.0,
        y_mm: 0.0,
        richtung_grad: 0.0,
    }
}

// ---------------------------------------------------------------------------
// Ein Stück
// ---------------------------------------------------------------------------

#[test]
fn eine_gerade_nach_osten_endet_dort_wo_sie_hinzeigt() {
    let ziel = ende(anfang(), &Bauform::Gerade { laenge_mm: 100.0 });

    gleich(
        ziel,
        Lage {
            x_mm: 100.0,
            y_mm: 0.0,
            richtung_grad: 0.0,
        },
    );
}

#[test]
fn eine_gerade_behaelt_ihre_richtung() {
    let schraeg = Lage {
        x_mm: 10.0,
        y_mm: 20.0,
        richtung_grad: 45.0,
    };
    let ziel = ende(schraeg, &Bauform::Gerade { laenge_mm: 100.0 });

    assert!((ziel.richtung_grad - 45.0).abs() < TOLERANZ_GRAD);
    // 100 mm unter 45° sind zweimal 70,71 mm.
    assert!((ziel.x_mm - (10.0 + 70.7107)).abs() < 0.01, "{ziel:?}");
    assert!((ziel.y_mm - (20.0 + 70.7107)).abs() < 0.01, "{ziel:?}");
}

#[test]
fn ein_viertelkreis_dreht_um_neunzig_grad() {
    let ziel = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 100.0,
            winkel_grad: 90.0,
        },
    );

    // Nach links: der Mittelpunkt liegt bei (0, 100), das Ende bei (100, 100).
    gleich(
        ziel,
        Lage {
            x_mm: 100.0,
            y_mm: 100.0,
            richtung_grad: 90.0,
        },
    );
}

#[test]
fn ein_bogen_nach_rechts_ist_der_gespiegelte() {
    let links = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 100.0,
            winkel_grad: 90.0,
        },
    );
    let rechts = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 100.0,
            winkel_grad: -90.0,
        },
    );

    assert!((links.x_mm - rechts.x_mm).abs() < TOLERANZ_MM);
    assert!((links.y_mm + rechts.y_mm).abs() < TOLERANZ_MM);
}

#[test]
fn ein_bogen_und_sein_gegenstueck_heben_sich_auf() {
    // Links herum und gleich wieder rechts herum: die Richtung ist wieder die
    // alte, der Ort nicht — das ist ein Gleisbogen und keine Drehung.
    let einmal = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 360.0,
            winkel_grad: 30.0,
        },
    );
    let zurueck = ende(
        einmal,
        &Bauform::Bogen {
            radius_mm: 360.0,
            winkel_grad: -30.0,
        },
    );

    assert!(
        (zurueck.richtung_grad - anfang().richtung_grad).abs() < TOLERANZ_GRAD,
        "{zurueck:?}"
    );
    assert!(zurueck.x_mm > 0.0 && zurueck.y_mm > 0.0, "{zurueck:?}");
}

#[test]
fn zwoelf_boegen_zu_dreissig_grad_schliessen_den_kreis() {
    // Die Rechnung, für die es diesen Kern gibt. Zwölf Bögen zu 30° sind ein
    // voller Kreis — und in Fließkomma verfehlen sie ihn um Bruchteile eines
    // Millimeters. Genau deshalb gibt es eine Toleranz.
    let mut lage = anfang();
    for _ in 0..12 {
        lage = ende(
            lage,
            &Bauform::Bogen {
                radius_mm: 437.5,
                winkel_grad: 30.0,
            },
        );
    }

    gleich(lage, anfang());
}

#[test]
fn zwei_halbkreise_sind_ein_kreis_mit_dem_richtigen_durchmesser() {
    let halb = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 200.0,
            winkel_grad: 180.0,
        },
    );

    // Ein Halbkreis endet gegenüber: zweimal der Radius zur Seite, in
    // Fahrtrichtung wieder auf null.
    assert!(halb.x_mm.abs() < TOLERANZ_MM, "{halb:?}");
    assert!((halb.y_mm - 400.0).abs() < TOLERANZ_MM, "{halb:?}");
}

#[test]
fn eine_weiche_hat_zwei_enden() {
    let weiche = Bauform::Weiche {
        laenge_mm: 200.0,
        radius_mm: 900.0,
        winkel_grad: 15.0,
    };

    let stamm = ende(anfang(), &weiche);
    let ab = abzweig(anfang(), &weiche).expect("Eine Weiche hat einen Abzweig");

    // Das Stammgleis läuft gerade durch.
    gleich(
        stamm,
        Lage {
            x_mm: 200.0,
            y_mm: 0.0,
            richtung_grad: 0.0,
        },
    );
    // Der Abzweig biegt ab — und endet woanders.
    assert!((ab.richtung_grad - 15.0).abs() < TOLERANZ_GRAD, "{ab:?}");
    assert!(ab.y_mm > 0.0, "{ab:?}");
}

#[test]
fn eine_gerade_hat_keinen_abzweig() {
    assert!(abzweig(anfang(), &Bauform::Gerade { laenge_mm: 100.0 }).is_none());
    assert!(abzweig(anfang(), &Bauform::Prellbock).is_none());
}

#[test]
fn ein_prellbock_geht_nirgendwo_hin() {
    gleich(ende(anfang(), &Bauform::Prellbock), anfang());
}

// ---------------------------------------------------------------------------
// Die Ausdehnung — für „alles einpassen"
// ---------------------------------------------------------------------------

#[test]
fn die_ausdehnung_eines_bogens_umfasst_den_scheitel_nicht_nur_die_sehne() {
    // Der Fehler, den man bei einer Zeichenfläche einmal macht: den Kasten aus
    // Anfang und Ende zu rechnen. Ein Viertelkreis wölbt sich über die
    // Verbindungslinie hinaus, und beim Einpassen verschwände der Scheitel
    // hinter dem Rand.
    let kasten = ausdehnung(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 100.0,
            winkel_grad: 90.0,
        },
    );

    assert!(kasten.links <= 0.0 + TOLERANZ_MM);
    assert!(kasten.rechts >= 100.0 - TOLERANZ_MM);
    assert!(kasten.oben >= 100.0 - TOLERANZ_MM);
    assert!(kasten.unten <= 0.0 + TOLERANZ_MM);
}

#[test]
fn die_ausdehnung_einer_geraden_ist_ihre_strecke() {
    let kasten = ausdehnung(anfang(), &Bauform::Gerade { laenge_mm: 100.0 });

    assert!((kasten.links - 0.0).abs() < TOLERANZ_MM);
    assert!((kasten.rechts - 100.0).abs() < TOLERANZ_MM);
    assert!((kasten.oben - kasten.unten).abs() < TOLERANZ_MM);
}

// ---------------------------------------------------------------------------
// Ein ganzer Plan
// ---------------------------------------------------------------------------

/// Ein Segment an der Stelle, an der es liegt.
fn segment(nummer: i64, lage: Lage, bauform: Bauform) -> Segment {
    Segment {
        id: nummer,
        lage,
        bauform,
        hoehe: Hoehe::default(),
    }
}

/// Eine Kette aus Bauformen, jede an das Ende der vorigen gesetzt.
fn kette(formen: &[Bauform]) -> Vec<Segment> {
    let mut lage = anfang();
    let mut raus = Vec::new();
    for (nummer, form) in formen.iter().enumerate() {
        raus.push(segment(nummer as i64, lage, *form));
        lage = ende(lage, form);
    }
    raus
}

#[test]
fn ein_geschlossener_kreis_hat_keine_offenen_enden() {
    let kreis = kette(
        &(0..12)
            .map(|_| Bauform::Bogen {
                radius_mm: 437.5,
                winkel_grad: 30.0,
            })
            .collect::<Vec<_>>(),
    );

    assert!(
        offene_enden(&kreis).is_empty(),
        "Ein Kreis hat kein offenes Ende: {:?}",
        offene_enden(&kreis)
    );
}

#[test]
fn eine_gerade_strecke_hat_zwei_offene_enden() {
    let strecke = kette(&[
        Bauform::Gerade { laenge_mm: 100.0 },
        Bauform::Gerade { laenge_mm: 100.0 },
    ]);

    assert_eq!(offene_enden(&strecke).len(), 2);
}

#[test]
fn zwei_getrennte_straenge_haben_vier_offene_enden() {
    let mut alle = kette(&[Bauform::Gerade { laenge_mm: 100.0 }]);
    alle.push(segment(
        99,
        Lage {
            x_mm: 5000.0,
            y_mm: 5000.0,
            richtung_grad: 0.0,
        },
        Bauform::Gerade { laenge_mm: 100.0 },
    ));

    assert_eq!(offene_enden(&alle).len(), 4);
}

#[test]
fn ein_prellbock_schliesst_ein_ende() {
    // Ein Prellbock ist kein offenes Ende — dort hört es auf, und das ist so
    // gewollt. Sonst hätte jede Abstellgruppe eine Warnung an jedem Stumpf.
    let strecke = kette(&[Bauform::Gerade { laenge_mm: 100.0 }, Bauform::Prellbock]);

    assert_eq!(
        offene_enden(&strecke).len(),
        1,
        "Nur der Anfang ist offen: {:?}",
        offene_enden(&strecke)
    );
}

#[test]
fn anschluesse_finden_die_stellen_an_denen_gleise_zusammenkommen() {
    let strecke = kette(&[
        Bauform::Gerade { laenge_mm: 100.0 },
        Bauform::Gerade { laenge_mm: 100.0 },
        Bauform::Gerade { laenge_mm: 100.0 },
    ]);

    assert_eq!(anschluesse(&strecke).len(), 2);
}

#[test]
fn ein_zehntelmillimeter_luecke_gilt_noch_als_anschluss() {
    // Zwölf Bögen zu 30° verfehlen den Kreis rechnerisch um Bruchteile eines
    // Millimeters. Ohne Toleranz meldete die Anwendung „der Kreis schließt sich
    // nicht" — und hätte recht, auf eine Weise, die niemandem hilft.
    let erste = segment(1, anfang(), Bauform::Gerade { laenge_mm: 100.0 });
    let zweite = segment(
        2,
        Lage {
            x_mm: 100.1,
            y_mm: 0.0,
            richtung_grad: 0.0,
        },
        Bauform::Gerade { laenge_mm: 100.0 },
    );

    assert_eq!(anschluesse(&[erste, zweite]).len(), 1);
}

#[test]
fn zwei_millimeter_luecke_sind_kein_anschluss() {
    // Die andere Richtung: die Toleranz ist großzügiger als jedes Gleisbett und
    // enger als jeder echte Fehler.
    let erste = segment(1, anfang(), Bauform::Gerade { laenge_mm: 100.0 });
    let zweite = segment(
        2,
        Lage {
            x_mm: 102.0,
            y_mm: 0.0,
            richtung_grad: 0.0,
        },
        Bauform::Gerade { laenge_mm: 100.0 },
    );

    assert!(anschluesse(&[erste, zweite]).is_empty());
}

#[test]
fn die_gesamtlaenge_zaehlt_bogen_nach_ihrer_bogenlaenge() {
    // Ein Viertelkreis mit R 100 ist π·100/2 ≈ 157,08 mm lang — nicht 141,42,
    // was die Sehne wäre.
    let strecke = kette(&[
        Bauform::Gerade { laenge_mm: 100.0 },
        Bauform::Bogen {
            radius_mm: 100.0,
            winkel_grad: 90.0,
        },
    ]);

    let laenge = gesamtlaenge(&strecke);
    assert!((laenge - (100.0 + 157.0796)).abs() < 0.01, "{laenge}");
}

#[test]
fn die_gesamtlaenge_eines_leeren_plans_ist_null() {
    assert!(gesamtlaenge(&[]).abs() < f64::EPSILON);
}

// ---------------------------------------------------------------------------
// Was nicht zusammenpasst
// ---------------------------------------------------------------------------

#[test]
fn ein_bogen_ohne_radius_bleibt_stehen_statt_zu_springen() {
    // Ein Radius von null wäre eine Division durch null. Statt `NaN` in die
    // Zeichnung zu schreiben — was sie unlesbar machte, ohne einen Fehler zu
    // melden — bleibt das Stück, wo es ist.
    let ziel = ende(
        anfang(),
        &Bauform::Bogen {
            radius_mm: 0.0,
            winkel_grad: 30.0,
        },
    );

    assert!(ziel.x_mm.is_finite() && ziel.y_mm.is_finite(), "{ziel:?}");
    gleich(ziel, anfang());
}

#[test]
fn eine_negative_laenge_wird_nicht_rueckwaerts_gefahren() {
    let ziel = ende(anfang(), &Bauform::Gerade { laenge_mm: -100.0 });

    assert!(
        ziel.x_mm >= 0.0,
        "Ein Gleis wächst nicht nach hinten: {ziel:?}"
    );
}

// ---------------------------------------------------------------------------
// Was dieses Modul nicht kennen darf
// ---------------------------------------------------------------------------

#[test]
fn der_geometriekern_kennt_weder_datenbank_noch_fehlerkatalog() {
    // Die Zusage aus #442: **reine Rechnung**. Sobald hier `rusqlite` oder
    // `AppError` auftaucht, ist es keine mehr — dann braucht jeder Test eine
    // Datei, und die Rechnung wird an derselben Stelle geprüft wie das
    // Speichern.
    //
    // Ein Textwächter und kein Übersetzungsfehler, weil er den Grund nennen
    // kann. `cargo` würde nur „unresolved import" sagen.
    let quelle = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/services/gleis.rs"
    ))
    .expect("gleis.rs muss lesbar sein");

    let ohne_kommentare: String = quelle
        .lines()
        .filter(|zeile| !zeile.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");

    for verboten in ["rusqlite", "AppError", "Database", "crate::db"] {
        assert!(
            !ohne_kommentare.contains(verboten),
            "`{verboten}` steht in gleis.rs — der Geometriekern soll reine Rechnung bleiben"
        );
    }
}

// ---------------------------------------------------------------------------
// Ein Anschluss ist mehr als ein gemeinsamer Ort (#464)
// ---------------------------------------------------------------------------

#[test]
fn zwei_deckungsgleiche_gleise_derselben_richtung_sind_nicht_verbunden() {
    // `selbe_stelle` verglich nur den Ort. Zwei übereinandergelegte Geraden
    // verbanden damit Anfang mit Anfang und Ende mit Ende — und der Plan
    // meldete sich als **geschlossen**. „Der Kreis schließt sich" ist dann eine
    // Falschaussage in genau der Auskunft, die die Ansicht als wichtigste
    // ausweist.
    //
    // An einer echten Verbindung stoßen zwei Gleise aneinander und zeigen
    // **voneinander weg**.
    let doppelt = [
        segment(1, anfang(), Bauform::Gerade { laenge_mm: 100.0 }),
        segment(2, anfang(), Bauform::Gerade { laenge_mm: 100.0 }),
    ];

    assert!(
        anschluesse(&doppelt).is_empty(),
        "Zwei gleichgerichtete Gleise am selben Ort sind keine Verbindung: {:?}",
        anschluesse(&doppelt)
    );
    assert_eq!(
        offene_enden(&doppelt).len(),
        4,
        "Beide Stränge haben beide Enden offen"
    );
}

#[test]
fn zwei_gleise_die_aneinanderstossen_sind_verbunden() {
    // Die Gegenprobe: dieselbe Stelle, entgegengesetzte Richtungen.
    let kette = [
        segment(1, anfang(), Bauform::Gerade { laenge_mm: 100.0 }),
        segment(
            2,
            Lage {
                x_mm: 100.0,
                y_mm: 0.0,
                richtung_grad: 0.0,
            },
            Bauform::Gerade { laenge_mm: 100.0 },
        ),
    ];

    assert_eq!(anschluesse(&kette).len(), 1);
    assert_eq!(offene_enden(&kette).len(), 2);
}

#[test]
fn ein_gleis_das_kopf_an_kopf_liegt_ist_auch_verbunden() {
    // Zwei Stränge, die aufeinander zulaufen: ihre Enden treffen sich, und die
    // Richtungen sind entgegengesetzt. Das ist eine Verbindung, auch wenn
    // niemand sie so gelegt hat.
    let kopf_an_kopf = [
        segment(1, anfang(), Bauform::Gerade { laenge_mm: 100.0 }),
        segment(
            2,
            Lage {
                x_mm: 200.0,
                y_mm: 0.0,
                richtung_grad: 180.0,
            },
            Bauform::Gerade { laenge_mm: 100.0 },
        ),
    ];

    assert_eq!(anschluesse(&kopf_an_kopf).len(), 1);
}
