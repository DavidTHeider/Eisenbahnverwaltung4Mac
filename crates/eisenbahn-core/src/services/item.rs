//! Records — the heart of the collection.
//!
//! Three things here are worth knowing before changing anything:
//!
//! * **Deleting is reversible.** A delete writes `deleted_at`; the row stays
//!   for 30 days (Z-4). Every read filters the trash out, so the rest of the
//!   application never has to think about it.
//! * **Areas are a field, not a table.** Moving a record between `Sammlung`,
//!   `Suchliste` and `Verkäufe` is an update, which is why it is instant and
//!   why nothing can be lost on the way.
//! * **Fields travel as one struct.** 47 columns as 47 arguments would be
//!   unreadable and impossible to extend; [`ItemFields`] keeps create and
//!   update honest about being the same shape.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

/// How long a deleted record stays recoverable (Z-4).
pub const TRASH_RETENTION_DAYS: u32 = 30;

/// The three working areas from `docs/Architektur.md` § 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    /// Active holdings.
    Sammlung,
    /// Wish and watch list.
    Suchliste,
    /// Sold, or intended for sale.
    #[serde(rename = "Verkäufe", alias = "Verkaeufe")]
    Verkaeufe,
}

impl Area {
    /// The string stored in the database and shown to the user.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sammlung => "Sammlung",
            Self::Suchliste => "Suchliste",
            Self::Verkaeufe => "Verkäufe",
        }
    }

    pub fn all() -> [Area; 3] {
        [Self::Sammlung, Self::Suchliste, Self::Verkaeufe]
    }

    pub fn parse(value: &str) -> Result<Self, AppError> {
        Self::all()
            .into_iter()
            .find(|area| area.as_str() == value)
            .ok_or_else(|| {
                AppError::new(&catalog::ITEM_AREA_UNKNOWN).with_detail("area_parse_failed")
            })
    }
}

/// Whether a record leaves its old area or is copied into the new one.
///
/// Both are everyday actions for this user: a model moves to `Verkäufe` when it
/// is sold, but a wish-list entry is *copied* into `Sammlung` when it arrives so
/// the original search note survives (`docs/Architektur.md` § 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Move,
    Copy,
}

/// Everything the user can type about a model.
///
/// Every field is optional except the name, because a collector often knows the
/// manufacturer long before the article number.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemFields {
    pub name: String,
    pub inventory_number: Option<String>,
    pub catalog_name: Option<String>,
    pub catalog_number: Option<String>,
    pub article_number: Option<String>,
    pub manufacturer: Option<String>,
    pub category: Option<String>,
    pub gattung: Option<String>,
    pub railway_administration: Option<String>,
    pub operating_number: Option<String>,
    pub axle_arrangement: Option<String>,
    pub year_built: Option<i64>,
    pub scale: Option<String>,
    pub epoch: Option<String>,
    pub series: Option<String>,
    pub edition: Option<String>,
    pub digital_address: Option<String>,
    pub digital_system: Option<String>,
    pub drive_type: Option<String>,
    pub power_system: Option<String>,
    pub interface: Option<String>,
    /// Hersteller des verbauten Decoders (#271).
    pub decoder_manufacturer: Option<String>,
    /// Typenbezeichnung des Decoders.
    pub decoder_type: Option<String>,
    /// CV-Werte, die von der Vorgabe abweichen — als Notiz, nicht als Tabelle.
    pub decoder_cvs: Option<String>,
    /// Wie lange das Modell insgesamt gelaufen ist (#273).
    pub operating_hours: Option<f64>,
    /// Wann das Stück zuletzt gesehen wurde — ISO-Datum (#264).
    pub last_seen_at: Option<String>,
    /// Vorhanden, nicht auffindbar, verliehen — der Vermerk der Inventur.
    pub presence: Option<String>,
    pub coupling: Option<String>,
    pub train_class: Option<String>,
    pub storage_location: Option<String>,
    pub condition: Option<String>,
    pub color: Option<String>,
    pub geared: Option<String>,
    pub original_packaging: Option<String>,
    pub limited_edition: Option<String>,
    pub played: Option<String>,
    pub spring_buffer: Option<String>,
    pub traction_tires: Option<String>,
    pub interior_lighting: Option<String>,
    pub smoke_generator: Option<String>,
    pub sound: Option<String>,
    pub top_signal: Option<String>,
    pub length_mm: Option<f64>,
    pub weight_g: Option<f64>,
    pub model_description: Option<String>,
    pub prototype_description: Option<String>,
    pub notes: Option<String>,
    pub purchase_price: Option<f64>,
    pub sale_price: Option<f64>,
    pub collector_value: Option<f64>,
    /// Wann der Sammlerwert galt — ISO-Datum (#267).
    pub value_date: Option<String>,
    /// Woher er stammt: Katalog, Auktionsergebnis, Schätzung.
    pub value_source: Option<String>,
    /// Was der Ersatz kostet — nicht dasselbe wie der Sammlerwert.
    pub insurance_value: Option<f64>,
    /// Wann gekauft — ISO-Datum (#266).
    pub purchase_date: Option<String>,
    /// Bei wem gekauft: Händler, Börse, Vorbesitzer.
    pub seller: Option<String>,
    /// Wann verkauft — ISO-Datum.
    pub sale_date: Option<String>,
    /// An wen verkauft.
    pub buyer: Option<String>,
    /// Wie weit der Verkauf gediehen ist: angeboten, reserviert, verkauft,
    /// bezahlt, versandt.
    pub sale_status: Option<String>,
    /// Bauform eines Gleisstücks: Gerade, Bogen, Weiche links … (#441).
    ///
    /// Nur für Gleise gefüllt. Eine Lok hat keine Bauform in diesem Sinn, und
    /// ein leeres Feld ist die ehrliche Antwort darauf.
    pub track_kind: Option<String>,
    /// Länge eines Gleisstücks in Millimetern.
    ///
    /// **Nicht** `length_mm`: das ist die Länge über Puffer eines Fahrzeugs.
    /// Ein Feld für zwei Bedeutungen wäre der Fehler, den diese Anwendung sonst
    /// nirgends macht — und ein Gleis hat keine Puffer.
    pub track_length_mm: Option<f64>,
    /// Radius eines Bogens oder des Abzweigs einer Weiche, in Millimetern.
    pub track_radius_mm: Option<f64>,
    /// Bogenwinkel in Grad.
    pub track_angle_deg: Option<f64>,
}

impl ItemFields {
    /// Convenience for tests and for the "new record" case.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    /// Trims every text field and turns blanks into "no value".
    ///
    /// Without this the database fills up with fields containing a single space,
    /// which then fail every "is it filled in?" check the user can see.
    pub(crate) fn normalised(&self) -> Result<Self, AppError> {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::new(&catalog::ITEM_NAME_EMPTY));
        }

        // Zahlen, die es so nicht geben kann (#259). Hier stand nichts: das
        // Schema hat keine `CHECK`-Bedingung, und `normalised()` prüfte nur die
        // Textfelder. Ein Kaufpreis von minus zehn Euro machte die Summe in der
        // Preistabelle kleiner, je mehr man besitzt; ein Baujahr von minus 999
        // stand einfach da.
        //
        // Geprüft wird beim **Schreiben**, nicht beim Lesen: wer eine Sammlung
        // aus einer Fassung ohne diese Prüfung öffnet, muss seine Datensätze
        // weiter aufmachen und berichtigen können.
        let nicht_negativ = |wert: Option<f64>, feld: &'static str| -> Result<(), AppError> {
            match wert {
                Some(zahl) if zahl < 0.0 || !zahl.is_finite() => {
                    Err(AppError::new(&catalog::ITEM_VALUE_OUT_OF_RANGE)
                        .with_reason_en(
                            format!("„{feld}“ kann nicht negativ sein."),
                            format!("“{feld}” cannot be negative."),
                        )
                        .with_detail(format!("value_out_of_range field={feld}")))
                }
                _ => Ok(()),
            }
        };
        nicht_negativ(self.purchase_price, "Kaufpreis")?;
        nicht_negativ(self.sale_price, "Verkaufspreis")?;
        nicht_negativ(self.collector_value, "Sammlerwert")?;
        nicht_negativ(self.length_mm, "Länge")?;
        nicht_negativ(self.weight_g, "Gewicht")?;

        if let Some(jahr) = self.year_built {
            // 1800: die erste Dampflok fuhr 1804. Das obere Ende bleibt weit —
            // wer ein Modell eines angekündigten Vorbilds erfasst, soll das
            // dürfen.
            if !(1800..=2200).contains(&jahr) {
                return Err(AppError::new(&catalog::ITEM_VALUE_OUT_OF_RANGE)
                    .with_reason_en(
                        format!("„Baujahr“ liegt mit {jahr} außerhalb dessen, was es geben kann."),
                        format!("“Year of construction” is {jahr}, which cannot be."),
                    )
                    .with_detail("value_out_of_range field=year_built"));
            }
        }

        let clean = |value: &Option<String>| -> Option<String> {
            value
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };

        // Zwei Zahlen, die nie negativ sein können — und die niemand als
        // Minus deuten könnte, stünden sie so da.
        for (wert, feld) in [
            (self.operating_hours, "operating_hours"),
            (self.insurance_value, "insurance_value"),
        ] {
            if wert.is_some_and(|zahl| zahl < 0.0 || !zahl.is_finite()) {
                return Err(AppError::new(&catalog::ITEM_VALUE_OUT_OF_RANGE)
                    .with_detail(format!("{feld}_invalid")));
            }
        }

        Ok(Self {
            name,
            inventory_number: clean(&self.inventory_number),
            catalog_name: clean(&self.catalog_name),
            catalog_number: clean(&self.catalog_number),
            article_number: clean(&self.article_number),
            manufacturer: clean(&self.manufacturer),
            category: clean(&self.category),
            gattung: clean(&self.gattung),
            railway_administration: clean(&self.railway_administration),
            operating_number: clean(&self.operating_number),
            axle_arrangement: clean(&self.axle_arrangement),
            scale: clean(&self.scale),
            epoch: clean(&self.epoch),
            series: clean(&self.series),
            edition: clean(&self.edition),
            digital_address: clean(&self.digital_address),
            digital_system: clean(&self.digital_system),
            drive_type: clean(&self.drive_type),
            power_system: clean(&self.power_system),
            interface: clean(&self.interface),
            decoder_manufacturer: clean(&self.decoder_manufacturer),
            decoder_type: clean(&self.decoder_type),
            decoder_cvs: clean(&self.decoder_cvs),
            operating_hours: self.operating_hours,
            last_seen_at: date(clean(&self.last_seen_at)),
            presence: clean(&self.presence),
            coupling: clean(&self.coupling),
            train_class: clean(&self.train_class),
            storage_location: clean(&self.storage_location),
            condition: clean(&self.condition),
            color: clean(&self.color),
            geared: clean(&self.geared),
            original_packaging: clean(&self.original_packaging),
            limited_edition: clean(&self.limited_edition),
            played: clean(&self.played),
            spring_buffer: clean(&self.spring_buffer),
            traction_tires: clean(&self.traction_tires),
            interior_lighting: clean(&self.interior_lighting),
            smoke_generator: clean(&self.smoke_generator),
            sound: clean(&self.sound),
            top_signal: clean(&self.top_signal),
            model_description: clean(&self.model_description),
            prototype_description: clean(&self.prototype_description),
            notes: clean(&self.notes),
            // Die Felder aus #266 und #267 gingen über `..self.clone()` an der
            // Reinigung vorbei: „  " blieb „  " statt nichts zu werden, und
            // die Suche fand daneben.
            value_date: date(clean(&self.value_date)),
            value_source: clean(&self.value_source),
            purchase_date: date(clean(&self.purchase_date)),
            seller: clean(&self.seller),
            sale_date: date(clean(&self.sale_date)),
            buyer: clean(&self.buyer),
            sale_status: clean(&self.sale_status),
            track_kind: clean(&self.track_kind),
            track_length_mm: self.track_length_mm,
            track_radius_mm: self.track_radius_mm,
            track_angle_deg: self.track_angle_deg,
            ..self.clone()
        })
    }
}

/// A stored record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub collection_id: i64,
    pub area: Area,
    #[serde(flatten)]
    pub fields: ItemFields,
    /// Set while the record sits in the trash.
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Woran zwei Datensätze als dasselbe Modell erkannt wurden (#265).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DuplicateKind {
    /// Dieselbe Inventarnummer — sie bezeichnet ein physisches Modell.
    InventoryNumber,
    /// Derselbe Hersteller **und** dieselbe Artikelnummer.
    ArticleNumber,
}

/// Ein Datensatz, wie ihn die Dublettensuche nennt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateItem {
    pub id: i64,
    pub name: String,
    /// Der Wert, wie er in **diesem** Datensatz steht — mit seiner Schreibweise.
    pub written: String,
}

/// Mehrere Datensätze, die dasselbe Modell zu sein scheinen (#265).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateGroup {
    pub kind: DuplicateKind,
    /// Der Wert, unter dem sie zusammengefasst wurden.
    pub value: String,
    pub items: Vec<DuplicateItem>,
}

/// Ein Datensatz, dessen Digitaladresse nicht ihm allein gehört (#271).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddressConflict {
    pub item_id: i64,
    /// Die Adresse, getrimmt — so, wie die Zentrale sie sieht.
    pub address: String,
    /// Die Bezeichnungen der anderen Datensätze auf derselben Adresse.
    pub others: Vec<String>,
}

#[derive(Debug)]
pub struct ItemService<'a> {
    db: &'a Database,
}

/// Was der Sammlungswechsel bewirkt hat.
///
/// Zwei Angaben statt einer (#258): ein Datensatz, der die Sammlung wechselt,
/// verliert seine Zugzuordnungen — ein Zug gehört zu einer Sammlung. Das
/// stillschweigend zu tun hieße, die Zugbildung des Nutzers hinter seinem
/// Rücken zu ändern.
#[derive(Debug, Clone, Serialize)]
pub struct CollectionMove {
    #[serde(flatten)]
    pub item: Item,
    /// Aus wie vielen Zügen der Datensatz dabei gelöst wurde.
    pub detached_from_trains: usize,
    /// Aus wie vielen Anlagen — genauer: wie viele Zuordnungen (#433).
    ///
    /// Getrennt vom Zug gezählt und nicht mit ihm verrechnet: der Nutzer soll
    /// beides erfahren, und beides heißt etwas anderes. Ein Stück kann in
    /// derselben Anlage zugleich verbaut und vorgesehen sein — dann sind es
    /// zwei Zuordnungen an einer Anlage.
    pub detached_from_layouts: usize,
}

impl<'a> ItemService<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    pub fn create(
        &self,
        collection_id: i64,
        area: Area,
        fields: &ItemFields,
    ) -> Result<Item, AppError> {
        let fields = fields.normalised()?;

        let id = self
            .db
            .with_connection(|conn| insert(conn, collection_id, area, &fields))
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht anlegen.",
                    "The record could not be created.",
                )
            })?;

        tracing::info!(item_id = id, collection_id, "Datensatz angelegt");
        self.get(id)
    }

    /// A record by id, whether or not it is in the trash.
    pub fn get(&self, id: i64) -> Result<Item, AppError> {
        self.db
            .with_connection(|conn| {
                conn.query_row(&format!("{SELECT_ITEM} WHERE id = ?1"), [id], row_to_item)
                    .optional()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht laden.",
                    "The record could not be loaded.",
                )
            })?
            .ok_or_else(|| {
                AppError::new(&catalog::ITEM_NOT_FOUND).with_detail(format!("get id={id}"))
            })
    }

    /// A record that is *not* in the trash.
    ///
    /// What the editing screens use: acting on a deleted record would look like
    /// the delete had failed.
    pub fn get_active(&self, id: i64) -> Result<Item, AppError> {
        let item = self.get(id)?;
        if item.deleted_at.is_some() {
            return Err(AppError::new(&catalog::ITEM_NOT_FOUND)
                .with_reason_en(
                    "Der Datensatz liegt im Papierkorb.",
                    "The record is in the wastebasket.",
                )
                .with_detail(format!("get_active_deleted id={id}")));
        }
        Ok(item)
    }

    pub fn update(&self, id: i64, fields: &ItemFields) -> Result<Item, AppError> {
        self.get_active(id)?;
        let fields = fields.normalised()?;

        self.db
            .with_connection(|conn| {
                let params = update_params(id, &fields);
                conn.execute(UPDATE_ITEM, rusqlite::params_from_iter(params.iter()))
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Änderungen ließen sich nicht speichern.",
                    "The changes could not be saved.",
                )
            })?;

        self.get(id)
    }

    /// Moves a record to the trash. Recoverable for 30 days (Z-4).
    pub fn delete(&self, id: i64) -> Result<(), AppError> {
        self.get_active(id)?;

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE items SET deleted_at = datetime('now'), updated_at = datetime('now') \
                     WHERE id = ?1",
                    [id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht löschen.",
                    "The record could not be deleted.",
                )
            })?;

        tracing::info!(item_id = id, "Datensatz in den Papierkorb gelegt");
        Ok(())
    }

    pub fn restore(&self, id: i64) -> Result<Item, AppError> {
        let item = self.get(id)?;
        if item.deleted_at.is_none() {
            return Err(AppError::new(&catalog::ITEM_NOT_IN_TRASH)
                .with_detail(format!("restore_not_deleted id={id}")));
        }

        self.db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE items SET deleted_at = NULL, updated_at = datetime('now') WHERE id = ?1",
                    [id],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht wiederherstellen.",
                    "The record could not be restored.",
                )
            })?;

        tracing::info!(item_id = id, "Datensatz wiederhergestellt");
        self.get(id)
    }

    /// Everything currently in the trash, newest first.
    pub fn trash(&self, collection_id: i64) -> Result<Vec<Item>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "{SELECT_ITEM} WHERE collection_id = ?1 AND deleted_at IS NOT NULL \
                     ORDER BY deleted_at DESC"
                ))?;
                let rows = stmt.query_map([collection_id], row_to_item)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Papierkorb ließ sich nicht laden.",
                    "The trash could not be loaded.",
                )
            })
    }

    /// Removes records deleted longer ago than the retention period.
    ///
    /// Returns how many were removed, so the interface can say "3 Datensätze
    /// endgültig entfernt" rather than nothing at all.
    pub fn purge_expired_trash(
        &self,
        media: &super::media::MediaService<'_>,
    ) -> Result<usize, AppError> {
        // **Alles in einem Zugriff** — und das ist der ganze Punkt (#480).
        //
        // Vorher waren es drei: Kennungen holen, Dateipfade merken, Zeilen
        // löschen. Wird ein Datensatz dazwischen wiederhergestellt, schließt
        // ihn das `DELETE` richtigerweise aus — seine zuvor gemerkten Anhänge
        // wurden trotzdem entfernt. Der Nutzer bekam seinen Datensatz zurück
        // und seine Bilder nicht, und niemand sagte ihm, dass sie weg sind.
        //
        // Solange die Funktion niemand rief, war das eine Fußnote. Seit sie
        // beim Start läuft — während die Oberfläche bedienbar ist und davor
        // womöglich sekundenlang gesichert wird —, ist das Zusammentreffen
        // plausibel. `with_connection` hält die Verbindung für die Dauer des
        // Rumpfes; was hier drinsteht, kann niemand unterbrechen.
        //
        // Die Reihenfolge innen bleibt die aus #226 und #337: erst die Pfade
        // merken (nach dem `DELETE` weiß niemand mehr, welche Dateien
        // dazugehörten), dann die Zeilen entfernen, und die Dateien ganz zum
        // Schluss außerhalb — was dort liegen bleibt, kostet Platz, aber ein
        // fehlgeschlagenes `DELETE` darf keine Bilder von Datensätzen kosten,
        // die stehen bleiben.
        let frist = format!("-{TRASH_RETENTION_DAYS} days");
        let (dateien, removed) = self
            .db
            .with_connection(|conn| {
                let abgelaufen: Vec<i64> = {
                    let mut stmt = conn.prepare(
                        "SELECT id FROM items \
                         WHERE deleted_at IS NOT NULL AND deleted_at < datetime('now', ?1)",
                    )?;
                    let rows = stmt.query_map([&frist], |row| row.get(0))?;
                    rows.collect::<Result<Vec<_>, _>>()?
                };

                let mut pfade: Vec<(i64, String)> = Vec::new();
                for id in &abgelaufen {
                    let mut stmt = conn.prepare(
                        "SELECT path FROM item_images WHERE item_id = ?1 \
                         UNION ALL \
                         SELECT path FROM item_documents WHERE item_id = ?1",
                    )?;
                    let rows = stmt.query_map([id], |row| row.get::<_, String>(0))?;
                    for pfad in rows {
                        pfade.push((*id, pfad?));
                    }
                }

                // **Genau die Kennungen von oben.** Ein zweites
                // `WHERE deleted_at < …` liefe zwar auf dieselbe Menge hinaus,
                // aber es wäre eine zweite Wahrheit — und die Dateien hingen
                // dann an der ersten.
                let mut entfernt: Vec<i64> = Vec::new();
                for id in &abgelaufen {
                    let zeilen = conn.execute(
                        "DELETE FROM items \
                         WHERE id = ?1 AND deleted_at IS NOT NULL \
                           AND deleted_at < datetime('now', ?2)",
                        rusqlite::params![id, &frist],
                    )?;
                    if zeilen > 0 {
                        entfernt.push(*id);
                    }
                }

                let dateien: Vec<String> = pfade
                    .into_iter()
                    .filter(|(id, _)| entfernt.contains(id))
                    .map(|(_, pfad)| pfad)
                    .collect();
                Ok((dateien, entfernt.len()))
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Papierkorb ließ sich nicht leeren.",
                    "The trash could not be emptied.",
                )
            })?;

        // Erst jetzt, und ohne Fehler: was hier liegen bleibt, kostet Platz.
        let im_ordner: Vec<std::path::PathBuf> = dateien
            .iter()
            .filter_map(|pfad| super::media::im_ordner(pfad, media.data_dir()).ok())
            .collect();
        super::media::remove_files(&im_ordner);

        if removed > 0 {
            tracing::info!(removed, "Abgelaufene Datensätze endgültig entfernt");
        }
        Ok(removed)
    }

    /// Removes one record from the trash for good.
    ///
    /// Der Mediendienst ist ein Parameter aus demselben Grund wie bei
    /// [`Self::duplicate`]: die Zeilen gingen über `ON DELETE CASCADE`, die
    /// Dateien blieben liegen — unerreichbar, und in jeder Sicherung wieder
    /// dabei (#226).
    pub fn purge(&self, id: i64, media: &super::media::MediaService<'_>) -> Result<(), AppError> {
        let item = self.get(id)?;
        if item.deleted_at.is_none() {
            return Err(AppError::new(&catalog::ITEM_NOT_IN_TRASH)
                .with_detail(format!("purge_not_deleted id={id}")));
        }

        // Die Pfade **vor** dem `DELETE` merken — danach weiß niemand mehr,
        // welche Dateien es waren (#226). Entfernt werden sie **danach**
        // (#337): schlug das `DELETE` fehl, blieb der Datensatz im Papierkorb
        // stehen, seine Bilder waren fort, und die Meldung sagte, es sei nichts
        // geschehen. Wer ihn dann wiederherstellte, bekam ihn ohne Anhänge.
        let dateien = media.files_of(id)?;

        self.db
            .with_connection(|conn| conn.execute("DELETE FROM items WHERE id = ?1", [id]))
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht endgültig entfernen.",
                    "The record could not be deleted for good.",
                )
            })?;

        super::media::remove_files(&dateien);

        Ok(())
    }

    /// Copies a record with everything attached to it.
    ///
    /// The media service is a parameter rather than something the caller may
    /// forget: copying the rows without copying the files would give two
    /// records one set of files, and removing either would break the other.
    /// Requiring it here makes that mistake impossible to make.
    pub fn duplicate(
        &self,
        id: i64,
        media: &super::media::MediaService<'_>,
    ) -> Result<(Item, super::media::CopyReport), AppError> {
        let original = self.get_active(id)?;

        let mut fields = original.fields.clone();
        fields.name = format!("{} (Kopie)", fields.name);
        // An inventory number identifies one physical model. Carrying it over
        // would give the user two records claiming to be the same object.
        fields.inventory_number = None;

        let copy = self.create(original.collection_id, original.area, &fields)?;

        // Scheitert irgendetwas danach, verschwindet die angefangene Kopie
        // wieder (#231). Sonst stand ein Datensatz in der Trefferliste, von dem
        // die Anwendung gerade gesagt hatte, er sei nicht zustande gekommen —
        // und ein zweiter Versuch legte eine weitere an.
        let anhaenge = match self
            .copy_children(id, copy.id)
            .and_then(|()| media.copy_all(id, copy.id))
        {
            Ok(bericht) => bericht,
            Err(fehler) => {
                self.verwirf_angefangene_kopie(copy.id, media);
                return Err(fehler);
            }
        };

        tracing::info!(
            source = id,
            copy = copy.id,
            attachments = anhaenge.copied,
            missing = anhaenge.missing,
            "Datensatz dupliziert"
        );
        Ok((copy, anhaenge))
    }

    /// Copies the rows that hang off a record: spare parts and service history.
    ///
    /// One place rather than two. Duplicating and copying into another area are
    /// the same act from the record's point of view, and two copies of this SQL
    /// would drift the first time a column is added — one of them would keep
    /// the new column and the other would quietly drop it.
    fn copy_children(&self, from: i64, to: i64) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO spare_parts (item_id, name, part_number, manufacturer, quantity, notes) \
                     SELECT ?1, name, part_number, manufacturer, quantity, notes \
                     FROM spare_parts WHERE item_id = ?2",
                    rusqlite::params![to, from],
                )?;
                conn.execute(
                    "INSERT INTO maintenance_events (item_id, event_type, title, event_date, cost, notes) \
                     SELECT ?1, event_type, title, event_date, cost, notes \
                     FROM maintenance_events WHERE item_id = ?2",
                    rusqlite::params![to, from],
                )
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Zusatzangaben ließen sich nicht mitkopieren.",
                    "The additional details could not be copied along with the record.",
                )
            })?;
        Ok(())
    }

    /// Räumt eine Kopie weg, die nicht fertig geworden ist (#231).
    ///
    /// Endgültig, nicht in den Papierkorb: der Nutzer hat diesen Datensatz nie
    /// gesehen, und ein Papierkorb voller halber Kopien wäre keine Hilfe.
    ///
    /// Fehlschläge beim Aufräumen werden geschluckt und protokolliert — der
    /// Fehler, der hierher geführt hat, ist der, den der Nutzer lesen soll.
    fn verwirf_angefangene_kopie(&self, id: i64, media: &super::media::MediaService<'_>) {
        let _ = media.remove_all(id);
        if let Err(fehler) = self
            .db
            .with_connection(|conn| conn.execute("DELETE FROM items WHERE id = ?1", [id]))
        {
            tracing::warn!(item_id = id, error = %fehler, "Angefangene Kopie blieb stehen");
        }
    }

    /// Moves or copies a record into another area.
    ///
    /// The media service is a parameter for the same reason it is one on
    /// [`Self::duplicate`]: copying a record without copying what hangs off it
    /// leaves a hull with the right name and nothing in it. It was exactly that
    /// for a while, and the dialog promised otherwise — „samt Bildern und
    /// Dokumenten" (#216).
    ///
    /// Moving needs it for nothing. Taking it anyway is what makes forgetting
    /// impossible.
    pub fn change_area(
        &self,
        id: i64,
        area: Area,
        kind: MoveKind,
        media: &super::media::MediaService<'_>,
    ) -> Result<(Item, super::media::CopyReport), AppError> {
        let item = self.get_active(id)?;

        match kind {
            MoveKind::Move => {
                self.db
                    .with_connection(|conn| {
                        conn.execute(
                            "UPDATE items SET area = ?1, updated_at = datetime('now') WHERE id = ?2",
                            rusqlite::params![area.as_str(), id],
                        )
                    })
                    .map_err(|fehler| {
                        failure(
                            &fehler,
                            "Der Datensatz ließ sich nicht verschieben.",
                            "The record could not be moved.",
                        )
                    })?;

                tracing::info!(item_id = id, to = area.as_str(), "Datensatz verschoben");
                // Beim Verschieben wird nichts kopiert — die Zahlen sind null.
                Ok((self.get(id)?, super::media::CopyReport::default()))
            }
            MoveKind::Copy => {
                let copy = self.create(item.collection_id, area, &item.fields)?;
                let anhaenge = match self
                    .copy_children(id, copy.id)
                    .and_then(|()| media.copy_all(id, copy.id))
                {
                    Ok(bericht) => bericht,
                    Err(fehler) => {
                        self.verwirf_angefangene_kopie(copy.id, media);
                        return Err(fehler);
                    }
                };
                tracing::info!(
                    source = id,
                    copy = copy.id,
                    to = area.as_str(),
                    attachments = anhaenge.copied,
                    missing = anhaenge.missing,
                    "Datensatz kopiert"
                );
                Ok((copy, anhaenge))
            }
        }
    }

    /// Moves a record into another collection.
    pub fn change_collection(
        &self,
        id: i64,
        collection_id: i64,
    ) -> Result<CollectionMove, AppError> {
        let vorher = self.get_active(id)?;

        // Ein „Wechsel" dorthin, wo der Datensatz schon liegt, ist keiner —
        // aber er kostete bis 1.4.6 alle Zug- und Anlagenzuordnungen (#454).
        // Das Lösen steht vor dem `UPDATE`, und das `UPDATE` schrieb dann
        // dieselbe Sammlung noch einmal hin.
        //
        // Über den Dialog kommt man nicht hierher; er bietet die eigene
        // Sammlung nicht an. Über den Befehl unmittelbar und über die
        // Schnittstelle im Schreibumfang schon — und für eine Schnittstelle mit
        // Paritätszusage ist „der Dialog ruft es nicht so auf" keine Zusage.
        if vorher.collection_id == collection_id {
            return Ok(CollectionMove {
                item: vorher,
                detached_from_trains: 0,
                detached_from_layouts: 0,
            });
        }

        let (detached_from_trains, detached_from_layouts) = self
            .db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                // Ein Zug gehört zu einer Sammlung — `TrainService::attach_item`
                // prüft das beim Anhängen. Der Sammlungswechsel änderte nur
                // `items.collection_id`; die Zuordnungen blieben stehen, und die
                // Zugliste der einen Sammlung zeigte ein Modell, das dort nicht
                // mehr ist (#258).
                //
                // Gelöst statt mitgenommen: der Zug bleibt, wo er ist. Wie viele
                // es waren, geht nach oben — der Nutzer soll erfahren, was mit
                // seiner Zugbildung geschah, statt es beim nächsten Blick in die
                // Zugliste zu bemerken.
                let geloest = tx.execute("DELETE FROM train_items WHERE item_id = ?1", [id])?;
                // Und die Anlagen, aus demselben Grund (#433). `LayoutService`
                // erzwingt beim Zuordnen dieselbe Sammlung und begründet es:
                // sonst zeigt die Anlage Stücke, die die offene Sammlung nicht
                // enthält, und bricht, sobald jemand die andere löscht. Die
                // Invariante wurde beim Anhängen geprüft und danach nie wieder
                // — der Sammlungswechsel ging an ihr vorbei.
                let aus_anlagen =
                    tx.execute("DELETE FROM layout_items WHERE item_id = ?1", [id])?;
                tx.execute(
                    "UPDATE items SET collection_id = ?1, updated_at = datetime('now') \
                     WHERE id = ?2",
                    rusqlite::params![collection_id, id],
                )?;
                tx.commit()?;
                Ok((geloest, aus_anlagen))
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Datensatz ließ sich nicht in die andere Sammlung legen.",
                    "The record could not be put into the other collection.",
                )
            })?;

        tracing::info!(
            item_id = id,
            to = collection_id,
            detached_from_trains,
            detached_from_layouts,
            "Datensatz in eine andere Sammlung gelegt"
        );
        Ok(CollectionMove {
            item: self.get(id)?,
            detached_from_trains,
            detached_from_layouts,
        })
    }

    /// How many active records each area holds — the counters in the toolbar.
    /// Datensätze, die dasselbe Modell zu sein scheinen (#265).
    ///
    /// Die Inventarnummer bezeichnet ein physisches Modell — `duplicate()`
    /// leert sie deshalb beim Kopieren. Erzwungen war die Eindeutigkeit
    /// nirgends: das Schema hat keinen eindeutigen Index darauf, und der
    /// Import legte jede gültige Zeile neu an.
    ///
    /// **Gesucht, nicht verboten.** Ein eindeutiger Index bräche jede
    /// vorhandene Sammlung, in der schon Dubletten stehen — und das sind
    /// gerade die, die ihn nötig hätten. Diese Suche findet, was da ist, und
    /// überlässt die Entscheidung dem Nutzer.
    ///
    /// Zwei Kriterien: dieselbe Inventarnummer, oder derselbe Hersteller mit
    /// derselben Artikelnummer. Beides gefaltet wie die Suche. Leere Werte
    /// zählen nie — zwei leere Felder sind nicht dieselbe Nummer, und eine
    /// naive Abfrage meldet daran die halbe Sammlung.
    pub fn duplicates(&self, collection_id: i64) -> Result<Vec<DuplicateGroup>, AppError> {
        let zeilen: Vec<DuplicateRow> = self
            .db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, name, inventory_number, manufacturer, article_number \
                     FROM items WHERE collection_id = ?1 AND deleted_at IS NULL \
                     ORDER BY name COLLATE NOCASE, id",
                )?;
                let rows = stmt.query_map([collection_id], |row| {
                    Ok(DuplicateRow {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        inventory_number: row.get(2)?,
                        manufacturer: row.get(3)?,
                        article_number: row.get(4)?,
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Datensätze ließen sich nicht vergleichen.",
                    "The records could not be compared.",
                )
            })?;

        let mut gruppen: Vec<(String, DuplicateGroup)> = Vec::new();
        for zeile in &zeilen {
            if let Some(wert) = nicht_leer(&zeile.inventory_number) {
                einordnen(
                    &mut gruppen,
                    DuplicateKind::InventoryNumber,
                    super::search::fold(wert),
                    wert,
                    zeile.id,
                    &zeile.name,
                );
            }
            if let (Some(marke), Some(nummer)) = (
                nicht_leer(&zeile.manufacturer),
                nicht_leer(&zeile.article_number),
            ) {
                let schluessel = format!(
                    "{}|{}",
                    super::search::fold(marke),
                    super::search::fold(nummer)
                );
                einordnen(
                    &mut gruppen,
                    DuplicateKind::ArticleNumber,
                    schluessel,
                    &format!("{marke} {nummer}"),
                    zeile.id,
                    &zeile.name,
                );
            }
        }

        // Was nur einmal vorkommt, ist keine Dublette.
        Ok(gruppen
            .into_iter()
            .map(|(_, gruppe)| gruppe)
            .filter(|gruppe| gruppe.items.len() > 1)
            .collect())
    }

    /// Digitaladressen, die in dieser Sammlung mehr als einmal vergeben sind.
    ///
    /// Zwei Loks auf derselben Adresse fahren gemeinsam los, und man sucht den
    /// Fehler in der Anlage statt in der Verwaltung (#271). Die Adresse steht
    /// in jedem Datensatz; sie gegeneinander zu halten ist eine Abfrage.
    ///
    /// Verglichen wird der **getrimmte** Wert: „03" und „03 " sind für die
    /// Zentrale dieselbe Adresse, und eine Warnung, die daran vorbeigeht, ist
    /// keine. Leere Adressen zählen nie — und der Papierkorb auch nicht: was
    /// dort liegt, fährt nicht.
    pub fn address_conflicts(&self, collection_id: i64) -> Result<Vec<AddressConflict>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT a.id, trim(a.digital_address), b.name \
                     FROM items a JOIN items b \
                       ON b.collection_id = a.collection_id \
                      AND b.deleted_at IS NULL \
                      AND trim(b.digital_address) = trim(a.digital_address) \
                      AND b.id <> a.id \
                     WHERE a.collection_id = ?1 \
                       AND a.deleted_at IS NULL \
                       AND a.digital_address IS NOT NULL \
                       AND trim(a.digital_address) <> '' \
                     ORDER BY trim(a.digital_address), a.name COLLATE NOCASE, a.id, \
                              b.name COLLATE NOCASE, b.id",
                )?;
                let rows = stmt.query_map([collection_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?;

                // Je Datensatz eine Zeile mit allen anderen: die Abfrage
                // liefert das Kreuzprodukt, und drei Loks auf einer Adresse
                // sollen nicht als sechs Warnungen erscheinen.
                let mut gebuendelt: Vec<AddressConflict> = Vec::new();
                for zeile in rows {
                    let (item_id, address, other) = zeile?;
                    match gebuendelt.last_mut() {
                        Some(letzter) if letzter.item_id == item_id => letzter.others.push(other),
                        _ => gebuendelt.push(AddressConflict {
                            item_id,
                            address,
                            others: vec![other],
                        }),
                    }
                }
                Ok(gebuendelt)
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Digitaladressen ließen sich nicht prüfen.",
                    "The digital addresses could not be checked.",
                )
            })
    }

    pub fn counts_by_area(&self, collection_id: i64) -> Result<Vec<(Area, i64)>, AppError> {
        Area::all()
            .into_iter()
            .map(|area| {
                let count = self
                    .db
                    .with_connection(|conn| {
                        conn.query_row(
                            "SELECT count(*) FROM items \
                             WHERE collection_id = ?1 AND area = ?2 AND deleted_at IS NULL",
                            rusqlite::params![collection_id, area.as_str()],
                            |row| row.get(0),
                        )
                    })
                    .map_err(|fehler| {
                        failure(
                            &fehler,
                            "Die Anzahl der Datensätze ließ sich nicht ermitteln.",
                            "The number of records could not be determined.",
                        )
                    })?;
                Ok((area, count))
            })
            .collect()
    }
}

fn failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("item_query_failed")
}

/// The read query. Column order is what `row_to_item` indexes into, so the two
/// must be changed together — `every_field_survives_a_save_and_a_reload` is the
/// test that notices when they are not.
/// Was die Trefferliste, die Liste, die Preistabelle und der Katalog zeigen.
///
/// Der vollständige Datensatz hat 44 Felder; keine dieser Sichten zeigt mehr
/// als die fünfzehn hier. Über 10 000 Datensätze gemessen ist der Unterschied
/// 12,3 MB gegen 3,5 MB — vor allem, weil Notizen und die beiden
/// Beschreibungen wegfallen, die keine Liste anzeigt (#96).
///
/// Wer ein Feld hier ergänzt, ergänzt es für jede Zeile jeder Suche. Der
/// vollständige Datensatz kommt über `ItemService::get`, sobald der Nutzer
/// einen auswählt.
///
/// # Die vier Gleiskennzahlen und ihr Preis (#493)
///
/// Seit 1.5.1 stehen `track_kind`, `track_length_mm`, `track_radius_mm` und
/// `track_angle_deg` mit dabei: die Ansetz-Maske des Gleisplans wählt aus
/// dieser Liste, und ohne sie verlangte sie Länge, Radius und Winkel per Hand,
/// obwohl beides am gewählten Datensatz steht.
///
/// Sie sind die einzigen Felder hier, die `skip_serializing_if` tragen — und
/// das ist kein Geschmack, sondern die Rechnung aus dem Absatz darüber: eine
/// Sammlung aus 10 000 Loks schleppte sonst 10 000 mal vier leere Felder durch
/// jede Suche. Was fehlt, ist leer; genau so liest es auch die andere Seite der
/// Brücke.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemSummary {
    pub id: i64,
    pub collection_id: i64,
    pub area: Area,
    pub name: String,
    pub inventory_number: Option<String>,
    pub manufacturer: Option<String>,
    pub category: Option<String>,
    pub scale: Option<String>,
    pub epoch: Option<String>,
    pub storage_location: Option<String>,
    pub condition: Option<String>,
    pub purchase_price: Option<f64>,
    pub sale_price: Option<f64>,
    pub collector_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_length_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_radius_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_angle_deg: Option<f64>,
    pub updated_at: String,
}

/// Dieselben Spalten wie [`ItemSummary`], in derselben Reihenfolge.
pub(crate) const SELECT_ITEM_SUMMARY: &str =
    "SELECT id, collection_id, area, name, inventory_number, manufacturer, category, \
     scale, epoch, storage_location, condition, purchase_price, sale_price, \
     collector_value, track_kind, track_length_mm, track_radius_mm, track_angle_deg, \
     updated_at FROM items";

/// Eine Zeile aus [`SELECT_ITEM_SUMMARY`].
pub(crate) fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<ItemSummary> {
    Ok(ItemSummary {
        id: row.get("id")?,
        collection_id: row.get("collection_id")?,
        area: Area::parse(&row.get::<_, String>("area")?).unwrap_or(Area::Sammlung),
        name: row.get("name")?,
        inventory_number: row.get("inventory_number")?,
        manufacturer: row.get("manufacturer")?,
        category: row.get("category")?,
        scale: row.get("scale")?,
        epoch: row.get("epoch")?,
        storage_location: row.get("storage_location")?,
        condition: row.get("condition")?,
        purchase_price: row.get("purchase_price")?,
        sale_price: row.get("sale_price")?,
        collector_value: row.get("collector_value")?,
        track_kind: row.get("track_kind")?,
        track_length_mm: row.get("track_length_mm")?,
        track_radius_mm: row.get("track_radius_mm")?,
        track_angle_deg: row.get("track_angle_deg")?,
        updated_at: row.get("updated_at")?,
    })
}

pub(crate) const SELECT_ITEM: &str =
    "SELECT id, collection_id, area, name, inventory_number, catalog_name, \
     catalog_number, article_number, manufacturer, category, gattung, railway_administration, \
     operating_number, axle_arrangement, year_built, scale, epoch, series, edition, \
     digital_address, digital_system, drive_type, power_system, interface, \
     decoder_manufacturer, decoder_type, decoder_cvs, operating_hours, \
     last_seen_at, presence, coupling, train_class, \
     storage_location, condition, color, geared, original_packaging, limited_edition, played, \
     spring_buffer, traction_tires, interior_lighting, smoke_generator, sound, top_signal, \
     length_mm, weight_g, model_description, prototype_description, notes, purchase_price, \
     sale_price, collector_value, value_date, value_source, insurance_value, \
     purchase_date, seller, sale_date, buyer, sale_status, \
     track_kind, track_length_mm, track_radius_mm, track_angle_deg, \
     deleted_at, created_at, updated_at FROM items";

const INSERT_ITEM: &str = "INSERT INTO items (collection_id, area, name, inventory_number, \
     catalog_name, catalog_number, article_number, manufacturer, category, gattung, \
     railway_administration, operating_number, axle_arrangement, year_built, scale, epoch, series, \
     edition, digital_address, digital_system, drive_type, power_system, interface, \
     decoder_manufacturer, decoder_type, decoder_cvs, operating_hours, \
     last_seen_at, presence, coupling, \
     train_class, storage_location, condition, color, geared, original_packaging, limited_edition, \
     played, spring_buffer, traction_tires, interior_lighting, smoke_generator, sound, top_signal, \
     length_mm, weight_g, model_description, prototype_description, notes, purchase_price, \
     sale_price, collector_value, value_date, value_source, insurance_value, \
     purchase_date, seller, sale_date, buyer, sale_status, \
     track_kind, track_length_mm, track_radius_mm, track_angle_deg) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
     ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, \
     ?37, ?38, ?39, ?40, ?41, ?42, ?43, ?44, ?45, ?46, ?47, ?48, ?49, ?50, ?51, ?52, ?53, ?54, ?55, ?56, ?57, ?58, ?59, ?60, ?61, ?62, ?63, ?64)";

const UPDATE_ITEM: &str = "UPDATE items SET name = ?2, inventory_number = ?3, catalog_name = ?4, \
     catalog_number = ?5, article_number = ?6, manufacturer = ?7, category = ?8, gattung = ?9, \
     railway_administration = ?10, operating_number = ?11, axle_arrangement = ?12, \
     year_built = ?13, scale = ?14, epoch = ?15, series = ?16, edition = ?17, \
     digital_address = ?18, digital_system = ?19, drive_type = ?20, power_system = ?21, \
     interface = ?22, decoder_manufacturer = ?23, decoder_type = ?24, decoder_cvs = ?25, \
     operating_hours = ?26, last_seen_at = ?27, presence = ?28, coupling = ?29, \
     train_class = ?30, storage_location = ?31, \
     condition = ?32, color = ?33, geared = ?34, original_packaging = ?35, \
     limited_edition = ?36, played = ?37, spring_buffer = ?38, traction_tires = ?39, \
     interior_lighting = ?40, smoke_generator = ?41, sound = ?42, top_signal = ?43, \
     length_mm = ?44, weight_g = ?45, model_description = ?46, prototype_description = ?47, \
     notes = ?48, purchase_price = ?49, sale_price = ?50, \
     collector_value = ?51, value_date = ?52, value_source = ?53, insurance_value = ?54, \
     purchase_date = ?55, seller = ?56, sale_date = ?57, buyer = ?58, sale_status = ?59, \
     track_kind = ?60, track_length_mm = ?61, track_radius_mm = ?62, track_angle_deg = ?63, \
     updated_at = datetime('now') WHERE id = ?1";

fn field_values(fields: &ItemFields) -> Vec<Box<dyn rusqlite::ToSql>> {
    vec![
        Box::new(fields.name.clone()),
        Box::new(fields.inventory_number.clone()),
        Box::new(fields.catalog_name.clone()),
        Box::new(fields.catalog_number.clone()),
        Box::new(fields.article_number.clone()),
        Box::new(fields.manufacturer.clone()),
        Box::new(fields.category.clone()),
        Box::new(fields.gattung.clone()),
        Box::new(fields.railway_administration.clone()),
        Box::new(fields.operating_number.clone()),
        Box::new(fields.axle_arrangement.clone()),
        Box::new(fields.year_built),
        Box::new(fields.scale.clone()),
        Box::new(fields.epoch.clone()),
        Box::new(fields.series.clone()),
        Box::new(fields.edition.clone()),
        Box::new(fields.digital_address.clone()),
        Box::new(fields.digital_system.clone()),
        Box::new(fields.drive_type.clone()),
        Box::new(fields.power_system.clone()),
        Box::new(fields.interface.clone()),
        Box::new(fields.decoder_manufacturer.clone()),
        Box::new(fields.decoder_type.clone()),
        Box::new(fields.decoder_cvs.clone()),
        Box::new(fields.operating_hours),
        Box::new(fields.last_seen_at.clone()),
        Box::new(fields.presence.clone()),
        Box::new(fields.coupling.clone()),
        Box::new(fields.train_class.clone()),
        Box::new(fields.storage_location.clone()),
        Box::new(fields.condition.clone()),
        Box::new(fields.color.clone()),
        Box::new(fields.geared.clone()),
        Box::new(fields.original_packaging.clone()),
        Box::new(fields.limited_edition.clone()),
        Box::new(fields.played.clone()),
        Box::new(fields.spring_buffer.clone()),
        Box::new(fields.traction_tires.clone()),
        Box::new(fields.interior_lighting.clone()),
        Box::new(fields.smoke_generator.clone()),
        Box::new(fields.sound.clone()),
        Box::new(fields.top_signal.clone()),
        Box::new(fields.length_mm),
        Box::new(fields.weight_g),
        Box::new(fields.model_description.clone()),
        Box::new(fields.prototype_description.clone()),
        Box::new(fields.notes.clone()),
        Box::new(fields.purchase_price),
        Box::new(fields.sale_price),
        Box::new(fields.collector_value),
        Box::new(fields.value_date.clone()),
        Box::new(fields.value_source.clone()),
        Box::new(fields.insurance_value),
        Box::new(fields.purchase_date.clone()),
        Box::new(fields.seller.clone()),
        Box::new(fields.sale_date.clone()),
        Box::new(fields.buyer.clone()),
        Box::new(fields.sale_status.clone()),
        Box::new(fields.track_kind.clone()),
        Box::new(fields.track_length_mm),
        Box::new(fields.track_radius_mm),
        Box::new(fields.track_angle_deg),
    ]
}

/// Writes a record within a transaction of the caller. The fields have to be
/// normalised already.
pub(crate) fn insert(
    conn: &rusqlite::Connection,
    collection_id: i64,
    area: Area,
    fields: &ItemFields,
) -> Result<i64, rusqlite::Error> {
    let params = insert_params(collection_id, area, fields);
    conn.execute(INSERT_ITEM, rusqlite::params_from_iter(params.iter()))?;
    Ok(conn.last_insert_rowid())
}

fn insert_params(
    collection_id: i64,
    area: Area,
    fields: &ItemFields,
) -> Vec<Box<dyn rusqlite::ToSql>> {
    let mut params: Vec<Box<dyn rusqlite::ToSql>> =
        vec![Box::new(collection_id), Box::new(area.as_str().to_owned())];
    params.extend(field_values(fields));
    params
}

fn update_params(id: i64, fields: &ItemFields) -> Vec<Box<dyn rusqlite::ToSql>> {
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(id)];
    params.extend(field_values(fields));
    params
}

#[allow(clippy::too_many_lines)]
pub(crate) fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    let area: String = row.get(2)?;
    Ok(Item {
        id: row.get(0)?,
        collection_id: row.get(1)?,
        // A value outside the three known areas would mean a hand-edited
        // database; treating it as `Sammlung` keeps the record reachable
        // instead of hiding it from every view.
        area: Area::parse(&area).unwrap_or(Area::Sammlung),
        fields: ItemFields {
            name: row.get(3)?,
            inventory_number: row.get(4)?,
            catalog_name: row.get(5)?,
            catalog_number: row.get(6)?,
            article_number: row.get(7)?,
            manufacturer: row.get(8)?,
            category: row.get(9)?,
            gattung: row.get(10)?,
            railway_administration: row.get(11)?,
            operating_number: row.get(12)?,
            axle_arrangement: row.get(13)?,
            year_built: row.get(14)?,
            scale: row.get(15)?,
            epoch: row.get(16)?,
            series: row.get(17)?,
            edition: row.get(18)?,
            digital_address: row.get(19)?,
            digital_system: row.get(20)?,
            drive_type: row.get(21)?,
            power_system: row.get(22)?,
            interface: row.get(23)?,
            decoder_manufacturer: row.get(24)?,
            decoder_type: row.get(25)?,
            decoder_cvs: row.get(26)?,
            operating_hours: row.get(27)?,
            last_seen_at: row.get(28)?,
            presence: row.get(29)?,
            coupling: row.get(30)?,
            train_class: row.get(31)?,
            storage_location: row.get(32)?,
            condition: row.get(33)?,
            color: row.get(34)?,
            geared: row.get(35)?,
            original_packaging: row.get(36)?,
            limited_edition: row.get(37)?,
            played: row.get(38)?,
            spring_buffer: row.get(39)?,
            traction_tires: row.get(40)?,
            interior_lighting: row.get(41)?,
            smoke_generator: row.get(42)?,
            sound: row.get(43)?,
            top_signal: row.get(44)?,
            length_mm: row.get(45)?,
            weight_g: row.get(46)?,
            model_description: row.get(47)?,
            prototype_description: row.get(48)?,
            notes: row.get(49)?,
            purchase_price: row.get(50)?,
            sale_price: row.get(51)?,
            collector_value: row.get(52)?,
            value_date: row.get(53)?,
            value_source: row.get(54)?,
            insurance_value: row.get(55)?,
            purchase_date: row.get(56)?,
            seller: row.get(57)?,
            sale_date: row.get(58)?,
            buyer: row.get(59)?,
            sale_status: row.get(60)?,
            track_kind: row.get(61)?,
            track_length_mm: row.get(62)?,
            track_radius_mm: row.get(63)?,
            track_angle_deg: row.get(64)?,
        },
        deleted_at: row.get(65)?,
        created_at: row.get(66)?,
        updated_at: row.get(67)?,
    })
}

/// Eine Zeile der Dublettensuche: was einen Datensatz als Modell kennzeichnet.
struct DuplicateRow {
    id: i64,
    name: String,
    inventory_number: Option<String>,
    manufacturer: Option<String>,
    article_number: Option<String>,
}

/// Der getrimmte Wert, oder nichts — ein Feld mit einem Leerzeichen ist leer.
fn nicht_leer(wert: &Option<String>) -> Option<&str> {
    wert.as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Legt einen Datensatz zu seiner Gruppe, oder eröffnet eine neue (#265).
///
/// Der **Schlüssel** ist gefaltet und wird nur hier gebraucht; der **Wert** in
/// der Gruppe ist die Schreibweise des ersten Datensatzes, denn der Nutzer soll
/// lesen, was er getippt hat, nicht die Vergleichsform.
fn einordnen(
    gruppen: &mut Vec<(String, DuplicateGroup)>,
    kind: DuplicateKind,
    schluessel: String,
    geschrieben: &str,
    id: i64,
    name: &str,
) {
    let eintrag = DuplicateItem {
        id,
        name: name.to_owned(),
        written: geschrieben.to_owned(),
    };
    match gruppen
        .iter_mut()
        .find(|(vorhanden, gruppe)| gruppe.kind == kind && *vorhanden == schluessel)
    {
        Some((_, gruppe)) => gruppe.items.push(eintrag),
        None => gruppen.push((
            schluessel,
            DuplicateGroup {
                kind,
                value: geschrieben.to_owned(),
                items: vec![eintrag],
            },
        )),
    }
}

/// A date in the notation the core sorts and counts by.
///
/// „12.3.2024“ comes from every German list; „Frühjahr 1998“ is all somebody
/// knows and stays, and so does a day that does not exist.
fn date(value: Option<String>) -> Option<String> {
    value.map(|text| iso_date(&text).unwrap_or(text))
}

/// Written as a day, month and year — and yet no day in the calendar.
pub(crate) fn is_impossible_day(text: &str) -> bool {
    day_month_year(text).is_some() && iso_date(text).is_none()
}

fn day_month_year(text: &str) -> Option<[&str; 3]> {
    let mut parts = text.trim().split('.').map(str::trim);
    let found = [parts.next()?, parts.next()?, parts.next()?];
    let are_numbers = found
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    (parts.next().is_none() && are_numbers).then_some(found)
}

fn iso_date(text: &str) -> Option<String> {
    let [day, month, year] = day_month_year(text)?;
    let (day, month) = (day.parse::<u32>().ok()?, month.parse::<u32>().ok()?);
    let year = match (year.len(), year.parse::<u32>().ok()?) {
        (4, year) => year,
        (2, year) if year < 50 => 2000 + year,
        (2, year) => 1900 + year,
        _ => return None,
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days)
        .contains(&day)
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether typed, imported or taken over: a date sorts and counts only in
    /// one notation. What is no date stays what somebody wrote.
    #[test]
    fn dates_are_stored_in_one_notation() {
        for (written, stored) in [
            ("12.3.2024", "2024-03-12"),
            (" 01.01.1998 ", "1998-01-01"),
            ("5.3.98", "1998-03-05"),
            ("5.3.24", "2024-03-05"),
            ("29.02.2024", "2024-02-29"),
            ("29.02.2023", "29.02.2023"),
            ("31.04.2024", "31.04.2024"),
            ("0.1.2024", "0.1.2024"),
            ("2024-03-12", "2024-03-12"),
            ("Frühjahr 1998", "Frühjahr 1998"),
            ("1998", "1998"),
        ] {
            let fields = ItemFields {
                purchase_date: Some(written.to_owned()),
                sale_date: Some(written.to_owned()),
                value_date: Some(written.to_owned()),
                last_seen_at: Some(written.to_owned()),
                ..ItemFields::named("Lok")
            }
            .normalised()
            .unwrap();
            for date in [
                &fields.purchase_date,
                &fields.sale_date,
                &fields.value_date,
                &fields.last_seen_at,
            ] {
                assert_eq!(date.as_deref(), Some(stored), "{written}");
            }
        }
    }

    #[test]
    fn the_statements_agree_on_how_many_fields_there_are() {
        // Three hand-written statements have to line up with `row_to_item`.
        // A miscount means a price silently lands in the year column, so it is
        // worth checking cheaply here as well as through the round-trip test.
        let selected = SELECT_ITEM
            .split(" FROM ")
            .next()
            .unwrap_or_default()
            .matches(',')
            .count()
            + 1;
        assert_eq!(selected, 68, "SELECT liest {selected} Spalten, erwartet 68");

        let placeholders = INSERT_ITEM.matches('?').count();
        assert_eq!(
            placeholders, 64,
            "INSERT bindet {placeholders} Werte, erwartet 64 (Sammlung, Bereich, 62 Felder)"
        );

        let fields = field_values(&ItemFields::default());
        assert_eq!(
            fields.len(),
            62,
            "field_values liefert {} Werte",
            fields.len()
        );
    }

    #[test]
    fn areas_round_trip_through_their_stored_text() {
        for area in Area::all() {
            assert_eq!(Area::parse(area.as_str()).unwrap(), area);
        }
    }

    #[test]
    fn an_unknown_area_is_refused_with_the_three_valid_names() {
        let shown = Area::parse("Dachboden").unwrap_err().to_user_error();
        assert_eq!(shown.code, "EBV-ITEM-0003");
        assert!(shown.remedy.contains("Sammlung"));
        assert!(shown.remedy.contains("Suchliste"));
        assert!(shown.remedy.contains("Verkäufe"));
    }
}

#[cfg(test)]
mod area_tests {
    use super::Area;

    /// The window sends and reads areas as JSON. Two spellings for one area
    /// left a list empty as soon as a single record stood in „Verkäufe“.
    #[test]
    fn an_area_has_one_spelling_everywhere() {
        for area in Area::all() {
            let json = serde_json::to_value(area).unwrap();
            assert_eq!(json, area.as_str());
            assert_eq!(serde_json::from_value::<Area>(json).unwrap(), area);
            assert_eq!(Area::parse(area.as_str()).unwrap(), area);
        }
        // What an older caller of the local interface may still send.
        assert_eq!(
            serde_json::from_str::<Area>("\"Verkaeufe\"").unwrap(),
            Area::Verkaeufe
        );
    }
}
