//! Track systems and the dimensions of their pieces (#593).
//!
//! The numbers are taken from what the manufacturers publish: product pages,
//! parts lists of printed track plans and the geometry brochure of the system.
//! A piece whose dimensions could not be found there is not in the list — a
//! plan that is wrong by three millimetres is found out with the saw in hand.
//!
//! `tests/gleissysteme.rs` checks the systems against themselves: a turnout and
//! its counter curve have to reach the parallel track, twelve curves have to
//! close a circle.
//!
//! Whoever uses another system enters the dimensions by hand, or keeps them
//! with the records of the collection.

use serde::Serialize;

use super::gleis::{self, Bauform, Lage, Linie};

/// One track system.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Gleissystem {
    /// Never changes: plans refer to it.
    pub kennung: &'static str,
    pub name: &'static str,
    pub hersteller: &'static str,
    pub spurweite: &'static str,
    /// Distance between two parallel tracks.
    pub abstand_mm: f64,
    pub stuecke: &'static [Systemstueck],
    #[serde(skip)]
    pub(crate) vorlage: Vorlagenteile,
}

/// One piece of a system. Curves are written to the left; they can be laid
/// either way round. Turnouts have a side, and an article for each.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Systemstueck {
    pub nummer: &'static str,
    /// What the manufacturer prints on it, for instance `R1` or `G231`.
    pub kurz: &'static str,
    pub bauform: Bauform,
    #[serde(skip)]
    pub spiegelbild: Option<&'static str>,
}

/// The pieces the ready-made figures are built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Vorlagenteile {
    /// Twelve of these make a circle.
    pub bogen: &'static str,
    /// The same for the parallel circle around it.
    pub aussenbogen: &'static str,
    pub gerade: &'static str,
    pub weiche_links: &'static str,
    pub weiche_rechts: &'static str,
    /// Leads from the branch of a turnout into the parallel track.
    pub gegenbogen: &'static str,
    /// As long as a turnout.
    pub statt_weiche: &'static str,
    /// Two of these fill the main track between the turnouts of a loop.
    pub fuellstueck: &'static str,
    pub prellbock: &'static str,
}

impl Systemstueck {
    /// The shape as it is laid: a curve bends to the right if asked to.
    #[must_use]
    pub fn gelegt(&self, rechts: bool) -> Bauform {
        match self.bauform {
            Bauform::Bogen {
                radius_mm,
                winkel_grad,
            } if rechts => Bauform::Bogen {
                radius_mm,
                winkel_grad: -winkel_grad,
            },
            andere => andere,
        }
    }
}

const fn gerade(nummer: &'static str, kurz: &'static str, laenge_mm: f64) -> Systemstueck {
    ohne_seite(nummer, kurz, Bauform::Gerade { laenge_mm })
}

const fn bogen(
    nummer: &'static str,
    kurz: &'static str,
    radius_mm: f64,
    winkel_grad: f64,
) -> Systemstueck {
    ohne_seite(
        nummer,
        kurz,
        Bauform::Bogen {
            radius_mm,
            winkel_grad,
        },
    )
}

const fn ohne_seite(nummer: &'static str, kurz: &'static str, bauform: Bauform) -> Systemstueck {
    Systemstueck {
        nummer,
        kurz,
        bauform,
        spiegelbild: None,
    }
}

/// A turnout; a negative angle makes it a right one.
const fn weiche(
    nummer: &'static str,
    spiegelbild: &'static str,
    kurz: &'static str,
    (laenge_mm, radius_mm, winkel_grad): (f64, f64, f64),
) -> Systemstueck {
    Systemstueck {
        nummer,
        kurz,
        bauform: Bauform::Weiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        },
        spiegelbild: Some(spiegelbild),
    }
}

/// A curved turnout: distance of the second arc, radius, angle.
const fn bogenweiche(
    nummer: &'static str,
    spiegelbild: &'static str,
    kurz: &'static str,
    (laenge_mm, radius_mm, winkel_grad): (f64, f64, f64),
) -> Systemstueck {
    Systemstueck {
        nummer,
        kurz,
        bauform: Bauform::Bogenweiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        },
        spiegelbild: Some(spiegelbild),
    }
}

const fn dreiweg(
    nummer: &'static str,
    kurz: &'static str,
    (laenge_mm, radius_mm, winkel_grad): (f64, f64, f64),
) -> Systemstueck {
    ohne_seite(
        nummer,
        kurz,
        Bauform::Dreiwegweiche {
            laenge_mm,
            radius_mm,
            winkel_grad,
        },
    )
}

const fn kreuzung(
    nummer: &'static str,
    kurz: &'static str,
    laenge_mm: f64,
    winkel_grad: f64,
) -> Systemstueck {
    ohne_seite(
        nummer,
        kurz,
        Bauform::Kreuzung {
            laenge_mm,
            winkel_grad,
        },
    )
}

const fn doppelkreuzung(
    nummer: &'static str,
    kurz: &'static str,
    laenge_mm: f64,
    winkel_grad: f64,
) -> Systemstueck {
    ohne_seite(
        nummer,
        kurz,
        Bauform::Kreuzungsweiche {
            laenge_mm,
            winkel_grad,
        },
    )
}

const fn flexgleis(nummer: &'static str, kurz: &'static str, laenge_mm: f64) -> Systemstueck {
    ohne_seite(
        nummer,
        kurz,
        Bauform::Flex {
            laenge_mm,
            radius_mm: 0.0,
        },
    )
}

const fn prellbock(nummer: &'static str) -> Systemstueck {
    ohne_seite(nummer, "Prellbock", Bauform::Prellbock)
}

const SCHLANK: (f64, f64, f64) = (236.1, 1114.6, 12.1);
const SCHLANK_RECHTS: (f64, f64, f64) = (236.1, 1114.6, -12.1);

const MAERKLIN_C: &[Systemstueck] = &[
    gerade("24360", "360", 360.0),
    gerade("24236", "236", 236.1),
    gerade("24229", "229", 229.3),
    gerade("24188", "188", 188.3),
    gerade("24172", "172", 171.7),
    gerade("24094", "94", 94.2),
    gerade("24077", "77", 77.5),
    gerade("24071", "71", 70.8),
    gerade("24064", "64", 64.3),
    bogen("24130", "R1", 360.0, 30.0),
    bogen("24115", "R1", 360.0, 15.0),
    bogen("24107", "R1", 360.0, 7.5),
    bogen("24230", "R2", 437.5, 30.0),
    bogen("24224", "R2", 437.5, 24.3),
    bogen("24215", "R2", 437.5, 15.0),
    bogen("24207", "R2", 437.5, 7.5),
    bogen("24206", "R2", 437.5, 5.7),
    bogen("24330", "R3", 515.0, 30.0),
    bogen("24315", "R3", 515.0, 15.0),
    bogen("24430", "R4", 579.3, 30.0),
    bogen("24530", "R5", 643.6, 30.0),
    bogen("24912", "R9", 1114.6, 12.1),
    weiche("24611", "24612", "R2", (188.3, 437.5, 24.3)),
    weiche("24612", "24611", "R2", (188.3, 437.5, -24.3)),
    weiche("24711", "24712", "schlank", SCHLANK),
    weiche("24712", "24711", "schlank", SCHLANK_RECHTS),
    bogenweiche("24671", "24672", "R1/R2", (77.5, 360.0, 30.0)),
    bogenweiche("24672", "24671", "R1/R2", (77.5, 360.0, -30.0)),
    dreiweg("24630", "R2", (188.3, 437.5, 24.3)),
    doppelkreuzung("24624", "DKW", 188.3, 24.3),
    doppelkreuzung("24720", "DKW schlank", 236.1, 12.1),
    kreuzung("24640", "K", 188.3, 24.3),
    kreuzung("24740", "K schlank", 236.1, 12.1),
    prellbock("24977"),
];

const TRIX_C: &[Systemstueck] = &[
    gerade("62236", "236", 236.1),
    gerade("62229", "229", 229.3),
    gerade("62188", "188", 188.3),
    gerade("62172", "172", 171.7),
    gerade("62094", "94", 94.2),
    gerade("62077", "77", 77.5),
    gerade("62071", "71", 70.8),
    gerade("62064", "64", 64.3),
    bogen("62130", "R1", 360.0, 30.0),
    bogen("62115", "R1", 360.0, 15.0),
    bogen("62107", "R1", 360.0, 7.5),
    bogen("62230", "R2", 437.5, 30.0),
    bogen("62224", "R2", 437.5, 24.3),
    bogen("62215", "R2", 437.5, 15.0),
    bogen("62207", "R2", 437.5, 7.5),
    bogen("62206", "R2", 437.5, 5.7),
    bogen("62330", "R3", 515.0, 30.0),
    bogen("62315", "R3", 515.0, 15.0),
    bogen("62430", "R4", 579.3, 30.0),
    bogen("62530", "R5", 643.6, 30.0),
    bogen("62912", "R9", 1114.6, 12.1),
    weiche("62611", "62612", "R2", (188.3, 437.5, 24.3)),
    weiche("62612", "62611", "R2", (188.3, 437.5, -24.3)),
    bogenweiche("62671", "62672", "R1/R2", (77.5, 360.0, 30.0)),
    bogenweiche("62672", "62671", "R1/R2", (77.5, 360.0, -30.0)),
    doppelkreuzung("62624", "DKW", 188.3, 24.3),
    doppelkreuzung("62720", "DKW schlank", 236.1, 12.1),
    prellbock("62977"),
];

const MAERKLIN_K: &[Systemstueck] = &[
    gerade("2209", "218", 217.9),
    gerade("2200", "1/1", 180.0),
    gerade("2206", "169", 168.9),
    gerade("2207", "156", 156.0),
    gerade("2201", "1/2", 90.0),
    gerade("2202", "1/4", 45.0),
    gerade("2293", "41", 41.3),
    gerade("2208", "35", 35.1),
    gerade("2203", "1/6", 30.0),
    gerade("2204", "1/8", 22.5),
    bogen("2221", "R1", 360.0, 30.0),
    bogen("2224", "R1", 360.0, 7.5),
    bogen("2231", "R2", 424.6, 30.0),
    bogen("2232", "R2", 424.6, 22.5),
    bogen("2233", "R2", 424.6, 15.0),
    bogen("2234", "R2", 424.6, 7.5),
    bogen("2241", "R4", 553.9, 30.0),
    bogen("2251", "R5", 618.5, 30.0),
    weiche("2262", "2263", "R2", (168.9, 424.6, 22.5)),
    weiche("2263", "2262", "R2", (168.9, 424.6, -22.5)),
    doppelkreuzung("2260", "DKW", 168.9, 22.5),
    flexgleis("2205", "Flex", 900.0),
    prellbock("7391"),
];

const PIKO_A: &[Systemstueck] = &[
    gerade("55200", "G239", 239.07),
    gerade("55201", "G231", 230.93),
    gerade("55202", "G119", 119.54),
    gerade("55203", "G115", 115.46),
    gerade("55204", "G107", 107.32),
    gerade("55205", "G62", 61.88),
    bogen("55211", "R1", 360.0, 30.0),
    bogen("55251", "R1", 360.0, 7.5),
    bogen("55212", "R2", 421.88, 30.0),
    bogen("55252", "R2", 421.88, 7.5),
    bogen("55213", "R3", 483.75, 30.0),
    bogen("55214", "R4", 545.63, 30.0),
    bogen("55219", "R9", 907.97, 15.0),
    weiche("55220", "55221", "WL", (239.07, 907.97, 15.0)),
    weiche("55221", "55220", "WR", (239.07, 907.97, -15.0)),
    bogenweiche("55222", "55223", "BWL", (61.88, 421.88, 30.0)),
    bogenweiche("55223", "55222", "BWR", (61.88, 421.88, -30.0)),
    bogenweiche("55227", "55228", "BWL-R3", (61.88, 483.75, 30.0)),
    bogenweiche("55228", "55227", "BWR-R3", (61.88, 483.75, -30.0)),
    dreiweg("55225", "W3", (239.07, 907.97, 15.0)),
    doppelkreuzung("55224", "DKW", 239.07, 15.0),
    kreuzung("55240", "K15", 239.07, 15.0),
    kreuzung("55241", "K30", 119.54, 30.0),
    flexgleis("55209", "G940", 940.0),
    prellbock("55280"),
];

const MINITRIX: &[Systemstueck] = &[
    gerade("14902", "312", 312.6),
    gerade("14904", "104", 104.2),
    gerade("14905", "76", 76.3),
    gerade("14906", "54", 54.2),
    gerade("14909", "34", 33.6),
    gerade("14908", "28", 27.9),
    gerade("14903", "17", 17.2),
    bogen("14912", "R1", 194.6, 30.0),
    bogen("14914", "R1", 194.6, 24.0),
    bogen("14916", "R1", 194.6, 6.0),
    bogen("14922", "R2", 228.2, 30.0),
    bogen("14910", "R2a", 261.8, 30.0),
    bogen("14911", "R2a", 261.8, 15.0),
    bogen("14920", "R2b", 295.4, 30.0),
    bogen("14921", "R2b", 295.4, 15.0),
    weiche("14951", "14953", "R1", (104.2, 194.6, 24.0)),
    weiche("14953", "14951", "R1", (104.2, 194.6, -24.0)),
    bogenweiche("14956", "14957", "R1/R2", (33.6, 194.6, 30.0)),
    bogenweiche("14957", "14956", "R1/R2", (33.6, 194.6, -30.0)),
    doppelkreuzung("14968", "DKW", 104.2, 30.0),
    kreuzung("14958", "K", 104.2, 30.0),
    prellbock("14991"),
];

/// Every system, in the order in which it is offered.
pub static SYSTEME: &[Gleissystem] = &[
    Gleissystem {
        kennung: "maerklin-c",
        name: "Märklin C-Gleis",
        hersteller: "Märklin",
        spurweite: "H0",
        abstand_mm: 77.5,
        stuecke: MAERKLIN_C,
        vorlage: Vorlagenteile {
            bogen: "24130",
            aussenbogen: "24230",
            gerade: "24188",
            weiche_links: "24611",
            weiche_rechts: "24612",
            gegenbogen: "24224",
            statt_weiche: "24188",
            fuellstueck: "24172",
            prellbock: "24977",
        },
    },
    Gleissystem {
        kennung: "maerklin-k",
        name: "Märklin K-Gleis",
        hersteller: "Märklin",
        spurweite: "H0",
        abstand_mm: 64.6,
        stuecke: MAERKLIN_K,
        vorlage: Vorlagenteile {
            bogen: "2221",
            aussenbogen: "2231",
            gerade: "2200",
            weiche_links: "2262",
            weiche_rechts: "2263",
            gegenbogen: "2232",
            statt_weiche: "2206",
            fuellstueck: "2207",
            prellbock: "7391",
        },
    },
    Gleissystem {
        kennung: "trix-c",
        name: "Trix C-Gleis",
        hersteller: "Trix",
        spurweite: "H0",
        abstand_mm: 77.5,
        stuecke: TRIX_C,
        vorlage: Vorlagenteile {
            bogen: "62130",
            aussenbogen: "62230",
            gerade: "62188",
            weiche_links: "62611",
            weiche_rechts: "62612",
            gegenbogen: "62224",
            statt_weiche: "62188",
            fuellstueck: "62172",
            prellbock: "62977",
        },
    },
    Gleissystem {
        kennung: "piko-a",
        name: "Piko A-Gleis",
        hersteller: "Piko",
        spurweite: "H0",
        abstand_mm: 61.88,
        stuecke: PIKO_A,
        vorlage: Vorlagenteile {
            bogen: "55211",
            aussenbogen: "55212",
            gerade: "55201",
            weiche_links: "55220",
            weiche_rechts: "55221",
            gegenbogen: "55219",
            statt_weiche: "55200",
            fuellstueck: "55201",
            prellbock: "55280",
        },
    },
    Gleissystem {
        kennung: "minitrix",
        name: "Minitrix",
        hersteller: "Minitrix",
        spurweite: "N",
        abstand_mm: 33.6,
        stuecke: MINITRIX,
        vorlage: Vorlagenteile {
            bogen: "14912",
            aussenbogen: "14922",
            gerade: "14904",
            weiche_links: "14951",
            weiche_rechts: "14953",
            gegenbogen: "14914",
            statt_weiche: "14904",
            fuellstueck: "14906",
            prellbock: "14991",
        },
    },
];

/// A system as the interface shows it, with every piece drawn at the origin.
#[derive(Debug, Clone, Serialize)]
pub struct Systemansicht {
    pub kennung: &'static str,
    pub name: &'static str,
    pub hersteller: &'static str,
    pub spurweite: &'static str,
    pub abstand_mm: f64,
    pub stuecke: Vec<Systemstueckansicht>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Systemstueckansicht {
    pub artikel: String,
    pub nummer: &'static str,
    pub kurz: &'static str,
    pub name: String,
    pub bauform: Bauform,
    pub linien: Vec<Linie>,
    pub enden: Vec<(u8, Lage)>,
}

/// The whole library, ready to be drawn.
#[must_use]
pub fn bibliothek() -> Vec<Systemansicht> {
    SYSTEME
        .iter()
        .map(|system| Systemansicht {
            kennung: system.kennung,
            name: system.name,
            hersteller: system.hersteller,
            spurweite: system.spurweite,
            abstand_mm: system.abstand_mm,
            stuecke: system
                .stuecke
                .iter()
                .map(|stueck| Systemstueckansicht {
                    artikel: format!("{}/{}", system.kennung, stueck.nummer),
                    nummer: stueck.nummer,
                    kurz: stueck.kurz,
                    name: super::plan_teile::gleisname(&stueck.bauform),
                    bauform: stueck.bauform,
                    linien: gleis::linien(Lage::ursprung(), &stueck.bauform),
                    enden: gleis::enden_von(Lage::ursprung(), &stueck.bauform),
                })
                .collect(),
        })
        .collect()
}

#[must_use]
pub fn system(kennung: &str) -> Option<&'static Gleissystem> {
    SYSTEME.iter().find(|system| system.kennung == kennung)
}

/// The system and the piece a full name like `maerklin-c/24130` stands for.
#[must_use]
pub fn nachschlagen(artikel: &str) -> Option<(&'static Gleissystem, &'static Systemstueck)> {
    let (kennung, nummer) = artikel.split_once('/')?;
    let system = system(kennung)?;
    let stueck = system
        .stuecke
        .iter()
        .find(|stueck| stueck.nummer == nummer)?;
    Some((system, stueck))
}

#[must_use]
pub fn stueck(artikel: &str) -> Option<&'static Systemstueck> {
    nachschlagen(artikel).map(|(_, stueck)| stueck)
}

/// The article that is this one seen in a mirror, if there is another one.
#[must_use]
pub fn spiegelbild(artikel: &str) -> Option<String> {
    let (system, stueck) = nachschlagen(artikel)?;
    stueck
        .spiegelbild
        .map(|nummer| format!("{}/{nummer}", system.kennung))
}
