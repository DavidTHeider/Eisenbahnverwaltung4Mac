//! Einen Gleisplan aus- und einlesen (#445).
//!
//! Drei Wege hinaus, einer herein.
//!
//! | Weg | Format | Warum gerade dieses |
//! |---|---|---|
//! | Export | `.ebvgleis` (JSON) | vollständig, dokumentiert, wieder einlesbar |
//! | Export | SVG | offen, überall lesbar, druckbar, ohne dieses Programm |
//! | Export | CSV | die Stückliste, die man dem Händler hinlegt |
//! | Import | `.ebvgleis`, mit Vorschau | erst sehen, dann tun |
//!
//! # Warum kein fremdes Format
//!
//! AnyRail, SCARM und XTrackCAD sind
//! geschlossen oder aufwendig. Ein halb gelesenes Fremdformat verspricht mehr,
//! als es hält, und der Nutzer merkt es erst, wenn seine Weichen falsch liegen.
//!
//! **SVG ist der ehrliche Austausch**: es zeigt jedem, was gemeint ist, und
//! behauptet nicht, wieder einlesbar zu sein.
//!
//! # Warum die Artikelnummer und nicht die Kennung
//!
//! Die Kennung eines Datensatzes gilt nur in *dieser* Sammlung. Eine Datei, die
//! sie trüge, verknüpfte beim Einlesen woanders irgendetwas — vermutlich eine
//! Lok. Zugeordnet wird deshalb über **Artikelnummer und Hersteller**; was sich
//! nicht findet, bleibt ohne Datensatz liegen und steht sichtbar als solches da.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::gleis::{self, ausdehnung_aller, Bauform, Hoehe, Lage, Segment};
use super::gleissysteme;
use super::plan::{pruefe_beschriftung, Einzulegendes, PlanService, Planstueck};
use super::plan_objekte::{Objektart, Planobjekt};

/// Wie groß eine Plandatei höchstens sein darf (Z-9).
///
/// Vier Megabyte sind für eine Zeichnung aus einigen hundert Stücken das
/// Vielfache dessen, was sie braucht — und wenig genug, dass eine verdorbene
/// oder böswillige Datei den Speicher nicht füllt. Geprüft wird **vor** dem
/// Lesen, nicht danach.
pub const MAX_PLAN_BYTES: u64 = 4 * 1024 * 1024;

/// Die Fassung des Dateiformats.
///
/// Im Kopf jeder Datei. Ohne sie ist eine Datei, die in zwei Jahren anders
/// aussieht, nicht von einer verdorbenen zu unterscheiden — und der Nutzer
/// bekäme „unlesbar", wo „aus einer neueren Fassung" richtig wäre.
pub const FASSUNG: u32 = 2;

/// Was über die Anlage in der Datei steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateiAnlage {
    pub name: String,
    pub spurweite: Option<String>,
    pub gleissystem: Option<String>,
}

/// Ein Gleisstück, wie es in der Datei steht.
///
/// Bewusst flach und mit deutschen Namen: wer die Datei in einem Editor
/// aufmacht, soll sie lesen können. Sie ist das dokumentierte Format dieser
/// Anwendung und kein internes Abbild.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DateiSegment {
    pub bauform: String,
    pub laenge_mm: Option<f64>,
    pub radius_mm: Option<f64>,
    pub winkel_grad: Option<f64>,
    pub x_mm: f64,
    pub y_mm: f64,
    pub richtung_grad: f64,
    /// Woran sich der Datensatz beim Einlesen wiederfinden lässt.
    pub artikelnummer: Option<String>,
    pub hersteller: Option<String>,
    /// Nur zur Anschauung: wer die Datei liest, soll wissen, was gemeint war.
    pub bezeichnung: Option<String>,
    /// Was auf dem Schild steht: „Bahnhof Nord", „Abstellgruppe" (#494).
    ///
    /// **Die Fassung bleibt 1.** Ein neues Feld verlangt keine neue Fassung,
    /// solange es in beide Richtungen folgenlos fehlt: `#[serde(default)]`
    /// macht eine Datei aus 1.5.0 ohne dieses Feld lesbar, und eine Datei aus
    /// 1.5.1 liest sich in 1.5.0, weil serde unbekannte Felder überliest. Eine
    /// erhöhte Fassung hätte die ältere Anwendung dazu gebracht, die Datei mit
    /// `EBV-PLAN-0004` abzuweisen — für ein Schild.
    #[serde(default)]
    pub label: Option<String>,
    /// Since version 2: heights, and the piece of a track system.
    #[serde(default)]
    pub hoehe_anfang_mm: f64,
    #[serde(default)]
    pub hoehe_ende_mm: f64,
    #[serde(default)]
    pub artikel: Option<String>,
}

impl DateiSegment {
    fn bauform(&self) -> Option<Bauform> {
        Bauform::bekannt_aus_teilen(
            &self.bauform,
            self.laenge_mm,
            self.radius_mm,
            self.winkel_grad,
        )
    }

    /// Was davon gelegt wird: Unbekanntes wird eine Gerade — wie beim Lesen aus
    /// der Datenbank.
    fn gelegte_bauform(&self) -> Bauform {
        self.bauform().unwrap_or(Bauform::Gerade {
            laenge_mm: self.laenge_mm.unwrap_or_default(),
        })
    }

    fn lage(&self) -> Lage {
        Lage {
            x_mm: self.x_mm,
            y_mm: self.y_mm,
            richtung_grad: self.richtung_grad,
        }
    }
}

/// Eine ganze Plandatei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanDatei {
    pub fassung: u32,
    pub anlage: DateiAnlage,
    pub segmente: Vec<DateiSegment>,
    /// Since version 2: base plates, platforms, buildings, captions.
    #[serde(default)]
    pub objekte: Vec<Planobjekt>,
}

/// Was ein Einlesen täte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Einlesevorschau {
    pub anlage_in_datei: String,
    pub segmente: usize,
    /// Wie viele sich einem Datensatz dieser Sammlung zuordnen lassen.
    pub zuzuordnen: usize,
    /// Und wie viele nicht.
    pub ohne_datensatz: usize,
    /// Wie viele eine Bauform tragen, die es nicht gibt (#466).
    ///
    /// Sie werden zu Geraden — und das gehört gesagt, bevor der Plan ersetzt
    /// ist, nicht danach.
    pub unbekannte_bauform: usize,
}

/// Was ein Einlesen getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Einlesebericht {
    pub gelegt: usize,
    pub ohne_datensatz: usize,
}

impl<'a> PlanService<'a> {
    /// Schreibt den Plan als `.ebvgleis` heraus.
    pub fn ausschreiben(&self, layout_id: i64, ziel: &Path) -> Result<usize, AppError> {
        let datei = self.als_datei(layout_id)?;
        let text = serde_json::to_string_pretty(&datei)
            // Kein Datenbankfehler, sondern ein Serialisierungsfehler — er geht
            // deshalb nicht über `failure_spec` (#479).
            .map_err(|_| {
                AppError::new(&catalog::DATABASE_UNREACHABLE).with_reason_en(
                    "Der Gleisplan ließ sich nicht schreiben.",
                    "The track plan could not be written.",
                )
            })?;
        std::fs::write(ziel, text).map_err(|_| nicht_schreibbar())?;
        Ok(datei.segmente.len())
    }

    /// Der Plan als Datenstruktur — für die Datei und für die Prüfung.
    pub fn als_datei(&self, layout_id: i64) -> Result<PlanDatei, AppError> {
        let anlage = super::layout::LayoutService::new(self.datenbank()).get(layout_id)?;
        let stuecke = self.segmente(layout_id)?;

        Ok(PlanDatei {
            fassung: FASSUNG,
            anlage: DateiAnlage {
                name: anlage.name,
                spurweite: anlage.gauge,
                gleissystem: anlage.track_system,
            },
            segmente: stuecke
                .into_iter()
                .map(|stueck| {
                    let (bauform, laenge, radius, winkel) = stueck.segment.bauform.teile();
                    DateiSegment {
                        bauform: bauform.to_owned(),
                        laenge_mm: laenge,
                        radius_mm: radius,
                        winkel_grad: winkel,
                        x_mm: stueck.segment.lage.x_mm,
                        y_mm: stueck.segment.lage.y_mm,
                        richtung_grad: stueck.segment.lage.richtung_grad,
                        artikelnummer: stueck
                            .item
                            .as_ref()
                            .and_then(|item| item.fields.article_number.clone()),
                        hersteller: stueck
                            .item
                            .as_ref()
                            .and_then(|item| item.fields.manufacturer.clone()),
                        bezeichnung: stueck.item.as_ref().map(|item| item.fields.name.clone()),
                        label: stueck.label.clone(),
                        hoehe_anfang_mm: stueck.segment.hoehe.anfang_mm,
                        hoehe_ende_mm: stueck.segment.hoehe.ende_mm,
                        artikel: stueck.artikel.clone(),
                    }
                })
                .collect(),
            objekte: self
                .objekte(layout_id)?
                .into_iter()
                .map(|objekt| Planobjekt { id: None, ..objekt })
                .collect(),
        })
    }

    /// Schreibt den Plan als SVG heraus — zum Ansehen und zum Drucken.
    ///
    /// Der ehrliche Austausch: jeder Betrachter kann es öffnen, und niemand
    /// bekommt den falschen Eindruck, es ließe sich wieder einlesen.
    pub fn als_svg(&self, layout_id: i64, ziel: &Path) -> Result<usize, AppError> {
        // Der Anlagenname stand zur Hand und fehlte trotzdem (#494): Wer drei
        // Ebenen ausschreibt, hatte danach drei Dateien mit demselben Titel.
        let anlage = super::layout::LayoutService::new(self.datenbank()).get(layout_id)?;
        let stuecke = self.segmente(layout_id)?;
        let text = svg_von(&anlage.name, &stuecke, &self.objekte(layout_id)?);
        std::fs::write(ziel, text).map_err(|_| nicht_schreibbar())?;
        Ok(stuecke.len())
    }

    /// Die Stückliste des Plans als CSV — für den Händler.
    pub fn stueckliste_csv(&self, layout_id: i64, ziel: &Path) -> Result<usize, AppError> {
        let teile = self.teileliste(layout_id)?;
        let mut zeilen =
            vec!["Artikelnummer;Hersteller;Bezeichnung;im Plan;im Bestand;fehlt noch".to_owned()];
        for zeile in &teile {
            zeilen.push(format!(
                "{};{};{};{};{};{}",
                csv_feld(zeile.nummer.as_deref().unwrap_or_default()),
                csv_feld(zeile.hersteller.as_deref().unwrap_or_default()),
                csv_feld(&zeile.name),
                zeile.gebraucht,
                zeile.vorhanden,
                zeile.fehlt
            ));
        }

        std::fs::write(ziel, zeilen.join("\r\n")).map_err(|_| nicht_schreibbar())?;
        Ok(teile.len())
    }
}

/// Was ein Einlesen täte — ohne es zu tun.
pub fn vorschau(db: &Database, layout_id: i64, quelle: &Path) -> Result<Einlesevorschau, AppError> {
    let datei = lies(quelle)?;
    let sammlung = sammlung_der_anlage(db, layout_id)?;
    // Jetzt schon: Eine Vorschau, die etwas ankündigt, das dann abgewiesen
    // wird, ist keine.
    pruefe_datei(&datei)?;

    let mut zuzuordnen = 0;
    let mut ohne = 0;
    let mut unbekannt = 0;
    for segment in &datei.segmente {
        if finde_datensatz(db, sammlung, segment)?.is_some() {
            zuzuordnen += 1;
        } else {
            ohne += 1;
        }
        if segment.bauform().is_none() {
            unbekannt += 1;
        }
    }

    Ok(Einlesevorschau {
        anlage_in_datei: datei.anlage.name,
        segmente: datei.segmente.len(),
        zuzuordnen,
        ohne_datensatz: ohne,
        unbekannte_bauform: unbekannt,
    })
}

/// Liest einen Plan ein und **ersetzt** den vorhandenen.
///
/// Ersetzt und nicht angehängt: sonst läge nach zweimal Einlesen alles doppelt
/// übereinander — und das sähe genauso aus wie einmal.
pub fn einlesen(db: &Database, layout_id: i64, quelle: &Path) -> Result<Einlesebericht, AppError> {
    let datei = lies(quelle)?;
    let sammlung = sammlung_der_anlage(db, layout_id)?;
    let objekte = pruefe_datei(&datei)?;
    let dienst = PlanService::new(db);

    // Erst alles zusammenstellen, dann **in einem Zug** tauschen (#462).
    // Vorher wurde geleert und danach Stück für Stück gelegt; ein Fehlschlag
    // mittendrin kostete den alten Plan.
    let mut ohne = 0;
    let mut stapel = Vec::with_capacity(datei.segmente.len());
    for segment in &datei.segmente {
        let item_id = finde_datensatz(db, sammlung, segment)?;
        if item_id.is_none() {
            ohne += 1;
        }
        stapel.push(Einzulegendes {
            lage: segment.lage(),
            bauform: segment.gelegte_bauform(),
            hoehe: Hoehe {
                anfang_mm: segment.hoehe_anfang_mm,
                ende_mm: segment.hoehe_ende_mm,
            },
            artikel: segment
                .artikel
                .clone()
                .filter(|artikel| gleissysteme::stueck(artikel).is_some()),
            item_id,
            // Die Beschriftung reist mit (#494). Sie fehlt in Dateien aus
            // 1.5.0 und ist dann schlicht keine.
            //
            // Und sie geht durch **dieselbe** Prüfung wie eine Eingabe im
            // Fenster (Nachlese zu #494): beschnitten, in der Länge begrenzt,
            // ohne Steuerzeichen. Eine Datei ist eine Nutzereingabe wie jede
            // andere — nur schreibt sie hier ein Programm. Abgewiesen wird der
            // **ganze** Import: `ersetzen` tauscht in einer Transaktion, es
            // steht also nichts halb da, und der Nutzer sieht seinen alten Plan
            // unversehrt.
            label: pruefe_beschriftung(segment.label.as_deref())?,
        });
    }

    // A file from before 1.6.0 knows nothing of plates and platforms. Taking
    // that for "there are none" would delete them without a word.
    let gelegt = if datei.fassung < 2 {
        dienst.ersetzen(layout_id, &stapel)?
    } else {
        dienst.alles_ersetzen(layout_id, &stapel, &objekte)?
    };

    tracing::info!(layout_id, gelegt, ohne, "Gleisplan eingelesen");
    Ok(Einlesebericht {
        gelegt,
        ohne_datensatz: ohne,
    })
}

/// Weist eine Datei ab, deren Maße es nicht gibt (#593).
///
/// Dieselben Prüfungen wie beim Legen von Hand — und **ganz** abgewiesen statt
/// stückweise: ein Plan mit Lücken sähe aus wie ein Fehler beim Zeichnen.
fn pruefe_datei(datei: &PlanDatei) -> Result<Vec<Planobjekt>, AppError> {
    for segment in &datei.segmente {
        super::plan_bau::endlich(segment.lage())?;
        super::plan::pruefe_masse(&segment.gelegte_bauform())?;
        super::plan::pruefe_hoehe(&[segment.hoehe_anfang_mm, segment.hoehe_ende_mm])?;
    }
    datei
        .objekte
        .iter()
        .map(super::plan_objekte::geprueft)
        .collect()
}

/// Liest die Datei — mit Größenschranke und verständlichen Fehlern.
fn lies(quelle: &Path) -> Result<PlanDatei, AppError> {
    // **Vor** dem Lesen (Z-9) — und aus **demselben** Griff.
    //
    // Vorher wurde `metadata(pfad)` geprüft und danach derselbe Pfad noch
    // einmal geöffnet. Zwischen beidem lässt sich die Datei tauschen; die
    // Schranke prüfte dann eine andere Datei als die, die gelesen wird (#466).
    // Einmal öffnen, aus dem Griff messen, aus dem Griff lesen.
    use std::io::Read;
    let griff = std::fs::File::open(quelle).map_err(|_| {
        AppError::new(&catalog::FILE_NOT_READABLE).with_detail("plan_datei_nicht_lesbar")
    })?;
    let groesse = griff
        .metadata()
        .map_err(|_| {
            AppError::new(&catalog::FILE_NOT_READABLE).with_detail("plan_datei_nicht_lesbar")
        })?
        .len();
    if groesse > MAX_PLAN_BYTES {
        return Err(AppError::new(&catalog::PLAN_FILE_TOO_LARGE)
            .with_detail(format!("plan_datei_zu_gross bytes={groesse}")));
    }

    // Und trotzdem begrenzt lesen: eine Datei, die zwischen `metadata` und dem
    // Lesen wächst, käme sonst doch ganz herein.
    let mut text = String::new();
    griff
        .take(MAX_PLAN_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|_| {
            AppError::new(&catalog::FILE_NOT_READABLE).with_detail("plan_datei_nicht_lesbar")
        })?;
    if text.len() as u64 > MAX_PLAN_BYTES {
        return Err(AppError::new(&catalog::PLAN_FILE_TOO_LARGE)
            .with_detail("plan_datei_zu_gross beim_lesen"));
    }

    // Erst die Fassung, dann der Rest: eine Datei aus einer neueren Fassung
    // scheitert sonst am unbekannten Feld und meldet „verdorben", wo „neuer"
    // richtig wäre.
    #[derive(Deserialize)]
    struct NurFassung {
        fassung: u32,
    }
    if let Ok(kopf) = serde_json::from_str::<NurFassung>(&text) {
        // Auch nach unten: `fassung: 0` hat es nie gegeben, und eine Datei, die
        // sie behauptet, ist keine dieser Anwendung (#466).
        if kopf.fassung > FASSUNG || kopf.fassung == 0 {
            return Err(AppError::new(&catalog::PLAN_FILE_VERSION)
                .with_detail(format!("plan_datei_fassung={}", kopf.fassung)));
        }
    }

    serde_json::from_str(&text).map_err(|_| {
        // Der Fehlertext von serde nennt Zeile, Spalte und erwartete Zeichen —
        // für den Nutzer, den diese Anwendung meint, ist das kein Satz.
        AppError::new(&catalog::PLAN_FILE_UNREADABLE).with_detail("plan_datei_unlesbar")
    })
}

fn sammlung_der_anlage(db: &Database, layout_id: i64) -> Result<i64, AppError> {
    use rusqlite::OptionalExtension;
    db.with_connection(|conn| {
        conn.query_row(
            "SELECT collection_id FROM layouts WHERE id = ?1",
            [layout_id],
            |row| row.get(0),
        )
        .optional()
    })
    .map_err(|error| {
        fehlschlag(
            &error,
            "Die Anlage ließ sich nicht laden.",
            "The layout could not be loaded.",
        )
    })?
    .ok_or_else(|| AppError::new(&catalog::LAYOUT_NOT_FOUND).with_detail("plan_layout_not_found"))
}

/// Sucht den Datensatz über Artikelnummer und Hersteller.
///
/// Beides zusammen und nicht nur die Nummer: „100" gibt es bei jedem
/// Hersteller. Wo der Hersteller in der Datei fehlt, entscheidet die Nummer
/// allein — das ist die schwächere Zuordnung, aber immer noch besser als keine.
fn finde_datensatz(
    db: &Database,
    collection_id: i64,
    segment: &DateiSegment,
) -> Result<Option<i64>, AppError> {
    use rusqlite::OptionalExtension;
    let Some(nummer) = segment.artikelnummer.as_deref().map(str::trim) else {
        return Ok(None);
    };
    if nummer.is_empty() {
        return Ok(None);
    }

    db.with_connection(|conn| match segment.hersteller.as_deref() {
        Some(hersteller) => conn
            .query_row(
                "SELECT id FROM items WHERE collection_id = ?1 AND article_number = ?2 \
                 AND manufacturer = ?3 AND deleted_at IS NULL LIMIT 1",
                rusqlite::params![collection_id, nummer, hersteller],
                |row| row.get(0),
            )
            .optional(),
        None => conn
            .query_row(
                "SELECT id FROM items WHERE collection_id = ?1 AND article_number = ?2 \
                 AND deleted_at IS NULL LIMIT 1",
                rusqlite::params![collection_id, nummer],
                |row| row.get(0),
            )
            .optional(),
    })
    .map_err(|error| {
        fehlschlag(
            &error,
            "Der Datensatz ließ sich nicht suchen.",
            "The record could not be looked up.",
        )
    })
}

/// Ein Feld für CSV: Anführungszeichen, wo es sein muss.
fn csv_feld(wert: &str) -> String {
    if wert.contains(';') || wert.contains('"') || wert.contains('\n') {
        format!("\"{}\"", wert.replace('"', "\"\""))
    } else {
        wert.to_owned()
    }
}

/// Der Plan als SVG.
///
/// Dieselben Formeln wie in der Zeichenfläche — und absichtlich hier noch
/// einmal statt aus dem Fenster geholt: der Kern soll eine Datei schreiben
/// können, ohne dass ein Fenster offen ist. Über die Schnittstelle ist genau
/// das der Normalfall.
fn svg_von(anlage: &str, stuecke: &[Planstueck], objekte: &[Planobjekt]) -> String {
    const RAND: f64 = 50.0;
    let segmente: Vec<Segment> = stuecke
        .iter()
        .map(|stueck| stueck.segment.clone())
        .collect();
    let mut kasten = ausdehnung_aller(&segmente);
    for objekt in objekte {
        kasten.vereinen(objekt.ausdehnung());
    }
    let (links, rechts, unten, oben) = if kasten.ist_leer() {
        (0.0, 200.0, 0.0, 200.0)
    } else {
        (kasten.links, kasten.rechts, kasten.unten, kasten.oben)
    };
    let breite = (rechts - links).max(1.0) + 2.0 * RAND;
    let hoehe = (oben - unten).max(1.0) + 2.0 * RAND;
    let strich = breite.max(hoehe) / 400.0;

    let mut raus = String::new();
    raus.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    raus.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" \
         width=\"{}mm\" height=\"{}mm\">\n",
        zahl(links - RAND),
        zahl(-oben - RAND),
        zahl(breite),
        zahl(hoehe),
        zahl(breite),
        zahl(hoehe)
    ));
    raus.push_str(&format!(
        "  <title>{} — Gleisplan, {} mm × {} mm</title>\n",
        xml(anlage),
        zahl(breite),
        zahl(hoehe)
    ));
    for objekt in objekte {
        raus.push_str(&objekt_svg(objekt, strich));
    }

    for stueck in stuecke {
        raus.push_str(&format!(
            "  <path d=\"{}\" fill=\"none\" stroke=\"black\" stroke-width=\"{}\" \
             stroke-linecap=\"round\"/>\n",
            pfad(&stueck.segment),
            zahl(strich)
        ));
    }

    // Die Beschriftungen zuletzt, damit kein Gleis über ihnen liegt — und
    // **waagerecht**: eine Schrift, die sich mit dem Gleis dreht, steht im
    // halben Plan auf dem Kopf.
    for stueck in stuecke {
        let Some(beschriftung) = stueck.label.as_deref() else {
            continue;
        };
        let lage = stueck.segment.lage;
        raus.push_str(&format!(
            "  <text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" \
             fill=\"black\">{}</text>\n",
            zahl(lage.x_mm),
            // Ein Stück über dem Anfangspunkt: auf dem Gleis wäre sie schlechter
            // zu lesen als daneben.
            zahl(-lage.y_mm - 8.0 * strich),
            zahl(12.0 * strich),
            xml(beschriftung)
        ));
    }

    // **Der Maßstabsbalken** (#498).
    //
    // Er steht unten links im Rand, außerhalb des Gleises. Hier ist er reine
    // Beschriftung und keine Rechnung: Die Datei ist 1 : 1 bemaßt — `width` in
    // Millimetern über einer `viewBox` in Millimetern —, ein Balken über 200
    // Einheiten ist also 200 mm lang, wenn jemand ihn in Originalgröße
    // ausdruckt. Verkleinert der Betrachter, verkleinert er den Balken mit, und
    // die Beschriftung stimmt weiter relativ zum Plan. Genau deshalb steht hier
    // ein Balken und keine Angabe „1 : n": Die wäre nach dem ersten
    // Fotokopierer falsch, ohne dass man es sähe.
    let balken = runde_laenge(breite / 4.0);
    let fuss = -unten + RAND * 0.4;
    let links_am_rand = links - RAND * 0.6;
    raus.push_str(&format!(
        "  <line data-rolle=\"massstab\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" \
         stroke=\"black\" stroke-width=\"{}\"/>\n",
        zahl(links_am_rand),
        zahl(fuss),
        zahl(links_am_rand + balken),
        zahl(fuss),
        zahl(strich)
    ));
    raus.push_str(&format!(
        "  <text data-rolle=\"massstabstext\" x=\"{}\" y=\"{}\" font-size=\"{}\" \
         fill=\"black\">{} mm</text>\n",
        zahl(links_am_rand),
        zahl(fuss - 4.0 * strich),
        zahl(12.0 * strich),
        zahl(balken)
    ));

    raus.push_str("</svg>\n");
    raus
}

/// A plate, a platform or a caption: an outline behind the tracks.
fn objekt_svg(objekt: &Planobjekt, strich: f64) -> String {
    let (breite, tiefe) = (objekt.breite_mm, objekt.tiefe_mm);
    let mut raus = format!(
        "  <g data-rolle=\"{}\" transform=\"translate({} {}) rotate({})\">",
        objekt.art.as_str(),
        zahl(objekt.x_mm),
        zahl(-objekt.y_mm),
        zahl(-objekt.drehung_grad)
    );
    if objekt.art != Objektart::Text {
        raus.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" \
             stroke=\"gray\" stroke-width=\"{}\"/>",
            zahl(-breite / 2.0),
            zahl(-tiefe / 2.0),
            zahl(breite),
            zahl(tiefe),
            zahl(strich / 2.0)
        ));
    }
    if let Some(text) = objekt.text.as_deref() {
        raus.push_str(&format!(
            "<text font-size=\"{}\" text-anchor=\"middle\" fill=\"gray\">{}</text>",
            zahl(12.0 * strich),
            xml(text)
        ));
    }
    raus.push_str("</g>\n");
    raus
}

/// Die nächstkleinere runde Länge: 1, 2 oder 5 mal eine Zehnerpotenz.
///
/// Dieselben Stufen wie am Bildschirm. „247 mm" auf einem Maßstabsbalken zwingt zum
/// Kopfrechnen; wer nachmisst, soll die Zahl im Kopf verdoppeln können.
fn runde_laenge(hoechstens: f64) -> f64 {
    if !hoechstens.is_finite() || hoechstens < 1.0 {
        return 1.0;
    }
    let stelle = 10f64.powf(hoechstens.log10().floor());
    for ziffer in [5.0, 2.0, 1.0] {
        if ziffer * stelle <= hoechstens {
            return ziffer * stelle;
        }
    }
    stelle
}

/// Text, wie er in XML darf.
///
/// Der Anlagenname und die Beschriftungen sind **Nutzereingaben**, und ein SVG
/// ist XML: ein „&" oder ein „<" darin macht die Datei für jedes Programm
/// unlesbar, das sie öffnen soll. Die Anführungszeichen sind mit dabei, weil
/// derselbe Text auch in einem Attribut stehen könnte.
///
/// # Und was XML gar nicht kennt
///
/// Die fünf Syntaxzeichen zu maskieren genügt nicht (Nachlese zu #494). XML 1.0
/// erlaubt von den Steuerzeichen **nur** Tabulator, Zeilenvorschub und
/// Wagenrücklauf; alles darunter — etwa ein `\u{7}` — ist in einem Dokument
/// schlicht nicht zulässig, gleichgültig wie man es schreibt. Es gibt dafür
/// auch keine Entität: `&#7;` ist genauso unzulässig wie das Zeichen selbst.
/// Ein Betrachter meldet dann „Datei fehlerhaft", und der Nutzer sucht den
/// Fehler bei sich.
///
/// Solche Zeichen fallen deshalb **weg**. Das ist die einzige Stelle in diesem
/// Modul, an der stillschweigend bereinigt wird, und sie ist es aus einem
/// Grund: Hier steht keine Eingabe zur Prüfung an, hier wird geschrieben. Die
/// Prüfung steht davor — bei `plan_set_label` und seit derselben Nachlese auch
/// beim Einlesen. Was hier ankommt, ist Altbestand, der sie nie durchlaufen
/// hat, und eine lesbare Datei ohne zwei unsichtbare Zeichen ist besser als
/// gar keine.
fn xml(text: &str) -> String {
    let mut raus = String::with_capacity(text.len());
    for zeichen in text.chars() {
        match zeichen {
            '&' => raus.push_str("&amp;"),
            '<' => raus.push_str("&lt;"),
            '>' => raus.push_str("&gt;"),
            '"' => raus.push_str("&quot;"),
            '\'' => raus.push_str("&apos;"),
            andere if !in_xml_erlaubt(andere) => {}
            andere => raus.push(andere),
        }
    }
    raus
}

/// Ob dieses Zeichen in einem XML-1.0-Dokument überhaupt vorkommen darf.
///
/// Die Menge steht in der Empfehlung selbst: `#x9 | #xA | #xD |
/// [#x20-#xD7FF] | [#xE000-#xFFFD] | [#x10000-#x10FFFF]`. Die
/// Ersatzzeichenbereiche kann ein Rust-`char` gar nicht tragen, es bleiben also
/// die Steuerzeichen unterhalb von `#x20` und die beiden Nichtzeichen `#xFFFE`
/// und `#xFFFF`.
fn in_xml_erlaubt(zeichen: char) -> bool {
    match zeichen {
        '\t' | '\n' | '\r' => true,
        andere => {
            let punkt = andere as u32;
            punkt >= 0x20 && punkt != 0xFFFE && punkt != 0xFFFF
        }
    }
}

/// Ein Pfad für ein Stück — dieselbe Rechnung wie in der Oberfläche.
fn pfad(stueck: &Segment) -> String {
    let anfang = stueck.lage;
    match &stueck.bauform {
        Bauform::Prellbock => {
            let quer = (anfang.richtung_grad + 90.0).to_radians();
            let (ax, ay) = (
                anfang.x_mm + 10.0 * quer.cos(),
                -(anfang.y_mm + 10.0 * quer.sin()),
            );
            let (bx, by) = (
                anfang.x_mm - 10.0 * quer.cos(),
                -(anfang.y_mm - 10.0 * quer.sin()),
            );
            format!("M {} {} L {} {}", zahl(ax), zahl(ay), zahl(bx), zahl(by))
        }
        bauform => gleis::linien(anfang, bauform)
            .iter()
            .map(|linie| {
                if linie.radius_mm > 0.0 {
                    bogenpfad(linie.anfang, linie.radius_mm, linie.winkel_grad)
                } else {
                    geradenpfad(linie.anfang, linie.laenge_mm)
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn geradenpfad(anfang: Lage, laenge_mm: f64) -> String {
    let ziel = super::gleis::ende(anfang, &Bauform::Gerade { laenge_mm });
    format!(
        "M {} {} L {} {}",
        zahl(anfang.x_mm),
        zahl(-anfang.y_mm),
        zahl(ziel.x_mm),
        zahl(-ziel.y_mm)
    )
}

fn bogenpfad(anfang: Lage, radius_mm: f64, winkel_grad: f64) -> String {
    if radius_mm <= 0.0 || !radius_mm.is_finite() || !winkel_grad.is_finite() {
        return geradenpfad(anfang, 0.0);
    }
    let ziel = super::gleis::ende(
        anfang,
        &Bauform::Bogen {
            radius_mm,
            winkel_grad,
        },
    );
    // `large-arc` erst über 180°, `sweep` umgekehrt zum Vorzeichen: die
    // Hochachse ist im Bild gespiegelt. Beides ist eine Falle.
    let gross = i32::from(winkel_grad.abs() > 180.0);
    let drehung = i32::from(winkel_grad < 0.0);
    format!(
        "M {} {} A {} {} 0 {} {} {} {}",
        zahl(anfang.x_mm),
        zahl(-anfang.y_mm),
        zahl(radius_mm),
        zahl(radius_mm),
        gross,
        drehung,
        zahl(ziel.x_mm),
        zahl(-ziel.y_mm)
    )
}

/// Eine Zahl, wie sie in eine Datei gehört: knapp, nie `NaN` und nie „−0".
///
/// Minus null ist eine Zahl, die es auf Papier nicht gibt, und ein SVG mit
/// `M 0 -0 L 188 -0` sieht aus, als hätte jemand nicht zu Ende gerechnet. Sie
/// entstand hier reihenweise: die Hochachse wird beim Zeichnen gespiegelt
/// (`-y_mm`), und jedes Stück auf der Nulllinie trug danach ein `-0.0`.
///
/// Der Bildschirm schrieb an derselben Stelle immer „0" — JavaScript kennt
/// `String(-0) === "0"`. Damit standen an einer Stelle zwei verschiedene
/// Zahlen für dieselbe Sache; die gemeinsamen Prüfvektoren aus
/// `tests/gleis-pruefvektoren.json` haben es sichtbar gemacht.
fn zahl(wert: f64) -> String {
    if !wert.is_finite() {
        return "0".to_owned();
    }
    let geschrieben = format!("{:.3}", wert)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    if geschrieben == "-0" {
        "0".to_owned()
    } else {
        geschrieben
    }
}

fn nicht_schreibbar() -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE).with_detail("plan_datei_nicht_schreibbar")
}

fn fehlschlag(error: &rusqlite::Error, grund: &str, grund_en: &str) -> AppError {
    // Der Fehler wird durchgereicht statt verworfen: bei voller Platte steht
    // sonst „schließen Sie andere Programme" vor einem Nutzer, der Platz
    // schaffen müsste (#479).
    AppError::new(crate::db::failure_spec(error))
        .with_reason_en(grund.to_owned(), grund_en.to_owned())
}

#[cfg(test)]
mod pruefvektoren {
    use super::*;

    /// Die Prüfvektoren: Anfang und Bauform eines Stücks, dazu Endpunkt und
    /// SVG-Pfad, Zeichen für Zeichen. Wer eine Formel anfasst, macht hier rot.
    #[derive(serde::Deserialize)]
    struct Vektor {
        name: String,
        anfang: Lage,
        bauform: Bauform,
        ende: Lage,
        pfad: String,
    }

    #[derive(serde::Deserialize)]
    struct Vektoren {
        vektoren: Vec<Vektor>,
    }

    fn gelesen() -> Vec<Vektor> {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/gleis-pruefvektoren.json"
        ))
        .expect("tests/gleis-pruefvektoren.json muss lesbar sein");
        let gelesen: Vektoren =
            serde_json::from_str(&text).expect("die Prüfvektoren müssen lesbar sein");
        assert!(
            gelesen.vektoren.len() >= 10,
            "Zu wenige Prüfvektoren — eine kurze Liste erfüllt jede Allaussage"
        );
        gelesen.vektoren
    }

    #[test]
    fn jeder_pruefvektor_trifft_das_ende_aus_dem_kern() {
        for vektor in gelesen() {
            let gerechnet = super::super::gleis::ende(vektor.anfang, &vektor.bauform);
            let abweichung = (gerechnet.x_mm - vektor.ende.x_mm)
                .abs()
                .max((gerechnet.y_mm - vektor.ende.y_mm).abs())
                .max((gerechnet.richtung_grad - vektor.ende.richtung_grad).abs());
            assert!(
                abweichung < 0.000_001,
                "„{}“: der Kern rechnet {gerechnet:?}, die Prüfvektoren sagen {:?}",
                vektor.name,
                vektor.ende
            );
        }
    }

    #[test]
    fn jeder_pruefvektor_trifft_den_pfad_aus_dem_svg_export() {
        for vektor in gelesen() {
            let stueck = Segment {
                id: 1,
                lage: vektor.anfang,
                bauform: vektor.bauform,
                hoehe: Hoehe::default(),
            };
            assert_eq!(
                pfad(&stueck),
                vektor.pfad,
                "„{}“: der SVG-Export schreibt einen anderen Pfad, als die \
                 Prüfvektoren nennen. Dieselben Vektoren prüfen die Oberfläche; sonst sieht der \
                 Ausdruck anders aus als der Bildschirm.",
                vektor.name
            );
        }
    }
}
