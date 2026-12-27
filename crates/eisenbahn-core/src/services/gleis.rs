//! Die Geometrie der Gleisführung (#442).
//!
//! Der Teil der Anlagenplanung, der **reine Rechnung** ist: keine Datenbank,
//! kein Fenster, keine Zeichenfläche. Wo ein Stück endet, wenn es hier anfängt;
//! welche Enden aufeinanderliegen; wo das Gleis aufhört; wie viel insgesamt
//! liegt.
//!
//! # Warum das ein eigenes Modul ist
//!
//! Weil es der einzige Teil ist, den ein Test wirklich prüfen kann. Ein Kreis
//! aus zwölf 30°-Bögen schließt sich, oder er schließt sich nicht — dazwischen
//! gibt es nichts zu diskutieren. Alles andere an einer Zeichenfläche ist
//! Augenschein.
//!
//! # Die Leitidee: gesteckt, nicht gezeichnet
//!
//! Der Nutzer zeichnet nicht frei. Er **setzt an**: er wählt ein offenes Ende
//! und sagt „hier ein Bogen R2, 30° nach links". Wo das Stück dann liegt,
//! rechnet dieses Modul.
//!
//! Das ist die Vereinfachung, die alles trägt — sie ist verständlich, weil sie
//! die Handlung am Teppich abbildet; sie ist exakt, weil die Lage aus der
//! Rechnung folgt und nicht aus der Mausgenauigkeit; und sie ist ohne Maus
//! bedienbar, weil „Ende wählen, Bauform wählen, ansetzen" von vornherein
//! tastaturförmig ist.
//!
//! # Einheiten
//!
//! **Millimeter und Grad.** Millimeter, weil die Hersteller so beschriften;
//! Grad, weil der Nutzer so denkt. Bogenmaß bleibt im Inneren der Rechnung und
//! kommt nie an die Oberfläche.
//!
//! Ein **positiver** Winkel biegt nach links, ein negativer nach rechts — wie
//! im mathematischen Sinn und wie auf jeder Herstellerpackung, auf der „links"
//! und „rechts" steht.

use serde::{Deserialize, Serialize};

/// Wie weit zwei Enden auseinanderliegen dürfen und trotzdem zusammengehören.
///
/// Zwölf Bögen zu 30° ergeben rechnerisch einen geschlossenen Kreis; in
/// Fließkomma verfehlen sie ihn um Bruchteile eines Millimeters. Ohne Toleranz
/// meldete die Anwendung „der Kreis schließt sich nicht" und hätte recht — auf
/// eine Weise, die niemandem hilft.
///
/// Ein Millimeter ist großzügiger als jedes Gleisbett und enger als jeder
/// echte Fehler.
pub const TOLERANZ_MM: f64 = 1.0;

/// Und wie weit ihre Richtungen auseinanderliegen dürfen. Aus demselben Grund.
pub const TOLERANZ_GRAD: f64 = 1.0;

/// Wo ein Gleis liegt und wohin es zeigt.
///
/// Der Ursprung liegt links oben, `x` wächst nach rechts, `y` nach oben — die
/// Rechnung denkt in Mathematik, nicht in Bildschirmkoordinaten. Die
/// Zeichenfläche dreht `y` einmal um, an genau einer Stelle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lage {
    pub x_mm: f64,
    pub y_mm: f64,
    /// Fahrtrichtung in Grad, 0 zeigt nach rechts.
    pub richtung_grad: f64,
}

impl Lage {
    /// Der Ursprung, nach rechts zeigend.
    #[must_use]
    pub fn ursprung() -> Self {
        Self {
            x_mm: 0.0,
            y_mm: 0.0,
            richtung_grad: 0.0,
        }
    }

    /// Dieselbe Stelle, um 180° gedreht — das andere Ende eines Stücks.
    #[must_use]
    pub fn umgekehrt(self) -> Self {
        Self {
            richtung_grad: (self.richtung_grad + 180.0).rem_euclid(360.0),
            ..self
        }
    }

    /// Ob zwei Lagen am selben **Ort** liegen.
    #[must_use]
    pub fn selbe_stelle(self, andere: Self) -> bool {
        (self.x_mm - andere.x_mm).abs() < TOLERANZ_MM
            && (self.y_mm - andere.y_mm).abs() < TOLERANZ_MM
    }

    /// Ob zwei Enden wirklich **aneinanderstoßen**.
    ///
    /// Ort **und** Richtung (#464). Der Ort allein genügt nicht: zwei
    /// deckungsgleich übereinandergelegte Geraden lägen mit Anfang auf Anfang
    /// und Ende auf Ende — und ein Plan aus zweien meldete sich als
    /// geschlossen. „Der Kreis schließt sich" wäre dann eine Falschaussage in
    /// genau der Auskunft, die die Ansicht als wichtigste ausweist.
    ///
    /// Beide Enden werden nach außen zeigend geführt (siehe `alle_enden`); an
    /// einer echten Verbindung zeigen sie deshalb **voneinander weg**, also um
    /// 180° versetzt.
    #[must_use]
    pub fn stoesst_an(self, andere: Self) -> bool {
        if !self.selbe_stelle(andere) {
            return false;
        }
        let versatz = (self.richtung_grad - andere.richtung_grad).rem_euclid(360.0);
        (versatz - 180.0).abs() < TOLERANZ_GRAD
    }

    /// Ob zwei Lagen dieselbe sind — Ort **und** Richtung (#496).
    ///
    /// Das Gegenstück zu [`Self::stoesst_an`]: dort zeigen zwei Enden
    /// voneinander weg, hier liegen zwei Lagen deckungsgleich übereinander.
    ///
    /// Gebraucht wird das beim Umbauen: Ob eine neue Bauform ein belegtes Ende
    /// überhaupt bewegt, entscheidet darüber, ob der Anhang mitgeführt werden
    /// muss. Ein Umbau, der nur den Datensatz wechselt, rührt kein Ende an —
    /// dafür eine Rückfrage zu stellen wäre eine Warnung, die man wegklickt.
    #[must_use]
    pub fn deckt_sich(self, andere: Self) -> bool {
        if !self.selbe_stelle(andere) {
            return false;
        }
        let versatz = (self.richtung_grad - andere.richtung_grad).rem_euclid(360.0);
        versatz < TOLERANZ_GRAD || (360.0 - versatz) < TOLERANZ_GRAD
    }
}

/// Eine starre Bewegung: dieselbe Zeichnung an einer anderen Stelle (#496).
///
/// # Warum starr und nicht neu gerechnet
///
/// Eine Kette neu zu rechnen hieße, sie Stück für Stück wieder aneinanderzu-
/// setzen — und dabei jeden Rundungsfehler ein zweites Mal einzusammeln. Ein
/// Kreis aus zwölf Bögen, der sich gerade noch schloss, schlösse sich danach
/// vielleicht nicht mehr. Eine starre Bewegung dreht und schiebt, was da ist:
/// die Stücke liegen danach untereinander **genau** so wie vorher.
///
/// Sie ist durch zwei Lagen bestimmt — wo das geführte Stück lag und wo es
/// hinsoll. Alles andere folgt.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Bewegung {
    pub von: Lage,
    pub nach: Lage,
}

impl Bewegung {
    /// Wohin diese Bewegung eine Lage bringt.
    #[must_use]
    pub fn auf(self, lage: Lage) -> Lage {
        let drehung = self.nach.richtung_grad - self.von.richtung_grad;
        let (sin, cos) = drehung.to_radians().sin_cos();
        let dx = lage.x_mm - self.von.x_mm;
        let dy = lage.y_mm - self.von.y_mm;
        Lage {
            x_mm: self.nach.x_mm + dx * cos - dy * sin,
            y_mm: self.nach.y_mm + dx * sin + dy * cos,
            richtung_grad: (lage.richtung_grad + drehung).rem_euclid(360.0),
        }
    }

    /// Ob diese Bewegung überhaupt eine ist.
    #[must_use]
    pub fn bewegt(self) -> bool {
        !self.von.deckt_sich(self.nach)
    }
}

/// Was für ein Gleisstück das ist.
///
/// Since 1.6.0 the planner knows the curved, the three-way and the double slip
/// turnout as well, and a crossing has its second track. Every shape is made of
/// straights and arcs ([`linien`]); nothing else needs to know its geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Bauform {
    Gerade {
        laenge_mm: f64,
    },
    /// Positiver Winkel biegt nach links, negativer nach rechts.
    Bogen {
        radius_mm: f64,
        winkel_grad: f64,
    },
    /// Stammgleis gerade, Abzweig als Bogen.
    Weiche {
        laenge_mm: f64,
        radius_mm: f64,
        winkel_grad: f64,
    },
    /// Zwei Gleise, die sich kreuzen — gerade durch, kein Abzweig.
    ///
    /// Without an angle only the straight track is known. That is what plans
    /// drawn before 1.6.0 contain, and they keep their two ends.
    Kreuzung {
        laenge_mm: f64,
        #[serde(default)]
        winkel_grad: f64,
    },
    /// A crossing that can also be switched. The same ends as a crossing.
    Kreuzungsweiche {
        laenge_mm: f64,
        winkel_grad: f64,
    },
    /// Straight on, or by the same arc to the left or to the right.
    Dreiwegweiche {
        laenge_mm: f64,
        radius_mm: f64,
        winkel_grad: f64,
    },
    /// Two equal arcs. The second one starts `laenge_mm` further along and so
    /// leads into the parallel curve.
    Bogenweiche {
        laenge_mm: f64,
        radius_mm: f64,
        winkel_grad: f64,
    },
    /// Hier hört es auf, und das ist so gewollt.
    Prellbock,
    /// Ein Stück, dessen Maße der Nutzer selbst bestimmt.
    ///
    /// Flexgleis lässt sich biegen; wer es verlegt hat, weiß hinterher, wie
    /// lang und wie stark gekrümmt. Rechnerisch ist es ein Bogen mit frei
    /// gewähltem Radius — und mit Radius null eine Gerade.
    Flex {
        laenge_mm: f64,
        radius_mm: f64,
    },
}

impl Bauform {
    /// Wie viel Gleis dieses Stück bringt, in Millimetern.
    ///
    /// Bei einem Bogen die **Bogenlänge** und nicht die Sehne: wer 12 m Gleis
    /// gekauft hat, hat 12 m Gleis, egal wie es liegt.
    #[must_use]
    pub fn laenge_mm(&self) -> f64 {
        linien(Lage::ursprung(), self)
            .iter()
            .map(|linie| linie.laenge_mm)
            .sum()
    }

    /// The way through the piece from its start to its end 1.
    ///
    /// A gradient is spread over this length, not over the branch as well.
    #[must_use]
    pub fn stammlaenge_mm(&self) -> f64 {
        linien(Lage::ursprung(), self)
            .first()
            .map_or(0.0, |linie| linie.laenge_mm)
    }

    /// Name, length, radius and angle — how a piece is written down, in the
    /// database as in a plan file.
    #[must_use]
    pub fn teile(&self) -> (&'static str, Option<f64>, Option<f64>, Option<f64>) {
        match *self {
            Self::Gerade { laenge_mm } => ("gerade", Some(laenge_mm), None, None),
            Self::Bogen {
                radius_mm,
                winkel_grad,
            } => ("bogen", None, Some(radius_mm), Some(winkel_grad)),
            Self::Weiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            } => (
                "weiche",
                Some(laenge_mm),
                Some(radius_mm),
                Some(winkel_grad),
            ),
            Self::Kreuzung {
                laenge_mm,
                winkel_grad,
            } => (
                "kreuzung",
                Some(laenge_mm),
                None,
                (winkel_grad != 0.0).then_some(winkel_grad),
            ),
            Self::Kreuzungsweiche {
                laenge_mm,
                winkel_grad,
            } => ("kreuzungsweiche", Some(laenge_mm), None, Some(winkel_grad)),
            Self::Dreiwegweiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            } => (
                "dreiwegweiche",
                Some(laenge_mm),
                Some(radius_mm),
                Some(winkel_grad),
            ),
            Self::Bogenweiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            } => (
                "bogenweiche",
                Some(laenge_mm),
                Some(radius_mm),
                Some(winkel_grad),
            ),
            Self::Prellbock => ("prellbock", None, None, None),
            Self::Flex {
                laenge_mm,
                radius_mm,
            } => ("flex", Some(laenge_mm), Some(radius_mm), None),
        }
    }

    /// The way back from [`Self::teile`], or `None` for a name nobody knows.
    #[must_use]
    pub fn bekannt_aus_teilen(
        name: &str,
        laenge: Option<f64>,
        radius: Option<f64>,
        winkel: Option<f64>,
    ) -> Option<Self> {
        let laenge_mm = laenge.unwrap_or_default();
        let radius_mm = radius.unwrap_or_default();
        let winkel_grad = winkel.unwrap_or_default();
        Some(match name {
            "gerade" => Self::Gerade { laenge_mm },
            "bogen" => Self::Bogen {
                radius_mm,
                winkel_grad,
            },
            "weiche" => Self::Weiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            },
            "kreuzung" => Self::Kreuzung {
                laenge_mm,
                winkel_grad,
            },
            "kreuzungsweiche" => Self::Kreuzungsweiche {
                laenge_mm,
                winkel_grad,
            },
            "dreiwegweiche" => Self::Dreiwegweiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            },
            "bogenweiche" => Self::Bogenweiche {
                laenge_mm,
                radius_mm,
                winkel_grad,
            },
            "prellbock" => Self::Prellbock,
            "flex" => Self::Flex {
                laenge_mm,
                radius_mm,
            },
            _ => return None,
        })
    }

    /// As [`Self::bekannt_aus_teilen`], with a straight for an unknown name.
    ///
    /// Ein Plan, der sich wegen einer einzigen unerwarteten Zeile nicht mehr
    /// öffnen lässt, ist der schlechtere Tausch.
    #[must_use]
    pub fn aus_teilen(
        name: &str,
        laenge: Option<f64>,
        radius: Option<f64>,
        winkel: Option<f64>,
    ) -> Self {
        Self::bekannt_aus_teilen(name, laenge, radius, winkel).unwrap_or(Self::Gerade {
            laenge_mm: laenge.unwrap_or_default(),
        })
    }

    /// Ob dieses Stück ein Ende schließt, statt es offen zu lassen.
    #[must_use]
    pub fn schliesst_ab(&self) -> bool {
        matches!(self, Self::Prellbock)
    }
}

/// One straight or one arc of a piece: what a drawing needs, and nothing more.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Linie {
    pub anfang: Lage,
    pub laenge_mm: f64,
    /// 0 for a straight.
    pub radius_mm: f64,
    /// Positive to the left, 0 for a straight.
    pub winkel_grad: f64,
}

impl Linie {
    fn gerade(anfang: Lage, laenge_mm: f64) -> Self {
        Self {
            anfang,
            laenge_mm: laenge_mm.max(0.0),
            radius_mm: 0.0,
            winkel_grad: 0.0,
        }
    }

    fn bogen(anfang: Lage, radius_mm: f64, winkel_grad: f64) -> Self {
        if radius_mm <= 0.0 || !radius_mm.is_finite() || !winkel_grad.is_finite() {
            return Self::gerade(anfang, 0.0);
        }
        Self {
            anfang,
            laenge_mm: radius_mm * winkel_grad.abs().to_radians(),
            radius_mm,
            winkel_grad,
        }
    }

    /// The pose after a share of the line, 0 at the start and 1 at the end.
    #[must_use]
    pub fn bei(&self, anteil: f64) -> Lage {
        if self.radius_mm > 0.0 {
            bogen(self.anfang, self.radius_mm, self.winkel_grad * anteil)
        } else {
            gerade(self.anfang, self.laenge_mm * anteil)
        }
    }

    /// Points along the line, close enough to stand in for the curve.
    #[must_use]
    pub fn punkte(&self) -> Vec<Lage> {
        let schritte = if self.radius_mm > 0.0 {
            // At most three degrees and 40 mm each: the chord then stays within
            // a tenth of a millimetre of any curve that exists as a model.
            let nach_winkel = (self.winkel_grad.abs() / 3.0).ceil();
            let nach_laenge = (self.laenge_mm / 40.0).ceil();
            nach_winkel.max(nach_laenge).clamp(1.0, 360.0) as usize
        } else {
            1
        };
        (0..=schritte)
            .map(|schritt| self.bei(schritt as f64 / schritte as f64))
            .collect()
    }
}

/// What a piece is made of. The first line leads to end 1.
#[must_use]
pub fn linien(anfang: Lage, bauform: &Bauform) -> Vec<Linie> {
    match *bauform {
        Bauform::Gerade { laenge_mm } => vec![Linie::gerade(anfang, laenge_mm)],
        Bauform::Bogen {
            radius_mm,
            winkel_grad,
        } => vec![Linie::bogen(anfang, radius_mm, winkel_grad)],
        Bauform::Weiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        } => vec![
            Linie::gerade(anfang, laenge_mm),
            Linie::bogen(anfang, radius_mm, winkel_grad),
        ],
        Bauform::Kreuzung {
            laenge_mm,
            winkel_grad,
        }
        | Bauform::Kreuzungsweiche {
            laenge_mm,
            winkel_grad,
        } => {
            let mut raus = vec![Linie::gerade(anfang, laenge_mm)];
            if winkel_grad != 0.0 && winkel_grad.is_finite() {
                let mitte = gerade(anfang, laenge_mm / 2.0);
                let zurueck = Lage {
                    richtung_grad: (anfang.richtung_grad + winkel_grad + 180.0).rem_euclid(360.0),
                    ..mitte
                };
                raus.push(Linie::gerade(
                    gerade(zurueck, laenge_mm / 2.0).umgekehrt(),
                    laenge_mm,
                ));
            }
            raus
        }
        Bauform::Dreiwegweiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        } => vec![
            Linie::gerade(anfang, laenge_mm),
            Linie::bogen(anfang, radius_mm, winkel_grad),
            Linie::bogen(anfang, radius_mm, -winkel_grad),
        ],
        Bauform::Bogenweiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        } => vec![
            Linie::bogen(anfang, radius_mm, winkel_grad),
            Linie::gerade(anfang, laenge_mm),
            Linie::bogen(gerade(anfang, laenge_mm), radius_mm, winkel_grad),
        ],
        Bauform::Flex {
            laenge_mm,
            radius_mm,
        } => {
            if radius_mm <= 0.0 {
                vec![Linie::gerade(anfang, laenge_mm)]
            } else {
                // Aus Länge und Radius folgt der Winkel: φ = s / r.
                vec![Linie::bogen(
                    anfang,
                    radius_mm,
                    (laenge_mm.max(0.0) / radius_mm).to_degrees(),
                )]
            }
        }
        Bauform::Prellbock => Vec::new(),
    }
}

/// Der Kasten um ein Stück oder um einen ganzen Plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ausdehnung {
    pub links: f64,
    pub rechts: f64,
    pub unten: f64,
    pub oben: f64,
}

impl Ausdehnung {
    /// Ein Kasten, der noch nichts enthält.
    #[must_use]
    pub fn leer() -> Self {
        Self {
            links: f64::INFINITY,
            rechts: f64::NEG_INFINITY,
            unten: f64::INFINITY,
            oben: f64::NEG_INFINITY,
        }
    }

    /// Nimmt einen Punkt auf.
    pub fn dazu(&mut self, x_mm: f64, y_mm: f64) {
        if !x_mm.is_finite() || !y_mm.is_finite() {
            return;
        }
        self.links = self.links.min(x_mm);
        self.rechts = self.rechts.max(x_mm);
        self.unten = self.unten.min(y_mm);
        self.oben = self.oben.max(y_mm);
    }

    /// Nimmt einen anderen Kasten auf.
    pub fn vereinen(&mut self, andere: Self) {
        if andere.ist_leer() {
            return;
        }
        self.dazu(andere.links, andere.unten);
        self.dazu(andere.rechts, andere.oben);
    }

    #[must_use]
    pub fn ist_leer(self) -> bool {
        self.links > self.rechts || self.unten > self.oben
    }

    #[must_use]
    pub fn breite_mm(self) -> f64 {
        if self.ist_leer() {
            0.0
        } else {
            self.rechts - self.links
        }
    }
}

/// How far two ends may differ in height and still count as joined, in mm.
///
/// Generous on purpose: a step of a few millimetres is a mistake to point out,
/// not a missing connection. The turns of a helix lie above each other by far
/// more, and those must not count as joined.
pub const HOEHENTOLERANZ_MM: f64 = 20.0;

/// How high a piece lies at its start and at its other ends, in millimetres
/// above the base plate.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Hoehe {
    pub anfang_mm: f64,
    pub ende_mm: f64,
}

impl Hoehe {
    #[must_use]
    pub fn eben(hoehe_mm: f64) -> Self {
        Self {
            anfang_mm: hoehe_mm,
            ende_mm: hoehe_mm,
        }
    }

    #[must_use]
    pub fn angehoben(self, um_mm: f64) -> Self {
        Self {
            anfang_mm: self.anfang_mm + um_mm,
            ende_mm: self.ende_mm + um_mm,
        }
    }
}

/// Ein Stück an der Stelle, an der es liegt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub id: i64,
    pub lage: Lage,
    pub bauform: Bauform,
    #[serde(default)]
    pub hoehe: Hoehe,
}

/// Ein Ende eines Segments: welches Stück, welches seiner Enden, und wo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ende {
    pub segment_id: i64,
    /// Welches Ende: 0 der Anfang, 1 das Ende, 2 der Abzweig einer Weiche, 3
    /// the second branch, or where the crossing track comes in.
    pub nummer: u8,
    pub lage: Lage,
    pub hoehe_mm: f64,
}

impl Ende {
    /// Ob zwei Enden wirklich verbunden sind — place, direction and height.
    #[must_use]
    pub fn stoesst_an(&self, anderes: &Self) -> bool {
        self.lage.stoesst_an(anderes.lage)
            && (self.hoehe_mm - anderes.hoehe_mm).abs() < HOEHENTOLERANZ_MM
    }
}

/// Wo das Stück aufhört, wenn es hier anfängt.
///
/// The end the track runs on from: straight through a turnout, along the inner
/// arc of a curved one. A buffer stop ends where it starts.
#[must_use]
pub fn ende(anfang: Lage, bauform: &Bauform) -> Lage {
    linien(anfang, bauform)
        .first()
        .map_or(anfang, |linie| linie.bei(1.0))
}

/// Every end of a piece with its number, pointing outwards.
#[must_use]
pub fn enden_von(anfang: Lage, bauform: &Bauform) -> Vec<(u8, Lage)> {
    let mut raus = vec![(0, anfang.umgekehrt())];
    if bauform.schliesst_ab() {
        return raus;
    }
    let linien = linien(anfang, bauform);
    let bis = |nummer: usize| linien.get(nummer).map(|linie| linie.bei(1.0));

    raus.extend(bis(0).map(|lage| (1, lage)));
    match bauform {
        Bauform::Weiche { .. } => raus.extend(bis(1).map(|lage| (2, lage))),
        Bauform::Dreiwegweiche { .. } => {
            raus.extend(bis(1).map(|lage| (2, lage)));
            raus.extend(bis(2).map(|lage| (3, lage)));
        }
        Bauform::Bogenweiche { .. } => raus.extend(bis(2).map(|lage| (2, lage))),
        Bauform::Kreuzung { .. } | Bauform::Kreuzungsweiche { .. } => {
            raus.extend(bis(1).map(|lage| (2, lage)));
            raus.extend(linien.get(1).map(|linie| (3, linie.anfang.umgekehrt())));
        }
        _ => {}
    }
    raus
}

/// One particular end of a piece, if it has it.
#[must_use]
pub fn endlage(anfang: Lage, bauform: &Bauform, nummer: u8) -> Option<Lage> {
    enden_von(anfang, bauform)
        .into_iter()
        .find(|(welches, _)| *welches == nummer)
        .map(|(_, lage)| lage)
}

/// Das zweite Ende einer Weiche — sonst nichts.
#[must_use]
pub fn abzweig(anfang: Lage, bauform: &Bauform) -> Option<Lage> {
    endlage(anfang, bauform, 2)
}

fn gerade(anfang: Lage, laenge_mm: f64) -> Lage {
    // Eine negative Länge ist eine Fehleingabe und kein Rückwärtsgang. Sie zu
    // fahren hieße, ein Stück dorthin zu legen, wo schon eines liegt.
    let laenge = laenge_mm.max(0.0);
    let bogen = anfang.richtung_grad.to_radians();
    Lage {
        x_mm: anfang.x_mm + laenge * bogen.cos(),
        y_mm: anfang.y_mm + laenge * bogen.sin(),
        richtung_grad: anfang.richtung_grad,
    }
}

/// Ein Kreisbogen, tangential am Anfang.
///
/// Der Mittelpunkt liegt senkrecht zur Fahrtrichtung, auf der Seite, in die
/// gebogen wird. Von dort ist das Ende eine Drehung um den Winkel.
fn bogen(anfang: Lage, radius_mm: f64, winkel_grad: f64) -> Lage {
    // Ein Radius von null wäre eine Division durch null und schriebe `NaN` in
    // die Zeichnung — was sie unlesbar machte, ohne einen Fehler zu melden.
    // Das Stück bleibt dann, wo es ist.
    if radius_mm <= 0.0 || !radius_mm.is_finite() || !winkel_grad.is_finite() {
        return anfang;
    }

    let richtung = anfang.richtung_grad.to_radians();
    let winkel = winkel_grad.to_radians();
    // Vorzeichen: positiv biegt nach links, der Mittelpunkt liegt links.
    let seite = if winkel_grad >= 0.0 { 1.0 } else { -1.0 };

    let mx = anfang.x_mm - seite * radius_mm * richtung.sin();
    let my = anfang.y_mm + seite * radius_mm * richtung.cos();

    // Der Anfangspunkt, um den Mittelpunkt gedreht.
    let (dx, dy) = (anfang.x_mm - mx, anfang.y_mm - my);
    let (sin, cos) = (winkel.sin(), winkel.cos());

    Lage {
        x_mm: mx + dx * cos - dy * sin,
        y_mm: my + dx * sin + dy * cos,
        richtung_grad: (anfang.richtung_grad + winkel_grad).rem_euclid(360.0),
    }
}

/// Der Kasten um ein Stück — für „alles einpassen".
///
/// # Warum nicht nur Anfang und Ende
///
/// Das ist der Fehler, den man bei einer Zeichenfläche einmal macht. Ein
/// Viertelkreis wölbt sich über die Verbindungslinie hinaus; wer den Kasten aus
/// den Endpunkten rechnet, lässt den Scheitel hinter dem Rand verschwinden.
/// Abgetastet wird deshalb in Schritten.
#[must_use]
pub fn ausdehnung(anfang: Lage, bauform: &Bauform) -> Ausdehnung {
    let mut kasten = Ausdehnung::leer();
    kasten.dazu(anfang.x_mm, anfang.y_mm);
    for linie in linien(anfang, bauform) {
        for punkt in linie.punkte() {
            kasten.dazu(punkt.x_mm, punkt.y_mm);
        }
    }
    kasten
}

/// Der Kasten um einen ganzen Plan.
#[must_use]
pub fn ausdehnung_aller(segmente: &[Segment]) -> Ausdehnung {
    let mut kasten = Ausdehnung::leer();
    for stueck in segmente {
        kasten.vereinen(ausdehnung(stueck.lage, &stueck.bauform));
    }
    kasten
}

/// The ends of one piece in place, with their heights.
#[must_use]
pub fn enden(stueck: &Segment) -> Vec<Ende> {
    enden_von(stueck.lage, &stueck.bauform)
        .into_iter()
        .map(|(nummer, lage)| Ende {
            segment_id: stueck.id,
            nummer,
            lage,
            // Where a track comes in, it lies at the starting height.
            hoehe_mm: match (nummer, &stueck.bauform) {
                (0, _) | (3, Bauform::Kreuzung { .. } | Bauform::Kreuzungsweiche { .. }) => {
                    stueck.hoehe.anfang_mm
                }
                _ => stueck.hoehe.ende_mm,
            },
        })
        .collect()
}

/// Jedes Ende jedes Segments.
fn alle_enden(segmente: &[Segment]) -> Vec<Ende> {
    segmente.iter().flat_map(enden).collect()
}

/// Which ends lie close to which, without comparing each with every other.
///
/// A plan of two thousand pieces has more than four thousand ends. Comparing
/// all pairs takes longer than drawing them.
fn verbundene(enden: &[Ende]) -> Vec<(usize, usize)> {
    // Wider than the tolerance, so that a partner is never more than one
    // cell away.
    const ZELLE_MM: f64 = 4.0 * TOLERANZ_MM;
    let zelle = |lage: Lage| {
        (
            (lage.x_mm / ZELLE_MM).floor() as i64,
            (lage.y_mm / ZELLE_MM).floor() as i64,
        )
    };

    let mut gitter: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::with_capacity(enden.len());
    let mut raus = Vec::new();
    for (nummer, ende) in enden.iter().enumerate() {
        let (spalte, zeile) = zelle(ende.lage);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let nachbarn = gitter.get(&(spalte.saturating_add(dx), zeile.saturating_add(dy)));
                for &anderer in nachbarn.into_iter().flatten() {
                    let passt = enden.get(anderer).is_some_and(|zweites| {
                        zweites.segment_id != ende.segment_id && zweites.stoesst_an(ende)
                    });
                    if passt {
                        raus.push((anderer, nummer));
                    }
                }
            }
        }
        gitter.entry((spalte, zeile)).or_default().push(nummer);
    }
    raus.sort_unstable();
    raus
}

/// Welche Endnummern es an **diesem** Segment gibt.
///
/// Für die Unterscheidung „belegt" von „gibt es nicht" (#492): Beides führt
/// dazu, dass ein Ende nicht in `offene_enden` steht, und beides verlangt eine
/// andere Antwort an den Nutzer. Ein Prellbock hat nur die 0, eine Weiche hat
/// 0, 1 und 2.
#[must_use]
pub fn alle_enden_von(segmente: &[Segment], segment_id: i64) -> Vec<u8> {
    alle_enden(segmente)
        .into_iter()
        .filter(|ende| ende.segment_id == segment_id)
        .map(|ende| ende.nummer)
        .collect()
}

/// Welche Enden aufeinanderliegen.
///
/// Jedes Paar genau einmal, und nie ein Segment mit sich selbst: ein Stück, das
/// an sich selbst anschlösse, wäre ein Kreis aus einem Bogen — den gibt es
/// nicht, und die Prüfung darauf kostet nichts.
#[must_use]
pub fn anschluesse(segmente: &[Segment]) -> Vec<(Ende, Ende)> {
    let enden = alle_enden(segmente);
    verbundene(&enden)
        .into_iter()
        .filter_map(|(eins, zwei)| Some((*enden.get(eins)?, *enden.get(zwei)?)))
        .collect()
}

/// Wo das Gleis aufhört — die wichtigste Auskunft der ganzen Ansicht.
///
/// Ein Ende ist offen, wenn an seiner Stelle kein anderes liegt. Ein Prellbock
/// zählt nicht als offenes Ende: dort hört es auf, und das ist so gewollt.
/// Sonst hätte jede Abstellgruppe eine Warnung an jedem Stumpf.
#[must_use]
pub fn offene_enden(segmente: &[Segment]) -> Vec<Ende> {
    let enden = alle_enden(segmente);
    let belegt: std::collections::HashSet<usize> = verbundene(&enden)
        .into_iter()
        .flat_map(|(eins, zwei)| [eins, zwei])
        .collect();

    enden
        .into_iter()
        .enumerate()
        .filter(|(nummer, _)| !belegt.contains(nummer))
        .map(|(_, ende)| ende)
        .collect()
}

/// Was an einem Gleisstück hängt (#496).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Anhang {
    /// Die Stücke, die mitgehen — ohne das geführte selbst, aufsteigend.
    pub segmente: Vec<i64>,
    /// Ob das geführte Stück in einem geschlossenen Kreis liegt.
    ///
    /// Dann hängt sein eigener vorderer Nachbar mit im Anhang: Es ließe sich
    /// nicht verschieben, ohne zugleich an seinem alten Platz zu bleiben.
    pub im_kreis: bool,
}

/// Was an einem Gleisstück hängt, von seinem **Ende 0** aus gesehen (#496).
///
/// # Wo die Kette getrennt wird
///
/// An Ende 0, dem Anfang des Stücks. Das ist keine Willkür, sondern die Naht,
/// an der die Zeichnung entstanden ist: [`super::plan::PlanService::ansetzen`]
/// legt jedes neue Stück mit **seinem** Anfang an das gewählte Ende des
/// vorhandenen. Jedes Stück außer dem allerersten hängt deshalb mit Ende 0 an
/// seinem Vorgänger — und wer es verschiebt, löst genau diese Naht.
///
/// Was danach noch mit ihm zusammenhängt, geht mit: der Rest der Kette, jeder
/// Abzweig, jede Abstellgruppe.
///
/// # Der Kreis
///
/// Führt der Anhang zum vorderen Nachbarn zurück, liegt das Stück in einem
/// geschlossenen Kreis. `im_kreis` sagt das, statt es zu verschweigen — ein
/// solches Stück lässt sich nicht verschieben, ohne den Kreis aufzutrennen.
#[must_use]
pub fn anhang(segmente: &[Segment], segment_id: i64) -> Anhang {
    let paare = anschluesse(segmente);

    // Womit das Stück an seinem Anfang verbunden ist — die Naht, die gelöst
    // wird.
    let mut wurzel: Vec<i64> = Vec::new();
    for (eins, zwei) in &paare {
        if eins.segment_id == segment_id && eins.nummer == 0 {
            wurzel.push(zwei.segment_id);
        }
        if zwei.segment_id == segment_id && zwei.nummer == 0 {
            wurzel.push(eins.segment_id);
        }
    }

    let mut gefunden: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    let mut offen = vec![segment_id];
    gefunden.insert(segment_id);
    while let Some(jetzt) = offen.pop() {
        for (eins, zwei) in &paare {
            // Vom geführten Stück aus wird die Naht an Ende 0 nicht überquert.
            let naechstes =
                if eins.segment_id == jetzt && !(jetzt == segment_id && eins.nummer == 0) {
                    zwei.segment_id
                } else if zwei.segment_id == jetzt && !(jetzt == segment_id && zwei.nummer == 0) {
                    eins.segment_id
                } else {
                    continue;
                };
            if gefunden.insert(naechstes) {
                offen.push(naechstes);
            }
        }
    }

    let im_kreis = wurzel.iter().any(|id| gefunden.contains(id));
    gefunden.remove(&segment_id);
    Anhang {
        segmente: gefunden.into_iter().collect(),
        im_kreis,
    }
}

/// Was an **einem bestimmten Ende** eines Stücks hängt (#496).
///
/// Für das Umbauen: Ändert sich die Bauform, wandert das Stammende anders als
/// der Abzweig einer Weiche. Beide Zweige einzeln zu führen ist der einzige Weg,
/// der die Zeichnung nicht verzieht — eine einzige Bewegung für beide gäbe es
/// nur, wenn sich beide Enden gleich bewegten.
///
/// Das geführte Stück selbst steht nie darin. Steht es doch im Ergebnis eines
/// Rundlaufs, schließt sich der Zweig zu einem Kreis — das meldet
/// [`anhang`] mit `im_kreis`, und hier bleibt es schlicht draußen.
#[must_use]
pub fn zweig(segmente: &[Segment], segment_id: i64, ende_nummer: u8) -> Vec<i64> {
    let paare = anschluesse(segmente);

    let mut gefunden: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    let mut offen: Vec<i64> = Vec::new();
    for (eins, zwei) in &paare {
        if eins.segment_id == segment_id && eins.nummer == ende_nummer {
            offen.push(zwei.segment_id);
        }
        if zwei.segment_id == segment_id && zwei.nummer == ende_nummer {
            offen.push(eins.segment_id);
        }
    }
    gefunden.extend(offen.iter().copied());

    while let Some(jetzt) = offen.pop() {
        for (eins, zwei) in &paare {
            let naechstes = if eins.segment_id == jetzt {
                zwei.segment_id
            } else if zwei.segment_id == jetzt {
                eins.segment_id
            } else {
                continue;
            };
            if naechstes == segment_id {
                continue;
            }
            if gefunden.insert(naechstes) {
                offen.push(naechstes);
            }
        }
    }

    gefunden.into_iter().collect()
}

/// Ein Flexstück, das eine Lücke schließt — und wie genau es passt (#495).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Flexschluss {
    /// Das Stück, das die Lücke schließt.
    pub bauform: Bauform,
    /// Wie weit sein Ende vom anderen Ende bleibt, in Millimetern.
    pub restluecke_mm: f64,
    /// Und wie weit seine Richtung, in Grad.
    pub restwinkel_grad: f64,
}

/// Das Flexstück, das von einem offenen Ende zum anderen führt (#495).
///
/// `von` und `nach` sind zwei Enden, wie [`offene_enden`] sie ausweist: beide
/// zeigen nach **außen**. Das Stück fängt bei `von` an und muss bei `nach`
/// ankommen — und dort so ankommen, dass die beiden aneinanderstoßen.
///
/// # Warum es nicht immer eines gibt
///
/// Ein Bogen ist durch Anfangspunkt, Anfangsrichtung und Endpunkt bereits
/// festgelegt: Radius und Länge folgen daraus, und damit auch die
/// **Endrichtung**. Sie ist keine freie Größe, die sich nachträglich passend
/// machen ließe. Trifft sie das andere Ende nicht, gibt es kein Flexstück
/// zwischen diesen beiden Enden — und ein Stück, das die Lücke „schließt",
/// indem es sich um zehn Grad verbiegt, ist kein Schluss.
///
/// # Warum nur nach links
///
/// [`Bauform::Flex`] rechnet seinen Winkel aus Länge durch Radius, und beide
/// sind positiv; ein Flexstück dreht deshalb immer nach links. Eine Lücke, die
/// von hier aus nach rechts ginge, wird nicht gerechnet — sie ist von der
/// **anderen** Seite her ein Linksbogen, und wer beide Richtungen versucht,
/// findet jedes Stück, das es gibt.
#[must_use]
pub fn flexstueck(von: Lage, nach: Lage) -> Option<Flexschluss> {
    let sehne = (nach.x_mm - von.x_mm).hypot(nach.y_mm - von.y_mm);
    // Unterhalb der Toleranz ist die Richtung der Verbindungslinie nur noch
    // Rauschen, und ein Stück, das kürzer ist als die Toleranz, ist keines.
    // Liegen zwei Enden wirklich aufeinander, sind sie ohnehin verbunden und
    // stehen gar nicht als offen da.
    if !sehne.is_finite() || sehne < TOLERANZ_MM {
        return None;
    }

    // Der Winkel zwischen der Fahrtrichtung und der Verbindungslinie. Er trägt
    // die ganze Rechnung: Ein tangentialer Bogen dreht um **zweimal** diesen
    // Winkel, und sein Radius folgt aus der Sehne.
    let versatz = spanne(
        (nach.y_mm - von.y_mm)
            .atan2(nach.x_mm - von.x_mm)
            .to_degrees()
            - von.richtung_grad,
    );
    if versatz < 0.0 {
        // Nach rechts kann ein Flexstück nicht. Von der anderen Seite her ist
        // dieselbe Lücke ein Linksbogen.
        return None;
    }
    // Ein Bogen kann sich nicht einmal ganz herumbiegen — dieselbe Grenze, die
    // `EBV-PLAN-0007` beim Ansetzen zieht. Hier liegt sie zusätzlich um die
    // Toleranz davor: unmittelbar am vollen Kreis besteht das Ergebnis nur noch
    // aus Rundungsfehlern, weil der Radius über alle Maße wächst.
    if 2.0 * versatz > 360.0 - TOLERANZ_GRAD {
        return None;
    }

    let bauform = if versatz < GERADE_GRAD {
        // Ein Flexgleis ohne Krümmung ist eine Gerade, und die trägt in dieser
        // Bauform den Radius null.
        Bauform::Flex {
            laenge_mm: sehne,
            radius_mm: 0.0,
        }
    } else {
        let radius_mm = sehne / (2.0 * versatz.to_radians().sin());
        let laenge_mm = radius_mm * (2.0 * versatz).to_radians();
        if !radius_mm.is_finite() || !laenge_mm.is_finite() || laenge_mm <= 0.0 {
            return None;
        }
        Bauform::Flex {
            laenge_mm,
            radius_mm,
        }
    };

    // **Nachgemessen, nicht nachgerechnet.** Gelegt wird das Stück mit [`ende`],
    // und das rechnet seinen Winkel aus Länge und Radius zurück. Was hier
    // zugesagt wird, muss deshalb an dem Ergebnis geprüft werden, das nachher
    // wirklich in der Zeichnung steht — und mit demselben Maßstab, nach dem
    // `offene_enden` entscheidet. Sonst meldete der Schluss einen Erfolg, den
    // die Auskunft nicht kennt.
    let liegt = ende(von, &bauform);
    let restluecke_mm = (liegt.x_mm - nach.x_mm).hypot(liegt.y_mm - nach.y_mm);
    let restwinkel_grad = spanne(liegt.richtung_grad - nach.richtung_grad - 180.0).abs();
    if restluecke_mm < TOLERANZ_MM && restwinkel_grad < TOLERANZ_GRAD {
        Some(Flexschluss {
            bauform,
            restluecke_mm,
            restwinkel_grad,
        })
    } else {
        None
    }
}

/// Ab wann ein Bogen als Bogen gerechnet wird und nicht als Gerade.
///
/// Ein Millionstel Grad: Darunter wächst der Radius so weit, dass die Rechnung
/// im Bogen mehr Stellen verliert, als die Gerade an Abweichung brächte. Bei
/// einem Meter Sehne sind ein Millionstel Grad siebzehn Nanometer.
const GERADE_GRAD: f64 = 1e-6;

/// Einen Winkel auf die Spanne von −180 bis 180 Grad bringen.
fn spanne(grad: f64) -> f64 {
    let gedreht = grad.rem_euclid(360.0);
    if gedreht > 180.0 {
        gedreht - 360.0
    } else {
        gedreht
    }
}

/// Wie viel Gleis insgesamt liegt, in Millimetern.
#[must_use]
pub fn gesamtlaenge(segmente: &[Segment]) -> f64 {
    segmente
        .iter()
        .map(|stueck| stueck.bauform.laenge_mm())
        .sum()
}
