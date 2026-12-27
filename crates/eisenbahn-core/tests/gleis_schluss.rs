//! Das Lückenstück zwischen zwei offenen Enden (#495).
//!
//! Reine Rechnung, wie die übrige Geometrie: keine Datenbank, kein Fenster.
//! Zwischen zwei Enden passt ein Flexstück, oder es passt keines — dazwischen
//! gibt es nichts zu diskutieren.
//!
//! # Was hier geprüft wird
//!
//! Ein **Bogen** ist durch seinen Anfang und einen zweiten Punkt schon
//! festgelegt: Anfangspunkt, Anfangsrichtung und Endpunkt bestimmen Radius und
//! Länge — und damit auch die **Endrichtung**. Sie ist keine freie Größe. Ein
//! Flexstück kann eine Lücke deshalb nur schließen, wenn die Endrichtung von
//! selbst auf das andere Ende passt.
//!
//! Genau das ist der Grund, warum hier gemessen und nicht gerundet wird: Ein
//! Stück, das die Lücke „schließt", indem es sich um zehn Grad verbiegt, ist
//! kein Schluss. Der Maßstab ist derselbe, den [`stoesst_an`] anlegt —
//! [`TOLERANZ_MM`] und [`TOLERANZ_GRAD`] —, denn genau danach entscheidet sich
//! hinterher, ob der Plan als geschlossen gilt.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eisenbahn_core::services::gleis::{
    ende, flexstueck, Bauform, Lage, TOLERANZ_GRAD, TOLERANZ_MM,
};

fn lage(x_mm: f64, y_mm: f64, richtung_grad: f64) -> Lage {
    Lage {
        x_mm,
        y_mm,
        richtung_grad,
    }
}

/// Was ein Flexstück ausmacht — Länge und Radius, ohne die Aufzählung.
fn masse(bauform: &Bauform) -> (f64, f64) {
    match bauform {
        Bauform::Flex {
            laenge_mm,
            radius_mm,
        } => (*laenge_mm, *radius_mm),
        andere => panic!("Gerechnet wird ein Flexstück, herausgekommen ist {andere:?}"),
    }
}

/// Das gerechnete Stück endet wirklich an dem Ende, das es treffen soll.
///
/// Der eine Beweis, an dem alles hängt: Nicht die Rechnung wird geglaubt,
/// sondern das Ergebnis wird nachgemessen — mit demselben Maßstab, den
/// `offene_enden` anlegt.
fn trifft(von: Lage, nach: Lage, bauform: &Bauform) {
    let liegt = ende(von, bauform);
    assert!(
        (liegt.x_mm - nach.x_mm).abs() < TOLERANZ_MM
            && (liegt.y_mm - nach.y_mm).abs() < TOLERANZ_MM,
        "Das Stück endet bei {liegt:?} statt bei {nach:?}"
    );
    let versatz = (liegt.richtung_grad - nach.richtung_grad).rem_euclid(360.0);
    assert!(
        (versatz - 180.0).abs() < TOLERANZ_GRAD,
        "Das Stück endet mit {liegt:?} und stößt damit nicht an {nach:?}"
    );
}

// ---------------------------------------------------------------------------
// Was passt
// ---------------------------------------------------------------------------

#[test]
fn zwei_enden_die_sich_ansehen_bekommen_eine_gerade() {
    // Der einfachste Fall überhaupt: zwei Enden auf einer Linie, einander
    // zugewandt. Dazwischen gehört ein gerades Stück — ein Flexstück mit
    // Radius null, denn ein Flexgleis ohne Krümmung ist eine Gerade.
    let von = lage(0.0, 0.0, 0.0);
    let nach = lage(200.0, 0.0, 180.0);

    let schluss = flexstueck(von, nach).expect("Zwei Enden auf einer Linie sind zu schließen");

    let (laenge, radius) = masse(&schluss.bauform);
    assert!((laenge - 200.0).abs() < 0.001, "Länge {laenge}");
    assert!(
        radius <= 0.0,
        "Eine Gerade hat keinen Radius, hier: {radius}"
    );
    trifft(von, nach, &schluss.bauform);
    assert!(schluss.restluecke_mm < TOLERANZ_MM);
    assert!(schluss.restwinkel_grad < TOLERANZ_GRAD);
}

#[test]
fn ein_viertelkreis_wird_als_flexbogen_gerechnet() {
    // Ende bei (0,0) nach Osten, Ende bei (100,100) nach Süden: dazwischen
    // passt ein Viertelkreis mit Radius 100. Seine Bogenlänge ist 157,08 mm.
    let von = lage(0.0, 0.0, 0.0);
    let nach = lage(100.0, 100.0, 270.0);

    let schluss = flexstueck(von, nach).expect("Ein Viertelkreis schließt diese Lücke");

    let (laenge, radius) = masse(&schluss.bauform);
    assert!((radius - 100.0).abs() < 0.001, "Radius {radius}");
    assert!((laenge - 157.0796).abs() < 0.001, "Länge {laenge}");
    trifft(von, nach, &schluss.bauform);
}

#[test]
fn ein_halbkreis_ist_auch_ein_schluss() {
    // Die Kehre: das Stück dreht um 180 Grad und kommt neben sich selbst
    // wieder heraus. Ein Flexgleis kann das, und die Rechnung darf es nicht
    // deshalb abweisen, weil es viel ist.
    let von = lage(0.0, 0.0, 0.0);
    let nach = lage(0.0, 200.0, 0.0);

    let schluss = flexstueck(von, nach).expect("Eine Kehre ist ein Schluss");

    let (laenge, radius) = masse(&schluss.bauform);
    assert!((radius - 100.0).abs() < 0.001, "Radius {radius}");
    assert!((laenge - 314.159).abs() < 0.01, "Länge {laenge}");
    trifft(von, nach, &schluss.bauform);
}

#[test]
fn der_letzte_bogen_eines_kreises_wird_gefunden() {
    // Der Fall, um dessentwillen es diese Rechnung gibt: elf Bögen zu 30 Grad
    // liegen, der zwölfte fehlt. Herauskommen muss genau er — Radius 437,5 und
    // 30 Grad, also 229,07 mm Bogenlänge.
    let mut lauf = lage(0.0, 0.0, 0.0);
    for _ in 0..11 {
        lauf = ende(
            lauf,
            &Bauform::Bogen {
                radius_mm: 437.5,
                winkel_grad: 30.0,
            },
        );
    }

    let schluss = flexstueck(lauf, lage(0.0, 0.0, 180.0)).expect("Der zwölfte Bogen fehlt");

    let (laenge, radius) = masse(&schluss.bauform);
    assert!((radius - 437.5).abs() < 0.01, "Radius {radius}");
    assert!((laenge - 229.0731).abs() < 0.01, "Länge {laenge}");
    trifft(lauf, lage(0.0, 0.0, 180.0), &schluss.bauform);
}

// ---------------------------------------------------------------------------
// Was nicht passt
// ---------------------------------------------------------------------------

#[test]
fn ein_flexstueck_biegt_nur_nach_links() {
    // `Bauform::Flex` rechnet seinen Winkel aus Länge durch Radius, und beide
    // sind positiv — ein Flexstück dreht deshalb immer nach links. Ein Schluss,
    // der nach rechts müsste, gibt es von diesem Ende aus nicht.
    let von = lage(0.0, 0.0, 0.0);
    let nach = lage(100.0, -100.0, 90.0);

    assert!(
        flexstueck(von, nach).is_none(),
        "Nach rechts kann ein Flexstück nicht"
    );

    // Und die Gegenprobe, auf der die ganze Sache ruht: **dieselbe** Lücke,
    // vom anderen Ende her angefangen, dreht nach links. Wer beide Richtungen
    // versucht, schließt jede Lücke, die überhaupt zu schließen ist.
    let umgekehrt = flexstueck(nach, von).expect("Von der anderen Seite dreht es nach links");
    let (laenge, radius) = masse(&umgekehrt.bauform);
    assert!((radius - 100.0).abs() < 0.001, "Radius {radius}");
    assert!((laenge - 157.0796).abs() < 0.001, "Länge {laenge}");
    trifft(nach, von, &umgekehrt.bauform);
}

#[test]
fn enden_die_voneinander_wegzeigen_bekommen_kein_stueck() {
    // Der Fall, den das Vorhaben ausdrücklich nennt: die beiden Enden zeigen
    // voneinander weg. Zwischen ihnen liegt kein Gleisstück, sondern eine
    // falsch verstandene Frage.
    assert!(flexstueck(lage(0.0, 0.0, 0.0), lage(200.0, 0.0, 0.0)).is_none());
}

#[test]
fn ein_stueck_das_die_richtung_verfehlt_wird_nicht_gelegt() {
    // Der heikle Fall, und der eigentliche Gegenstand dieser Datei: Der Ort
    // ließe sich treffen — ein Bogen von (0,0) nach (200,50) ist leicht zu
    // rechnen —, aber er käme dort mit 28 Grad an, wo 0 Grad gebraucht sind.
    //
    // Ein Stück, das sich um 28 Grad verbiegen müsste, damit es passt, passt
    // nicht. Es hier zu legen hieße: die Anwendung meldet „geschlossen", und
    // `offene_enden` zählt weiter zwei.
    assert!(flexstueck(lage(0.0, 0.0, 0.0), lage(200.0, 50.0, 180.0)).is_none());
}

#[test]
fn zwei_enden_uebereinander_bekommen_kein_stueck() {
    // Unterhalb der Toleranz ist die Richtung der Verbindungslinie nur noch
    // Rauschen, und ein Stück, das kürzer ist als die Toleranz, ist keines.
    // Liegen die Enden wirklich aufeinander, sind sie ohnehin schon verbunden
    // und stehen gar nicht mehr als offen da.
    assert!(flexstueck(lage(0.0, 0.0, 0.0), lage(0.4, 0.0, 90.0)).is_none());
}

#[test]
fn ein_ende_hinter_dem_anderen_bekommt_kein_stueck() {
    // Das andere Ende liegt genau hinter diesem. Ein Bogen dorthin müsste sich
    // einmal ganz herumbiegen — dasselbe, was `EBV-PLAN-0007` schon beim
    // Ansetzen abweist. Und er käme dabei nicht einmal an: ein Bogen, der um
    // volle 360 Grad dreht, endet an seinem Anfang.
    assert!(flexstueck(lage(0.0, 0.0, 0.0), lage(-200.0, 0.0, 180.0)).is_none());
    // Auch knapp davor, wo die Rechnung noch ginge und das Ergebnis nur noch
    // aus Rundungsfehlern bestünde.
    assert!(flexstueck(lage(0.0, 0.0, 0.0), lage(-200.0, 0.7, 180.2)).is_none());
}
