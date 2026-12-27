//! Backups: making them, inspecting them, and putting them back.
//!
//! The old application could create a backup but had **no way to restore one** —
//! `restore_backup` was written and tested, and no button ever called it. That
//! is the single most important gap this module closes: a backup nobody can
//! restore is a false sense of safety, not a safety net.
//!
//! Two rules follow from that:
//!
//! * the user sees **what is inside** an archive before it replaces anything;
//! * restoring keeps the state it overwrites, so a mistaken restore is itself
//!   reversible.

use std::collections::HashSet;
use std::io::{BufRead as _, Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use super::restore::{ablage_neben, eintrag_zulaessig, entpacke, nicht_entpackt};
use super::schluesselbund::{Schluesselbund, ABLAGE};
use crate::db::Database;
use crate::error::{catalog, AppError};

pub use super::restore::{tausche_bestandteile, Ausgang, RestoreService};

/// How many automatic backups are kept (Z-7) — which ones, see
/// `automatic_backups_to_keep`.
pub const AUTOMATIC_BACKUP_COUNT: usize = 10;

/// Path inside the archive that holds the collection.
pub(super) const DATABASE_ENTRY: &str = "database/eisenbahnverwaltung.db";

/// Wo im Archiv die Schlüsselablage einer verschlossenen Sammlung liegt.
///
/// Ohne sie ließ sich eine zurückgespielte Sammlung auf einem anderen Rechner
/// mit nichts mehr öffnen (#593). Ein Schlüssel im Klartext steht darin nicht,
/// siehe [`super::schluesselbund`].
pub(super) const RING_ENTRY: &str = "database/eisenbahnverwaltung.schluessel";

/// Der Dateiname der Sammlung im Datenordner.
pub(super) const DATABASE_FILE: &str = "eisenbahnverwaltung.db";

/// Die Nebendateien, die SQLite im WAL-Modus daneben führt (#330).
pub(super) const WAL_SUFFIX: &str = "eisenbahnverwaltung.db-wal";
pub(super) const SHM_SUFFIX: &str = "eisenbahnverwaltung.db-shm";

/// Die Ordner, die neben der Sammlung zum Stand gehören.
pub(super) const ANHAENGE: [&str; 2] = ["media", "documents"];

/// Name prefix of a backup taken before a migration.
const MIGRATION_PREFIX: &str = "vor-migration";

/// How many backups from before an upgrade are kept (#196).
///
/// Fewer than the daily ones on purpose: they only ever appear when the schema
/// actually changes, so three of them span three releases — and the oldest of
/// those belongs to a schema this application can no longer open anyway.
pub const MIGRATION_BACKUP_COUNT: usize = 3;

/// The first eight bytes of every SQLite file.
///
/// Checked before a bare `.db` is treated as a collection: without it, any file
/// somebody dropped into the folder with the right name would be handed to
/// SQLite, and the error the user sees would be about page headers.
const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";

/// Whether a backup was made by the user, on the way out, or before an upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BackupKind {
    Manual,
    Automatic,
    /// Taken immediately before a schema migration (#196).
    ///
    /// A third kind rather than a second `Automatic` one, because the two
    /// differ in both directions: this one holds **only** the collection — no
    /// pictures, no documents — and it must not compete with the daily backups
    /// for the ten slots the retention rule keeps.
    Migration,
}

impl BackupKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manuell",
            Self::Automatic => "automatisch",
            Self::Migration => "vor-aktualisierung",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Manual => "sicherung",
            Self::Automatic => "auto",
            Self::Migration => MIGRATION_PREFIX,
        }
    }

    /// Reads the kind back out of a file name.
    fn from_filename(filename: &str) -> Self {
        if filename.starts_with(MIGRATION_PREFIX) {
            Self::Migration
        } else if filename.starts_with(Self::Automatic.prefix()) {
            Self::Automatic
        } else {
            Self::Manual
        }
    }
}

/// One archive on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupFile {
    pub filename: String,
    pub bytes: u64,
    pub kind: BackupKind,
    /// Ob zum Zurückspielen ein Kennwort nötig ist (#374).
    ///
    /// In der Liste und nicht erst beim Versuch: der Nutzer soll vor der Wahl
    /// sehen, welche Sicherung ihn nach etwas fragen wird — und nicht erst,
    /// nachdem er sie ausgewählt hat.
    #[serde(default)]
    pub verschluesselt: bool,
}

/// What an archive contains, shown before it replaces anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupContents {
    pub filename: String,
    pub bytes: u64,
    /// Which kind of backup this is — the dialog says different things for
    /// each, and „keine Bilder" means something else for a migration backup
    /// than for a full one that happens to have none.
    pub kind: BackupKind,
    pub has_database: bool,
    pub images: usize,
    pub documents: usize,
    /// Records inside the archived database, read without unpacking it in place.
    pub items: Option<i64>,
    pub collections: Option<i64>,
    /// Ob die gesicherte Sammlung selbst verschlossen ist (#471).
    ///
    /// Nicht zu verwechseln mit `BackupFile::verschluesselt`: dort geht es um
    /// ein kennwortgeschütztes **Archiv**, hier um das Sammlungsschloss in der
    /// Datei. Der Unterschied zählt für den Dialog — eine verschlossene
    /// Sammlung lässt sich ohne Kennwort zurückspielen, aber nicht zählen.
    #[serde(default)]
    pub verschlossene_sammlung: bool,
    /// The collection alone, without pictures and documents: those the user
    /// has stay as they are when this is restored.
    #[serde(default)]
    pub nur_sammlung: bool,
}

impl BackupContents {
    /// Whether this archive is worth restoring at all.
    pub fn is_restorable(&self) -> bool {
        self.has_database
    }
}

#[derive(Debug)]
pub struct BackupService<'a> {
    pub(super) data_dir: PathBuf,
    pub(super) database_path: PathBuf,
    backup_dir: PathBuf,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> BackupService<'a> {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        Self {
            database_path: data_dir.join(DATABASE_FILE),
            backup_dir: data_dir.join("backups"),
            data_dir,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn backup_dir(&self) -> &Path {
        &self.backup_dir
    }

    /// Writes a backup of the database, the images and the documents.
    ///
    /// `db` is checkpointed first: SQLite in WAL mode keeps recent writes in a
    /// side file, so copying only the main file would silently lose the last
    /// few minutes of work.
    /// Legt eine **verschlüsselte** Sicherung an (#374).
    ///
    /// Derselbe Weg wie [`Self::create`], nur wandert das fertige Archiv noch
    /// einmal durch den Tresor, bevor es an seinen Platz kommt. Das ganze
    /// Archiv, nicht die einzelnen Einträge: ein ZIP mit verschlüsselten
    /// Einträgen verrät im Verzeichnis weiterhin, wie die Dateien heißen und
    /// wie groß sie sind. Bei einer Sammlung wäre allein das eine Auskunft.
    ///
    /// **Ein vergessenes Kennwort ist eine verlorene Sicherung.** Es gibt keine
    /// Hintertür, und es soll keine geben — eine, die dem Hersteller offensteht,
    /// steht auch dem offen, der die Datei findet. Der Dialog sagt das, bevor
    /// jemand hier ankommt.
    pub fn create_verschluesselt(
        &self,
        db: &Database,
        kind: BackupKind,
        kennwort: &str,
    ) -> Result<BackupFile, AppError> {
        // Vor allem anderen. Sonst entstünde erst eine vollständige Sicherung
        // im Klartext, und die Meldung käme, wenn sie schon dasteht.
        if kennwort.trim().is_empty() {
            return Err(
                AppError::new(&catalog::BACKUP_PASSWORD_EMPTY).with_detail("backup_password_empty")
            );
        }

        // Derselbe Weg wie die offene Sicherung, nur mit einem Schritt mehr —
        // und der steht **vor** dem Umbenennen (#512). Bis 1.5.1 rief diese
        // Funktion `create` und überschrieb hinterher: dazwischen lag die
        // ganze Sammlung im Klartext unter dem Namen, den der Dialog als
        // Sicherung anbietet.
        let created = self.create_intern(db, kind, Some(kennwort))?;
        self.tidy_up(kind)?;
        Ok(created)
    }

    /// Ob diese Datei ein Kennwort verlangt.
    ///
    /// Die Anwendung muss das wissen, **bevor** sie fragt: sonst bekäme der
    /// Nutzer „das ist keine gültige Sicherung" für eine Datei, die vollkommen
    /// in Ordnung ist — nur eben verschlossen.
    #[must_use]
    pub fn ist_verschluesselt(&self, pfad: &Path) -> bool {
        let Ok(mut datei) = std::fs::File::open(pfad) else {
            return false;
        };
        let mut anfang = [0_u8; 8];
        use std::io::Read as _;
        datei.read_exact(&mut anfang).is_ok()
            && crate::services::tresor::ist_verschluesselt(&anfang)
    }

    pub fn create(&self, db: &Database, kind: BackupKind) -> Result<BackupFile, AppError> {
        let created = self.create_intern(db, kind, None)?;
        self.tidy_up(kind)?;
        Ok(created)
    }

    /// Das Netz vor einem Zurückspielen.
    ///
    /// **Ohne aufzuräumen**: das nähme womöglich genau die Sicherung weg, die
    /// gerade zurückgespielt wird. Die nächste automatische holt es nach.
    pub(super) fn create_net(&self, db: &Database) -> Result<(), AppError> {
        self.create_intern(db, BackupKind::Automatic, None)
            .map(|_| ())
    }

    fn tidy_up(&self, kind: BackupKind) -> Result<(), AppError> {
        if kind == BackupKind::Automatic {
            self.prune(BackupKind::Automatic, automatic_backups_to_keep)?;
        }
        Ok(())
    }

    /// Der gemeinsame Weg für beide Sicherungen (#512).
    ///
    /// **Die Reihenfolge ist die ganze Sorgfalt**: packen → *verschlüsseln* →
    /// umbenennen. Bis 1.5.1 lag die Verschlüsselung **hinter** dem Umbenennen:
    /// `create_verschluesselt` rief `create`, las die fertige Datei wieder ein
    /// und überschrieb sie. Dazwischen lag die ganze Sammlung im Klartext unter
    /// ihrem endgültigen Namen — dem, den der Dialog als Sicherung anbietet.
    ///
    /// Ein Prozessabbruch, ein Stromausfall, ein `kill`: die Aufräumpfade
    /// greifen dann nicht, und die Datei bleibt liegen. Wie lang das Fenster
    /// war, hing an der Größe der Sammlung — also genau die Zeit, in der ein
    /// Rechner in den Ruhezustand geht oder jemand die Anwendung abwürgt.
    fn create_intern(
        &self,
        db: &Database,
        kind: BackupKind,
        kennwort: Option<&str>,
    ) -> Result<BackupFile, AppError> {
        crate::paths::ensure_dir(&self.backup_dir)?;
        // Vor allem anderen: eine beschädigte Sammlung darf nicht zur Sicherung
        // werden (#104). Sonst fällt der Schaden erst auf, wenn eine Abfrage
        // stolpert — und bis dahin hat die Rotation die letzte heile Sicherung
        // womöglich schon hinausgeschoben.
        verify_intact(db)?;
        checkpoint(db)?;

        let (filename, target) = self.free_name(kind);
        // Daneben schreiben, am Ende umbenennen (#257). Wurde direkt in den
        // endgültigen Namen geschrieben, blieb bei einem Abbruch eine halbe
        // `.zip` liegen — die aussah wie eine Sicherung und in der Liste stand.
        // Der Name kommt aus `paths`, samt Ausweichnamen bei Kollision: eine
        // vorhandene `…​.imbau` gehört dem Nutzer und wird nicht entfernt (#331).
        //
        // Der Fehler wird auf den fachlichen umgeschrieben: „Am gewählten Ort
        // ließ sich nicht schreiben" ist wahr und sagt dem Nutzer weniger als
        // „Die Sicherung konnte nicht angelegt werden" (Z-5).
        //
        // Die **offene Datei** wird weiterverwendet, nicht der Pfad noch einmal
        // geöffnet: sonst schriebe die Sicherung in einen Namen, der zwischen
        // Reservierung und Schreiben etwas anderes bezeichnen kann.
        let (im_bau, file) = crate::paths::reserve_sidecar(&target).map_err(|_| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Sicherung konnte nicht angelegt werden.",
                    "The backup could not be created.",
                )
                .with_detail("backup_create_sidecar")
        })?;

        let archive = zip::ZipWriter::new(file);
        let options: zip::write::SimpleFileOptions =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        // Jeder Fehlschlag räumt die halb geschriebene Datei weg (#257).
        //
        // Der Schreiber wird **hineingegeben**, nicht ausgeliehen: So fällt er
        // auf jedem Weg aus dieser Funktion heraus, auch auf dem, den ein `?`
        // mitten im Packen nimmt.
        let gepackt = (|mut archive: zip::ZipWriter<std::fs::File>| {
            add_file(&mut archive, options, &self.database_path, DATABASE_ENTRY)?;
            if Database::ist_verschluesselt(&self.database_path) {
                let ablage = self.data_dir.join(ABLAGE);
                add_file(&mut archive, options, &ablage, RING_ENTRY)?;
            }
            add_tree(&mut archive, options, &self.data_dir.join("media"), "media")?;
            add_tree(
                &mut archive,
                options,
                &self.data_dir.join("documents"),
                "documents",
            )?;
            archive.finish().map_err(|_| write_failed("finish"))?;
            Ok::<(), AppError>(())
        })(archive);
        if let Err(fehler) = gepackt {
            let _ = std::fs::remove_file(&im_bau);
            return Err(fehler);
        }

        // **Vor** dem Umbenennen (#512). Was hier schiefgeht, hinterlässt eine
        // Nebendatei — und die trägt nicht den Namen einer Sicherung.
        if let Some(kennwort) = kennwort {
            let klartext = std::fs::read(&im_bau).map_err(|fehler| {
                let _ = std::fs::remove_file(&im_bau);
                AppError::new(&catalog::FILE_NOT_READABLE)
                    .with_detail(format!("backup_encrypt_read kind={:?}", fehler.kind()))
            })?;

            let verschlossen = match crate::services::tresor::verschliessen(&klartext, kennwort) {
                Ok(inhalt) => inhalt,
                Err(fehler) => {
                    let _ = std::fs::remove_file(&im_bau);
                    return Err(fehler);
                }
            };

            std::fs::write(&im_bau, &verschlossen).map_err(|fehler| {
                let _ = std::fs::remove_file(&im_bau);
                AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_detail(format!("backup_encrypt_write kind={:?}", fehler.kind()))
            })?;
        }

        std::fs::rename(&im_bau, &target).map_err(|error| {
            let _ = std::fs::remove_file(&im_bau);
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Sicherung konnte nicht abgelegt werden.",
                    "The backup could not be stored.",
                )
                .with_detail(format!("backup_rename kind={:?}", error.kind()))
        })?;
        // Die Sicherung enthält dieselbe Sammlung wie die Datenbank und geht
        // deshalb genauso wenig andere an (#104).
        crate::paths::ensure_private_file(&target)?;

        let bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        record_metadata(db, &filename, kind, bytes);

        // **Danach** den Zeitstempel der Sicherung nachziehen (#366).
        //
        // `record_metadata` schreibt eine Zeile in dieselbe Datenbank, die
        // gerade gesichert wurde. Das ist eine Änderung an der Sammlung — und
        // damit war die eben entstandene Sicherung sofort wieder älter als der
        // Stand, gegen den sie geprüft wird.
        //
        // Die Folge sah man nicht sofort: bei jedem Start eine neue
        // automatische Sicherung, und nach zehn Starts hatte die Rotation die
        // einzige brauchbare hinausgeschoben. Genau der Schaden, den #218
        // abwenden sollte.
        //
        // Die Zeile nicht zu schreiben wäre die andere Möglichkeit; sie kostete
        // die Angaben, aus denen die Liste ihre Zahlen nimmt. Den Zeitstempel
        // nachzuziehen kostet nichts und sagt die Wahrheit: die Sicherung ist
        // fertig, nachdem alles geschrieben ist.
        if let Ok(datei) = std::fs::File::options().write(true).open(&target) {
            let _ = datei.set_modified(std::time::SystemTime::now());
        }

        let verschluesselt = kennwort.is_some();
        tracing::info!(
            bytes,
            kind = kind.as_str(),
            verschluesselt,
            "Sicherung angelegt"
        );
        Ok(BackupFile {
            filename,
            bytes,
            kind,
            verschluesselt,
        })
    }

    /// Legt eine automatische Sicherung an, wenn seit der letzten etwas geschah.
    ///
    /// Z-7 sagt „automatisches Backup **beim Beenden**, rollierend die letzten
    /// 10". Gebaut war alles — `BackupKind::Automatic`, `AUTOMATIC_BACKUP_COUNT`
    /// und die Rotation in [`Self::create`] —, nur ausgelöst wurde es nie außer
    /// als Sicherheitsnetz vor einem Zurückspielen. Wer den Sicherungsdialog
    /// nicht von selbst öffnete — und warum sollte er, es steht ja da, dass es
    /// automatisch geht —, hatte nach einem Jahr Arbeit genau eine Sicherung
    /// (#218).
    ///
    /// **Beim Start statt beim Beenden**, und das ist eine Abweichung vom
    /// Wortlaut von Z-7, keine Auslegung: Eine große Sammlung mit vielen
    /// Bildern braucht dafür Sekunden, und ein Fenster, das nicht zugeht, wirkt
    /// kaputt. Beim Start ist ohnehin die Stelle, an der migriert und aufgeräumt
    /// wird — und ein Absturz kostet dann höchstens eine Sitzung statt aller.
    ///
    /// `database_modified` ist der Stand der Datei **vor** dem Öffnen. Ohne ihn
    /// entstünde bei jedem Start eine Sicherung, auch wenn niemand etwas
    /// geändert hat; nach zehn Starts stünden zehn gleiche da, und die Rotation
    /// hätte die einzige brauchbare hinausgeschoben. `None` heißt „nicht
    /// feststellbar" und führt zur Sicherung — im Zweifel lieber eine zu viel.
    pub fn create_if_due(
        &self,
        db: &Database,
        database_modified: Option<std::time::SystemTime>,
    ) -> Result<Option<BackupFile>, AppError> {
        if !self.is_due(database_modified) {
            return Ok(None);
        }
        self.create(db, BackupKind::Automatic).map(Some)
    }

    /// Der Stand der Sammlung — über **alle drei** Dateien hinweg (#330).
    ///
    /// Eine SQLite-Datenbank im WAL-Modus ist keine Datei, sondern drei:
    /// `…​.db`, `…​.db-wal` und `…​.db-shm`. Wer nur die erste ansieht, sieht nach
    /// einem Absturz einen Stand von vorgestern, während im WAL bestätigte
    /// Transaktionen von eben liegen. Die Fälligkeitsprüfung entschiede dann,
    /// es sei nichts zu sichern — und ließe genau die Arbeit ungesichert, die
    /// am ehesten verloren geht.
    ///
    /// Ein sauberer Verbindungsabbau mit Checkpoint begrenzt den Fall. Genau
    /// darauf kann man sich nach einem Absturz aber nicht berufen.
    ///
    /// **Vor** dem Öffnen der Datenbank aufzurufen: das Öffnen legt das WAL an
    /// und macht damit jeden Start zu einer Änderung.
    ///
    /// `None` heißt „nicht feststellbar" und führt zur Sicherung — im Zweifel
    /// lieber eine zu viel.
    pub fn database_modified(&self) -> Option<std::time::SystemTime> {
        let mut juengste = std::fs::metadata(&self.database_path)
            .and_then(|daten| daten.modified())
            .ok();

        // **Nur `-wal`, nicht `-shm`.** Im Write-Ahead-Log stehen bestätigte
        // Transaktionen — dort kann Arbeit liegen, die die Hauptdatei nicht
        // kennt. `-shm` ist geteilter Speicher zur Abstimmung zwischen
        // Verbindungen und wird auch beim reinen **Lesen** angefasst. Wer ihn
        // mitzählt, hält eine Sitzung, in der nur geblättert wurde, für eine
        // Änderung — und legt bei jedem Start eine Sicherung an. Nach zehn
        // Starts hätte die Rotation die einzige brauchbare hinausgeschoben, und
        // das ist genau der Schaden, den #218 abwenden sollte.
        let mut neben = self.database_path.clone().into_os_string();
        neben.push("-wal");
        let wal = std::fs::metadata(PathBuf::from(neben))
            .and_then(|daten| daten.modified())
            .ok();

        juengste = match (juengste, wal) {
            (Some(datei), Some(log)) => Some(datei.max(log)),
            (datei, log) => datei.or(log),
        };

        juengste
    }

    /// Ob seit der jüngsten automatischen Sicherung etwas geschehen ist.
    fn is_due(&self, database_modified: Option<std::time::SystemTime>) -> bool {
        let Some(geaendert) = database_modified else {
            return true;
        };

        let Ok(entries) = std::fs::read_dir(&self.backup_dir) else {
            return true;
        };

        let juengste = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| BackupKind::from_filename(name) == BackupKind::Automatic)
            })
            .filter_map(|entry| entry.metadata().ok()?.modified().ok())
            .max();

        // Keine automatische Sicherung: dann ist sie fällig.
        juengste.is_none_or(|stand| geaendert > stand)
    }

    /// Finds a file name that is not taken yet.
    fn free_name(&self, kind: BackupKind) -> (String, PathBuf) {
        next_free_name(
            &self.backup_dir,
            &format!("{}-{}", kind.prefix(), timestamp()),
            "zip",
        )
    }

    /// Every archive in the backup folder, newest first.
    pub fn list(&self) -> Result<Vec<BackupFile>, AppError> {
        let Ok(entries) = std::fs::read_dir(&self.backup_dir) else {
            return Ok(Vec::new());
        };

        // Auch `.db` (#196): die Sicherung vor einer Aktualisierung ist eine
        // nackte Datenbankdatei. Sie hier zu übergehen hieß, dass sie in keiner
        // Liste stand, über keinen Knopf zurückzuspielen war und von der
        // Aufbewahrung nie erfasst wurde — sie lag für immer da.
        let mut found: Vec<BackupFile> = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "zip" || ext == "db")
            })
            .filter_map(|entry| {
                let filename = entry.file_name().to_string_lossy().into_owned();
                let bytes = entry.metadata().ok()?.len();
                let kind = BackupKind::from_filename(&filename);
                // Am Inhalt und nicht am Namen: ein Dateiname lässt sich
                // umbenennen, und eine Sicherung, die sich für offen ausgibt
                // und es nicht ist, gäbe eine unverständliche Meldung.
                let verschluesselt = self.ist_verschluesselt(&entry.path());
                Some(BackupFile {
                    filename,
                    bytes,
                    kind,
                    verschluesselt,
                })
            })
            .collect();

        // Sort by the timestamp *inside* the name, not by the whole name: the
        // prefix differs between manual and automatic backups, so a plain name
        // sort would put every manual backup ahead of every automatic one
        // regardless of age — and "newest first" would be a lie.
        found.sort_by(|a, b| {
            age_key(&b.filename)
                .cmp(&age_key(&a.filename))
                .then_with(|| b.filename.cmp(&a.filename))
        });
        Ok(found)
    }

    /// Legt eine Kopie einer Sicherung dorthin, wo der Nutzer sie haben will.
    ///
    /// Der eigene Datenordner ist die richtige Voreinstellung — er kostet keine
    /// Frage. Er schützt nur gegen den Fehler nicht, gegen den man sichert:
    /// eine defekte Festplatte nimmt die Sammlung **und alle zehn Sicherungen**
    /// mit (#229).
    ///
    /// Geschrieben wird über eine Nebendatei und erst dann umbenannt. Bricht
    /// das Kopieren auf halbem Weg ab — der Stick wird gezogen, der Platz geht
    /// aus —, liegt am Ziel keine halbe Sicherung, die aussieht wie eine ganze.
    /// Die ursprüngliche Datei wird dabei nur gelesen.
    pub fn copy_to(&self, filename: &str, target: &Path) -> Result<(), AppError> {
        let quelle = self.backup_dir.join(schlichter_name(filename)?);
        // **Nicht** `with_extension`: das ersetzt die Endung, statt sie
        // anzuhängen — aus `sicherung.zip` wurde `sicherung.imbau`, und wer
        // eine eigene Datei dieses Namens hatte, verlor sie wortlos (#331).
        //
        // Auch hier der fachliche Fehler: der häufigste Fall ist ein Stick, der
        // nicht steckt, und dazu gehört „Die Sicherung ließ sich nicht an den
        // gewählten Ort kopieren" samt EBV-BACK-0005 (Z-5).
        let (unfertig, mut ziel) = crate::paths::reserve_sidecar(target).map_err(|_| {
            AppError::new(&catalog::BACKUP_COPY_FAILED)
                .with_reason_en(
                    "Die Sicherung ließ sich nicht an den gewählten Ort kopieren.",
                    "The backup could not be copied to the chosen location.",
                )
                .with_detail("copy_sidecar")
        })?;

        // `io::copy` in die reservierte Datei statt `fs::copy` auf ihren Pfad:
        // der Pfad kann zwischen Reservierung und Kopie ein anderer geworden
        // sein, die Datei nicht.
        let ergebnis = std::fs::File::open(&quelle)
            .and_then(|mut aus| std::io::copy(&mut aus, &mut ziel))
            .and_then(|_| ziel.sync_all())
            .and_then(|()| {
                drop(ziel);
                std::fs::rename(&unfertig, target)
            })
            .map_err(|error| {
                AppError::new(&catalog::BACKUP_COPY_FAILED)
                    .with_reason_en(
                        "Die Sicherung ließ sich nicht an den gewählten Ort kopieren.",
                        "The backup could not be copied to the chosen location.",
                    )
                    .with_detail(format!("copy_failed: {error}"))
            });

        if ergebnis.is_err() {
            // Kein zweiter Fehler daraus: die Nebendatei ist nur dann da, wenn
            // das Kopieren durchkam und das Umbenennen scheiterte.
            let _ = std::fs::remove_file(&unfertig);
        }
        ergebnis?;

        // Zu einer nackten Kopie gehört ihre Ablage (#593). Was dort schon
        // liegt, gehört dem Nutzer und bleibt.
        let ablage = ablage_neben(&quelle);
        let daneben = ablage_neben(target);
        if is_bare_database(&quelle) && ablage.exists() && !daneben.exists() {
            std::fs::copy(&ablage, &daneben).map_err(|error| {
                AppError::new(&catalog::BACKUP_COPY_FAILED)
                    .with_detail(format!("copy_keyring kind={:?}", error.kind()))
            })?;
        }
        Ok(())
    }

    /// Takes a backup from somewhere else into the backup folder.
    ///
    /// The way back for what [`Self::copy_to`] carried out of the house: on a
    /// new computer the folder is empty, and the file on the stick is all there
    /// is. It is looked at before anything is copied, and it counts as made by
    /// hand — the retention rule for automatic ones would throw the oldest
    /// away, which is exactly the one just fetched.
    pub fn bring_in(&self, source: &Path) -> Result<BackupFile, AppError> {
        let filename = file_name_of(source);
        let own = self.backup_dir.join(&filename);
        let is_here = matches!(
            (own.canonicalize(), source.canonicalize()),
            (Ok(own), Ok(source)) if own == source
        );
        if is_here {
            return self.listed(&filename);
        }
        let bare = is_bare_database(source);
        // SQLite keeps the newest entries in a file beside the collection until
        // the application is quit. Copied without it they were gone, unnoticed.
        let pending = beside(source, "-wal");
        if bare && std::fs::metadata(pending).is_ok_and(|data| data.len() > 0) {
            return Err(AppError::new(&catalog::BACKUP_NOT_FINISHED).with_detail("bring_in_wal"));
        }
        if !self.ist_verschluesselt(source) && !self.inspect(source)?.has_database {
            return Err(
                AppError::new(&catalog::BACKUP_WITHOUT_DATABASE).with_detail("bring_in_foreign")
            );
        }

        crate::paths::ensure_dir(&self.backup_dir)?;
        let base = format!(
            "{}-{}",
            BackupKind::Manual.prefix(),
            moment_of(&filename, source)
        );
        let extension = if bare { "db" } else { "zip" };
        let same = format!("{base}.{extension}");
        let already = self.backup_dir.join(&same);
        if same_content(source, &already) {
            // Fetched before, but without its key: this is the way to add it.
            if bare && !ablage_neben(&already).exists() {
                bring_ring(source, &already)?;
            }
            return self.listed(&same);
        }

        let (name, target) = next_free_name(&self.backup_dir, &base, extension);
        let (unfinished, mut file) = crate::paths::reserve_sidecar(&target)?;
        let copied = std::fs::File::open(source)
            .and_then(|mut from| std::io::copy(&mut from, &mut file))
            .and_then(|_| file.sync_all());
        drop(file);
        let result = copied
            .map_err(|error| bring_failed("bring_in", &error))
            .and_then(|()| crate::paths::ensure_private_file(&unfinished))
            .and_then(|()| {
                // The key ring of a locked collection first: without it the
                // copy in the list could not be opened.
                let ring = bare && bring_ring(source, &target)?;
                std::fs::rename(&unfinished, &target).map_err(|error| {
                    if ring {
                        let _ = std::fs::remove_file(ablage_neben(&target));
                    }
                    bring_failed("bring_rename", &error)
                })
            });
        if result.is_err() {
            let _ = std::fs::remove_file(&unfinished);
        }
        result?;
        self.listed(&name)
    }

    /// One entry of [`Self::list`].
    fn listed(&self, filename: &str) -> Result<BackupFile, AppError> {
        self.list()?
            .into_iter()
            .find(|file| file.filename == filename)
            .ok_or_else(|| {
                AppError::new(&catalog::BACKUP_WITHOUT_DATABASE).with_detail("bring_in_not_listed")
            })
    }

    /// [`Self::inspect`] for a name taken from [`Self::list`].
    ///
    /// The check sits here and not with the callers: a path assembled from an
    /// unchecked name leaves the backup folder with a single `../`.
    pub fn inspect_named(&self, filename: &str) -> Result<BackupContents, AppError> {
        self.inspect(&self.backup_dir.join(schlichter_name(filename)?))
    }

    /// Looks inside an archive without changing anything.
    ///
    /// This is what makes restoring a decision rather than a gamble: the user
    /// sees how many records and pictures are in there before it replaces what
    /// they have.
    pub fn inspect(&self, path: &Path) -> Result<BackupContents, AppError> {
        if is_bare_database(path) {
            return self.inspect_bare(path);
        }

        let file = std::fs::File::open(path).map_err(|error| {
            AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Die Sicherungsdatei ließ sich nicht öffnen.",
                    "The backup file could not be opened.",
                )
                .with_detail(format!("inspect_open kind={:?}", error.kind()))
        })?;
        let mut archive = zip::ZipArchive::new(file).map_err(|_| not_an_archive())?;
        self.inspect_archive(path, &mut archive)
    }

    /// Dasselbe an einem geöffneten Archiv; `path` gibt Namen und Größe.
    pub(super) fn inspect_archive<R: Read + std::io::Seek>(
        &self,
        path: &Path,
        archive: &mut zip::ZipArchive<R>,
    ) -> Result<BackupContents, AppError> {
        let mut has_database = false;
        let mut images = 0;
        let mut documents = 0;
        for index in 0..archive.len() {
            let Ok(entry) = archive.by_index(index) else {
                continue;
            };
            if !entry.is_file() {
                continue;
            }
            // An undecodable name is none of ours; restoring rejects it below.
            let Ok(name) = entry.name() else {
                continue;
            };
            if name == DATABASE_ENTRY {
                has_database = true;
            } else if name.starts_with("media/") {
                images += 1;
            } else if name.starts_with("documents/") {
                documents += 1;
            }
        }

        // Der Name allein genügt nicht (#224). Hier stand einmal nur
        // `has_database`, gesetzt, weil ein Eintrag so heißt. Ein ZIP mit zwölf
        // Byte Text unter diesem Namen galt damit als wiederherstellbare
        // Sammlung — und `restore()` kopierte die Bytes über die laufende.
        //
        // Wiederherstellbar ist eine Sicherung erst, wenn die enthaltene Datei
        // sich als SQLite öffnen **und** befragen lässt.
        let (items, collections) = if has_database {
            count_inside(archive, &self.data_dir)?.unwrap_or((None, None))
        } else {
            (None, None)
        };

        // Nicht zu zählen heißt nicht: nicht vorhanden (#474).
        //
        // Eine verschlossene Sammlung (#400) lässt sich ohne Kennwort nicht
        // befragen, und genau daran fiel sie hier durch. Der `.db`-Weg hat das
        // mit #471 gelernt — `inspect_bare` sagt es ausführlich —, der ZIP-Weg
        // hatte denselben Satz nie bekommen. Das ist der häufigere Weg: er ist
        // der aus dem Dialog.
        let verschlossen = has_database
            && items.is_none()
            && collections.is_none()
            && verschlossen_im_archiv(archive);

        let has_database =
            has_database && (verschlossen || (items.is_some() && collections.is_some()));

        Ok(BackupContents {
            filename: file_name_of(path),
            bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            kind: BackupKind::from_filename(&file_name_of(path)),
            has_database,
            images,
            documents,
            items,
            collections,
            verschlossene_sammlung: verschlossen,
            nur_sammlung: false,
        })
    }

    /// Looks into a bare database file — the shape a migration backup has.
    ///
    /// No archive to open, so no entries to count: a migration backup holds the
    /// collection and nothing else. The counts still come from the file itself,
    /// because a number the user confirms a restore on must not be guessed.
    fn inspect_bare(&self, path: &Path) -> Result<BackupContents, AppError> {
        let filename = file_name_of(path);

        // Eine verschlossene Sammlung (#400) beginnt mit dem Salz von SQLCipher
        // und nicht mit `SQLite format 3\0`. Bis 1.5.0 fiel sie deshalb hier
        // heraus und bekam „das ist keine Sammlung" zu hören — ausgerechnet die
        // Sicherung derer, die den stärksten Schutz gewählt haben (#471).
        //
        // Sie **ist** eine Sammlung, und das Zurückspielen kopiert ohnehin nur
        // Bytes; das Kennwort braucht erst der nächste Programmstart. Was hier
        // fehlt, sind die Zahlen: sie stehen hinter dem Schloss, und dieser
        // Dienst hat den Schlüssel nicht. Also `None` — nicht geraten.
        if !looks_like_sqlite(path) {
            if !sieht_aus_wie_verschlossene_sammlung(path) {
                return Err(AppError::new(&catalog::BACKUP_UNREADABLE)
                    .with_reason_en(
                        "Diese Datei ist keine Sammlung der Eisenbahnverwaltung. Es wurde nichts \
                         verändert.",
                        "This file is not a collection of the Eisenbahnverwaltung. Nothing was \
                         changed.",
                    )
                    .with_detail("inspect_bare_not_sqlite"));
            }
            return Ok(BackupContents {
                bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                kind: BackupKind::from_filename(&filename),
                filename,
                has_database: true,
                images: 0,
                documents: 0,
                items: None,
                collections: None,
                verschlossene_sammlung: true,
                nur_sammlung: true,
            });
        }

        let (items, collections) = count_in_file(path).unwrap_or((None, None));
        if items.is_none() && collections.is_none() {
            return Err(AppError::new(&catalog::BACKUP_UNREADABLE)
                .with_reason_en(
                    "Die Sicherungsdatei ließ sich nicht lesen. Es wurde nichts verändert.",
                    "The backup file could not be read. Nothing was changed.",
                )
                .with_detail("inspect_bare_unreadable"));
        }

        Ok(BackupContents {
            bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            kind: BackupKind::from_filename(&filename),
            filename,
            has_database: true,
            // Eine Migrationssicherung enthält **nur** die Sammlung. Das ist
            // keine Lücke, sondern die Entscheidung aus #196: sie entsteht beim
            // Programmstart, und alle Bilder mitzuschreiben kostete dort Zeit
            // und Platz, ohne dass eine Migration je Bilder anfasst.
            images: 0,
            documents: 0,
            items,
            collections,
            verschlossene_sammlung: false,
            nur_sammlung: true,
        })
    }

    /// Copies the database aside before a migration changes it (#196).
    ///
    /// Hier statt in `db/mod.rs`, damit der Name, die Art und die Aufbewahrung
    /// an einer Stelle stehen — dort standen sie auseinander, und deshalb kannte
    /// die Liste diese Dateien nicht.
    ///
    /// **Checkpointed first.** WAL mode keeps recent writes in a side file, and
    /// that file is not copied along. Ohne den Checkpoint wäre die Kopie ein
    /// älterer Stand als die Datei, die sie schützen soll — und das fiele erst
    /// an dem Tag auf, an dem sie gebraucht wird.
    ///
    /// Gibt den Dateinamen zurück, damit der Aufrufer ihn protokollieren kann.
    pub fn back_up_before_migration(&self, db: &Database, from: u32) -> Result<String, AppError> {
        let source = self.database_path.clone();
        db.with_connection(|conn| conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);"))
            .map_err(|error| {
                checkpoint_before_migration_failed(&error, "checkpoint_before_migration")
            })?;
        self.copy_aside(&source, from)
    }

    /// Dasselbe auf einer Verbindung, die noch keine `Database` ist.
    ///
    /// `Database::open` sichert **innerhalb** des Öffnens: die Migration läuft,
    /// bevor der Wert fertig ist, den die öffentliche Fassung verlangt. Der Pfad
    /// kommt deshalb von außen mit — beim Öffnen steht noch nicht fest, dass die
    /// Datei so heißt, wie dieser Dienst es annimmt (Tests öffnen andere Namen).
    pub(crate) fn back_up_before_migration_on(
        &self,
        connection: &rusqlite::Connection,
        source: &Path,
        from: u32,
    ) -> Result<String, AppError> {
        // Erst prüfen, dann kopieren (#260). Die gewöhnliche Sicherung tut das
        // seit #104 — „eine beschädigte Sammlung darf nicht zur Sicherung
        // werden" —, diese hier nicht. Sie ist aber die eine, auf die es
        // ankommt: sie soll den Nutzer vor einer schiefgehenden Migration
        // schützen, und war sie selbst schon defekt, schützt sie vor nichts.
        //
        // Beim Öffnen wird nur `SELECT count(*) FROM sqlite_master` ausgeführt;
        // das gelingt auch, wenn andere Seiten beschädigt sind.
        // Vollständig, nicht `integrity_check(1)`: die Kurzfassung bricht nach
        // dem ersten Fund ab und übersieht eine Beschädigung, die weiter hinten
        // liegt. Sie läuft einmal beim Start und nur, wenn wirklich migriert
        // wird — dort ist Gründlichkeit die richtige Wahl.
        let antwort = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .map_err(|error| {
                // Über `failure_spec`, damit eine volle Platte hier nicht als
                // „schließen Sie andere Programme" herauskommt (#479).
                AppError::new(crate::db::failure_spec(&error))
                    .with_reason_en(
                        "Die Sammlung ließ sich vor der Aktualisierung nicht prüfen.",
                        "The collection could not be checked before the upgrade.",
                    )
                    .with_detail("integrity_check_before_migration_unavailable")
            })?;
        if antwort != "ok" {
            return Err(AppError::new(&catalog::DATABASE_CORRUPT)
                .with_reason_en(
                    "Ihre Sammlung ist beschädigt. Die Aktualisierung wurde deshalb nicht \
                     begonnen — eine Sicherung davon wäre ebenfalls beschädigt.",
                    "Your collection is damaged. The upgrade was therefore not started — a \
                     backup of it would be damaged as well.",
                )
                .with_detail("integrity_check_before_migration_failed"));
        }

        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|error| {
                checkpoint_before_migration_failed(&error, "checkpoint_before_migration")
            })?;
        self.copy_aside(source, from)
    }

    /// Die Ablage einer verschlossenen Sammlung, neben ihre Kopie.
    fn copy_ring_aside(&self, source: &Path, target: &Path) -> Result<(), AppError> {
        if !Database::ist_verschluesselt(source) || !Schluesselbund::vorhanden(source) {
            return Ok(());
        }
        let ablage = ablage_neben(target);
        std::fs::copy(source.with_file_name(ABLAGE), &ablage)
            .map_err(|_| write_failed("keyring"))?;
        crate::paths::ensure_private_file(&ablage)
    }

    /// Legt die Kopie ab und räumt die ältesten weg.
    fn copy_aside(&self, source: &Path, from: u32) -> Result<String, AppError> {
        crate::paths::ensure_dir(&self.backup_dir)?;

        let (filename, target) = next_free_name(
            &self.backup_dir,
            &format!("{}-v{from}-{}", MIGRATION_PREFIX, timestamp()),
            "db",
        );

        std::fs::copy(source, &target).map_err(|error| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Vor der Aktualisierung Ihrer Sammlung konnte keine Sicherung angelegt \
                     werden. Die Aktualisierung wurde deshalb nicht begonnen.",
                    "No backup could be made before your collection was upgraded. The upgrade \
                     was therefore not started.",
                )
                .with_detail(format!("backup kind={:?}", error.kind()))
        })?;
        crate::paths::ensure_private_file(&target)?;
        self.copy_ring_aside(source, &target)?;

        self.prune(BackupKind::Migration, |names| {
            names
                .iter()
                .take(MIGRATION_BACKUP_COUNT)
                .map(ToString::to_string)
                .collect()
        })?;
        tracing::info!(from_version = from, "Sicherung vor Migration angelegt");
        Ok(filename)
    }

    /// Removes the backups of one kind that `keep` does not name.
    ///
    /// `keep` is given the file names, newest first.
    fn prune(
        &self,
        kind: BackupKind,
        keep: fn(&[&str]) -> HashSet<String>,
    ) -> Result<(), AppError> {
        let gleicher_art: Vec<BackupFile> = self
            .list()?
            .into_iter()
            .filter(|entry| entry.kind == kind)
            .collect();

        let names: Vec<&str> = gleicher_art
            .iter()
            .map(|entry| entry.filename.as_str())
            .collect();
        let kept = keep(&names);
        for stale in names.iter().filter(|name| !kept.contains(**name)) {
            let stale = self.backup_dir.join(stale);
            let _ = std::fs::remove_file(&stale);
            if is_bare_database(&stale) {
                let _ = std::fs::remove_file(ablage_neben(&stale));
                for ending in ["-shm", "-wal"] {
                    let mut sidecar = stale.clone().into_os_string();
                    sidecar.push(ending);
                    let _ = std::fs::remove_file(sidecar);
                }
            }
        }
        Ok(())
    }
}

/// Which automatic backups stay, out of names sorted newest first.
///
/// The newest alone are not enough: ten starts in one day would push out every
/// older state, and damage is rarely noticed on the day it happens. So the
/// slots are shared: the newest ones, the last of each of the latest days, the
/// last of each of the latest months. The newest of all counts in each of the
/// three groups, which is why 4 + 4 + 4 never exceeds the ten.
fn automatic_backups_to_keep(names: &[&str]) -> HashSet<String> {
    const PER_GROUP: usize = 4;
    /// Length of `JJJJMMTT` and of `JJJJMM` at the start of an age key.
    const PERIODS: [usize; 2] = [8, 6];

    let mut kept: HashSet<String> = names
        .iter()
        .take(PER_GROUP)
        .map(ToString::to_string)
        .collect();
    for length in PERIODS {
        let mut seen: HashSet<String> = HashSet::new();
        for name in names {
            let period: String = age_key(name).chars().take(length).collect();
            if seen.len() < PER_GROUP && seen.insert(period) {
                kept.insert((*name).to_owned());
            }
        }
    }
    // Whatever is left of the ten goes to the next newest.
    for name in names {
        if kept.len() >= AUTOMATIC_BACKUP_COUNT {
            break;
        }
        kept.insert((*name).to_owned());
    }
    kept
}

fn bring_failed(step: &str, error: &std::io::Error) -> AppError {
    AppError::new(&catalog::BACKUP_COPY_FAILED)
        .with_reason_en(
            "Die Sicherung ließ sich nicht in den Sicherungsordner kopieren.",
            "The backup could not be copied into the backup folder.",
        )
        .with_detail(format!("{step} kind={:?}", error.kind()))
}

/// Copies the key ring lying beside `source` to `target`; says whether there
/// was one. Under a name of its own until it is complete: half a key opens
/// nothing, and it would keep the whole one from being fetched later.
fn bring_ring(source: &Path, target: &Path) -> Result<bool, AppError> {
    let ring = ablage_neben(source);
    if !ring.exists() {
        return Ok(false);
    }
    let target = ablage_neben(target);
    let (unfinished, mut file) = crate::paths::reserve_sidecar(&target)?;
    let result = std::fs::File::open(&ring)
        .and_then(|mut from| std::io::copy(&mut from, &mut file))
        .and_then(|_| file.sync_all())
        .map_err(|error| bring_failed("bring_ring", &error))
        .and_then(|()| crate::paths::ensure_private_file(&unfinished))
        .and_then(|()| {
            std::fs::rename(&unfinished, &target)
                .map_err(|error| bring_failed("bring_ring_rename", &error))
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&unfinished);
    }
    result.map(|()| true)
}

/// `path` with something added to its whole name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// When a backup from elsewhere was made: from its name, or else from the
/// file. The question before restoring shows this moment, so today's date is
/// the last resort.
fn moment_of(filename: &str, path: &Path) -> String {
    find_stamp(filename)
        .or_else(|| find_unix_seconds(filename).map(stamp_from_unix))
        .or_else(|| {
            let changed = std::fs::metadata(path).and_then(|data| data.modified());
            changed.ok().map(stamp_of)
        })
        .unwrap_or_else(timestamp)
}

/// Whether both files are there and equal, byte for byte.
fn same_content(a: &Path, b: &Path) -> bool {
    let length = |path: &Path| std::fs::metadata(path).map(|data| data.len()).ok();
    if length(a).is_none() || length(a) != length(b) {
        return false;
    }
    let (Ok(a), Ok(b)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let (mut a, mut b) = (std::io::BufReader::new(a), std::io::BufReader::new(b));
    loop {
        let (Ok(left), Ok(right)) = (a.fill_buf(), b.fill_buf()) else {
            return false;
        };
        let count = left.len().min(right.len());
        if left.get(..count) != right.get(..count) {
            return false;
        }
        if count == 0 {
            return left.is_empty() && right.is_empty();
        }
        a.consume(count);
        b.consume(count);
    }
}

/// Appends a counter until the name is free.
///
/// The millisecond timestamp makes a collision unlikely, not impossible: a fast
/// machine can write two backups inside the same millisecond, and then the
/// second would silently replace the first — exactly the moment a user clicks
/// the button twice because they are unsure it worked.
fn next_free_name(directory: &Path, base: &str, extension: &str) -> (String, PathBuf) {
    let first = format!("{base}.{extension}");
    let path = directory.join(&first);
    if !path.exists() {
        return (first, path);
    }

    for suffix in 2..1000 {
        let candidate = format!("{base}-{suffix}.{extension}");
        let path = directory.join(&candidate);
        if !path.exists() {
            return (candidate, path);
        }
    }

    // A thousand backups within one millisecond is not a real case; replacing
    // the last one beats refusing to back up at all.
    let fallback = format!("{base}-999.{extension}");
    let path = directory.join(&fallback);
    (fallback, path)
}

/// Ob der Pfad auf eine nackte Datenbankdatei zeigt statt auf ein Archiv.
pub(super) fn is_bare_database(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "db")
}

/// Der Dateiname als Zeichenkette, oder leer.
pub(super) fn file_name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// Ob die Datei mit der Kennung beginnt, die jede SQLite-Datei trägt.
fn looks_like_sqlite(path: &Path) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut kopf = [0u8; 16];
    file.read_exact(&mut kopf).is_ok() && kopf == SQLITE_MAGIC
}

/// Die kleinste Größe, die eine verschlossene Sammlung haben kann.
///
/// SQLite legt eine leere Datenbank in Seiten zu 4096 Byte an, und eine
/// Sammlung mit Schema hat davon mehrere. Zwei ist die vorsichtige Untergrenze.
const SEITE: u64 = 4096;

/// Ob diese Datei eine verschlossene Sammlung sein **kann** (#471).
///
/// Hier ist Vorsicht in beide Richtungen nötig, und die Begründung gehört
/// aufgeschrieben, weil beide Fehler wehtun:
///
/// - Wer eine echte verschlossene Sammlung abweist, sagt „das ist keine
///   Sammlung" zu jemandem, dessen Sicherung völlig in Ordnung ist — das war
///   der Befund.
/// - Wer beliebige Dateien durchlässt, lässt den Nutzer seinen heutigen Stand
///   durch etwas ersetzen, das keine Sammlung ist.
///
/// `Database::ist_verschluesselt` beantwortet die Frage nicht: es prüft nur,
/// dass der Kopf **nicht** `SQLite format 3\0` ist. Für die Sammlung beim
/// Programmstart reicht das — dort ist die Datei die eigene. Hier kommt sie
/// aus dem Dateiauswahldialog, und dann ist „kein SQLite" auch jedes Bild und
/// jedes Textdokument.
///
/// Sicher unterscheiden lässt sich das nicht: eine SQLCipher-Datei ist ab dem
/// Salz vollständig Zufall, und Zufall sieht ohne den Schlüssel wie Zufall aus.
/// Was bleibt, ist die **Form**: SQLCipher schreibt ganze Seiten, also ist die
/// Datei ein Vielfaches der Seitengröße und mindestens zwei Seiten groß. Das
/// weist alles ab, was zufällig hier landet, und lässt jede Sammlung durch, die
/// diese Anwendung je geschrieben hat.
///
/// Was eine 8-KiB-Datei aus lauter Zufall betrifft: die käme durch, und der
/// nächste Start sagte dann ehrlich, dass er sie nicht öffnen kann. Vorher
/// sichert `restore` den heutigen Stand — das ist der Unterschied zwischen
/// einem Ärgernis und einem Verlust.
fn sieht_aus_wie_verschlossene_sammlung(path: &Path) -> bool {
    if !Database::ist_verschluesselt(path) {
        return false;
    }
    let Ok(daten) = std::fs::metadata(path) else {
        return false;
    };
    form_einer_verschlossenen_sammlung(daten.len())
}

/// Die Form allein — Kopf schon geprüft, Größe noch nicht.
///
/// Getrennt, weil dieselbe Frage an zwei Stellen gestellt wird: an einer Datei
/// und an einem Archiveintrag (#474). Zwei Wege in dieselbe Sicherung dürfen
/// sich nicht unterscheiden — bis 1.5.0 taten sie es, und der ZIP-Weg war der
/// falsche.
fn form_einer_verschlossenen_sammlung(groesse: u64) -> bool {
    groesse >= 2 * SEITE && groesse.is_multiple_of(SEITE)
}

/// Ob die Sammlung **im Archiv** eine verschlossene ist (#474).
///
/// Dieselbe Frage wie `sieht_aus_wie_verschlossene_sammlung`, nur an einem
/// Archiveintrag statt an einer Datei: der Kopf ist nicht der von SQLite, und
/// die Größe hat die Form ganzer Seiten.
///
/// Warum das überhaupt nötig ist: `count_inside` entpackt die Sammlung und
/// öffnet sie **ohne Schlüssel**. Bei einer verschlossenen scheitert dort
/// `PRAGMA integrity_check` an den verschlüsselten Seiten, und aus „nicht zu
/// zählen" wurde „nicht vorhanden" — die Sicherung derer, die den stärksten
/// Schutz gewählt haben, galt als „keine Sammlung".
fn verschlossen_im_archiv<R: Read + std::io::Seek>(archive: &mut zip::ZipArchive<R>) -> bool {
    let Ok(mut entry) = archive.by_name(DATABASE_ENTRY) else {
        return false;
    };
    let groesse = entry.size();
    let mut kopf = [0_u8; 16];
    // Was kürzer ist als der Kopf, ist keine Sammlung — und ganz sicher keine
    // verschlossene.
    if entry.read_exact(&mut kopf).is_err() {
        return false;
    }
    kopf != SQLITE_MAGIC && form_einer_verschlossenen_sammlung(groesse)
}

/// A path as the inside of a `file:` address. Folder names contain spaces,
/// umlauts and sometimes a `?` or a `%`, which would otherwise mean something.
fn percent_encoded(path: &Path) -> String {
    use std::fmt::Write as _;
    use std::os::unix::ffi::OsStrExt as _;

    let mut out = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing into a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Zählt Datensätze und Sammlungen in einer Datenbankdatei.
///
/// Anders als `count_inside` braucht das keine Zwischenkopie: die Datei liegt
/// schon einzeln da. Geöffnet wird sie nur lesend — sie ist eine Sicherung und
/// darf vom Hineinsehen nicht verändert werden.
///
/// Read-only alone is not enough: the copy says "write-ahead log" in its header,
/// and SQLite then creates `-shm` and `-wal` next to it. `immutable` promises
/// that nobody writes to the file, which is what a backup is. It also reads
/// exactly the bytes a restore would copy.
fn count_in_file(path: &Path) -> Option<(Option<i64>, Option<i64>)> {
    let conn = rusqlite::Connection::open_with_flags(
        format!("file:{}?immutable=1", percent_encoded(path)),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX
            | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()?;
    let items = conn
        .query_row(
            "SELECT count(*) FROM items WHERE deleted_at IS NULL",
            [],
            |row| row.get::<_, i64>(0),
        )
        .ok();
    let collections = conn
        .query_row("SELECT count(*) FROM collections", [], |row| {
            row.get::<_, i64>(0)
        })
        .ok();
    Some((items, collections))
}

/// The sortable part of a backup file name: the timestamp inside it.
///
/// Drei Vorsilben, verschieden lang: `sicherung-`, `auto-` und
/// `vor-migration-v2-`. Den Namen als Ganzes zu vergleichen, sortierte nach der
/// Vorsilbe statt nach dem Alter — jede Migrationssicherung stünde vor jeder
/// anderen, gleich wie alt sie ist. Gesucht wird deshalb das Muster selbst
/// (#196).
fn age_key(filename: &str) -> String {
    if let Some(stamp) = find_stamp(filename) {
        return stamp;
    }
    // Fassung 1.4.0 schrieb Sekunden seit 1970 in den Namen. Diese Dateien
    // liegen auf Rechnern, die schon einmal aktualisiert haben, und sollen
    // nicht ans falsche Ende der Liste rutschen.
    if let Some(seconds) = find_unix_seconds(filename) {
        return stamp_from_unix(seconds);
    }
    filename.to_owned()
}

/// Findet `JJJJMMTT-HHMMSS` im Namen, wo immer es steht — samt Millisekunden.
///
/// Die Millisekunden gehören dazu: zwei Sicherungen innerhalb derselben Sekunde
/// sind ein echter Fall (jemand klickt zweimal, weil er unsicher ist, ob es
/// geklappt hat), und ohne sie wären beide gleich alt.
fn find_stamp(filename: &str) -> Option<String> {
    let bytes = filename.as_bytes();
    // `get`, nicht `[..]`: ein Schnitt über das Ende hinaus wäre ein Absturz,
    // und der Name kommt aus einem Verzeichnis, in dem alles liegen kann.
    let digits = |from: usize, count: usize| {
        bytes
            .get(from..from + count)
            .is_some_and(|teil| teil.iter().all(u8::is_ascii_digit))
    };

    (0..bytes.len()).find_map(|start| {
        if !(digits(start, 8) && bytes.get(start + 8) == Some(&b'-') && digits(start + 9, 6)) {
            return None;
        }
        let mut ende = start + 15;
        if bytes.get(ende) == Some(&b'-') && digits(ende + 1, 3) {
            ende += 4;
        }
        filename.get(start..ende).map(str::to_owned)
    })
}

/// Findet eine zehnstellige Sekundenangabe, wie 1.4.0 sie schrieb.
fn find_unix_seconds(filename: &str) -> Option<u64> {
    filename
        .split(['-', '.'])
        .find(|teil| teil.len() == 10 && teil.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|teil| teil.parse().ok())
}

/// Bringt Sekunden seit 1970 auf dieselbe Form wie die übrigen Namen.
fn stamp_from_unix(seconds: u64) -> String {
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    let time = seconds % 86_400;
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        time / 3600,
        (time % 3600) / 60,
        time % 60
    )
}

/// Fragt SQLite, ob die Datei noch heil ist (#104).
///
/// `PRAGMA integrity_check` liest jede Seite und jeden Index. Das kostet bei
/// einer Sammlung dieser Größe Millisekunden und wird genau einmal je Sicherung
/// getan — der richtige Ort dafür, denn hier entscheidet sich, ob der Schaden
/// in die Rotation wandert.
///
/// Die Antwort ist bei einer heilen Datei genau `ok`.
fn verify_intact(db: &Database) -> Result<(), AppError> {
    let antwort = db
        .with_connection(|conn| {
            conn.query_row("PRAGMA integrity_check(1)", [], |row| {
                row.get::<_, String>(0)
            })
        })
        .map_err(|error| {
            AppError::new(crate::db::failure_spec(&error))
                .with_reason_en(
                    "Die Sammlung ließ sich vor der Sicherung nicht prüfen.",
                    "The collection could not be checked before the backup.",
                )
                .with_detail("integrity_check_unavailable")
        })?;

    if antwort == "ok" {
        return Ok(());
    }

    Err(AppError::new(&catalog::DATABASE_CORRUPT)
        .with_reason_en(
            "Die Datei Ihrer Sammlung ist beschädigt. Es wurde deshalb keine Sicherung \
             angelegt — eine Sicherung der beschädigten Datei würde die letzte heile \
             verdrängen.",
            "The file of your collection is damaged. No backup was made — a backup of the \
             damaged file would push out the last intact one.",
        )
        .with_detail("integrity_check_failed"))
}

/// Der Fehler, wenn sich der letzte Stand vor einer Migration nicht
/// festschreiben lässt.
///
/// Eigene Meldung statt der allgemeinen: hier ist das Entscheidende, dass die
/// Aktualisierung **nicht begonnen** wurde — der Nutzer soll nicht rätseln, in
/// welchem Zustand seine Sammlung nun ist.
fn checkpoint_before_migration_failed(error: &rusqlite::Error, detail: &str) -> AppError {
    AppError::new(crate::db::failure_spec(error))
        .with_reason_en(
            "Vor der Aktualisierung Ihrer Sammlung ließ sich der letzte Stand nicht \
             festschreiben. Die Aktualisierung wurde deshalb nicht begonnen.",
            "The latest state could not be committed before your collection was upgraded. The \
             upgrade was therefore not started.",
        )
        .with_detail(detail.to_owned())
}

/// Flushes the write-ahead log into the main database file.
fn checkpoint(db: &Database) -> Result<(), AppError> {
    db.with_connection(|conn| conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);"))
        .map_err(|error| {
            AppError::new(crate::db::failure_spec(&error))
                .with_reason_en(
                    "Die Sammlung ließ sich vor der Sicherung nicht abschließen.",
                    "The collection could not be finalised before the backup.",
                )
                .with_detail("checkpoint_failed")
        })
}

/// Notes the backup in the database. Failing to note it is not worth failing
/// the backup over — the file is what matters.
fn record_metadata(db: &Database, filename: &str, kind: BackupKind, bytes: u64) {
    let _ = db.with_connection(|conn| {
        let items: i64 = conn
            .query_row(
                "SELECT count(*) FROM items WHERE deleted_at IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO backup_metadata (filename, kind, item_count, notes) \
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![filename, kind.as_str(), items, format!("{} Bytes", bytes)],
        )
    });
}

/// Distinguishes the scratch copies of two inspections running at once.
static INSPECTIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Records and collections, as far as they could be counted.
type Counts = (Option<i64>, Option<i64>);

/// Reads record counts out of the archived database.
///
/// Unpacked to a scratch file because SQLite cannot read from inside a ZIP.
/// That file is a full copy of somebody's collection, so it goes into the
/// managed data folder rather than the system's temporary directory: deleting
/// the data folder has to be enough to delete everything (Z-9).
///
/// The name carries the process id and a counter because two inspections can
/// overlap — two windows, or an automatic backup while a restore dialog is
/// open. Sharing one name means each deletes the other's copy, and the numbers
/// the user confirms a restore on belong to the wrong archive.
fn count_inside<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    data_dir: &Path,
) -> Result<Option<Counts>, AppError> {
    let Ok(mut entry) = archive.by_name(DATABASE_ENTRY) else {
        return Ok(None);
    };
    // Mit Deckel (#224): das Nachsehen findet vor jeder Bestätigung statt.
    if !eintrag_zulaessig(&entry) {
        tracing::warn!("Die Sammlung in der Sicherung ist unverhältnismäßig groß");
        return Ok(None);
    }

    let scratch_dir = data_dir.join("tmp");
    crate::paths::ensure_dir(&scratch_dir)?;
    let temporary = scratch_dir.join(format!(
        "pruefung-{}-{}.db",
        std::process::id(),
        INSPECTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let unpacked = std::fs::File::create(&temporary)
        .map_err(|error| nicht_entpackt(&error))
        .and_then(|mut file| entpacke(&mut entry, &mut file));
    if let Err(error) = unpacked {
        let _ = std::fs::remove_file(&temporary);
        // A full disk says nothing about the backup. Taken for "no collection
        // inside", somebody would throw the good stick away.
        return if error.spec().code == catalog::FILE_NOT_WRITABLE.code {
            Err(error)
        } else {
            Ok(None)
        };
    }

    let counts = rusqlite::Connection::open(&temporary)
        .ok()
        .and_then(|conn| {
            // Nicht nur öffnen: SQLite öffnet auch, was es nie lesen wird (#224).
            // Erst `integrity_check` sagt, ob die Seiten heil sind — dieselbe
            // Prüfung, die `verify_intact` beim Anlegen einer Sicherung macht.
            let heil = conn
                .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
                .map(|antwort| antwort == "ok")
                .unwrap_or(false);
            if !heil {
                tracing::warn!("Die Sicherung enthält eine beschädigte Sammlung");
                return None;
            }
            let items = conn
                .query_row(
                    "SELECT count(*) FROM items WHERE deleted_at IS NULL",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .ok();
            let collections = conn
                .query_row("SELECT count(*) FROM collections", [], |row| {
                    row.get::<_, i64>(0)
                })
                .ok();
            Some((items, collections))
        });

    let _ = std::fs::remove_file(&temporary);
    Ok(counts)
}

/// Turns an archive entry name into a safe relative path, or refuses it.
///
/// This is the defence against zip-slip (Z-9): an entry called
/// `../../../.ssh/authorized_keys` must never be written.
pub(super) fn safe_entry_path(name: &str) -> Option<PathBuf> {
    let candidate = Path::new(name);
    if candidate.is_absolute() {
        return None;
    }

    let mut safe = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => safe.push(part),
            // `.` is harmless but pointless; everything else is an escape
            // attempt or a Windows drive prefix.
            Component::CurDir => {}
            _ => return None,
        }
    }

    (!safe.as_os_str().is_empty()).then_some(safe)
}

/// Legt eine Datei ins Archiv.
///
/// **Fehlt** sie, ist das erlaubt: eine fehlende Datenbank heißt, dass die
/// Sammlung nie geöffnet wurde, und ein fehlender Anhang steht bereits in
/// `missing_files()`. Ist sie **da und nicht lesbar**, ist das etwas anderes —
/// dann bricht die Sicherung ab (#257).
///
/// Hier stand einmal ein `let Ok(…) = … else { return Ok(()) }` für beides.
/// Damit wurde das Archiv fertiggeschrieben und als erfolgreiche Sicherung
/// protokolliert, obwohl Bilder fehlten. Eine Sicherung, der man nicht trauen
/// kann, ist schlimmer als keine: sie verhindert, dass man eine zweite anlegt.
fn add_file<W: Write + std::io::Seek>(
    archive: &mut zip::ZipWriter<W>,
    options: zip::write::SimpleFileOptions,
    source: &Path,
    name: &str,
) -> Result<(), AppError> {
    let gelesen = std::fs::File::open(source).and_then(|datei| {
        let groesse = datei.metadata()?.len();
        Ok((datei, groesse))
    });
    let (mut datei, groesse) = match gelesen {
        Ok(gelesen) => gelesen,
        Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(fehler) => {
            return Err(AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Ein Anhang ließ sich für die Sicherung nicht lesen.",
                    "An attachment could not be read for the backup.",
                )
                .with_detail(format!("backup_read kind={:?}", fehler.kind())));
        }
    };
    archive
        // Ab vier Gigabyte braucht ein Eintrag die lange Form.
        .start_file(name, options.large_file(groesse >= u64::from(u32::MAX)))
        .map_err(|_| write_failed("start"))?;
    std::io::copy(&mut datei, archive).map_err(|_| write_failed("write"))?;
    Ok(())
}

fn add_tree<W: Write + std::io::Seek>(
    archive: &mut zip::ZipWriter<W>,
    options: zip::write::SimpleFileOptions,
    root: &Path,
    prefix: &str,
) -> Result<(), AppError> {
    let entries = match std::fs::read_dir(root) {
        Ok(gelesen) => gelesen,
        // Kein Ordner heißt: nichts angehängt. Alles andere heißt: er ist da
        // und nicht lesbar — und das darf keine erfolgreiche Sicherung ergeben
        // (#257).
        Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(fehler) => {
            return Err(AppError::new(&catalog::FILE_NOT_READABLE)
                .with_reason_en(
                    "Ein Ordner mit Anhängen ließ sich für die Sicherung nicht lesen.",
                    "A folder of attachments could not be read for the backup.",
                )
                .with_detail(format!("backup_read_dir kind={:?}", fehler.kind())));
        }
    };

    // Sorted so two backups of the same state are byte-comparable.
    let mut sorted: Vec<_> = entries
        .map(|eintrag| {
            eintrag.map_err(|fehler| {
                AppError::new(&catalog::FILE_NOT_READABLE)
                    .with_reason_en(
                        "Ein Anhang ließ sich für die Sicherung nicht lesen.",
                        "An attachment could not be read for the backup.",
                    )
                    .with_detail(format!("backup_dir_entry kind={:?}", fehler.kind()))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    sorted.sort_by_key(std::fs::DirEntry::file_name);

    for entry in sorted {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let inner = format!("{prefix}/{name}");

        // **Symlinks bleiben draußen** (#346). `path.is_dir()` und
        // `std::fs::File::open` folgen ihnen, ohne zu fragen: ein Verweis im
        // Bilderordner, der aus dem Datenordner hinausführt, packte die fremde
        // Datei in die Sicherung — und ein Verweis auf einen Ordner ließe die
        // Sicherung im Kreis laufen, bis der Platz ausgeht.
        //
        // `symlink_metadata` sieht den Verweis selbst an, statt ihm zu folgen.
        // Ein Verweis wird übersprungen und protokolliert; was er zeigt, gehört
        // nicht der Sammlung, auch wenn es zufällig innerhalb liegt.
        let Ok(eigenschaft) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if eigenschaft.file_type().is_symlink() {
            // Ohne den Pfad: er stammt aus einer Datei des Nutzers und gehört
            // nicht ins Protokoll (Z-6).
            tracing::warn!("Verweis im Anhangsordner übersprungen");
            continue;
        }

        if eigenschaft.is_dir() {
            add_tree(archive, options, &path, &inner)?;
        } else {
            add_file(archive, options, &path, &inner)?;
        }
    }
    Ok(())
}

/// Weist einen Namen ab, der woandershin zeigt.
///
/// Die Oberfläche schickt nur, was sie aus der Liste hat — aber das ist ein
/// Versprechen über den heutigen Code, keine Zusage (Z-9).
pub(super) fn schlichter_name(dateiname: &str) -> Result<String, AppError> {
    let schlicht = Path::new(dateiname)
        .file_name()
        .and_then(|wert| wert.to_str())
        .unwrap_or_default();

    if schlicht.is_empty() || schlicht != dateiname {
        return Err(AppError::new(&catalog::PATH_OUTSIDE_DATA_DIRECTORY)
            .with_detail("backup_filename_not_plain"));
    }
    Ok(schlicht.to_owned())
}

/// Sortable timestamp for backup file names.
///
/// Milliseconds, not seconds: at one-second resolution two backups taken in
/// quick succession get names that neither distinguish them nor order them, and
/// "newest first" stops being true. The date part stays readable so a user
/// scanning the folder can see at a glance which backup is which.
pub(super) fn timestamp() -> String {
    stamp_of(std::time::SystemTime::now())
}

fn stamp_of(moment: std::time::SystemTime) -> String {
    let now = moment
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs();
    let millis = now.subsec_millis();

    let days = seconds / 86_400;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{millis:03}",
        time / 3600,
        (time % 3600) / 60,
        time % 60
    )
}

/// Howard Hinnant's `civil_from_days`, the standard branch-free conversion.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn write_failed(step: &str) -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Die Sicherung ließ sich nicht schreiben.",
            "The backup could not be written.",
        )
        .with_detail(format!("backup_zip step={step}"))
}

pub(super) fn not_an_archive() -> AppError {
    AppError::new(&catalog::BACKUP_UNREADABLE).with_detail("zip_unreadable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_attempts_in_archive_entries_are_refused() {
        // Z-9: the classic zip-slip payloads.
        assert!(safe_entry_path("../../../.ssh/authorized_keys").is_none());
        assert!(safe_entry_path("/etc/passwd").is_none());
        assert!(safe_entry_path("media/../../ausbruch.txt").is_none());
        assert!(safe_entry_path("..").is_none());
    }

    #[test]
    fn ordinary_entries_are_accepted_unchanged() {
        assert_eq!(
            safe_entry_path("media/7/bild.jpg"),
            Some(PathBuf::from("media/7/bild.jpg"))
        );
        assert_eq!(
            safe_entry_path("./documents/beleg.pdf"),
            Some(PathBuf::from("documents/beleg.pdf"))
        );
        assert_eq!(safe_entry_path(""), None);
    }

    #[test]
    fn the_timestamp_sorts_the_way_the_dates_do() {
        // Backups are ordered by file name, so the format has to sort
        // chronologically or "newest first" silently lies.
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
        assert!("20260730-120000" < "20260730-120001");
        assert!("20251231-235959" < "20260101-000000");
    }

    #[test]
    fn age_beats_the_prefix_when_ordering_backups() {
        // Without this, every manual backup sorts ahead of every automatic one
        // because 's' > 'a', and the newest backup is not the first in the list.
        let old_manual = age_key("sicherung-20260101-000000-000.zip");
        let new_automatic = age_key("auto-20261231-235959-000.zip");
        assert!(
            new_automatic > old_manual,
            "Die neuere automatische Sicherung muss vor der älteren manuellen stehen"
        );
    }

    #[test]
    fn a_damaged_collection_does_not_become_a_backup() {
        // #104: Eine beschädigte Datenbank fiel bisher erst auf, wenn eine
        // Abfrage stolperte. Bis dahin waren womöglich schon zwei Sicherungen
        // von ihr gezogen — und die heile Sicherung aus der Rotation gefallen.
        let dir = std::env::temp_dir().join(format!("ebv-kaputt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let datei = dir.join("eisenbahnverwaltung.db");

        {
            let db = Database::open(&datei).unwrap();
            db.with_connection(|conn| {
                conn.execute_batch("CREATE TABLE probe(x TEXT); ")?;
                for i in 0..200 {
                    conn.execute("INSERT INTO probe VALUES (?1)", [format!("zeile {i}")])?;
                }
                Ok(())
            })
            .unwrap();
            db.close();
        }

        // Eine Seite mitten in der Datei überschreiben. Der Kopf bleibt heil,
        // die Datei öffnet also weiter — genau der heimtückische Fall.
        let mut roh = std::fs::read(&datei).unwrap();
        let von = 4096.min(roh.len() / 2);
        for byte in roh.iter_mut().skip(von).take(2048) {
            *byte = 0xff;
        }
        std::fs::write(&datei, &roh).unwrap();

        let db = Database::open(&datei).unwrap();
        let dienst = BackupService::new(dir.clone());

        let fehler = dienst
            .create(&db, BackupKind::Manual)
            .expect_err("Eine beschädigte Sammlung darf nicht gesichert werden");
        assert_eq!(fehler.code(), "EBV-DB-0003");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_that_is_already_taken_gets_a_suffix() {
        // Tested against a fixed base, because through the service the
        // timestamp alone would already keep two names apart and this guard
        // would never be exercised.
        let dir = std::env::temp_dir().join(format!("ebv-freename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let base = "sicherung-20260730-120000-042";

        let (first, path) = next_free_name(&dir, base, "zip");
        assert_eq!(first, "sicherung-20260730-120000-042.zip");
        std::fs::write(&path, b"belegt").unwrap();

        let (second, second_path) = next_free_name(&dir, base, "zip");
        assert_eq!(second, "sicherung-20260730-120000-042-2.zip");
        std::fs::write(&second_path, b"belegt").unwrap();

        let (third, _) = next_free_name(&dir, base, "zip");
        assert_eq!(third, "sicherung-20260730-120000-042-3.zip");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backups_taken_milliseconds_apart_sort_correctly() {
        // The case the one-second timestamp could not express.
        let earlier = age_key("auto-20260730-120000-001.zip");
        let later = age_key("auto-20260730-120000-002.zip");
        assert!(later > earlier);
    }

    #[test]
    fn the_three_kinds_are_told_apart_by_their_file_name() {
        assert_eq!(BackupKind::Manual.prefix(), "sicherung");
        assert_eq!(BackupKind::Automatic.prefix(), "auto");
        assert_eq!(BackupKind::Migration.prefix(), "vor-migration");

        // Und zurück: der Dialog liest die Art aus dem Namen (#196).
        assert_eq!(
            BackupKind::from_filename("vor-migration-v2-20260801-120000-042.db"),
            BackupKind::Migration
        );
        assert_eq!(
            BackupKind::from_filename("auto-20260801-120000-042.zip"),
            BackupKind::Automatic
        );
        assert_eq!(
            BackupKind::from_filename("sicherung-20260801-120000-042.zip"),
            BackupKind::Manual
        );
        assert_ne!(BackupKind::Manual.prefix(), BackupKind::Automatic.prefix());
    }
}
