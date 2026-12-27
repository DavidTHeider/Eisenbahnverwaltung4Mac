//! Images and documents attached to a record.
//!
//! The rule from `docs/Architektur.md` § 4 that shapes everything here: files are
//! **copied into the application's own folders**, never merely linked. A
//! collection that breaks the day the user tidies up their Downloads folder is
//! not a collection.
//!
//! What the database stores is therefore a *relative* path — `media/7/a1b2…jpg`
//! — so a backup restored on a different machine, under a different user name,
//! still finds every picture.

use std::path::{Component, Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{catalog, AppError};

/// Largest file accepted. Generous for a photo, small enough that one mistaken
/// video does not quietly fill the user's disk.
pub const MAX_MEDIA_BYTES: u64 = 50 * 1024 * 1024;

/// Bildformate, die angenommen werden.
/// macOS zeichnet sie alle ohne Zusatz.
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp"];

/// Document types worth keeping with a model: receipts, manuals, spare part lists.
pub const DOCUMENT_EXTENSIONS: &[&str] = &[
    "pdf", "txt", "md", "rtf", "doc", "docx", "xls", "xlsx", "csv", "odt", "ods",
];

/// Which of the two managed folders a file belongs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Document,
}

impl MediaKind {
    fn folder(self) -> &'static str {
        match self {
            Self::Image => "media",
            Self::Document => "documents",
        }
    }

    /// Decides from the file extension, refusing anything we cannot show.
    pub fn of(path: &Path) -> Result<Self, AppError> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default();

        if IMAGE_EXTENSIONS.contains(&extension.as_str()) {
            Ok(Self::Image)
        } else if DOCUMENT_EXTENSIONS.contains(&extension.as_str()) {
            Ok(Self::Document)
        } else {
            // The extension is the user's own file name, so it belongs in the
            // reason, not in the log detail (Z-6).
            let (grund, grund_en) = if extension.is_empty() {
                (
                    "Die Datei hat keine erkennbare Endung.".to_owned(),
                    "The file has no recognisable extension.".to_owned(),
                )
            } else {
                (
                    format!("Dateien vom Typ „{extension}“ werden nicht unterstützt."),
                    format!("Files of type “{extension}” are not supported."),
                )
            };
            Err(AppError::new(&catalog::MEDIA_TYPE_UNSUPPORTED)
                .with_reason_en(grund, grund_en)
                .with_detail("unsupported_extension"))
        }
    }
}

/// One attached file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaEntry {
    pub id: i64,
    pub item_id: i64,
    pub kind: MediaKind,
    /// Relative to the data directory. Never absolute (`docs/Architektur.md` § 4).
    pub path: String,
    /// What the file was called when the user picked it, shown in the list.
    pub original_filename: String,
    pub title: Option<String>,
    pub sort_order: i64,
    /// Only meaningful for images: the one shown in the catalogue view.
    pub is_primary: bool,
    pub mime_type: Option<String>,
}

/// Was beim Kopieren der Anhänge herauskam.
///
/// Zwei Zahlen statt einer (#232): eine Kopie, die stillschweigend weniger
/// Bilder hat als das Original, ist kein Erfolg — auch wenn sie benutzbar ist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CopyReport {
    /// Wie viele Anhänge wirklich kopiert wurden.
    pub copied: usize,
    /// Wie viele übersprungen wurden, weil ihre Datei fehlt oder nicht im
    /// Datenordner liegt.
    pub missing: usize,
}

impl MediaEntry {
    /// Where the file actually is, given the data directory.
    ///
    /// **Ungeprüft.** Der gespeicherte Pfad kommt aus der eigenen Datenbank —
    /// aber eine zurückgespielte Sicherung oder eine von Hand bearbeitete Datei
    /// kann `../../` enthalten. Wer mit dem Ergebnis etwas *tut*, nimmt
    /// [`Self::contained_path`]; wer nur nachsieht, ob etwas da ist, darf dies
    /// hier nehmen.
    pub fn absolute_path(&self, data_dir: &Path) -> PathBuf {
        data_dir.join(&self.path)
    }

    /// Wie [`Self::absolute_path`], aber nur innerhalb des Datenordners.
    ///
    /// Rein an den Bestandteilen geprüft, nicht über `canonicalize`: die Datei
    /// muss nicht existieren. Genau das ist der Fall, um den es geht — ein
    /// Eintrag, dessen Datei fehlt, muss sich weiter entfernen lassen (#221).
    ///
    /// Der Kommentar an [`MediaService::resolve`] behauptete, dort sei „die eine
    /// Stelle", die einen gespeicherten Pfad in einen echten verwandelt. Es
    /// waren vier, und eine davon rief `remove_file`.
    pub fn contained_path(&self, data_dir: &Path) -> Result<PathBuf, AppError> {
        im_ordner(&self.path, data_dir)
            .map_err(|fehler| fehler.with_detail(format!("media_path_escaped id={}", self.id)))
    }
}

/// Ein gespeicherter Pfad, geprüft und an den Datenordner gehängt.
///
/// Getrennt von [`MediaEntry::contained_path`], weil dieselbe Prüfung auch dort
/// gebraucht wird, wo kein ganzer Eintrag zur Hand ist — beim Leeren des
/// Papierkorbs etwa, das die Pfade in **einem** Datenbankzugriff einsammelt und
/// dabei nur die Spalte `path` liest (#480).
///
/// Die Prüfung selbst bleibt eine: Ein zweiter Ort, der einen gespeicherten
/// Pfad in einen echten verwandelt, ist genau das, was der Kommentar oben
/// bereits einmal beklagt hat.
pub fn im_ordner(gespeichert: &str, data_dir: &Path) -> Result<PathBuf, AppError> {
    let relativ = Path::new(gespeichert);
    let heraus = relativ.is_absolute()
        || relativ.components().any(|teil| {
            matches!(
                teil,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        });

    if heraus {
        return Err(
            AppError::new(&catalog::PATH_OUTSIDE_DATA_DIRECTORY).with_detail("media_path_escaped")
        );
    }
    Ok(data_dir.join(relativ))
}

/// Warum ein Anhang aus fremder Hand nicht übernommen wird.
///
/// Zwei Gründe, weil die Oberfläche daraus zwei verschiedene Sätze macht: „lag
/// außerhalb" ist ein Befund über die fremde Datei, „fehlt" ist einer über den
/// Rechner des Nutzers. Beides unter einer Zahl zu führen hieße, ihm bei einer
/// schlicht gelöschten Datei einen Ausbruchsversuch zu unterstellen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abweisung {
    /// Der Pfad führt aus `base` hinaus — absolut, über `..` oder über einen Symlink.
    Ausserhalb,
    /// An der Stelle liegt keine Datei.
    Fehlt,
}

/// Ein Anhangspfad aus fremder Hand, begrenzt auf `base`.
///
/// Das Gegenstück zu [`MediaEntry::contained_path`]. Dort geht es um einen Pfad
/// aus der **eigenen** Datenbank, der auf eine Datei zeigt, die es geben kann
/// oder auch nicht; deshalb prüft er nur die Bestandteile. Hier geht es um
/// einen Pfad aus einer **fremden** Datei, der auf etwas zeigt, das gleich
/// **kopiert** werden soll. Also wird zusätzlich aufgelöst: ein Symlink, der
/// aus `base` hinausführt, sieht in seinen Bestandteilen harmlos aus und ist es
/// nicht (#329).
///
/// Aufgelöst wird auch `base` selbst — auf macOS ist schon `/tmp` ein Symlink,
/// und ein Vergleich gegen den unaufgelösten Ordner schlüge dort für **jede**
/// Datei fehl.
///
/// Ein Fehlschlag heißt: nicht übernehmen. Der Aufrufer zählt das und meldet es;
/// still verschwinden darf ein Anhang nicht.
///
/// **Was das nicht leistet.** Die Prüfung arbeitet auf Pfaden, und zwischen ihr
/// und dem Kopieren liegt ein Zeitfenster. Wer während des Imports in den
/// Altordner schreiben kann, kann die geprüfte Datei danach durch einen Symlink
/// ersetzen. Ebenso bleibt ein **Hardlink** im Altordner auf eine Datei
/// außerhalb unentdeckt — er *ist* eine Datei im Altordner, mit demselben Recht
/// wie jeder andere Name desselben Inodes. Beides setzt Schreibrechte im
/// Altordner voraus; wer die hat, liest die fremde Datei ohnehin direkt. Die
/// Grenze hier ist gegen eine **präparierte Altdatenbank** gezogen, nicht gegen
/// einen gleichzeitig laufenden Angreifer.
pub fn contained_source(base: &Path, relative: &str) -> Result<PathBuf, Abweisung> {
    let candidate = Path::new(relative);
    if candidate.as_os_str().is_empty() {
        return Err(Abweisung::Fehlt);
    }
    if candidate.is_absolute()
        || candidate.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Err(Abweisung::Ausserhalb);
    }

    let root = base.canonicalize().map_err(|_| Abweisung::Fehlt)?;
    // Scheitert das Auflösen, gibt es die Datei nicht — ein Ausbruchsversuch
    // sähe anders aus, denn sein Ziel muss existieren, um kopiert zu werden.
    let target = root
        .join(candidate)
        .canonicalize()
        .map_err(|_| Abweisung::Fehlt)?;
    if !target.starts_with(&root) {
        return Err(Abweisung::Ausserhalb);
    }
    if target.is_file() {
        Ok(target)
    } else {
        Err(Abweisung::Fehlt)
    }
}

/// Kopiert aus einem bereits geöffneten Griff (#363).
///
/// Der Unterschied zu `std::fs::copy` ist der Pfad, den es **nicht** noch
/// einmal auflöst.
fn kopiere_aus(mut quelle: std::fs::File, ziel: &Path) -> std::io::Result<u64> {
    let mut hinein = std::fs::File::create(ziel)?;
    std::io::copy(&mut quelle, &mut hinein)
}

/// Entfernt gemerkte Dateien und zählt, wie viele wirklich fielen.
///
/// Fehlschläge werden protokolliert, nicht gemeldet: der Aufrufer hat die Zeile
/// bereits entfernt, und eine Datei, die liegen bleibt, kostet Platz — kein
/// Bild. Genau in diese Richtung soll die Gefahr zeigen (#337).
pub fn remove_files(pfade: &[PathBuf]) -> usize {
    let mut entfernt = 0;
    for pfad in pfade {
        match std::fs::remove_file(pfad) {
            Ok(()) => entfernt += 1,
            Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => {}
            Err(fehler) => {
                tracing::warn!(kind = ?fehler.kind(), "Anhang ließ sich nicht löschen");
            }
        }
    }
    entfernt
}

/// Manages the two file folders and the rows that point into them.
#[derive(Debug)]
pub struct MediaService<'a> {
    db: &'a Database,
    data_dir: PathBuf,
}

impl<'a> MediaService<'a> {
    /// Der Datenordner, gegen den die gespeicherten Pfade gelten.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn new(db: &'a Database, data_dir: impl Into<PathBuf>) -> Self {
        Self {
            db,
            data_dir: data_dir.into(),
        }
    }

    /// Copies a file into the managed folders and attaches it to a record.
    ///
    /// The source is read, not moved: the user's original stays where it is, so
    /// nothing they did not ask for disappears from their disk.
    pub fn attach(&self, item_id: i64, source: &Path) -> Result<MediaEntry, AppError> {
        let kind = MediaKind::of(source)?;
        // **Einmal öffnen, dann nur noch den Griff benutzen** (#363).
        //
        // Hier stand `metadata(source)` und weiter unten `copy(source, …)` —
        // zwei Blicke auf denselben Pfad, und dazwischen ein Zeitfenster. Wer
        // in den Quellordner schreiben kann, ersetzt die geprüfte Datei danach
        // durch einen Verweis nach außen oder durch eine viel größere: geprüft
        // wurde die eine, kopiert die andere.
        //
        // Ein geöffneter Griff zeigt auf eine bestimmte Datei, nicht auf einen
        // Namen. Was danach mit dem Namen geschieht, ändert nichts mehr.
        //
        // **Was das nicht schließt:** die Lücke zwischen der Pfadprüfung des
        // Aufrufers und diesem Öffnen. Sie bleibt, und sie ist hinnehmbar —
        // wer in den Quellordner des Nutzers schreiben kann, während dieser
        // importiert, kann ohnehin mehr.
        let griff = std::fs::File::open(source).map_err(|error| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die Datei konnte nicht geöffnet werden.",
                    "The file could not be opened.",
                )
                .with_detail(format!("attach_open kind={:?}", error.kind()))
        })?;

        let metadata = griff.metadata().map_err(|error| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die gewählte Datei ließ sich nicht öffnen.",
                    "The chosen file could not be opened.",
                )
                .with_detail(format!("attach_stat kind={:?}", error.kind()))
        })?;

        if !metadata.is_file() {
            return Err(AppError::new(&catalog::MEDIA_TYPE_UNSUPPORTED)
                .with_reason_en(
                    "Es wurde kein einzelnes Dokument oder Bild ausgewählt.",
                    "No single document or image was chosen.",
                )
                .with_detail("attach_not_a_file"));
        }

        if metadata.len() > MAX_MEDIA_BYTES {
            return Err(AppError::new(&catalog::MEDIA_TOO_LARGE)
                .with_reason_en(
                    format!(
                        "Die Datei ist {} MB groß, erlaubt sind {} MB.",
                        metadata.len() / 1024 / 1024,
                        MAX_MEDIA_BYTES / 1024 / 1024
                    ),
                    format!(
                        "The file is {} MB; the limit is {} MB.",
                        metadata.len() / 1024 / 1024,
                        MAX_MEDIA_BYTES / 1024 / 1024
                    ),
                )
                .with_detail(format!("attach_too_large bytes={}", metadata.len())));
        }

        let original_filename = source
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("unbenannt")
            .to_owned();

        let relative = self.reserve_path(item_id, kind, source)?;
        let target = self.data_dir.join(&relative);
        if let Some(parent) = target.parent() {
            crate::paths::ensure_dir(parent)?;
        }

        // Aus dem Griff und nicht noch einmal aus dem Pfad (#363): kopiert wird
        // genau die Datei, die eben gemessen wurde.
        kopiere_aus(griff, &target).map_err(|error| {
            let _ = std::fs::remove_file(&target);
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Datei konnte nicht in Ihre Sammlung übernommen werden.",
                    "The file could not be taken into your collection.",
                )
                .with_detail(format!("attach_copy kind={:?}", error.kind()))
        })?;

        let entry = self.insert_row(item_id, kind, &relative, &original_filename);
        if entry.is_err() {
            // The row is the record of truth. A file with no row would sit in
            // the folder forever, invisible and unremovable.
            let _ = std::fs::remove_file(&target);
        }
        let entry = entry?;

        tracing::info!(item_id, media_id = entry.id, "Anhang übernommen");
        Ok(entry)
    }

    /// Builds the stored path: `media/<item>/<random>.<ext>`.
    ///
    /// A generated name rather than the user's own, because two files called
    /// `IMG_0001.jpg` from two different cameras must not collide, and because
    /// a file name is user input that would otherwise end up in a path.
    fn reserve_path(
        &self,
        item_id: i64,
        kind: MediaKind,
        source: &Path,
    ) -> Result<String, AppError> {
        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_lowercase)
            .unwrap_or_else(|| "bin".to_owned());

        // Enough entropy that a collision needs more files than a lifetime of
        // collecting produces, without pulling in a uuid dependency.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let counter = self
            .db
            .with_connection(|conn| {
                conn.query_row("SELECT count(*) FROM item_images", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .unwrap_or(0);

        Ok(format!(
            "{}/{item_id}/{stamp:x}{counter:x}.{extension}",
            kind.folder()
        ))
    }

    fn insert_row(
        &self,
        item_id: i64,
        kind: MediaKind,
        relative: &str,
        original_filename: &str,
    ) -> Result<MediaEntry, AppError> {
        let id = self
            .db
            .with_connection(|conn| {
                let next_order: i64 = match kind {
                    MediaKind::Image => conn.query_row(
                        "SELECT coalesce(max(sort_order), -1) + 1 FROM item_images WHERE item_id = ?1",
                        [item_id],
                        |row| row.get(0),
                    )?,
                    MediaKind::Document => conn.query_row(
                        "SELECT coalesce(max(sort_order), -1) + 1 FROM item_documents WHERE item_id = ?1",
                        [item_id],
                        |row| row.get(0),
                    )?,
                };

                match kind {
                    MediaKind::Image => conn.execute(
                        "INSERT INTO item_images (item_id, path, original_filename, sort_order, is_primary) \
                         VALUES (?1, ?2, ?3, ?4, \
                           (SELECT CASE WHEN count(*) = 0 THEN 1 ELSE 0 END FROM item_images WHERE item_id = ?1))",
                        rusqlite::params![item_id, relative, original_filename, next_order],
                    )?,
                    MediaKind::Document => conn.execute(
                        "INSERT INTO item_documents (item_id, path, original_filename, mime_type, sort_order) \
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        rusqlite::params![
                            item_id,
                            relative,
                            original_filename,
                            mime_type_for(relative),
                            next_order
                        ],
                    )?,
                };
                Ok(conn.last_insert_rowid())
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Anhang ließ sich nicht speichern.",
                    "The attachment could not be saved.",
                )
            })?;

        self.get(kind, id)
    }

    pub fn get(&self, kind: MediaKind, id: i64) -> Result<MediaEntry, AppError> {
        let found = self
            .db
            .with_connection(|conn| match kind {
                MediaKind::Image => conn
                    .query_row(
                        "SELECT id, item_id, path, original_filename, title, sort_order, is_primary \
                         FROM item_images WHERE id = ?1",
                        [id],
                        image_row,
                    )
                    .optional(),
                MediaKind::Document => conn
                    .query_row(
                        "SELECT id, item_id, path, original_filename, title, mime_type, sort_order \
                         FROM item_documents WHERE id = ?1",
                        [id],
                        document_row,
                    )
                    .optional(),
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Anhang ließ sich nicht laden.",
                    "The attachment could not be loaded.",
                )
            })?;

        found.ok_or_else(|| {
            AppError::new(&catalog::MEDIA_NOT_FOUND).with_detail(format!("get id={id}"))
        })
    }

    /// Every image of a record, in display order.
    pub fn images(&self, item_id: i64) -> Result<Vec<MediaEntry>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, item_id, path, original_filename, title, sort_order, is_primary \
                     FROM item_images WHERE item_id = ?1 ORDER BY sort_order, id",
                )?;
                let rows = stmt.query_map([item_id], image_row)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Bilder ließen sich nicht laden.",
                    "The images could not be loaded.",
                )
            })
    }

    /// Every document of a record, in display order.
    pub fn documents(&self, item_id: i64) -> Result<Vec<MediaEntry>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id, item_id, path, original_filename, title, mime_type, sort_order \
                     FROM item_documents WHERE item_id = ?1 ORDER BY sort_order, id",
                )?;
                let rows = stmt.query_map([item_id], document_row)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Dokumente ließen sich nicht laden.",
                    "The documents could not be loaded.",
                )
            })
    }

    /// Which picture the catalogue shows for each record of a collection.
    ///
    /// One query rather than one per record: the catalogue draws up to a
    /// thousand tiles, and a round trip per tile would be a thousand crossings
    /// of the bridge. Records without a picture are simply absent.
    pub fn primary_images(&self, collection_id: i64) -> Result<Vec<(i64, i64)>, AppError> {
        self.db
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT images.item_id, images.id \
                     FROM item_images AS images \
                     JOIN items ON items.id = images.item_id \
                     WHERE items.collection_id = ?1 \
                       AND items.deleted_at IS NULL \
                       AND images.is_primary = 1 \
                     ORDER BY images.item_id",
                )?;
                let rows = stmt.query_map([collection_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Hauptbilder ließen sich nicht laden.",
                    "The main images could not be loaded.",
                )
            })
    }

    /// The image shown in the catalogue view.
    pub fn primary_image(&self, item_id: i64) -> Result<Option<MediaEntry>, AppError> {
        Ok(self
            .images(item_id)?
            .into_iter()
            .find(|entry| entry.is_primary))
    }

    /// Marks one image as the one to show. Only one per record can be primary.
    pub fn set_primary_image(&self, id: i64) -> Result<(), AppError> {
        let entry = self.get(MediaKind::Image, id)?;

        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                tx.execute(
                    "UPDATE item_images SET is_primary = 0 WHERE item_id = ?1",
                    [entry.item_id],
                )?;
                tx.execute("UPDATE item_images SET is_primary = 1 WHERE id = ?1", [id])?;
                tx.commit()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Das Hauptbild ließ sich nicht festlegen.",
                    "The main image could not be set.",
                )
            })
    }

    pub fn set_title(&self, kind: MediaKind, id: i64, title: Option<&str>) -> Result<(), AppError> {
        self.get(kind, id)?;
        let title = title
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);

        self.db
            .with_connection(|conn| match kind {
                MediaKind::Image => conn.execute(
                    "UPDATE item_images SET title = ?1 WHERE id = ?2",
                    rusqlite::params![title, id],
                ),
                MediaKind::Document => conn.execute(
                    "UPDATE item_documents SET title = ?1 WHERE id = ?2",
                    rusqlite::params![title, id],
                ),
            })
            .map(|_| ())
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die Beschriftung ließ sich nicht speichern.",
                    "The caption could not be saved.",
                )
            })
    }

    /// Applies a new display order.
    pub fn reorder(&self, kind: MediaKind, ids_in_order: &[i64]) -> Result<(), AppError> {
        self.db
            .with_connection(|conn| {
                let tx = conn.unchecked_transaction()?;
                for (position, id) in ids_in_order.iter().enumerate() {
                    match kind {
                        MediaKind::Image => tx.execute(
                            "UPDATE item_images SET sort_order = ?1 WHERE id = ?2",
                            rusqlite::params![position as i64, id],
                        )?,
                        MediaKind::Document => tx.execute(
                            "UPDATE item_documents SET sort_order = ?1 WHERE id = ?2",
                            rusqlite::params![position as i64, id],
                        )?,
                    };
                }
                tx.commit()
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Die neue Reihenfolge ließ sich nicht speichern.",
                    "The new order could not be saved.",
                )
            })
    }

    /// Removes an attachment and its file.
    ///
    /// If the removed image was the primary one, the next remaining image takes
    /// over — a record whose catalogue tile is suddenly blank looks broken.
    pub fn remove(&self, kind: MediaKind, id: i64) -> Result<(), AppError> {
        let entry = self.get(kind, id)?;

        self.db
            .with_connection(|conn| match kind {
                MediaKind::Image => conn.execute("DELETE FROM item_images WHERE id = ?1", [id]),
                MediaKind::Document => {
                    conn.execute("DELETE FROM item_documents WHERE id = ?1", [id])
                }
            })
            .map_err(|fehler| {
                failure(
                    &fehler,
                    "Der Anhang ließ sich nicht entfernen.",
                    "The attachment could not be removed.",
                )
            })?;

        // Best effort: a file we cannot delete is untidy, not broken, and the
        // user has already been told the attachment is gone.
        //
        // Aber nur innerhalb des Datenordners (#221). Ein Pfad, der
        // herausführt, wird **nicht** angefasst — die Zeile verschwindet
        // trotzdem, denn einen Eintrag, den man nicht loswird, hilft niemandem.
        match entry.contained_path(&self.data_dir) {
            Ok(pfad) => {
                let _ = std::fs::remove_file(pfad);
            }
            Err(fehler) => {
                tracing::warn!(error = %fehler, "Anhang zeigt aus dem Datenordner heraus")
            }
        }

        if kind == MediaKind::Image && entry.is_primary {
            if let Some(next) = self.images(entry.item_id)?.first() {
                self.set_primary_image(next.id)?;
            }
        }

        Ok(())
    }

    /// Copies every attachment of one record onto another.
    ///
    /// This is what completes duplicating a record: copying only the rows would
    /// give two records one set of files, and removing either would break the
    /// other.
    pub fn copy_all(&self, from_item: i64, to_item: i64) -> Result<CopyReport, AppError> {
        let mut copied = 0;
        // Was übersprungen wurde. Ohne diese Zahl meldete die Anwendung
        // „Datensatz dupliziert", und die Kopie hatte stillschweigend weniger
        // Bilder als das Original (#232). Die Anwendung **weiß**, dass Dateien
        // fehlen können — `missing_files()` gibt es, und ihr Kopfkommentar sagt
        // wozu: damit der Nutzer es erfährt, „before they need the picture, not
        // while showing the collection to a visitor". Beim Kopieren wurde
        // dieselbe Erkenntnis weggeworfen.
        let mut missing = 0;
        // Welches Bild in der Kopie das Hauptbild werden soll. `insert_row`
        // erklärt das erste eingefügte dazu — richtig für einen frisch
        // angehängten Anhang, falsch für eine Kopie: dort hat der Nutzer die
        // Wahl bereits getroffen, und der Katalog zeigte danach ein anderes
        // Bild als beim Original (#216).
        let mut hauptbild = None;

        for (kind, entries) in [
            (MediaKind::Image, self.images(from_item)?),
            (MediaKind::Document, self.documents(from_item)?),
        ] {
            for entry in entries {
                // **Aufgelöst und nicht nur angesehen** (#346). Hier stand
                // `contained_path`, das die Bestandteile des gespeicherten
                // Pfades prüft: keine `..`, nicht absolut, also in Ordnung.
                //
                // Wird die verwaltete Datei aber durch einen Symlink ersetzt,
                // der aus dem Datenordner hinausführt, ist der gespeicherte
                // Pfad weiterhin unauffällig — und `std::fs::copy` folgte ihm.
                // Die fremde Datei lag danach als Anhang eines Modells in der
                // Sammlung, und niemand wusste mehr, woher sie kam.
                //
                // `contained_source` löst auf, statt zu raten. Es ist derselbe
                // Griff, den #329 für den Altimport gebracht hat; diese Stelle
                // ist der Zwilling davon, nur andersherum.
                let Ok(source) = contained_source(&self.data_dir, &entry.path) else {
                    tracing::warn!(
                        item_id = from_item,
                        "Anhang zeigt aus dem Datenordner heraus"
                    );
                    missing += 1;
                    continue;
                };
                if !source.exists() {
                    // The original is already missing. Skipping keeps the copy
                    // usable rather than failing the whole duplication — gezählt
                    // wird es trotzdem, damit die Oberfläche es sagen kann.
                    tracing::warn!(item_id = from_item, "Anhang fehlt beim Kopieren");
                    missing += 1;
                    continue;
                }

                let relative = self.reserve_path(to_item, kind, &source)?;
                let target = self.data_dir.join(&relative);
                if let Some(parent) = target.parent() {
                    crate::paths::ensure_dir(parent)?;
                }
                std::fs::copy(&source, &target).map_err(|error| {
                    AppError::new(&catalog::FILE_NOT_WRITABLE)
                        .with_reason_en(
                            "Ein Anhang ließ sich nicht mitkopieren.",
                            "An attachment could not be copied along.",
                        )
                        .with_detail(format!("copy_all kind={:?}", error.kind()))
                })?;

                let neu = self.insert_row(to_item, kind, &relative, &entry.original_filename)?;
                // Die Beschriftung ist der Text des Nutzers — „Führerstand",
                // „Rechnung vom 3.5." Sie fiel bisher weg, weil `insert_row`
                // sie nicht kennt: es legt an, was frisch angehängt wurde.
                if entry.title.is_some() {
                    self.set_title(kind, neu.id, entry.title.as_deref())?;
                }
                if kind == MediaKind::Image && entry.is_primary {
                    hauptbild = Some(neu.id);
                }
                copied += 1;
            }
        }

        // Erst am Ende: `set_primary_image` nimmt das Kennzeichen allen anderen
        // Bildern ab, und ein später eingefügtes bekäme es sonst nie.
        if let Some(id) = hauptbild {
            self.set_primary_image(id)?;
        }

        Ok(CopyReport { copied, missing })
    }

    /// Entfernt die Dateien aller Anhänge eines Datensatzes.
    ///
    /// Für das endgültige Löschen (#226). Die **Zeilen** räumt dort
    /// `ON DELETE CASCADE` ab; hier geht es nur um die Dateien, und die kennt
    /// nach dem `DELETE` niemand mehr.
    ///
    /// Eine Datei, die sich nicht löschen lässt, hält den Vorgang nicht auf:
    /// der Datensatz soll verschwinden, auch wenn ein Bild schreibgeschützt
    /// ist. Sie steht im Log.
    pub fn remove_all(&self, item_id: i64) -> Result<usize, AppError> {
        Ok(remove_files(&self.files_of(item_id)?))
    }

    /// Die Dateien dieses Datensatzes — als Pfade, ohne sie anzufassen.
    ///
    /// Für Aufrufer, die **erst** die Zeile entfernen und **dann** die Dateien
    /// (#337). Nach dem `DELETE` weiß niemand mehr, welche Dateien dazugehörten
    /// (#226) — also werden sie vorher gemerkt.
    ///
    /// Ein Eintrag, dessen Pfad aus dem Datenordner hinausführt, wird
    /// übersprungen: die Anwendung löscht nichts, was ihr nicht gehört.
    pub fn files_of(&self, item_id: i64) -> Result<Vec<PathBuf>, AppError> {
        let mut pfade = Vec::new();
        for entry in self
            .images(item_id)?
            .into_iter()
            .chain(self.documents(item_id)?)
        {
            match entry.contained_path(&self.data_dir) {
                Ok(pfad) => pfade.push(pfad),
                Err(_) => tracing::warn!(item_id, "Anhang zeigt aus dem Datenordner heraus"),
            }
        }
        Ok(pfade)
    }

    /// Attachments whose file has gone missing.
    ///
    /// Shown in the diagnostics screen so the user learns about it before they
    /// need the picture, not while showing the collection to a visitor.
    pub fn missing_files(&self, item_id: i64) -> Result<Vec<MediaEntry>, AppError> {
        let mut missing = Vec::new();
        for entry in self
            .images(item_id)?
            .into_iter()
            .chain(self.documents(item_id)?)
        {
            if !entry.absolute_path(&self.data_dir).exists() {
                missing.push(entry);
            }
        }
        Ok(missing)
    }

    /// Opens an attachment, refusing anything outside the data directory.
    ///
    /// The stored path comes from our own database, but a restored backup or a
    /// hand-edited file could carry `../../` — and this is the one place that
    /// turns a stored path into a real one (Z-9).
    pub fn resolve(&self, entry: &MediaEntry) -> Result<PathBuf, AppError> {
        // Erst an den Bestandteilen, dann an der Wirklichkeit: `canonicalize`
        // fängt zusätzlich einen symbolischen Verweis ab, der nach außen zeigt.
        let candidate = entry.contained_path(&self.data_dir)?;

        let root = self.data_dir.canonicalize().map_err(|error| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Der Datenordner ließ sich nicht öffnen.",
                    "The data folder could not be opened.",
                )
                .with_detail(format!("resolve_root kind={:?}", error.kind()))
        })?;
        let resolved = candidate.canonicalize().map_err(|_| {
            AppError::new(&catalog::MEDIA_FILE_MISSING)
                .with_reason_en(
                    format!("Die Datei „{}“ fehlt.", entry.original_filename),
                    format!("The file “{}” is missing.", entry.original_filename),
                )
                .with_detail("resolve_missing")
        })?;

        if !resolved.starts_with(&root) {
            return Err(AppError::new(&catalog::PATH_OUTSIDE_DATA_DIRECTORY)
                .with_detail("resolve_escaped_data_dir"));
        }

        Ok(resolved)
    }
}

fn image_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaEntry> {
    Ok(MediaEntry {
        id: row.get(0)?,
        item_id: row.get(1)?,
        kind: MediaKind::Image,
        path: row.get(2)?,
        original_filename: row.get(3)?,
        title: row.get(4)?,
        sort_order: row.get(5)?,
        is_primary: row.get(6)?,
        mime_type: None,
    })
}

fn document_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaEntry> {
    Ok(MediaEntry {
        id: row.get(0)?,
        item_id: row.get(1)?,
        kind: MediaKind::Document,
        path: row.get(2)?,
        original_filename: row.get(3)?,
        title: row.get(4)?,
        mime_type: row.get(5)?,
        sort_order: row.get(6)?,
        is_primary: false,
    })
}

/// Best-effort type hint so the system can pick the right application.
fn mime_type_for(path: &str) -> Option<&'static str> {
    let extension = Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_lowercase)?;

    Some(match extension.as_str() {
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
        "rtf" => "application/rtf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        _ => return None,
    })
}

fn failure(fehler: &rusqlite::Error, reason: &str, reason_en: &str) -> AppError {
    AppError::new(crate::db::failure_spec(fehler))
        .with_reason_en(reason.to_owned(), reason_en.to_owned())
        .with_detail("media_query_failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_photo_and_document_types_are_recognised() {
        assert_eq!(
            MediaKind::of(Path::new("Lok.JPG")).unwrap(),
            MediaKind::Image
        );
        assert_eq!(
            MediaKind::of(Path::new("foto.heic")).unwrap(),
            MediaKind::Image
        );
        assert_eq!(
            MediaKind::of(Path::new("Rechnung.pdf")).unwrap(),
            MediaKind::Document
        );
    }

    #[test]
    fn an_executable_is_refused_and_the_message_names_what_is_allowed() {
        let error = MediaKind::of(Path::new("virus.exe")).unwrap_err();
        let shown = error.to_user_error();

        assert_eq!(shown.code, "EBV-MEDIA-0001");
        assert!(shown.remedy.contains("PDF"));
        assert!(shown.remedy.contains("JPEG"));
        // Z-6: the user's file name must not reach the log.
        assert!(!error.to_string().contains("virus"));
    }

    #[test]
    fn a_file_without_an_extension_says_so_plainly() {
        let shown = MediaKind::of(Path::new("Datei"))
            .unwrap_err()
            .to_user_error();
        assert!(shown
            .reason
            .unwrap_or_default()
            .contains("keine erkennbare Endung"));
    }

    #[test]
    fn stored_paths_stay_relative_and_carry_the_record() {
        // An absolute path would break the moment a backup is restored under a
        // different user name (docs/Architektur.md § 4).
        assert_eq!(MediaKind::Image.folder(), "media");
        assert_eq!(MediaKind::Document.folder(), "documents");
    }
}
