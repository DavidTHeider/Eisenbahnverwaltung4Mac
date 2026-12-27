//! Der Gleisplan einer Anlage (#443).
//!
//! Die Zeichnung — und vor allem das, wofür sie in **dieser** Anwendung liegt
//! und nicht in einer eigenen.
//!
//! # Warum hier und nicht daneben
//!
//! Ein eigener Editor, der den Bestand über die Schnittstelle liest, wäre auch
//! gegangen (#440). **Der Wert der Zeichnung liegt nicht in der Zeichnung.** Er liegt in der
//! Differenz zwischen Zeichnung und Bestand — *ich habe hier zwölf Bögen R2
//! gezeichnet und liegen habe ich neun.*
//!
//! Wer beides trennt, hat zwei Wahrheiten, und niemand gleicht sie ab.
//!
//! # Gesteckt, nicht gezeichnet
//!
//! Der Nutzer zeichnet nicht frei. Er **setzt an**: er wählt ein Ende und sagt,
//! was dort hinkommt. Wo das Stück dann liegt, rechnet [`super::gleis`].
//!
//! # Wo der Rest steht
//!
//! Ansetzen, Verschieben, Höhen und Objekte in `plan_bau`, die Prüfung in
//! `plan_pruefung`, die Teileliste in `plan_teile`, das Rückgängig in
//! `plan_gedaechtnis`.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

use super::gleis::{
    self, ausdehnung_aller, Ausdehnung, Bauform, Bewegung, Ende, Hoehe, Lage, Segment,
};
use super::item::{row_to_item, Item, SELECT_ITEM};
use super::plan_gedaechtnis::{merken, Planschritt};
use super::plan_objekte::Planobjekt;

/// Eine Zeile aus `track_segments`, bevor der Datensatz dazugeholt wird.
///
/// Ein eigener Typ und kein Dreiertupel: `(Segment, Option<i64>, Option<String>)`
/// sagt an der Aufrufstelle nicht, was die beiden Letzteren sind — und clippy
/// sagt zu Recht, dass es niemand lesen kann.
#[derive(Debug, Clone)]
pub(crate) struct Rohsegment {
    pub(crate) segment: Segment,
    pub(crate) item_id: Option<i64>,
    pub(crate) label: Option<String>,
    pub(crate) artikel: Option<String>,
}

/// Ein Stück im Plan, samt dem Datensatz, an dem es hängt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Planstueck {
    #[serde(flatten)]
    pub segment: Segment,
    /// Der Datensatz aus der Sammlung — oder keiner.
    ///
    /// Wer zeichnet, bevor er kauft, hat Stücke ohne Datensatz. Das ist ein
    /// gewöhnlicher Zustand und kein Fehler.
    pub item: Option<Item>,
    pub label: Option<String>,
    /// The piece of a track system this is, for instance `maerklin-c/24130`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artikel: Option<String>,
}

/// Was der Plan als Ganzes hergibt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Planauskunft {
    pub segmente: usize,
    /// Wo das Gleis aufhört — die wichtigste Auskunft der ganzen Ansicht.
    pub offene_enden: Vec<Ende>,
    /// Ob kein Ende offen bleibt.
    pub geschlossen: bool,
    pub gesamtlaenge_mm: f64,
    pub ausdehnung: Ausdehnung,
}

/// Welches Ende gemeint ist: welches Stück, welche Nummer (#495).
///
/// [`Ende`] ist die **Auskunft** — es trägt die Lage mit, die der Kern
/// gerechnet hat. Dies hier ist die **Angabe**: was der Aufrufer benennt, und
/// mehr soll er nicht mitschicken. Eine Lage vom Aufrufer entgegenzunehmen
/// hieße, die Zeichnung von der Mausgenauigkeit abhängig zu machen — genau
/// das, was „gesteckt, nicht gezeichnet" vermeidet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endkennung {
    pub segment_id: i64,
    /// 0 der Anfang, 1 das Ende, 2 der Abzweig einer Weiche.
    pub nummer: u8,
}

/// Was ein Flexstück zwischen zwei offenen Enden täte (#495).
///
/// Erst sehen, dann tun — wie bei jedem Import. Die Rückfrage vor dem Legen
/// nennt Restlücke und Restwinkel, und die kann sie nur von einem Aufruf
/// bekommen, der nichts anfasst.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Schlussvorschau {
    /// An welchem der beiden Enden das Stück anfängt.
    ///
    /// **Nicht immer das erste.** Ein Flexstück biegt in dieser Anwendung nur
    /// nach links (siehe [`gleis::flexstueck`]); geht die Lücke von hier aus
    /// nach rechts, fängt dasselbe Stück am anderen Ende an.
    pub an: Endkennung,
    /// Und an welchem es ankommt.
    pub nach: Endkennung,
    /// Das Stück, das gelegt würde — immer ein [`Bauform::Flex`].
    pub bauform: Bauform,
    /// Wie weit die beiden Enden danach noch auseinanderliegen, in Millimetern.
    pub restluecke_mm: f64,
    /// Und wie weit ihre Richtungen, in Grad.
    pub restwinkel_grad: f64,
    /// Ob danach kein Ende mehr offen ist.
    pub schliesst_den_plan: bool,
}

/// Was der Schluss gelegt hat (#495).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Schlussbericht {
    /// Das gelegte Stück, mit seiner Kennung und seiner Lage.
    pub segment: Segment,
    /// Was die Vorschau versprochen hat — und was jetzt gilt.
    #[serde(flatten)]
    pub schluss: Schlussvorschau,
}

/// Wie lang eine Beschriftung höchstens sein darf (#494).
///
/// Sechzig Zeichen, und die Zahl ist eine Abwägung: „Bahnhof Nord" und
/// „Abstellgruppe hinten links" passen bequem hinein, ein Satz nicht mehr. Die
/// Beschriftung steht später als Text **in** der Zeichnung; was dort länger ist
/// als das Gleisstück, verdeckt den Plan, den es benennen soll.
pub const MAX_BESCHRIFTUNG: usize = 60;

/// Ein Stück, wie es der Tausch entgegennimmt (#494).
///
/// Ein eigener Typ und kein Vierertupel: `(Lage, Bauform, Option<i64>,
/// Option<String>)` sagt an der Aufrufstelle nicht, was die beiden Letzteren
/// sind — derselbe Grund wie bei [`Rohsegment`].
#[derive(Debug, Clone, PartialEq)]
pub struct Einzulegendes {
    pub lage: Lage,
    pub bauform: Bauform,
    pub hoehe: Hoehe,
    /// The piece of a track system this is, see [`super::gleissysteme`].
    pub artikel: Option<String>,
    pub item_id: Option<i64>,
    pub label: Option<String>,
}

impl Einzulegendes {
    /// A piece on the base plate, without a record, an article or a caption.
    #[must_use]
    pub fn neu(lage: Lage, bauform: Bauform) -> Self {
        Self {
            lage,
            bauform,
            hoehe: Hoehe::default(),
            artikel: None,
            item_id: None,
            label: None,
        }
    }
}

/// The one place that writes a new piece, behind all others of its layout.
pub(crate) fn einfuegen(
    conn: &rusqlite::Connection,
    layout_id: i64,
    stueck: &Einzulegendes,
) -> Result<i64, rusqlite::Error> {
    let (kind, laenge, radius, winkel) = stueck.bauform.teile();
    conn.execute(
        "INSERT INTO track_segments \
         (layout_id, item_id, kind, length_mm, radius_mm, angle_deg, x_mm, y_mm, heading_deg, \
          label, height_start_mm, height_end_mm, article, position) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, \
          (SELECT coalesce(max(position), -1) + 1 FROM track_segments WHERE layout_id = ?1))",
        rusqlite::params![
            layout_id,
            stueck.item_id,
            kind,
            laenge,
            radius,
            winkel,
            stueck.lage.x_mm,
            stueck.lage.y_mm,
            stueck.lage.richtung_grad,
            stueck.label,
            stueck.hoehe.anfang_mm,
            stueck.hoehe.ende_mm,
            stueck.artikel,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Was an einem Gleisstück hängt — die Zahl vor der Rückfrage (#496).
///
/// Erst sehen, dann tun, wie bei jedem Import: Wer ein Stück verschiebt oder
/// umbaut, an dem eine halbe Anlage hängt, soll das **vorher** erfahren und
/// nicht hinterher an der Zeichnung merken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Anhangauskunft {
    /// Wie viele Stücke mitgingen.
    pub mitgehende: usize,
    /// Und welche — damit die Zeichnung sie vorher hervorheben kann.
    pub segmente: Vec<i64>,
    /// Ob das Stück in einem geschlossenen Kreis liegt und sich deshalb weder
    /// verschieben noch umbauen lässt.
    pub im_kreis: bool,
}

/// Was der Aufrufer über den Anhang zugesagt hat (#496, Nachlese).
///
/// # Warum das kein `bool` mehr ist
///
/// Weil ein Ja an nichts hing. Bis 1.5.1 hieß die Angabe `mit_anhang: bool`;
/// der Kern rechnete den Anhang beim Ausführen neu und prüfte nur, ob das Ja
/// dastand. Zwischen der Rückfrage („3 Stücke gehen mit") und dem Bestätigen
/// konnte ein anderer Schreiber die Kette verlängern — die lokale Schnittstelle
/// geht am Formular vorbei —, und dieselbe Zusage bewegte dann sieben Stücke.
///
/// Die Zusage nennt seitdem **die Stücke, die in der Rückfrage standen**.
/// Stimmen sie nicht mehr mit dem überein, was jetzt hängt, wird abgewiesen
/// (`EBV-PLAN-0020`) statt geraten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anhangzusage {
    /// Keine Zusage — was hängt, hält die Handlung an (`EBV-PLAN-0016`).
    ///
    /// Das ist die Voreinstellung für Aufrufer, die nichts mitschicken, und der
    /// Weg für einen Umbau, der gar kein Ende verrückt: „Was nicht bewegt,
    /// braucht keine Rückfrage."
    Keine,
    /// Genau diese Stücke standen in der Rückfrage und dürfen mitgehen.
    Genau(Vec<i64>),
}

impl Anhangzusage {
    /// Ob die Zusage noch zu dem passt, was jetzt wirklich hängt.
    ///
    /// Verglichen wird als **Menge**: `gleis::anhang` gibt aufsteigend zurück,
    /// aber ein Aufrufer schickt seine Liste, wie er sie hat. Eine Zusage
    /// abzuweisen, weil zwei Zahlen vertauscht sind, wäre eine Absage ohne
    /// Sache.
    fn pruefe_aktuell(&self, wirklich: &[i64]) -> Result<(), AppError> {
        let Self::Genau(gesehen) = self else {
            return Ok(());
        };
        let mut sortiert: Vec<i64> = gesehen.clone();
        sortiert.sort_unstable();
        sortiert.dedup();
        if sortiert == wirklich {
            return Ok(());
        }
        Err(
            AppError::new(&catalog::PLAN_CHAIN_CHANGED).with_detail(format!(
                "plan_chain_changed gesehen={} jetzt={}",
                sortiert.len(),
                wirklich.len()
            )),
        )
    }

    /// Ob sie den Anhang überhaupt deckt.
    fn deckt_anhang(&self) -> bool {
        matches!(self, Self::Genau(_))
    }
}

/// Was ein Verschieben oder ein Umbau getan hat (#496).
///
/// **Ein** Bericht für beide, weil beide dasselbe berichten: wie das Stück
/// danach dasteht und wie viele mitgegangen sind. Zwei Gestalten mit denselben
/// zwei Feldern wären zwei Stellen, an denen sich dieselbe Änderung machen
/// ließe — und eine, an der man sie vergisst.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Umbaubericht {
    /// Das Stück, wie es jetzt liegt und aussieht.
    pub segment: Segment,
    /// Wie viele Stücke die Bewegung mitgeführt hat.
    pub mitgegangen: usize,
}

/// Eine Zeile des Abgleichs: ein Artikel, drei Zahlen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Abgleichzeile {
    pub item_id: i64,
    pub name: String,
    /// Wie viele in der Zeichnung liegen.
    pub soll: i64,
    /// Wie viele der Bestand führt — verbaut und vorgesehen.
    pub ist: i64,
    /// Die Differenz, nie negativ: Reserve ist kein Mangel.
    pub fehlt: i64,
}

/// Die Zeichnung gegen den Bestand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bestandsabgleich {
    pub zeilen: Vec<Abgleichzeile>,
    /// Wie viele Stücke im Plan an keinem Datensatz hängen.
    ///
    /// Sie zu verschweigen hieße, die Zeichnung kleiner zu rechnen, als sie
    /// ist — und die Einkaufsliste zu kurz.
    pub ohne_datensatz: usize,
}

/// Was die Übernahme aus dem Plan täte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Uebernahmezeile {
    /// None: the record comes into being along the way.
    pub item_id: Option<i64>,
    pub name: String,
    pub vorher: i64,
    pub nachher: i64,
    /// What has to be bought if the plan is not built yet.
    pub fehlt: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Uebernahmevorschau {
    pub zeilen: Vec<Uebernahmezeile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Uebernahmebericht {
    pub geaendert: usize,
}

/// In welcher Rolle die Übernahme den Bestand fortschreibt.
///
/// Eine Aufzählung und kein `bool`: `uebernehmen(id, true)` sagt an der
/// Aufrufstelle nichts darüber, was `true` bedeutet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Uebernahme {
    /// What is drawn has been built: the stock is what the plan needs.
    AlsVerbaut,
    /// What is drawn is a plan. What is there stays as it is; what is not there
    /// is noted as missing — `Rolle::Vorgesehen` means "lies in the box", and
    /// drawing a piece does not put it there.
    AlsVorgesehen,
}

#[derive(Debug)]
pub struct PlanService<'a> {
    db: &'a Database,
}

impl<'a> PlanService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Die Datenbank, an der dieser Dienst hängt.
    ///
    /// Für `plan_austausch`, das denselben Zugang braucht und trotzdem eine
    /// eigene Datei ist: das Aus- und Einlesen ist ein Thema für sich, und ein
    /// Dienst, der beides trägt, wird unlesbar.
    pub(crate) fn datenbank(&self) -> &'a Database {
        self.db
    }

    /// Legt ein Stück an eine **gegebene** Stelle, ohne zu rechnen.
    ///
    /// Nur für das Einlesen (#445): dort steht die Lage in der Datei und ist
    /// dieselbe, die beim Ausschreiben herauskam. Sie neu zu rechnen hieße, das
    /// Ergebnis eines Rundlaufs von der Reihenfolge abhängig zu machen.
    ///
    /// Nicht für die Bedienung — dort gilt [`Self::ansetzen`], damit die Lage
    /// aus der Rechnung folgt und nicht aus der Mausgenauigkeit.
    pub fn legen(
        &self,
        layout_id: i64,
        lage: Lage,
        bauform: &Bauform,
        item_id: Option<i64>,
    ) -> Result<i64, AppError> {
        let stueck = Einzulegendes {
            item_id,
            ..Einzulegendes::neu(lage, *bauform)
        };
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                merken(&tx, layout_id, Planschritt::Ansetzen)?;
                let id = einfuegen(&tx, layout_id, &stueck)?;
                tx.commit()?;
                Ok(id)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht ablegen.",
                    "The track piece could not be stored.",
                )
            })
    }

    /// Tauscht den **ganzen** Plan gegen einen anderen — in einer Transaktion.
    ///
    /// # Warum das nicht `leeren` plus `legen` in einer Schleife ist
    ///
    /// Genau so war es, und genau das war der Fehler (#462): scheiterte ein
    /// Schreibvorgang mittendrin, war der alte Plan fort und der neue halb da.
    /// Für einen Gleisplan gibt es keinen Papierkorb, und der Nutzer hatte die
    /// Handlung gerade bestätigt — die Rückfrage sagt „wird ersetzt", nicht
    /// „wird halb ersetzt".
    ///
    /// Entweder ganz oder gar nicht. Ein Fremdschlüssel auf einen Datensatz,
    /// den es nicht gibt, rollt den ganzen Tausch zurück.
    pub fn ersetzen(&self, layout_id: i64, stuecke: &[Einzulegendes]) -> Result<usize, AppError> {
        let objekte = self.objekte(layout_id)?;
        self.alles_ersetzen(layout_id, stuecke, &objekte)
    }

    /// The same for the pieces and everything around them, in one step.
    pub fn alles_ersetzen(
        &self,
        layout_id: i64,
        stuecke: &[Einzulegendes],
        objekte: &[Planobjekt],
    ) -> Result<usize, AppError> {
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Der einzige Aufrufer ist das Einlesen (#445), und das ist der
                // zweite Fall, den #497 umkehrbar machen soll: Es ersetzt den
                // ganzen Plan.
                merken(&tx, layout_id, Planschritt::Einlesen)?;
                tx.execute(
                    "DELETE FROM track_segments WHERE layout_id = ?1",
                    [layout_id],
                )?;
                for stueck in stuecke {
                    einfuegen(&tx, layout_id, stueck)?;
                }
                super::plan_objekte::einspielen(&tx, layout_id, objekte)?;
                tx.commit()?;
                Ok(stuecke.len())
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht ersetzen.",
                    "The track plan could not be replaced.",
                )
            })
    }

    /// Alle Stücke des Plans, in der Reihenfolge, in der sie gelegt wurden.
    pub fn segmente(&self, layout_id: i64) -> Result<Vec<Planstueck>, AppError> {
        let roh = self.rohe_segmente(layout_id)?;

        self.db
            .with_connection(|conn| {
                // Zwei Abfragen statt eines Verbunds, aus demselben Grund wie
                // bei den Anlagen: `SELECT_ITEM` liest unqualifizierte
                // Spaltennamen, und `track_segments` hat eine eigene `id`.
                let mut eins = conn.prepare(&format!(
                    "{SELECT_ITEM} WHERE id = ?1 AND deleted_at IS NULL"
                ))?;
                let mut raus = Vec::with_capacity(roh.len());
                for zeile in roh {
                    let item = match zeile.item_id {
                        Some(id) => eins.query_row([id], row_to_item).optional()?,
                        None => None,
                    };
                    raus.push(Planstueck {
                        segment: zeile.segment,
                        item,
                        label: zeile.label,
                        artikel: zeile.artikel,
                    });
                }
                Ok(raus)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht laden.",
                    "The track plan could not be loaded.",
                )
            })
    }

    /// Nur die Geometrie — für die Rechnung, ohne die Datensätze zu holen.
    pub(crate) fn rohe_segmente(&self, layout_id: i64) -> Result<Vec<Rohsegment>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, item_id, kind, length_mm, radius_mm, angle_deg, \
                     x_mm, y_mm, heading_deg, label, height_start_mm, height_end_mm, article \
                     FROM track_segments \
                     WHERE layout_id = ?1 ORDER BY position, id",
                )?;
                let raus: Result<Vec<_>, _> = stmt
                    .query_map([layout_id], |row| {
                        let segment = Segment {
                            id: row.get(0)?,
                            lage: Lage {
                                x_mm: row.get(6)?,
                                y_mm: row.get(7)?,
                                richtung_grad: row.get(8)?,
                            },
                            bauform: Bauform::aus_teilen(
                                &row.get::<_, String>(2)?,
                                row.get(3)?,
                                row.get(4)?,
                                row.get(5)?,
                            ),
                            hoehe: Hoehe {
                                anfang_mm: row.get(10)?,
                                ende_mm: row.get(11)?,
                            },
                        };
                        Ok(Rohsegment {
                            segment,
                            item_id: row.get(1)?,
                            label: row.get(9)?,
                            artikel: row.get(12)?,
                        })
                    })?
                    .collect();
                raus
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht laden.",
                    "The track plan could not be loaded.",
                )
            })
    }

    /// Setzt ein Stück an — an ein vorhandenes oder als erstes.
    ///
    /// `an` ist das Stück, an dessen **Ende** angesetzt wird. Ohne Angabe
    /// beginnt der Plan im Ursprung.
    pub fn ansetzen(
        &self,
        layout_id: i64,
        an: Option<i64>,
        bauform: &Bauform,
        item_id: Option<i64>,
    ) -> Result<Segment, AppError> {
        self.ansetzen_intern(layout_id, an.map(|id| (id, 1)), bauform, item_id)
    }

    /// Setzt an ein **bestimmtes** Ende an.
    ///
    /// `ende_nummer`: 1 das Ende, 2 der Abzweig einer Weiche.
    ///
    /// Ohne das war der Abzweig einer Weiche zwar als offenes Ende gerechnet
    /// und angezeigt, aber nicht zu erreichen — es ließ sich keine
    /// Abstellgruppe bauen, und eine Weiche war eine teure Gerade (#466).
    pub fn ansetzen_an_ende(
        &self,
        layout_id: i64,
        an: i64,
        ende_nummer: u8,
        bauform: &Bauform,
        item_id: Option<i64>,
    ) -> Result<Segment, AppError> {
        self.ansetzen_intern(layout_id, Some((an, ende_nummer)), bauform, item_id)
    }

    fn ansetzen_intern(
        &self,
        layout_id: i64,
        an: Option<(i64, u8)>,
        bauform: &Bauform,
        item_id: Option<i64>,
    ) -> Result<Segment, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;

        if let Some(id) = item_id {
            self.pruefe_datensatz(id, sammlung)?;
        }
        pruefe_masse(bauform)?;

        // **Einmal holen, zweimal brauchen.** Die Prüfung unten und die
        // Lagebestimmung darunter fragen dieselben Segmente ab; zwei Abfragen
        // wären zwei Gelegenheiten, verschiedene Antworten zu bekommen.
        let alle: Vec<Segment> = match an {
            None => Vec::new(),
            Some(_) => self
                .rohe_segmente(layout_id)?
                .into_iter()
                .map(|zeile| zeile.segment)
                .collect(),
        };

        // **Ist dieses Ende überhaupt noch frei?** (#492)
        //
        // Seit #492 bietet „Ansetzen an" nur offene Enden an. Das ist die
        // Bedienung, nicht der Schutz: Die lokale Schnittstelle und MCP gehen
        // am Formular vorbei. Ohne diese Prüfung läge dort ein Stück auf dem
        // anderen — die Zeichnung malt beide übereinander, und niemand merkt
        // es, bis jemand nachmisst oder den Bestand abgleicht.
        //
        // Geprüft wird gegen dieselbe Auskunft, die die Oberfläche sieht
        // (`gleis::offene_enden`), damit beide nie unterschiedlicher Meinung
        // sein können, welches Ende frei ist.
        if let Some((vorheriges, ende_nummer)) = an {
            // Nur ablehnen, wenn das Ende **existiert** und belegt ist. Ein Ende,
            // das es gar nicht gibt, bekommt weiter unten seine eigene, genauere
            // Antwort (`EBV-PLAN-0006`) — „belegt" wäre dort schlicht falsch.
            let bekannt = gleis::alle_enden_von(&alle, vorheriges).contains(&ende_nummer);
            let frei = gleis::offene_enden(&alle)
                .into_iter()
                .any(|ende| ende.segment_id == vorheriges && ende.nummer == ende_nummer);
            if bekannt && !frei {
                return Err(
                    AppError::new(&catalog::PLAN_END_OCCUPIED).with_detail(format!(
                        "plan_end_occupied segment={vorheriges} nummer={ende_nummer}"
                    )),
                );
            }
        }

        let (lage, hoehe_mm) = match an {
            None => (Lage::ursprung(), 0.0),
            Some((vorheriges, ende_nummer)) => {
                let segment = alle
                    .iter()
                    .find(|segment| segment.id == vorheriges)
                    .ok_or_else(|| {
                        AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                            .with_detail(format!("plan_segment_not_found id={vorheriges}"))
                    })?;
                // An end that is drawn can be built on, whatever its number —
                // the calculation that draws it is the one asked here (#490).
                gleis::enden(segment)
                    .into_iter()
                    .find(|ende| ende.nummer == ende_nummer)
                    .map(|ende| (ende.lage, ende.hoehe_mm))
                    .ok_or_else(|| {
                        AppError::new(&catalog::PLAN_END_NOT_FOUND)
                            .with_detail(format!("plan_end_not_found nummer={ende_nummer}"))
                    })?
            }
        };

        let stueck = Einzulegendes {
            hoehe: Hoehe::eben(hoehe_mm),
            item_id,
            ..Einzulegendes::neu(lage, *bauform)
        };

        let id = self
            .db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Erst nach jeder Prüfung und unmittelbar vor dem Schreiben
                // (#497): ein gemerkter Stand zu einer Handlung, die dann gar
                // nicht stattfand, wäre ein Rückgängig, das nichts tut — und
                // damit eines, dem der Nutzer beim nächsten Mal nicht mehr
                // glaubt.
                merken(&tx, layout_id, Planschritt::Ansetzen)?;
                let id = einfuegen(&tx, layout_id, &stueck)?;
                tx.commit()?;
                Ok(id)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht ablegen.",
                    "The track piece could not be stored.",
                )
            })?;

        tracing::info!(layout_id, segment_id = id, "Gleisstück angesetzt");
        Ok(Segment {
            id,
            lage,
            bauform: *bauform,
            hoehe: stueck.hoehe,
        })
    }

    /// Was ein Flexstück zwischen zwei offenen Enden täte — ohne es zu legen.
    ///
    /// Erst sehen, dann tun, wie bei jedem Import: Die Rückfrage vor dem Legen
    /// braucht Restlücke und Restwinkel, und die kann sie nur von einem Aufruf
    /// bekommen, der die Zeichnung nicht anfasst.
    pub fn schluss_vorschau(
        &self,
        layout_id: i64,
        a: Endkennung,
        b: Endkennung,
    ) -> Result<Schlussvorschau, AppError> {
        Ok(self.schluss_rechnen(layout_id, a, b)?.1)
    }

    /// Schließt die Lücke zwischen zwei offenen Enden mit einem Flexstück.
    ///
    /// **Ein** Stück, und sonst nichts: Die übrigen werden nicht umgerechnet,
    /// die Kette wird nicht aufgebogen, und auf Kollisionen wird nicht geprüft
    /// — wie im ganzen Modul (#495).
    pub fn schliessen(
        &self,
        layout_id: i64,
        a: Endkennung,
        b: Endkennung,
    ) -> Result<Schlussbericht, AppError> {
        let ((lage, hoehe), schluss) = self.schluss_rechnen(layout_id, a, b)?;
        let stueck = Einzulegendes {
            hoehe,
            ..Einzulegendes::neu(lage, schluss.bauform)
        };

        let id = self
            .db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Erst nach jeder Prüfung und unmittelbar vor dem Schreiben
                // (#497) — aus demselben Grund wie beim Ansetzen: ein gemerkter
                // Stand zu einer Handlung, die gar nicht stattfand, wäre ein
                // Rückgängig, das nichts tut.
                merken(&tx, layout_id, Planschritt::Ansetzen)?;
                let id = einfuegen(&tx, layout_id, &stueck)?;
                tx.commit()?;
                Ok(id)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Flexstück ließ sich nicht ablegen.",
                    "The flexible track piece could not be stored.",
                )
            })?;

        tracing::info!(
            layout_id,
            segment_id = id,
            "Lücke mit einem Flexstück geschlossen"
        );
        Ok(Schlussbericht {
            segment: Segment {
                id,
                lage,
                bauform: schluss.bauform,
                hoehe,
            },
            schluss,
        })
    }

    /// Der gemeinsame Kern von Vorschau und Tat: die Lage, an der das Stück
    /// anfängt, und was es leisten würde.
    fn schluss_rechnen(
        &self,
        layout_id: i64,
        a: Endkennung,
        b: Endkennung,
    ) -> Result<((Lage, Hoehe), Schlussvorschau), AppError> {
        // **Zuerst**, und vor jedem Blick in die Datenbank: Ein Stück mit sich
        // selbst zu verbinden ist fast immer ein Vergriff in der Liste, und die
        // Antwort darauf hängt an keiner Zeichnung.
        if a.segment_id == b.segment_id {
            return Err(AppError::new(&catalog::PLAN_CLOSE_SAME_SEGMENT)
                .with_detail(format!("plan_close_same_segment id={}", a.segment_id)));
        }

        // Einmal holen, dreimal brauchen: die beiden Enden nachschlagen und die
        // Frage beantworten, ob danach noch etwas offen bliebe. Zwei Abfragen
        // wären zwei Gelegenheiten, verschiedene Antworten zu bekommen.
        let alle: Vec<Segment> = self
            .rohe_segmente(layout_id)?
            .into_iter()
            .map(|zeile| zeile.segment)
            .collect();
        let offene = gleis::offene_enden(&alle);

        let ende_a = offenes_ende(&alle, &offene, a)?;
        let ende_b = offenes_ende(&alle, &offene, b)?;
        let (lage_a, lage_b) = (ende_a.lage, ende_b.lage);

        // **Beide Richtungen.** Ein Flexstück biegt nur nach links (siehe
        // `gleis::flexstueck`); dieselbe Lücke ist vom anderen Ende her ein
        // Linksbogen. Wer nur eine Richtung versuchte, wiese die Hälfte aller
        // Schleifen ab — und zwar die Hälfte, die nach rechts herumläuft.
        let (an, nach, von, schluss) = match gleis::flexstueck(lage_a, lage_b) {
            Some(schluss) => (a, b, ende_a, schluss),
            None => match gleis::flexstueck(lage_b, lage_a) {
                Some(schluss) => (b, a, ende_b, schluss),
                None => {
                    return Err(AppError::new(&catalog::PLAN_CLOSE_IMPOSSIBLE).with_detail(
                        format!(
                            "plan_close_impossible a={} b={}",
                            a.segment_id, b.segment_id
                        ),
                    ))
                }
            },
        };

        // The piece climbs from the one end to the other, whichever way round
        // it was laid.
        let hoehe = Hoehe {
            anfang_mm: von.hoehe_mm,
            ende_mm: if von.segment_id == a.segment_id {
                ende_b.hoehe_mm
            } else {
                ende_a.hoehe_mm
            },
        };
        Ok((
            (von.lage, hoehe),
            Schlussvorschau {
                an,
                nach,
                bauform: schluss.bauform,
                restluecke_mm: schluss.restluecke_mm,
                restwinkel_grad: schluss.restwinkel_grad,
                // Das Stück verbraucht genau diese beiden Enden und lässt
                // keines übrig: sein Anfang stößt an das eine, sein Ende an das
                // andere. Waren es die letzten zwei, ist der Plan danach zu.
                schliesst_den_plan: offene.len() == 2,
            },
        ))
    }

    /// Entfernt ein Stück — und lässt alles andere liegen, wo es liegt.
    ///
    /// Bewusst ohne Nachrücken: ein Plan, bei dem das Entfernen eines Stücks
    /// alles danach verschiebt, ist beim ersten Versehen verloren.
    pub fn entfernen(&self, layout_id: i64, segment_id: i64) -> Result<(), AppError> {
        // **Erst nachsehen, dann merken** (#497). Der Fall, den
        // `EBV-PLAN-0001` selbst beschreibt, ist der häufigste hier: Die
        // Zeichnung im Fenster ist nicht mehr aktuell, und der Nutzer klickt auf
        // ein Stück, das es nicht mehr gibt. Entstünde dabei ein Stand, hätte er
        // danach ein Rückgängig, das sichtbar nichts tut — und einem
        // Rückgängig, das nichts tut, glaubt beim nächsten Mal niemand mehr.
        let gibt_es = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT 1 FROM track_segments WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![layout_id, segment_id],
                    |_| Ok(()),
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht prüfen.",
                    "The track piece could not be checked.",
                )
            })?;
        if gibt_es.is_none() {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                .with_detail(format!("plan_segment_not_found id={segment_id}")));
        }

        let entfernt = self
            .db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                merken(&tx, layout_id, Planschritt::Entfernen)?;
                let entfernt = tx.execute(
                    "DELETE FROM track_segments WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![layout_id, segment_id],
                )?;
                tx.commit()?;
                Ok(entfernt)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht entfernen.",
                    "The track piece could not be removed.",
                )
            })?;

        if entfernt == 0 {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                .with_detail(format!("plan_segment_not_found id={segment_id}")));
        }
        Ok(())
    }

    /// Beschriftet ein Gleisstück — oder nimmt die Beschriftung wieder weg (#494).
    ///
    /// Die Beschriftung ist der Unterschied zwischen einer Zeichnung und einem
    /// Plan: „Bahnhof Nord", „Abstellgruppe". Die Spalte gibt es seit 1.5.0,
    /// geschrieben wurde sie bis 1.5.1 nie.
    ///
    /// Sie ist eine **Nutzereingabe** und wird als solche behandelt: beschnitten
    /// wie jeder Name, in der Länge begrenzt ([`MAX_BESCHRIFTUNG`]) und auf
    /// Steuerzeichen geprüft. Leer heißt „keine" und nicht „drei Leerzeichen".
    pub fn beschriften(
        &self,
        layout_id: i64,
        segment_id: i64,
        label: Option<&str>,
    ) -> Result<(), AppError> {
        let beschriftung = pruefe_beschriftung(label)?;
        // **Erst nachsehen, dann merken** (#497), aus demselben Grund wie beim
        // Entfernen: ein Stand zu einer Handlung, die gar nicht stattfand, wäre
        // ein Rückgängig, das sichtbar nichts tut.
        self.pruefe_stueck(layout_id, segment_id)?;

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                merken(&tx, layout_id, Planschritt::Beschriften)?;
                tx.execute(
                    "UPDATE track_segments SET label = ?3 \
                     WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![layout_id, segment_id, beschriftung],
                )?;
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Beschriftung ließ sich nicht speichern.",
                    "The caption could not be saved.",
                )
            })?;

        tracing::info!(layout_id, segment_id, "Gleisstück beschriftet");
        Ok(())
    }

    /// Was an einem Gleisstück hängt — die Zahl vor der Rückfrage (#496).
    ///
    /// Erst sehen, dann tun. Ohne diese Auskunft müsste die Oberfläche raten,
    /// wie viele Stücke ein Verschieben mitnimmt — oder es dem Nutzer erst
    /// hinterher zeigen.
    pub fn anhang(&self, layout_id: i64, segment_id: i64) -> Result<Anhangauskunft, AppError> {
        let alle = self.nur_geometrie(layout_id)?;
        if !alle.iter().any(|segment| segment.id == segment_id) {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                .with_detail(format!("plan_segment_not_found id={segment_id}")));
        }

        let anhang = gleis::anhang(&alle, segment_id);
        Ok(Anhangauskunft {
            mitgehende: anhang.segmente.len(),
            segmente: anhang.segmente,
            im_kreis: anhang.im_kreis,
        })
    }

    /// Verschiebt ein gelegtes Stück an ein anderes offenes Ende (#496).
    ///
    /// # Warum nicht frei mit der Maus
    ///
    /// Weil „gesteckt, nicht gezeichnet" sonst aufhörte zu gelten. Verschoben
    /// wird an ein **anderes offenes Ende**; wo das Stück dann liegt, rechnet
    /// weiterhin [`super::gleis`] und nicht die Mausgenauigkeit.
    ///
    /// # Was mit dem Anhang geschieht
    ///
    /// Alles, was an diesem Stück hängt, geht mit — als **eine starre
    /// Bewegung**. Die Stücke liegen danach untereinander genau so wie vorher;
    /// nichts wird neu gerechnet und dabei ein zweites Mal gerundet.
    ///
    /// Hängt etwas und sagt der Aufrufer nichts zu, wird abgewiesen
    /// (`EBV-PLAN-0016`). Ein Verschieben, das die Kette zerreißt, ohne es zu
    /// sagen, ist schlimmer als kein Verschieben — der Nutzer sähe den Bruch
    /// erst, wenn er die Stelle wiederfindet.
    ///
    /// Und die Zusage nennt **die Stücke, die er gesehen hat**: Hängt inzwischen
    /// etwas anderes daran, wird ebenfalls abgewiesen (`EBV-PLAN-0020`, siehe
    /// [`Anhangzusage`]).
    pub fn verschieben(
        &self,
        layout_id: i64,
        segment_id: i64,
        ziel: Endkennung,
        zusage: &Anhangzusage,
    ) -> Result<Umbaubericht, AppError> {
        let alle = self.nur_geometrie(layout_id)?;
        let stueck = alle
            .iter()
            .find(|segment| segment.id == segment_id)
            .ok_or_else(|| {
                AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                    .with_detail(format!("plan_segment_not_found id={segment_id}"))
            })?;

        // Dieselbe Unterscheidung wie beim Ansetzen und beim Schließen: ein
        // Stück, das es nicht gibt, ein Ende, das dieses Stück nicht hat, und
        // ein Ende, an dem schon etwas liegt, sind drei verschiedene Auskünfte.
        let offene = gleis::offene_enden(&alle);
        let ziel_ende = offenes_ende(&alle, &offene, ziel)?;
        let ziel_lage = ziel_ende.lage;
        let gehoben = ziel_ende.hoehe_mm - stueck.hoehe.anfang_mm;

        let anhang = gleis::anhang(&alle, segment_id);
        if ziel.segment_id == segment_id || anhang.segmente.contains(&ziel.segment_id) {
            return Err(
                AppError::new(&catalog::PLAN_MOVE_INTO_CHAIN).with_detail(format!(
                    "plan_move_into_chain segment={segment_id} ziel={}",
                    ziel.segment_id
                )),
            );
        }
        if anhang.im_kreis {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_IN_CIRCUIT)
                .with_detail(format!("plan_segment_in_circuit id={segment_id}")));
        }
        // **Erst die Zusage gegen das halten, was jetzt hängt** (#496,
        // Nachlese): Der Nutzer hat eine Zahl und eine Hervorhebung gesehen;
        // beides gilt nur für den Anhang von damals.
        zusage.pruefe_aktuell(&anhang.segmente)?;
        if !anhang.segmente.is_empty() && !zusage.deckt_anhang() {
            return Err(
                AppError::new(&catalog::PLAN_CHAIN_ATTACHED).with_detail(format!(
                    "plan_chain_attached id={segment_id} anhang={}",
                    anhang.segmente.len()
                )),
            );
        }

        let bewegung = Bewegung {
            von: stueck.lage,
            nach: ziel_lage,
        };
        let neue = verruecken(
            &alle,
            &bewegung,
            std::iter::once(segment_id).chain(anhang.segmente.iter().copied()),
        );
        let bauform = stueck.bauform;
        let hoehe = stueck.hoehe.angehoben(gehoben);

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Erst nach jeder Prüfung und unmittelbar vor dem Schreiben
                // (#497) — und **in derselben Transaktion**, damit ein Abbruch
                // mittendrin nicht einen Stand zu einer Änderung hinterlässt,
                // die es nie gab.
                merken(&tx, layout_id, Planschritt::Verschieben)?;
                for (id, lage) in &neue {
                    tx.execute(
                        "UPDATE track_segments SET x_mm = ?3, y_mm = ?4, heading_deg = ?5, \
                         height_start_mm = height_start_mm + ?6, \
                         height_end_mm = height_end_mm + ?6 \
                         WHERE layout_id = ?1 AND id = ?2",
                        rusqlite::params![
                            layout_id,
                            id,
                            lage.x_mm,
                            lage.y_mm,
                            lage.richtung_grad,
                            gehoben
                        ],
                    )?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht verschieben.",
                    "The track piece could not be moved.",
                )
            })?;

        tracing::info!(
            layout_id,
            segment_id,
            mitgegangen = anhang.segmente.len(),
            "Gleisstück verschoben"
        );
        Ok(Umbaubericht {
            segment: Segment {
                id: segment_id,
                lage: ziel_lage,
                bauform,
                hoehe,
            },
            mitgegangen: anhang.segmente.len(),
        })
    }

    /// Ändert Bauform oder Datensatz eines gelegten Stücks (#496).
    ///
    /// # Warum der Anhang nachrücken muss
    ///
    /// Weil die Nachfolger **absolut** liegen: gespeichert wird das Ergebnis
    /// der Rechnung, nicht die Kette. Wird aus einer Geraden zu 188 mm eine zu
    /// 230 mm, läge das nächste Stück ohne Nachrücken 42 mm im Gleis.
    ///
    /// Jedes vordere Ende wird **einzeln** geführt: bei einer Weiche wandert
    /// das Stammende anders als der Abzweig, und eine gemeinsame Bewegung für
    /// beide gäbe es nur, wenn sie sich gleich bewegten.
    ///
    /// # Was nicht bewegt, braucht keine Rückfrage
    ///
    /// Nur den Datensatz zu wechseln rührt kein Ende an. Dafür eine Zusage zu
    /// verlangen wäre eine Warnung, die man wegklickt — und die nächste, die
    /// zählt, gleich mit. [`Anhangzusage::Keine`] genügt dafür.
    ///
    /// `item_id` wird **gesetzt** und nicht ergänzt, wie beim Ansetzen: wer den
    /// Datensatz behalten will, schickt ihn mit.
    pub fn umbauen(
        &self,
        layout_id: i64,
        segment_id: i64,
        bauform: &Bauform,
        item_id: Option<i64>,
        zusage: &Anhangzusage,
    ) -> Result<Umbaubericht, AppError> {
        self.umbauen_in(layout_id, segment_id, bauform, item_id, None, zusage)
    }

    pub(crate) fn umbauen_in(
        &self,
        layout_id: i64,
        segment_id: i64,
        bauform: &Bauform,
        item_id: Option<i64>,
        artikel: Option<&str>,
        zusage: &Anhangzusage,
    ) -> Result<Umbaubericht, AppError> {
        let sammlung = self.sammlung_der_anlage(layout_id)?;
        if let Some(id) = item_id {
            self.pruefe_datensatz(id, sammlung)?;
        }
        pruefe_masse(bauform)?;

        let alle = self.nur_geometrie(layout_id)?;
        let stueck = alle
            .iter()
            .find(|segment| segment.id == segment_id)
            .ok_or_else(|| {
                AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                    .with_detail(format!("plan_segment_not_found id={segment_id}"))
            })?;

        // An end that stays where it is moves nothing — not even in a closed
        // circuit, where a turnout may take the place of a straight as long.
        let zweige = [1u8, 2, 3].map(|nummer| {
            let vorher = gleis::endlage(stueck.lage, &stueck.bauform, nummer);
            let nachher = gleis::endlage(stueck.lage, bauform, nummer);
            let bleibt = matches!((vorher, nachher), (Some(vorher), Some(nachher))
                if vorher.deckt_sich(nachher));
            let mitglieder = if bleibt {
                Vec::new()
            } else {
                gleis::zweig(&alle, segment_id, nummer)
            };
            (nummer, mitglieder)
        });
        let anhang = gleis::anhang(&alle, segment_id);
        // Ein Stück, dessen beide vorderen Zweige sich wiederfinden, liegt in
        // einem Kreis: zwei verschiedene Bewegungen auf dieselben Stücke
        // anzuwenden ginge nicht, und eine gemeinsame gibt es nicht.
        let bewegt_etwas = zweige.iter().any(|(_, mitglieder)| !mitglieder.is_empty());
        let im_kreis = (bewegt_etwas && anhang.im_kreis) || {
            let mut gesehen = std::collections::HashSet::new();
            zweige
                .iter()
                .flat_map(|(_, mitglieder)| mitglieder)
                .any(|id| !gesehen.insert(*id))
        };
        if im_kreis {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_IN_CIRCUIT)
                .with_detail(format!("plan_segment_in_circuit id={segment_id}")));
        }

        // Dieselbe Bindung wie beim Verschieben: Die Rückfrage hat eine Zahl
        // genannt und Stücke hervorgehoben; hängt inzwischen etwas anderes
        // daran, gilt die Zusage nicht mehr (#496, Nachlese).
        zusage.pruefe_aktuell(&anhang.segmente)?;

        let mut neue: Vec<(i64, Lage)> = Vec::new();
        for (nummer, mitglieder) in &zweige {
            if mitglieder.is_empty() {
                continue;
            }
            let (Some(vorher), Some(nachher)) = (
                gleis::endlage(stueck.lage, &stueck.bauform, *nummer),
                gleis::endlage(stueck.lage, bauform, *nummer),
            ) else {
                return Err(
                    AppError::new(&catalog::PLAN_END_WOULD_VANISH).with_detail(format!(
                        "plan_end_would_vanish id={segment_id} nummer={nummer}"
                    )),
                );
            };
            let bewegung = Bewegung {
                von: vorher,
                nach: nachher,
            };
            if !bewegung.bewegt() {
                continue;
            }
            if !zusage.deckt_anhang() {
                return Err(
                    AppError::new(&catalog::PLAN_CHAIN_ATTACHED).with_detail(format!(
                        "plan_chain_attached id={segment_id} anhang={}",
                        mitglieder.len()
                    )),
                );
            }
            neue.extend(verruecken(&alle, &bewegung, mitglieder.iter().copied()));
        }

        let (kind, laenge, radius, winkel) = bauform.teile();
        let lage = stueck.lage;
        let hoehe = stueck.hoehe;

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Erst nach jeder Prüfung und unmittelbar vor dem Schreiben
                // (#497) — und in derselben Transaktion wie der Umbau selbst.
                merken(&tx, layout_id, Planschritt::Umbauen)?;
                tx.execute(
                    "UPDATE track_segments SET kind = ?3, length_mm = ?4, radius_mm = ?5, \
                     angle_deg = ?6, item_id = ?7, article = ?8 \
                     WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![
                        layout_id, segment_id, kind, laenge, radius, winkel, item_id, artikel
                    ],
                )?;
                for (id, lage) in &neue {
                    tx.execute(
                        "UPDATE track_segments SET x_mm = ?3, y_mm = ?4, heading_deg = ?5 \
                         WHERE layout_id = ?1 AND id = ?2",
                        rusqlite::params![layout_id, id, lage.x_mm, lage.y_mm, lage.richtung_grad],
                    )?;
                }
                tx.commit()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht umbauen.",
                    "The track piece could not be changed.",
                )
            })?;

        tracing::info!(
            layout_id,
            segment_id,
            kind,
            mitgegangen = neue.len(),
            "Gleisstück umgebaut"
        );
        Ok(Umbaubericht {
            segment: Segment {
                id: segment_id,
                lage,
                bauform: *bauform,
                hoehe,
            },
            mitgegangen: neue.len(),
        })
    }

    /// Nur die Geometrie eines Plans — ohne die Datensätze dazuzuholen.
    pub(crate) fn nur_geometrie(&self, layout_id: i64) -> Result<Vec<Segment>, AppError> {
        Ok(self
            .rohe_segmente(layout_id)?
            .into_iter()
            .map(|zeile| zeile.segment)
            .collect())
    }

    /// Ob es dieses Stück in diesem Plan überhaupt gibt.
    fn pruefe_stueck(&self, layout_id: i64, segment_id: i64) -> Result<(), AppError> {
        let gibt_es = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT 1 FROM track_segments WHERE layout_id = ?1 AND id = ?2",
                    rusqlite::params![layout_id, segment_id],
                    |_| Ok(()),
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gleisstück ließ sich nicht prüfen.",
                    "The track piece could not be checked.",
                )
            })?;

        if gibt_es.is_none() {
            return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
                .with_detail(format!("plan_segment_not_found id={segment_id}")));
        }
        Ok(())
    }

    /// Leert den ganzen Plan. Die Anlage und ihr Bestand bleiben.
    pub fn leeren(&self, layout_id: i64) -> Result<usize, AppError> {
        let entfernt = self
            .db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                merken(&tx, layout_id, Planschritt::Leeren)?;
                let entfernt = tx.execute(
                    "DELETE FROM track_segments WHERE layout_id = ?1",
                    [layout_id],
                )?;
                tx.execute("DELETE FROM plan_objects WHERE layout_id = ?1", [layout_id])?;
                tx.commit()?;
                Ok(entfernt)
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Gleisplan ließ sich nicht leeren.",
                    "The track plan could not be cleared.",
                )
            })?;

        tracing::info!(layout_id, entfernt, "Gleisplan geleert");
        Ok(entfernt)
    }

    /// Was der Plan als Ganzes hergibt.
    pub fn auskunft(&self, layout_id: i64) -> Result<Planauskunft, AppError> {
        let segmente: Vec<Segment> = self
            .rohe_segmente(layout_id)?
            .into_iter()
            .map(|zeile| zeile.segment)
            .collect();

        let offene = gleis::offene_enden(&segmente);
        Ok(Planauskunft {
            segmente: segmente.len(),
            geschlossen: offene.is_empty() && !segmente.is_empty(),
            offene_enden: offene,
            gesamtlaenge_mm: gleis::gesamtlaenge(&segmente),
            ausdehnung: ausdehnung_aller(&segmente),
        })
    }

    /// Die Zeichnung gegen den Bestand — der eigentliche Gewinn.
    pub fn bestandsabgleich(&self, layout_id: i64) -> Result<Bestandsabgleich, AppError> {
        let mut abgleich = Bestandsabgleich {
            zeilen: Vec::new(),
            ohne_datensatz: 0,
        };
        for teil in self.teileliste(layout_id)? {
            match teil.item_id {
                None => {
                    abgleich.ohne_datensatz += usize::try_from(teil.gebraucht).unwrap_or_default();
                }
                Some(item_id) => abgleich.zeilen.push(Abgleichzeile {
                    item_id,
                    name: teil.name,
                    soll: teil.gebraucht,
                    ist: teil.vorhanden,
                    // Nie negativ: wer mehr liegen hat, als er verbaut, hat
                    // Reserve und kein Problem.
                    fehlt: teil.fehlt,
                }),
            }
        }
        // Zwei Aufrufe, dieselbe Reihenfolge — eine Liste, die springt, glaubt
        // niemand.
        abgleich.zeilen.sort_by_key(|zeile| zeile.item_id);
        Ok(abgleich)
    }

    /// Was der Bestand je Artikel führt — verbaut **und** vorgesehen.
    ///
    /// „Vorgesehen" heißt: liegt in der Kiste, gehört hierher. Für die Frage
    /// „muss ich noch etwas kaufen" ist das dasselbe wie verbaut. „Fehlt noch"
    /// zählt nicht mit — das ist ja gerade die Aussage, dass es nicht da ist.
    pub(crate) fn bestand_je_artikel(
        &self,
        layout_id: i64,
    ) -> Result<std::collections::BTreeMap<i64, i64>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT item_id, sum(quantity) FROM layout_items \
                     WHERE layout_id = ?1 AND role IN ('verbaut', 'vorgesehen') \
                     GROUP BY item_id",
                )?;
                let raus: Result<std::collections::BTreeMap<i64, i64>, _> = stmt
                    .query_map([layout_id], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect();
                raus
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Bestand der Anlage ließ sich nicht lesen.",
                    "The stock of the layout could not be read.",
                )
            })
    }

    /// Was die Übernahme täte — ohne sie zu tun.
    ///
    /// Wie bei jedem Import: erst sehen, dann tun. Eine Übernahme, die
    /// stillschweigend den Bestand überschreibt, wäre eine zweite Wahrheit.
    pub fn uebernahme_vorschau(&self, layout_id: i64) -> Result<Uebernahmevorschau, AppError> {
        Ok(Uebernahmevorschau {
            zeilen: self
                .teileliste(layout_id)?
                .into_iter()
                .filter(|zeile| zeile.item_id.is_some() || zeile.artikel.is_some())
                .map(|zeile| Uebernahmezeile {
                    vorher: zeile.vorhanden,
                    nachher: zeile.gebraucht,
                    fehlt: zeile.fehlt,
                    item_id: zeile.item_id,
                    name: zeile.name,
                })
                .collect(),
        })
    }

    pub(crate) fn sammlung_der_anlage(&self, layout_id: i64) -> Result<i64, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT collection_id FROM layouts WHERE id = ?1",
                    [layout_id],
                    |row| row.get(0),
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Die Anlage ließ sich nicht laden.",
                    "The layout could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::LAYOUT_NOT_FOUND).with_detail("plan_layout_not_found")
            })
    }

    /// Ein Stück im Plan gehört in die Sammlung der Anlage.
    ///
    /// Dieselbe Grenze wie bei den Anlagen selbst (#433): sonst zeigt die
    /// Zeichnung ein Stück, das die offene Sammlung nicht enthält.
    pub(crate) fn pruefe_datensatz(
        &self,
        item_id: i64,
        collection_id: i64,
    ) -> Result<(), AppError> {
        let passt = self
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT 1 FROM items WHERE id = ?1 AND collection_id = ?2 \
                     AND deleted_at IS NULL",
                    rusqlite::params![item_id, collection_id],
                    |_| Ok(()),
                )
                .optional()
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der Datensatz ließ sich nicht prüfen.",
                    "The record could not be checked.",
                )
            })?;

        if passt.is_none() {
            return Err(AppError::new(&catalog::PLAN_ITEM_FOREIGN_COLLECTION)
                .with_detail("plan_item_other_collection"));
        }
        Ok(())
    }
}

/// Die Lage eines Endes, das wirklich offen ist (#495).
///
/// Drei verschiedene Antworten, und die Unterscheidung ist dieselbe wie beim
/// Ansetzen (#492): Ein Stück, das es nicht gibt, ein Ende, das dieses Stück
/// nicht hat, und ein Ende, an dem schon etwas liegt, sind drei verschiedene
/// Auskünfte. „Belegt" für ein Ende zu melden, das es gar nicht gibt, wäre
/// schlicht falsch — und schickte den Nutzer suchen, was er wegräumen soll.
pub(crate) fn offenes_ende(
    alle: &[Segment],
    offene: &[Ende],
    gesucht: Endkennung,
) -> Result<Ende, AppError> {
    if let Some(ende) = offene
        .iter()
        .find(|ende| ende.segment_id == gesucht.segment_id && ende.nummer == gesucht.nummer)
    {
        return Ok(*ende);
    }

    if !alle.iter().any(|segment| segment.id == gesucht.segment_id) {
        return Err(AppError::new(&catalog::PLAN_SEGMENT_NOT_FOUND)
            .with_detail(format!("plan_segment_not_found id={}", gesucht.segment_id)));
    }
    if !gleis::alle_enden_von(alle, gesucht.segment_id).contains(&gesucht.nummer) {
        return Err(AppError::new(&catalog::PLAN_END_NOT_FOUND)
            .with_detail(format!("plan_end_not_found nummer={}", gesucht.nummer)));
    }
    Err(
        AppError::new(&catalog::PLAN_END_OCCUPIED).with_detail(format!(
            "plan_end_occupied segment={} nummer={}",
            gesucht.segment_id, gesucht.nummer
        )),
    )
}

/// Wohin eine starre Bewegung die genannten Stücke bringt (#496).
///
/// Eine Kennung, die es nicht mehr gibt, fällt still weg: Sie stammt aus
/// derselben Abfrage, aus der die Lagen kommen, und kann dort gar nicht fehlen
/// — ein Fehlerpfad dafür wäre einer, den kein Test je erreicht.
fn verruecken(
    alle: &[Segment],
    bewegung: &Bewegung,
    kennungen: impl Iterator<Item = i64>,
) -> Vec<(i64, Lage)> {
    kennungen
        .filter_map(|id| {
            alle.iter()
                .find(|segment| segment.id == id)
                .map(|segment| (id, bewegung.auf(segment.lage)))
        })
        .collect()
}

/// Eine Beschriftung, wie sie in die Datenbank darf (#494).
///
/// Beschnitten, begrenzt, ohne Steuerzeichen. **Abgewiesen und nicht still
/// bereinigt**: Eine Eingabe, die anders wieder herauskommt, als sie
/// hineinging, ist eine Überraschung — und Überraschungen sind das, was diese
/// Anwendung ihrem Nutzer erspart.
///
/// Leer heißt „keine Beschriftung" und nicht „drei Leerzeichen" — dieselbe
/// Regel wie bei den Anlagen.
///
/// `pub(crate)`, weil das Einlesen einer `.ebvgleis`-Datei durch dieselbe
/// Prüfung muss (Nachlese zu #494). Sie ging bis dahin daran vorbei: eine
/// Beschriftung mit einem Steuerzeichen kam aus der Datei in die Zeichnung und
/// von dort in den SVG-Export — als ungültiges XML.
pub(crate) fn pruefe_beschriftung(label: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(text) = label else {
        return Ok(None);
    };
    let getrimmt = text.trim();
    if getrimmt.is_empty() {
        return Ok(None);
    }
    if getrimmt.chars().any(char::is_control) {
        return Err(AppError::new(&catalog::PLAN_LABEL_INVALID).with_detail("plan_label_invalid"));
    }
    let zeichen = getrimmt.chars().count();
    if zeichen > MAX_BESCHRIFTUNG {
        return Err(AppError::new(&catalog::PLAN_LABEL_TOO_LONG)
            .with_detail(format!("plan_label_too_long zeichen={zeichen}")));
    }
    Ok(Some(getrimmt.to_owned()))
}

/// Ob es dieses Gleisstück geben kann: sein Winkel und seine Maße.
///
/// Ein Bogen kann sich nicht einmal ganz herumbiegen (#466).
/// Es gibt kein solches Gleisstück, und die Zeichenfläche könnte es nicht
/// darstellen: ein einzelner SVG-Bogen endet bei 360° an seinem Anfang und wird
/// unsichtbar, darüber verliert er Umläufe. Ein voller Kreis entsteht aus
/// mehreren Bögen — zwölf zu 30° zum Beispiel.
pub(crate) fn pruefe_masse(bauform: &Bauform) -> Result<(), AppError> {
    let winkel = match bauform {
        Bauform::Bogen { winkel_grad, .. }
        | Bauform::Weiche { winkel_grad, .. }
        | Bauform::Bogenweiche { winkel_grad, .. }
        | Bauform::Dreiwegweiche { winkel_grad, .. }
        | Bauform::Kreuzung { winkel_grad, .. }
        | Bauform::Kreuzungsweiche { winkel_grad, .. } => *winkel_grad,
        _ => 0.0,
    };
    if !winkel.is_finite() || winkel.abs() >= 360.0 {
        return Err(AppError::new(&catalog::PLAN_ANGLE_OUT_OF_RANGE)
            .with_detail(format!("plan_angle_out_of_range winkel={winkel}")));
    }
    // Längen und Radien, die auf keine Anlage passen (#593): Die Zeichenfläche
    // müsste sie unterbringen, und das Rechnen damit hört irgendwann auf.
    let (_, laenge, radius, _) = bauform.teile();
    if [laenge, radius]
        .into_iter()
        .flatten()
        .any(|mass| !(0.0..=50_000.0).contains(&mass))
    {
        return Err(AppError::new(&catalog::PLAN_VALUE_OUT_OF_RANGE).with_detail("plan_dimension"));
    }
    Ok(())
}

/// Höhen von einem tiefen Keller bis unter jede Decke.
pub(crate) fn pruefe_hoehe(hoehen: &[f64]) -> Result<(), AppError> {
    if hoehen
        .iter()
        .all(|hoehe| (-2_000.0..=5_000.0).contains(hoehe))
    {
        Ok(())
    } else {
        Err(AppError::new(&catalog::PLAN_VALUE_OUT_OF_RANGE).with_detail("plan_height"))
    }
}

pub(crate) fn fehlschlag(fehler: &rusqlite::Error, grund: &str, grund_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(grund.to_owned(), grund_en.to_owned())
}

#[cfg(test)]
mod naht {
    use super::*;

    /// Jede Bauform überlebt den Weg durch die Datenbank.
    ///
    /// Wie bei den Rollen (#417): hin als Text, zurück als Bauform. Liefe das
    /// auseinander, würde aus einer gespeicherten Weiche beim nächsten Öffnen
    /// eine Gerade — und die Zeichnung sähe anders aus als beim Schließen.
    #[test]
    fn jede_bauform_ueberlebt_den_weg_durch_die_datenbank() {
        let formen = [
            Bauform::Gerade { laenge_mm: 188.0 },
            Bauform::Bogen {
                radius_mm: 437.5,
                winkel_grad: 30.0,
            },
            Bauform::Weiche {
                laenge_mm: 200.0,
                radius_mm: 900.0,
                winkel_grad: 15.0,
            },
            Bauform::Kreuzung {
                laenge_mm: 188.0,
                winkel_grad: 24.3,
            },
            // Laid the other way round, the angle is negative.
            Bauform::Kreuzungsweiche {
                laenge_mm: 188.0,
                winkel_grad: -24.3,
            },
            Bauform::Dreiwegweiche {
                laenge_mm: 188.0,
                radius_mm: 437.5,
                winkel_grad: 24.3,
            },
            Bauform::Bogenweiche {
                laenge_mm: 77.5,
                radius_mm: 360.0,
                winkel_grad: -30.0,
            },
            Bauform::Prellbock,
            Bauform::Flex {
                laenge_mm: 900.0,
                radius_mm: 1200.0,
            },
        ];

        for form in formen {
            let (kind, laenge, radius, winkel) = form.teile();
            assert_eq!(
                Bauform::aus_teilen(kind, laenge, radius, winkel),
                form,
                "In der Datenbank steht „{kind}“, zurückgelesen wird daraus etwas anderes"
            );
        }
    }
}
