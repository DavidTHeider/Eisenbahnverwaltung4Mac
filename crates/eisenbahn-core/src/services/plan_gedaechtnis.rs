//! Das Gedächtnis des Gleisplans (#497).
//!
//! # Warum es das gibt
//!
//! Für den Gleisplan gibt es keinen Papierkorb. `plan_clear` und `plan_import`
//! ersetzen die ganze Zeichnung in einem Zug und waren bis 1.5.0 unumkehrbar —
//! die Oberfläche kündigte beides ausdrücklich als endgültig an. Z-4 verlangt
//! „kein Datenverlust"; eine Stunde Arbeit, die ein Klick auslöscht, ist genau
//! der Fall, den das meint. Mit dieser Fassung kommen Entfernen, Verschieben
//! und Verbinden dazu, und damit wird aus dem Sonderfall der Normalfall.
//!
//! # Was hier **nicht** steht
//!
//! Kein allgemeines Rückgängig über die ganze Anwendung. Das
//! Rückgängig im Formular gehört der Oberfläche; es hängt
//! am ausgewählten Datensatz und weiß von einer Zeichnung nichts. Zwei
//! Gedächtnisse nebeneinander sind hier die ehrlichere Lösung als eines, das
//! beides zu können vorgibt: Cmd+Z im Formular meint das Feld, das man gerade
//! getippt hat, und Cmd+Z am Plan meint das Stück, das man gerade gesetzt hat.
//!
//! # Die Gestalt
//!
//! Zwei Stapel in einer Tabelle (`db/migrations.rs`, Migration 12):
//!
//! ```text
//!   zurueck        vor
//!   ┌───────┐      ┌───────┐
//!   │ …     │      │       │   zuruecknehmen:  zurueck ──▶ jetzt ──▶ vor
//!   │ Stand │      │       │   wiederholen:    vor     ──▶ jetzt ──▶ zurueck
//!   └───────┘      └───────┘   neue Handlung:  jetzt   ──▶ zurueck, vor leeren
//! ```
//!
//! Gemerkt wird der **ganze** Stand und nicht der einzelne Schritt. Ein
//! Änderungsprotokoll wäre sparsamer und ist nur so gut wie seine
//! Vollständigkeit: eine Operation, die jemand einzutragen vergisst, macht das
//! ganze Protokoll falsch — unbemerkt, bis es gebraucht wird. Ein voller Stand
//! ist stumpf und stimmt immer.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{catalog, AppError};

use super::plan::PlanService;
use super::plan_objekte::Planobjekt;

/// Wie viele Schritte das Gedächtnis je Anlage zurückreicht.
///
/// Fifty: with the mouse every small move is a step of its own, and somebody
/// trying things out for a while should find the way back. The limit also caps
/// what the collection file carries along — a large plan takes about a hundred
/// kilobytes per step, so five megabytes at worst.
///
/// Die Zahl steht hier und in `docs/Funktionen.md`; `historie` gibt sie mit
/// heraus, damit die Oberfläche sie nicht abschreiben muss.
pub const TIEFE: usize = 50;

/// Welche Handlung einen Stand hinterlassen hat.
///
/// Für die Auskunft, nicht für die Rechnung: Zurückgespielt wird immer der
/// ganze Stand, gleichgültig, was ihn ausgelöst hat. Die Oberfläche kann damit
/// sagen, was ein Cmd+Z gleich rückgängig macht — „Ansetzen" oder „Plan
/// leeren" sind sehr verschiedene Zusagen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Planschritt {
    /// Ein Stück angesetzt (`plan_append`) oder eine Lücke geschlossen
    /// (`plan_close`) — beides legt ein Stück dazu (#495).
    Ansetzen,
    /// Ein Stück entfernt (`plan_remove`).
    Entfernen,
    /// Den ganzen Plan geleert (`plan_clear`).
    Leeren,
    /// Einen Plan eingelesen und damit ersetzt (`plan_import`).
    Einlesen,
    /// Ein Stück an ein anderes offenes Ende verschoben (`plan_move`, #496).
    Verschieben,
    /// Bauform oder Datensatz eines gelegten Stücks geändert
    /// (`plan_update_shape`, #496).
    Umbauen,
    /// Ein Stück beschriftet (`plan_set_label`, #494).
    Beschriften,
    Drehen,
    Verdoppeln,
    Spiegeln,
    Hoehe,
    Objekt,
}

impl Planschritt {
    /// Wie er in der Datenbank steht.
    ///
    /// Als Text und nicht als Zahl, wie überall hier: wer die Datei von Hand
    /// ansieht, soll lesen können, was dasteht.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ansetzen => "ansetzen",
            Self::Entfernen => "entfernen",
            Self::Leeren => "leeren",
            Self::Einlesen => "einlesen",
            Self::Verschieben => "verschieben",
            Self::Umbauen => "umbauen",
            Self::Beschriften => "beschriften",
            Self::Drehen => "drehen",
            Self::Verdoppeln => "verdoppeln",
            Self::Spiegeln => "spiegeln",
            Self::Hoehe => "hoehe",
            Self::Objekt => "objekt",
        }
    }

    /// Aus dem, was in der Datenbank steht.
    ///
    /// Ein unbekannter Wert wird zu `Ansetzen` und **nicht** zu einem Fehler —
    /// derselbe Gedanke wie bei [`super::layout::Rolle::aus`]: Ein Gedächtnis,
    /// das sich wegen einer unerwarteten Beschriftung nicht mehr öffnen lässt,
    /// ist schlimmer als eines, das den Schritt falsch benennt. Zurückgespielt
    /// wird ohnehin der ganze Stand.
    #[must_use]
    pub fn aus(text: &str) -> Self {
        match text {
            "entfernen" => Self::Entfernen,
            "leeren" => Self::Leeren,
            "einlesen" => Self::Einlesen,
            "verschieben" => Self::Verschieben,
            "umbauen" => Self::Umbauen,
            "beschriften" => Self::Beschriften,
            "drehen" => Self::Drehen,
            "verdoppeln" => Self::Verdoppeln,
            "spiegeln" => Self::Spiegeln,
            "hoehe" => Self::Hoehe,
            "objekt" => Self::Objekt,
            _ => Self::Ansetzen,
        }
    }
}

/// Wie weit das Gedächtnis einer Anlage in beide Richtungen reicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Planhistorie {
    /// Die Grenze, die gilt — [`TIEFE`].
    pub tiefe: usize,
    /// Wie viele Schritte sich zurücknehmen lassen.
    pub zurueck: usize,
    /// Wie viele sich wiederholen lassen.
    pub vor: usize,
    /// Welcher Schritt als Nächstes zurückgenommen würde.
    pub naechster_zurueck: Option<Planschritt>,
    /// Welcher als Nächstes wiederholt würde.
    pub naechster_vor: Option<Planschritt>,
}

/// Was eine Rücknahme oder eine Wiederholung getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Ruecknahmebericht {
    /// Welcher Schritt zurückgenommen beziehungsweise wiederholt wurde.
    pub schritt: Planschritt,
    /// Wie viele Stücke der Plan danach hat.
    pub segmente: usize,
}

/// Ein Gleisstück, wie es in einem gemerkten Stand steht.
///
/// Eigene Gestalt und nicht [`super::gleis::Segment`]: Der Stand muss alles
/// tragen, was in der Zeile stand — auch `item_id`, `label` und `position`,
/// die das Fachobjekt nicht kennt. Und er muss über Fassungen hinweg lesbar
/// bleiben, deshalb steht jede Zahl einzeln da und nicht als verschachtelte
/// Aufzählung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Standsegment {
    /// Missing in what was remembered before 1.6.
    #[serde(default)]
    id: Option<i64>,
    kind: String,
    #[serde(default)]
    length_mm: Option<f64>,
    #[serde(default)]
    radius_mm: Option<f64>,
    #[serde(default)]
    angle_deg: Option<f64>,
    x_mm: f64,
    y_mm: f64,
    heading_deg: f64,
    #[serde(default)]
    item_id: Option<i64>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    height_start_mm: f64,
    #[serde(default)]
    height_end_mm: f64,
    #[serde(default)]
    article: Option<String>,
    position: i64,
}

/// One remembered plan as it is read back.
///
/// Up to 1.5.2 a snapshot was the bare list of pieces. Those lie in existing
/// collections and must still be undoable.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum GemerkterStand {
    Nurgleise(Vec<Standsegment>),
    Ganz {
        segmente: Vec<Standsegment>,
        objekte: Vec<Planobjekt>,
    },
}

impl GemerkterStand {
    fn teile(self) -> (Vec<Standsegment>, Vec<Planobjekt>) {
        match self {
            Self::Nurgleise(segmente) => (segmente, Vec::new()),
            Self::Ganz { segmente, objekte } => (segmente, objekte),
        }
    }
}

#[derive(Debug, Serialize)]
struct ZuMerken<'a> {
    segmente: &'a [Standsegment],
    objekte: &'a [Planobjekt],
}

/// Ein Plan, wie er gemerkt wird: der Text und wie viele Stücke darin liegen.
///
/// Die Zahl reist mit, statt aus dem Text zurückgerechnet zu werden. Sonst
/// müsste [`ablegen`] das eben Geschriebene wieder auseinandernehmen — und
/// hätte an dieser Stelle einen Fehlerfall zu behandeln, den es nicht geben
/// kann.
#[derive(Debug, Clone)]
struct Stand {
    json: String,
    segmente: usize,
}

/// Merkt sich den Plan, wie er **jetzt** aussieht — vor einer Änderung.
///
/// Wird von jeder verändernden Planoperation gerufen, unmittelbar vor dem
/// Schreiben und nach jeder Prüfung. `services_plan_gedaechtnis.rs` hält mit
/// einem Wächter fest, dass keine Operation das vergisst.
///
/// Der Weg nach vorn wird dabei weggeräumt: Wer zurückgeht und dann etwas
/// anderes tut, hat eine neue Geschichte, und die alte Zukunft passt nicht mehr
/// dazu.
///
/// # Warum das eine **Verbindung** entgegennimmt und keine eigene öffnet
///
/// Weil der Schnappschuss und die Änderung sonst zwei Vorgänge wären (Nachlese
/// zu #497). Bis dahin öffnete diese Funktion eine eigene Transaktion und
/// schloss sie ab; erst danach begann die Transaktion des Verschiebens oder
/// Umbauens. Scheiterte die zweite, blieb ein gemerkter Stand zu einer Änderung
/// liegen, die nie stattgefunden hatte — **und ein vorhandener
/// Wiederholen-Zweig war dabei schon gelöscht.** Zwischen beiden Transaktionen
/// passte außerdem ein zweiter Schreiber hindurch, dessen Arbeit dann im
/// falschen Stand stand.
///
/// Der Aufrufer öffnet deshalb **eine** Transaktion und reicht sie hier herein.
/// Rollt sie zurück, rollt der Stand mit zurück.
pub(crate) fn merken(
    conn: &Connection,
    layout_id: i64,
    schritt: Planschritt,
) -> Result<(), rusqlite::Error> {
    let stand = stand_aus(conn, layout_id)?;
    ablegen(conn, layout_id, "zurueck", schritt, &stand)?;
    conn.execute(
        "DELETE FROM plan_snapshots WHERE layout_id = ?1 AND stack = 'vor'",
        [layout_id],
    )?;
    stutzen(conn, layout_id, "zurueck")?;
    Ok(())
}

impl PlanService<'_> {
    /// Nimmt den letzten Schritt zurück.
    pub fn zuruecknehmen(&self, layout_id: i64) -> Result<Ruecknahmebericht, AppError> {
        self.umschalten(layout_id, Richtung::Zurueck)
    }

    /// Und wiederholt ihn.
    pub fn wiederholen(&self, layout_id: i64) -> Result<Ruecknahmebericht, AppError> {
        self.umschalten(layout_id, Richtung::Vor)
    }

    /// Wie weit das Gedächtnis dieser Anlage reicht.
    pub fn historie(&self, layout_id: i64) -> Result<Planhistorie, AppError> {
        let (zurueck, naechster_zurueck) = self.stapel(layout_id, "zurueck")?;
        let (vor, naechster_vor) = self.stapel(layout_id, "vor")?;

        Ok(Planhistorie {
            tiefe: TIEFE,
            zurueck,
            vor,
            naechster_zurueck,
            naechster_vor,
        })
    }

    /// Wie viele Stände ein Stapel führt und welcher obenauf liegt.
    fn stapel(
        &self,
        layout_id: i64,
        stapel: &str,
    ) -> Result<(usize, Option<Planschritt>), AppError> {
        self.datenbank()
            .with_connection(|conn| {
                let anzahl: i64 = conn.query_row(
                    "SELECT count(*) FROM plan_snapshots WHERE layout_id = ?1 AND stack = ?2",
                    rusqlite::params![layout_id, stapel],
                    |row| row.get(0),
                )?;
                let oben: Option<String> = conn
                    .query_row(
                        "SELECT step FROM plan_snapshots WHERE layout_id = ?1 AND stack = ?2 \
                         ORDER BY id DESC LIMIT 1",
                        rusqlite::params![layout_id, stapel],
                        |row| row.get(0),
                    )
                    .optional()?;
                Ok((
                    usize::try_from(anzahl).unwrap_or(0),
                    oben.as_deref().map(Planschritt::aus),
                ))
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Das Gedächtnis ließ sich nicht lesen.",
                    "The undo history could not be read.",
                )
            })
    }

    /// Der gemeinsame Kern von Zurücknehmen und Wiederholen.
    ///
    /// Beide sind dieselbe Bewegung in verschiedene Richtungen: den obersten
    /// Stand des einen Stapels holen, den jetzigen auf den anderen legen, jenen
    /// einspielen. Sie zweimal zu schreiben hieße, den Fehler zweimal machen zu
    /// können.
    fn umschalten(
        &self,
        layout_id: i64,
        richtung: Richtung,
    ) -> Result<Ruecknahmebericht, AppError> {
        // **Alles in einer Transaktion**, aus demselben Grund wie bei [`merken`]:
        // Zwischen „den jetzigen Stand lesen" und „ihn auf den Gegenstapel
        // legen" passte sonst ein zweiter Schreiber, dessen Arbeit dann weder
        // im Plan noch im Gedächtnis stünde.
        let ausgang = self
            .datenbank()
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                let Some((id, schritt, stand)) = tx
                    .query_row(
                        "SELECT id, step, plan_json FROM plan_snapshots \
                         WHERE layout_id = ?1 AND stack = ?2 ORDER BY id DESC LIMIT 1",
                        rusqlite::params![layout_id, richtung.stapel()],
                        |row| {
                            Ok((
                                row.get::<_, i64>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, String>(2)?,
                            ))
                        },
                    )
                    .optional()?
                else {
                    return Ok(Ausgang::LeererStapel);
                };

                let schritt = Planschritt::aus(&schritt);
                // **Vor** jedem Schreiben entpacken: Ein unlesbarer Stand soll
                // den vorhandenen Plan nicht anrühren und mit seiner eigenen
                // Meldung scheitern — nicht mit „Datenbank nicht erreichbar".
                //
                // Und er fällt dabei weg. Bliebe er liegen, stünde er beim
                // nächsten Versuch wieder obenauf: Der Nutzer käme nie an ihm
                // vorbei, und das Gedächtnis dieser Anlage wäre dauerhaft
                // blockiert statt um einen Schritt ärmer. Verloren geht nichts,
                // was noch zu lesen wäre — genau das sagt auch die
                // Handlungsempfehlung von `EBV-PLAN-0010`.
                let Ok(gemerkt) = serde_json::from_str::<GemerkterStand>(&stand) else {
                    tx.execute("DELETE FROM plan_snapshots WHERE id = ?1", [id])?;
                    tx.commit()?;
                    return Ok(Ausgang::Unlesbar(id));
                };

                // Der jetzige Stand geht auf den Gegenstapel — sonst wäre die
                // Rücknahme selbst die eine Handlung ohne Weg zurück.
                let jetzt = stand_aus(&tx, layout_id)?;
                ablegen(&tx, layout_id, richtung.gegenstapel(), schritt, &jetzt)?;
                stutzen(&tx, layout_id, richtung.gegenstapel())?;
                tx.execute("DELETE FROM plan_snapshots WHERE id = ?1", [id])?;
                let (segmente, objekte) = gemerkt.teile();
                let gelegt = einspielen(&tx, layout_id, &segmente)?;
                super::plan_objekte::einspielen(&tx, layout_id, &objekte)?;
                tx.commit()?;
                Ok(Ausgang::Umgeschaltet(schritt, gelegt))
            })
            .map_err(|fehler| {
                fehlschlag(
                    &fehler,
                    "Der gemerkte Stand ließ sich nicht einspielen.",
                    "The remembered state could not be restored.",
                )
            })?;

        let (schritt, gelegt) = match ausgang {
            Ausgang::LeererStapel => return Err(AppError::new(richtung.leerer_stapel())),
            Ausgang::Unlesbar(id) => {
                tracing::warn!(layout_id, "plan_memory_unreadable");
                return Err(AppError::new(&catalog::PLAN_MEMORY_UNREADABLE)
                    .with_detail(format!("plan_memory_unreadable id={id}")));
            }
            Ausgang::Umgeschaltet(schritt, gelegt) => (schritt, gelegt),
        };

        tracing::info!(
            layout_id,
            richtung = richtung.stapel(),
            schritt = schritt.as_str(),
            segmente = gelegt,
            "Gleisplan zurückgenommen"
        );
        Ok(Ruecknahmebericht {
            schritt,
            segmente: gelegt,
        })
    }
}

/// Wie ein Umschalten ausgegangen ist.
///
/// Drei Ausgänge, und zwei davon sind Fehler. Sie werden **außerhalb** der
/// Transaktion zu einem [`AppError`], damit die typisierte Meldung nicht durch
/// `failure_spec` läuft und als „Datenbank nicht erreichbar" herauskommt.
#[derive(Debug, Clone, Copy)]
enum Ausgang {
    LeererStapel,
    /// Der oberste Stand war nicht zu lesen und ist weggefallen.
    Unlesbar(i64),
    Umgeschaltet(Planschritt, usize),
}

/// Der Plan, wie er jetzt in der Datenbank steht, als JSON.
///
/// Unmittelbar aus `track_segments` und nicht über [`PlanService::segmente`]:
/// jenes holt zu jedem Stück den Datensatz dazu und lässt `item_id`, `label`
/// und `position` unter den Tisch fallen — genau die drei Angaben, die ein Stand
/// braucht, um die Zeile wiederherzustellen.
fn stand_aus(conn: &Connection, layout_id: i64) -> Result<Stand, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT kind, length_mm, radius_mm, angle_deg, x_mm, y_mm, heading_deg, \
         item_id, label, position, height_start_mm, height_end_mm, article, id \
         FROM track_segments \
         WHERE layout_id = ?1 ORDER BY position, id",
    )?;
    let segmente: Vec<Standsegment> = stmt
        .query_map([layout_id], |row| {
            Ok(Standsegment {
                kind: row.get(0)?,
                length_mm: row.get(1)?,
                radius_mm: row.get(2)?,
                angle_deg: row.get(3)?,
                x_mm: row.get(4)?,
                y_mm: row.get(5)?,
                heading_deg: row.get(6)?,
                item_id: row.get(7)?,
                label: row.get(8)?,
                position: row.get(9)?,
                height_start_mm: row.get(10)?,
                height_end_mm: row.get(11)?,
                article: row.get(12)?,
                id: row.get(13)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    // Für unsere eigenen Typen kann die Umwandlung nicht scheitern; der
    // Übersetzer weiß das nicht, und ein `unwrap` stünde im Produktivpfad. Sie
    // reist als Datenbankfehler weiter, weil sie mitten in der Transaktion der
    // Änderung steht — und die soll daran ganz zurückrollen, nicht halb.
    let objekte = super::plan_objekte::lesen(conn, layout_id)?;
    let json = serde_json::to_string(&ZuMerken {
        segmente: &segmente,
        objekte: &objekte,
    })
    .map_err(|fehler| rusqlite::Error::ToSqlConversionFailure(Box::new(fehler)))?;
    Ok(Stand {
        json,
        segmente: segmente.len(),
    })
}

/// In welche Richtung umgeschaltet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Richtung {
    Zurueck,
    Vor,
}

impl Richtung {
    /// Der Stapel, aus dem geholt wird.
    fn stapel(self) -> &'static str {
        match self {
            Self::Zurueck => "zurueck",
            Self::Vor => "vor",
        }
    }

    /// Und der, auf den der jetzige Stand gelegt wird.
    fn gegenstapel(self) -> &'static str {
        match self {
            Self::Zurueck => "vor",
            Self::Vor => "zurueck",
        }
    }

    /// Was gemeldet wird, wenn er leer ist.
    fn leerer_stapel(self) -> &'static crate::error::ErrorSpec {
        match self {
            Self::Zurueck => &catalog::PLAN_NOTHING_TO_UNDO,
            Self::Vor => &catalog::PLAN_NOTHING_TO_REDO,
        }
    }
}

/// Legt einen Stand auf einen Stapel.
fn ablegen(
    conn: &Connection,
    layout_id: i64,
    stapel: &str,
    schritt: Planschritt,
    stand: &Stand,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO plan_snapshots (layout_id, stack, step, plan_json, segments) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            layout_id,
            stapel,
            schritt.as_str(),
            stand.json,
            i64::try_from(stand.segmente).unwrap_or(i64::MAX),
        ],
    )?;
    Ok(())
}

/// Wirft weg, was über [`TIEFE`] hinausgeht — den ältesten zuerst.
///
/// Vergessen und nicht abweisen: Eine Grenze, die beim Überschreiten einen
/// Fehler wirft, hielte den Nutzer mitten in der Arbeit an, statt
/// den ersten zu vergessen.
fn stutzen(conn: &Connection, layout_id: i64, stapel: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "DELETE FROM plan_snapshots \
         WHERE layout_id = ?1 AND stack = ?2 AND id NOT IN ( \
             SELECT id FROM plan_snapshots WHERE layout_id = ?1 AND stack = ?2 \
             ORDER BY id DESC LIMIT ?3 \
         )",
        rusqlite::params![layout_id, stapel, i64::try_from(TIEFE).unwrap_or(i64::MAX)],
    )?;
    Ok(())
}

/// Spielt einen gemerkten Stand ein: alles weg, alles wieder hin.
///
/// In **einer** Transaktion, aus demselben Grund wie bei
/// [`PlanService::ersetzen`] (#462): Scheitert ein Schreibvorgang mittendrin,
/// wäre der alte Plan fort und der zurückgeholte halb da — und der Nutzer hätte
/// das mit einem Rückgängig ausgelöst.
///
/// The pieces keep their numbers: whoever has one selected must not find
/// another one selected after an undo. Numbers count across all layouts, so one
/// that a piece elsewhere has taken since is not used again — an undo that
/// fails would be worse than a selection that is lost.
fn einspielen(
    conn: &Connection,
    layout_id: i64,
    segmente: &[Standsegment],
) -> Result<usize, rusqlite::Error> {
    conn.execute(
        "DELETE FROM track_segments WHERE layout_id = ?1",
        [layout_id],
    )?;

    let mut gibt_es = conn.prepare("SELECT 1 FROM items WHERE id = ?1")?;
    let mut vergeben = conn.prepare("SELECT 1 FROM track_segments WHERE id = ?1")?;
    // Those that keep their number first: a number handed out in between could
    // be the one the next piece still needs.
    let mut reihe = Vec::with_capacity(segmente.len());
    let mut ohne = Vec::new();
    for segment in segmente {
        match segment.id {
            Some(id) if !vergeben.exists([id])? => reihe.push((segment, Some(id))),
            _ => ohne.push((segment, None)),
        }
    }
    reihe.append(&mut ohne);
    for (segment, id) in reihe {
        // Ein Datensatz kann seit dem Merken endgültig gelöscht worden sein.
        // Daran darf die Rücknahme nicht scheitern: Sonst kostete ein
        // aufgeräumter Papierkorb den ganzen Weg zurück. Das Stück kommt dann
        // ohne Datensatz wieder — ein gewöhnlicher Zustand, denn wer zeichnet,
        // bevor er kauft, hat lauter solche Stücke.
        let item_id = match segment.item_id {
            Some(id) => gibt_es.query_row([id], |_| Ok(())).optional()?.map(|()| id),
            None => None,
        };

        conn.execute(
            "INSERT INTO track_segments \
             (layout_id, item_id, kind, length_mm, radius_mm, angle_deg, \
              x_mm, y_mm, heading_deg, label, position, \
              height_start_mm, height_end_mm, article, id) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            rusqlite::params![
                layout_id,
                item_id,
                segment.kind,
                segment.length_mm,
                segment.radius_mm,
                segment.angle_deg,
                segment.x_mm,
                segment.y_mm,
                segment.heading_deg,
                segment.label,
                segment.position,
                segment.height_start_mm,
                segment.height_end_mm,
                segment.article,
                id,
            ],
        )?;
    }
    Ok(segmente.len())
}

fn fehlschlag(fehler: &rusqlite::Error, grund: &str, grund_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(grund.to_owned(), grund_en.to_owned())
}

#[cfg(test)]
mod naht {
    use super::*;

    /// Jeder Schritt überlebt den Weg durch die Datenbank.
    ///
    /// Wie bei den Rollen (#417) und den Bauformen (#443): hin als Text, zurück
    /// als Schritt. Liefe das auseinander, sagte die Oberfläche „Ansetzen
    /// rückgängig", während in Wahrheit ein geleerter Plan zurückkommt.
    #[test]
    fn jeder_schritt_ueberlebt_den_weg_durch_die_datenbank() {
        for schritt in [
            Planschritt::Ansetzen,
            Planschritt::Entfernen,
            Planschritt::Leeren,
            Planschritt::Einlesen,
            Planschritt::Verschieben,
            Planschritt::Umbauen,
            Planschritt::Beschriften,
        ] {
            assert_eq!(
                Planschritt::aus(schritt.as_str()),
                schritt,
                "In der Datenbank steht „{}“, zurückgelesen wird daraus etwas anderes",
                schritt.as_str()
            );
        }
    }
}
