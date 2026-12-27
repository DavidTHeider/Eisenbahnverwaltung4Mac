//! Access to the single SQLite file that holds every collection.
//!
//! The guiding rule for this module is the one from `docs/Architektur.md` § 4: the
//! database is the truth, and the user's data survives everything — restarts,
//! failed migrations, and the odd apostrophe in a locomotive's name.

pub mod migrations;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub use migrations::Migration;
use rusqlite::Connection;

use crate::error::{catalog, AppError};

/// An open collection database.
///
/// Single-user application, single connection: a mutex is simpler than a pool
/// and removes a whole class of "database is locked" surprises. SQLite in WAL
/// mode handles the concurrency that actually occurs here.
/// Womit die Sammlung geöffnet wird (#400).
///
/// # Warum das eine Aufzählung ist und kein `Option<String>`
///
/// „Kein Kennwort" und „das leere Kennwort" sind zwei verschiedene Dinge, und
/// ein `Option<String>` lädt dazu ein, sie zu verwechseln. Eine Sammlung, die
/// mit dem leeren Kennwort verschlüsselt wäre, sähe verschlossen aus und wäre
/// von jedem zu öffnen.
#[derive(Clone, PartialEq, Eq)]
pub enum Schluessel {
    /// Ab Werk. Eine gewöhnliche SQLite-Datei.
    Offen,
    /// Das Kennwort des Nutzers, im Klartext — hier und nur hier.
    Kennwort(String),
    /// Ein bereits abgeleiteter Rohschlüssel, hexadezimal.
    ///
    /// Der Weg für die Wiederherstellungscodes: sie tragen den Schlüssel
    /// selbst, verschlüsselt mit dem Code. Ohne diesen Fall müsste ein Code
    /// das Kennwort wiederherstellen — und ein Kennwort, das sich aus etwas
    /// anderem herleiten lässt, ist keines mehr.
    Roh(String),
}

/// **Zeigt das Kennwort nicht.**
///
/// `Debug` landet in Protokollen, in Fehlermeldungen und in jedem
/// `dbg!`, das jemand beim Suchen stehen lässt. Ein abgeleitetes `Debug` hätte
/// das Kennwort der Sammlung dorthin geschrieben — und Z-6 sagt: keine
/// Nutzerdaten ins Log, nur Kennungen und Zahlen.
impl std::fmt::Debug for Schluessel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offen => f.write_str("Schluessel::Offen"),
            Self::Kennwort(_) => f.write_str("Schluessel::Kennwort(…)"),
            Self::Roh(_) => f.write_str("Schluessel::Roh(…)"),
        }
    }
}

impl Schluessel {
    /// Setzt den Schlüssel auf der frisch geöffneten Verbindung.
    ///
    /// **Als allererste Anweisung.** SQLCipher entschlüsselt beim ersten
    /// Lesezugriff; jede Anweisung davor arbeitet auf einer Datei, die es so
    /// nicht gibt.
    fn anwenden(&self, conn: &Connection) -> Result<(), AppError> {
        match self {
            Self::Offen => Ok(()),
            Self::Kennwort(kennwort) => {
                // Über den Parameter und **nicht** in die Zeichenkette gehängt:
                // ein Kennwort mit einem Anführungszeichen darin wäre sonst ein
                // Syntaxfehler — oder Schlimmeres.
                conn.pragma_update(None, "key", kennwort)
                    .map_err(|_| schluessel_abgewiesen())
            }
            Self::Roh(hex) => conn
                .pragma_update(None, "key", format!("x'{hex}'"))
                .map_err(|_| schluessel_abgewiesen()),
        }
    }

    /// Ob überhaupt verschlüsselt wird.
    #[must_use]
    pub fn verschliesst(&self) -> bool {
        !matches!(self, Self::Offen)
    }
}

/// Der Fehler, wenn sich eine Sammlung nicht öffnen lässt.
///
/// **Einer für alles**: falsches Kennwort, falscher Code, beschädigte Datei.
/// Von außen sieht das gleich aus, und das ist Absicht — wer aus der Meldung
/// ablesen könnte, dass das Kennwort stimmte und nur die Datei kaputt ist,
/// wüsste mehr, als ihm zusteht. Für den rechtmäßigen Besitzer ist der Rat
/// derselbe.
fn umstellung_gescheitert(detail: &str) -> AppError {
    AppError::new(&catalog::DATABASE_UNREACHABLE)
        .with_reason_en(
            "Die Sammlung ließ sich nicht umstellen. Ihr bisheriger Stand ist unverändert.",
            "The collection could not be converted. Your existing data is unchanged.",
        )
        .with_detail(format!("db_convert {detail}"))
}

fn schluessel_abgewiesen() -> AppError {
    AppError::new(&catalog::DATABASE_LOCKED).with_detail("db_key_rejected")
}

#[derive(Debug)]
pub struct Database {
    /// `None` once the collection has been closed for a restore. Every query
    /// then fails instead of quietly reading a file that is being replaced.
    connection: Mutex<Option<Connection>>,
    path: PathBuf,
    /// Womit sie geöffnet wurde, damit sie nach einem gescheiterten
    /// Zurückspielen wieder aufgeht, ohne nach dem Kennwort zu fragen.
    schluessel: Schluessel,
    schema_version: u32,
}

impl Database {
    /// Opens the collection at `path`, migrating it if needed.
    ///
    /// Creates the file and its parent directory on first run. Safety backups
    /// go next to the database, in `backups/`.
    pub fn open(path: &Path) -> Result<Self, AppError> {
        Self::open_mit(path, &Schluessel::Offen)
    }

    /// Öffnet die Sammlung — offen oder verschlossen (#400).
    pub fn open_mit(path: &Path, schluessel: &Schluessel) -> Result<Self, AppError> {
        let backups = path.parent().map(|parent| parent.join("backups"));
        Self::open_with_key(path, migrations::all(), backups.as_deref(), schluessel)
    }

    /// Stellt eine vorhandene Sammlung um — offen zu verschlossen oder zurück.
    ///
    /// # Dieselbe Sorgfalt wie beim Zurückspielen
    ///
    /// Erst danebenschreiben, dann tauschen (#339). SQLCipher kann eine
    /// Sammlung in eine zweite Datei überführen, ohne die erste anzufassen;
    /// erst wenn die zweite vollständig dasteht, tritt sie an ihre Stelle.
    ///
    /// Bricht es dazwischen ab — kein Platz, kein Schreibrecht, ein falsches
    /// altes Kennwort —, steht der alte Stand da, als sei nichts gewesen. Für
    /// eine über Jahre gepflegte Sammlung ist das die einzige zu verantwortende
    /// Reihenfolge.
    pub fn umstellen(path: &Path, alt: &Schluessel, neu: &Schluessel) -> Result<(), AppError> {
        let quelle = Connection::open(path).map_err(|_| schluessel_abgewiesen())?;
        alt.anwenden(&quelle)?;

        // Prüft das alte Kennwort, **bevor** irgendetwas entsteht. Ohne diese
        // Zeile schlägt erst der Export fehl, und dann liegt eine halbe Datei
        // daneben.
        quelle
            .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
            .map_err(|_| schluessel_abgewiesen())?;

        let (daneben, datei) = crate::paths::reserve_sidecar(path)?;
        // SQLCipher legt die Datei selbst an; der reservierte Griff hat nur den
        // Namen freigehalten (#365).
        drop(datei);
        let _ = std::fs::remove_file(&daneben);

        let ergebnis = (|| -> Result<(), AppError> {
            let ziel = daneben.to_string_lossy().replace('\'', "''");
            quelle
                .execute_batch(&format!(
                    "ATTACH DATABASE '{ziel}' AS umstellung KEY {};",
                    match neu {
                        Schluessel::Offen => "''".to_owned(),
                        Schluessel::Kennwort(k) => format!("'{}'", k.replace('\'', "''")),
                        Schluessel::Roh(hex) => format!("\"x'{hex}'\""),
                    }
                ))
                .map_err(|_| umstellung_gescheitert("attach"))?;
            quelle
                .query_row("SELECT sqlcipher_export('umstellung')", [], |_| Ok(()))
                .map_err(|_| umstellung_gescheitert("export"))?;

            // **Den Datenstand mitnehmen** (#400). `sqlcipher_export` überträgt
            // Tabellen und Inhalte, aber nicht `user_version` — die neue Datei
            // stünde auf 0, und beim nächsten Öffnen liefen alle Migrationen
            // noch einmal über ein Schema, das es schon gibt. Die Sammlung
            // wäre nach der Umstellung nicht mehr zu öffnen.
            let stand: u32 = quelle
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(|_| umstellung_gescheitert("version_lesen"))?;
            quelle
                .execute_batch(&format!("PRAGMA umstellung.user_version = {stand};"))
                .map_err(|_| umstellung_gescheitert("version_setzen"))?;
            quelle
                .execute_batch("DETACH DATABASE umstellung;")
                .map_err(|_| umstellung_gescheitert("detach"))?;
            Ok(())
        })();

        drop(quelle);

        if let Err(fehler) = ergebnis {
            let _ = std::fs::remove_file(&daneben);
            return Err(fehler);
        }

        // Die Nebendateien der alten Sammlung: sie gehören zu einem Stand, den
        // es gleich nicht mehr gibt, und würden auf die neue Datei angewandt.
        for anhang in ["-wal", "-shm"] {
            let mut neben = path.as_os_str().to_owned();
            neben.push(anhang);
            let _ = std::fs::remove_file(PathBuf::from(neben));
        }

        std::fs::rename(&daneben, path).map_err(|fehler| {
            let _ = std::fs::remove_file(&daneben);
            umstellung_gescheitert(&format!("rename {}", fehler.kind()))
        })?;
        crate::paths::ensure_private_file(path)?;

        tracing::info!(verschlossen = neu.verschliesst(), "Sammlung umgestellt");
        Ok(())
    }

    /// Stellt um und legt **zehn Wiederherstellungscodes** dazu.
    ///
    /// # Warum es die geben muss
    ///
    /// Der Unterschied zur verschlüsselten Sicherung ist der ganze Grund,
    /// warum diese Stufe so lange gewartet hat: dort kostet ein vergessenes
    /// Kennwort **eine Datei**, und neun andere liegen daneben. Hier kostet es
    /// **die Sammlung**.
    ///
    /// Z-4 verspricht, dass nichts verlorengeht. Ohne einen Weg zurück wäre
    /// diese Einstellung die größte Falle, die diese Anwendung je hatte — und
    /// sie sähe aus wie ein Sicherheitsgewinn.
    ///
    /// # Wie
    ///
    /// Die Sammlung wird mit einem **Rohschlüssel** verschlossen, nicht direkt
    /// mit dem Kennwort. Dieser Rohschlüssel liegt daneben, elfmal abgelegt:
    /// einmal mit dem Kennwort verschlossen, zehnmal mit je einem Code. Wer
    /// eines von beidem hat, kommt an den Rohschlüssel und damit an die
    /// Sammlung.
    ///
    /// Der Preis ist eine zweite Datei. Der Gewinn ist, dass ein vergessenes
    /// Kennwort ein Ärgernis bleibt statt eines Totalverlusts.
    pub fn umstellen_mit_ausweg(
        path: &Path,
        alt: &Schluessel,
        kennwort: &Schluessel,
    ) -> Result<Vec<String>, AppError> {
        let Schluessel::Kennwort(kennwort) = kennwort else {
            return Err(umstellung_gescheitert("ausweg_ohne_kennwort"));
        };

        let mut roh = [0_u8; 32];
        crate::services::mfa::fuelle_zufaellig(&mut roh)?;
        let hex: String = roh.iter().map(|byte| format!("{byte:02x}")).collect();

        let codes = crate::services::mfa::neue_wiederherstellungscodes()?;
        let tresor = crate::services::schluesselbund::Schluesselbund::neu(&hex, kennwort, &codes)?;

        // **Erst daneben, dann umstellen, dann einhängen** (#502).
        //
        // Hier stand die Ablage **nach** der Umstellung, mit der Begründung,
        // eine Schlüsselablage neben einer noch offenen Sammlung sei eine
        // Anleitung zum Aufschließen. Der Einwand stimmt — der Preis dafür war
        // aber eine Aussperrung: Scheiterte das Ablegen, war die Sammlung mit
        // einem Zufallsschlüssel zu, den niemand mehr hatte. Weder das
        // Kennwort noch einer der zehn Codes öffnet sie dann, denn beide führen
        // über den Bund. Und die Sicherung, die `collection_lock` unmittelbar
        // davor anlegt, ließ sich nicht zurückspielen: eine verschlossene
        // Sammlung kommt dafür seit #477 nicht in Frage, sonst wäre das Schloss
        // über den Sicherungsdialog aufhebelbar.
        //
        // Die Nebendatei trägt nicht den Namen der Ablage, der Einwand bleibt
        // also gewahrt. Und was danach noch schiefgehen kann, dauert so lange
        // wie ein `rename` — und wird zurückgestellt, denn den Schlüssel haben
        // wir hier noch.
        let neben = tresor.vorbereiten(path)?;

        if let Err(fehler) = Self::umstellen(path, alt, &Schluessel::Roh(hex.clone())) {
            let _ = std::fs::remove_file(&neben);
            return Err(fehler);
        }

        if let Err(fehler) =
            crate::services::schluesselbund::Schluesselbund::einhaengen(&neben, path)
        {
            // Zurück in den Zustand von vorher. Gelingt auch das nicht, ist der
            // Schlüssel im Fehlertext nichts wert — dann steht im Log, was los
            // ist, und die Sicherung von eben ist der Weg.
            if let Err(zurueck) = Self::umstellen(path, &Schluessel::Roh(hex), alt) {
                tracing::error!(
                    error = %zurueck,
                    "Sammlung ließ sich nach fehlgeschlagener Schlüsselablage nicht zurückstellen"
                );
            }
            return Err(fehler);
        }

        Ok(codes)
    }

    /// Öffnet eine Sammlung mit einem Wiederherstellungscode.
    pub fn mit_wiederherstellungscode(path: &Path, code: &str) -> Result<Self, AppError> {
        let tresor = crate::services::schluesselbund::Schluesselbund::laden(path)?;
        let hex = tresor.mit_code(code)?;
        Self::open_mit(path, &Schluessel::Roh(hex))
    }

    /// Öffnet eine Sammlung, die einen Schlüsselbund hat, mit dem Kennwort.
    pub fn mit_kennwort(path: &Path, kennwort: &str) -> Result<Self, AppError> {
        match crate::services::schluesselbund::Schluesselbund::laden(path) {
            Ok(tresor) => {
                let hex = tresor.mit_kennwort(kennwort)?;
                Self::open_mit(path, &Schluessel::Roh(hex))
            }
            // Kein Schlüsselbund: dann ist die Sammlung unmittelbar mit dem
            // Kennwort verschlossen.
            Err(_) => Self::open_mit(path, &Schluessel::Kennwort(kennwort.to_owned())),
        }
    }

    /// Ob diese Datei ein Kennwort verlangt.
    ///
    /// **Vor** dem Fragen zu wissen, ob gefragt werden muss, ist der ganze
    /// Zweck: sonst bekommt der Nutzer beim Start „Ihre Sammlung ist
    /// beschädigt" für eine Datei, die vollkommen in Ordnung ist.
    ///
    /// Erkannt am Kopf: eine offene SQLite-Datei beginnt mit
    /// `SQLite format 3\0`. Eine von SQLCipher verschlüsselte beginnt mit
    /// Zufall — dort steht das Salz.
    #[must_use]
    pub fn ist_verschluesselt(path: &Path) -> bool {
        use std::io::Read as _;
        let Ok(mut datei) = std::fs::File::open(path) else {
            return false;
        };
        let mut kopf = [0_u8; 16];
        if datei.read_exact(&mut kopf).is_err() {
            // Eine Datei, die kürzer ist als der Kopf, ist noch keine
            // Sammlung — und ganz sicher keine verschlossene.
            return false;
        }
        &kopf != b"SQLite format 3\0"
    }

    /// Same, with an explicit migration set and backup location.
    ///
    /// Public so tests can drive a partially migrated database and a
    /// deliberately broken migration — the two cases that decide whether the
    /// user's collection is really safe.
    ///
    /// `backup_dir` darf `None` sein — dann ist die Migration eines **leeren**
    /// Bestands erlaubt und die eines vorhandenen nicht (#501). Was das soll,
    /// steht bei `keine_migration_ohne_sicherung`.
    pub fn open_with(
        path: &Path,
        migrations: &[Migration],
        backup_dir: Option<&Path>,
    ) -> Result<Self, AppError> {
        Self::open_with_key(path, migrations, backup_dir, &Schluessel::Offen)
    }

    /// Wie [`Self::open_with`], mit Schlüssel (#400).
    pub fn open_with_key(
        path: &Path,
        migrations: &[Migration],
        backup_dir: Option<&Path>,
        schluessel: &Schluessel,
    ) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            crate::paths::ensure_dir(parent)?;
        }

        let connection = Connection::open(path).map_err(|error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Die Datei Ihrer Sammlung ließ sich nicht öffnen.",
                    "The file of your collection could not be opened.",
                )
                .with_detail(format!("open {}", technical(&error)))
        })?;

        // **Vor allem anderen der Schlüssel** (#400). SQLCipher verlangt
        // `PRAGMA key` als allererste Anweisung auf der Verbindung; jede
        // andere davor arbeitet auf einer Datei, die es so nicht gibt.
        schluessel.anwenden(&connection)?;

        // **Gleich nachsehen, ob der Schlüssel stimmt** (#400). SQLCipher nimmt
        // jedes `PRAGMA key` an und scheitert erst beim ersten Lesen — dort
        // sieht es aus wie eine beschädigte Datei. Der Nutzer bekäme „Ihre
        // Sammlung ist beschädigt" für ein vertipptes Kennwort und suchte nach
        // einer Sicherung, statt es noch einmal einzugeben.
        //
        // Nur für eine Datei, die es schon gibt: eine frisch angelegte hat noch
        // kein `sqlite_master`, an dem sich etwas prüfen ließe.
        //
        // Und nur, wo ein Schlüssel im Spiel ist. Eine Sammlung ohne Schloss,
        // die sich nicht lesen lässt, ist beschädigt; das meldet
        // `verify_readable` weiter unten, und nur dann steht dem Nutzer der Weg
        // zur Sicherung offen.
        let mit_schloss =
            !matches!(schluessel, Schluessel::Offen) || Self::ist_verschluesselt(path);
        if mit_schloss && std::fs::metadata(path).is_ok_and(|daten| daten.len() > 0) {
            connection
                .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
                .map_err(|_| schluessel_abgewiesen())?;
        }

        // **Vor** `configure`: dort wird der WAL-Modus eingeschaltet, und SQLite
        // legt `-wal` und `-shm` mit den Rechten an, die die Hauptdatei in
        // diesem Moment hat. Danach zu setzen hieße, die Sammlung zu schützen
        // und ihre letzten Schreibvorgänge offen liegen zu lassen (#104).
        crate::paths::ensure_private_file(path)?;

        verify_readable(&connection)?;

        // **Vor** `configure` (#225): dort wird der WAL-Modus eingeschaltet,
        // und das schreibt in den Dateikopf. Eine fremde Datei, die wir gleich
        // ablehnen, wäre damit angefasst — entgegen dem Satz, den
        // `EBV-DB-0004` dem Nutzer sagt: „Sie wurde nicht verändert."
        //
        // Die Entscheidung braucht nur `user_version` und `sqlite_master`;
        // beides geht ohne WAL.
        let current = adopt_or_reject(&connection, read_version(&connection)?, migrations)?;
        let target = migrations.last().map_or(0, |m| m.version);

        // **Vor** `configure` (#478), aus demselben Grund wie `EBV-DB-0004`
        // darüber: der WAL-Modus schreibt in den Dateikopf, und eine Sammlung,
        // die wir gleich abweisen, wäre damit angefasst — entgegen dem Satz,
        // den `EBV-DB-0007` dem Nutzer sagt. Sichtbar wird das an Byte 18 der
        // Datei, der Schreibfassung des Dateiformats.
        //
        // Zurückmigrieren ist ausdrücklich kein Weg (`migrations.rs`): der
        // Nutzer installiert die neuere Fassung oder greift zur Sicherung, die
        // vor der Aktualisierung entstand.
        if current > target {
            return Err(AppError::new(&catalog::DATABASE_FROM_THE_FUTURE)
                .with_reason_en(
                    format!(
                        "Ihre Sammlung wurde mit einer neueren Fassung der Eisenbahnverwaltung \
                         angelegt (Datenstand {current}, diese Fassung kennt {target}). \
                         Sie wurde nicht verändert."
                    ),
                    format!(
                        "Your collection was created by a newer version of Eisenbahnverwaltung \
                         (schema {current}; this version knows {target}). It has not been changed."
                    ),
                )
                .with_detail(format!("version_ahead current={current} target={target}")));
        }

        configure(&connection)?;

        // Für ältere Installationen, deren Begleitdateien schon existierten.
        for endung in ["-wal", "-shm"] {
            let mut begleiter = path.as_os_str().to_owned();
            begleiter.push(endung);
            let begleiter = std::path::PathBuf::from(begleiter);
            if begleiter.exists() {
                crate::paths::ensure_private_file(&begleiter)?;
            }
        }

        if current < target {
            // Z-7: never migrate without a way back.
            if current > 0 {
                let dir = keine_migration_ohne_sicherung(backup_dir, current, target)?;
                // Über den Sicherungsdienst (#196): Name, Art und
                // Aufbewahrung dieser Datei gehören zu den übrigen
                // Sicherungen, nicht hierher. Solange sie hier entstand,
                // kannte der Sicherungsdialog sie nicht.
                crate::services::backup::BackupService::new(dir.parent().unwrap_or(dir))
                    .back_up_before_migration_on(&connection, path, current)?;
            }
            run_migrations(&connection, migrations, current)?;
        }

        let schema_version = read_version(&connection)?;

        Ok(Self {
            connection: Mutex::new(Some(connection)),
            path: path.to_path_buf(),
            schluessel: schluessel.clone(),
            schema_version,
        })
    }

    /// Runs `work` against the connection.
    ///
    /// Every query in the application goes through here, which keeps the
    /// connection private and makes "SQL only ever parametrised" (Z-9) a rule
    /// with exactly one place to check.
    pub fn with_connection<T, F>(&self, work: F) -> Result<T, rusqlite::Error>
    where
        F: FnOnce(&Connection) -> Result<T, rusqlite::Error>,
    {
        let guard = match self.connection.lock() {
            Ok(guard) => guard,
            // A poisoned lock means a previous caller panicked while holding
            // it. The connection itself is still sound.
            Err(poisoned) => poisoned.into_inner(),
        };

        match guard.as_ref() {
            Some(connection) => work(connection),
            None => Err(closed()),
        }
    }

    /// Closes the collection so the file underneath can be replaced.
    ///
    /// Only used when restoring a backup. A connection to the old
    /// file would write a stale journal over the restored one. The collection
    /// is opened anew right afterwards, so nothing goes looking for the
    /// connection again — and if something does, it gets an error rather than
    /// the wrong collection.
    pub fn close(&self) {
        let mut guard = match self.connection.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        // Dropping the connection is what closes the file.
        guard.take();
    }

    /// Öffnet dieselbe Datei noch einmal, mit demselben Schlüssel.
    pub fn wieder_oeffnen(&self) -> Result<Self, AppError> {
        Self::open_mit(&self.path, &self.schluessel)
    }

    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// What a query gets once the collection has been closed for a restore.
///
/// `SQLITE_MISUSE` is what SQLite itself reports for using a connection that is
/// no longer usable, so callers that already map failures to
/// `DATABASE_UNREACHABLE` need no special case.
fn closed() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISUSE),
        Some("Die Sammlung ist für das Zurückspielen einer Sicherung geschlossen.".to_owned()),
    )
}

/// The catalog entry that fits a failure coming out of SQLite (#479).
///
/// **One place, used by all nine services.** Before this existed, every service
/// named `DATABASE_UNREACHABLE` itself, and that entry advises the user to close
/// other programs. For a locked file that is the right sentence; for a full disk
/// it sends the user in exactly the wrong direction — and Z-5 asks an error to
/// say what to do *now*. Nine copies of the same `match` would have been nine
/// chances to write it differently.
///
/// The distinction is the one SQLite itself draws: `SQLITE_FULL` is what a write
/// with no room left reports, and `SQLITE_CORRUPT`/`SQLITE_NOTADB` mean the file
/// is damaged. Everything else — busy, locked, a closed connection, a query that
/// returned nothing — keeps the general entry, whose remedy still fits.
///
/// Damage matters twice over: the set-aside path from #476 hangs on
/// `EBV-DB-0003`. If a corrupt file surfaced as `EBV-DB-0001`, a genuinely
/// damaged collection could still block the very restore its own message
/// recommends.
#[must_use]
pub fn failure_spec(error: &rusqlite::Error) -> &'static crate::error::ErrorSpec {
    if is_out_of_space(error) {
        &catalog::DATABASE_DISK_FULL
    } else if is_damaged(error) {
        &catalog::DATABASE_CORRUPT
    } else {
        &catalog::DATABASE_UNREACHABLE
    }
}

/// Whether SQLite is reporting a shortage of space rather than a busy file.
///
/// Deliberately narrow: `SQLITE_FULL` and nothing else. `SQLITE_IOERR_WRITE`
/// stood here once, but it covers *any* failed
/// write — an unplugged drive, a filesystem fault, a revoked permission. Saying
/// "no room left" to those states names a cause that is not established, and
/// `DATABASE_DISK_FULL` promises on top of it that nothing was changed.
fn is_out_of_space(error: &rusqlite::Error) -> bool {
    let rusqlite::Error::SqliteFailure(inner, _) = error else {
        return false;
    };
    inner.code == rusqlite::ErrorCode::DiskFull
}

/// Whether SQLite is reporting a damaged file.
fn is_damaged(error: &rusqlite::Error) -> bool {
    let rusqlite::Error::SqliteFailure(inner, _) = error else {
        return false;
    };
    matches!(
        inner.code,
        rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
    )
}

/// Technical description of a SQLite failure, safe for the log.
///
/// Deliberately not the full message: `rusqlite` happily includes the offending
/// statement, and a statement can contain what the user typed (Z-6).
fn technical(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(inner, _) => format!(
            "sqlite code={:?} extended={}",
            inner.code, inner.extended_code
        ),
        rusqlite::Error::QueryReturnedNoRows => "no_rows".to_owned(),
        rusqlite::Error::InvalidColumnName(_) => "invalid_column_name".to_owned(),
        rusqlite::Error::InvalidColumnType(index, _, kind) => {
            format!("invalid_column_type index={index} kind={kind:?}")
        }
        rusqlite::Error::ExecuteReturnedResults => "execute_returned_results".to_owned(),
        // Anything else is categorised, never quoted: `rusqlite` includes the
        // offending statement in its message, and a statement can carry what
        // the user typed (Z-6).
        _ => "other".to_owned(),
    }
}

/// Z-7 mit `else`: keine Migration eines vorhandenen Bestands ohne Sicherung (#501).
///
/// Hier stand ein `if let Some(dir) = backup_dir` **ohne** `else`. Fehlte der
/// Ordner, fiel die Sicherung weg und die Migration lief trotzdem — leise, und
/// genau in der Reihenfolge, in der man es nicht merkt: erst hinterher fehlt
/// etwas, und dann fehlt auch die Sicherung, mit der man es zurückholte.
///
/// Im Produktivpfad war das nie erreichbar: [`Database::open_mit`] setzt den
/// Ordner immer. Erreichbar war es über [`Database::open_with`] — den Weg, der
/// ausdrücklich für Tests offensteht, also für genau die Aufrufe, die
/// halbmigrierte Bestände herstellen. Eine Zusage, die nur dort bricht, wo sie
/// geprüft wird, ist die unangenehmste Sorte.
///
/// **Warum nicht `&Path` statt `Option<&Path>`**, also die Unmöglichkeit im Typ:
/// Das schlösse den Aufruf ohne Ordner zwar zur Übersetzungszeit aus, verlegte
/// die Zusage aber an die Tür statt an die Stelle, an der sie gilt. Hier steht
/// sie da, wo migriert wird — sie deckt damit auch jeden künftigen Weg
/// hierher. Und sie lässt sich rot sehen: `tests/db_stoerfall.rs` führt den
/// Aufruf vor, der vorher stillschweigend durchlief. Ein Typ, den man nicht
/// falsch benutzen kann, hat keinen Test, der beweist, dass er das verhindert.
///
/// Ein **leerer** Bestand (`current == 0`) kommt hier nicht an: dort gibt es
/// nichts zu verlieren, und eine Regel, die jedem Testaufbau einen Ordner
/// aufzwingt, den niemand ansieht, wird umgangen statt befolgt.
fn keine_migration_ohne_sicherung(
    backup_dir: Option<&Path>,
    current: u32,
    target: u32,
) -> Result<&Path, AppError> {
    backup_dir.ok_or_else(|| {
        AppError::new(&catalog::DATABASE_MIGRATION_FAILED)
            .with_reason_en(
                "Ohne einen Ordner für die Sicherung wird nicht migriert. Ihre Sammlung \
                 wurde nicht verändert.",
                "Without a folder for the safety backup no migration is run. Your \
                 collection has not been changed.",
            )
            .with_detail(format!(
                "migration_without_backup_dir current={current} target={target}"
            ))
    })
}

fn configure(connection: &Connection) -> Result<(), AppError> {
    let pragma_failed = |what: &'static str| {
        move |error: rusqlite::Error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Die Sammlung ließ sich nicht für den Zugriff vorbereiten.",
                    "The collection could not be prepared for access.",
                )
                .with_detail(format!("pragma={what} {}", technical(&error)))
        }
    };

    // Readers never block the writer, which is what keeps saving instant while
    // a long list is on screen.
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .map_err(pragma_failed("journal_mode"))?;
    // Off by default in SQLite. Without it a deleted collection leaves items
    // behind that appear in no view and can never be reached again.
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(pragma_failed("foreign_keys"))?;
    // Wait rather than fail if something else holds the file for a moment.
    connection
        .pragma_update(None, "busy_timeout", 5000)
        .map_err(pragma_failed("busy_timeout"))?;
    // NORMAL is the documented safe pairing with WAL and avoids an fsync per
    // transaction — the difference between saving in 5 ms and 50 ms (Z-2).
    connection
        .pragma_update(None, "synchronous", "NORMAL")
        .map_err(pragma_failed("synchronous"))?;

    register_fold_function(connection)?;

    Ok(())
}

/// Makes the search's folding rules available inside SQL.
///
/// Both sides of a comparison have to be folded by the same code — doing it
/// only in Rust would mean the stored text and the search term were normalised
/// differently, and „Güterwagen" would stop matching „guterwagen".
///
/// Public because a migration may need the same folding (#150), and because a
/// test that builds an intermediate database by hand has to prepare its
/// connection the way [`Database::open`] does. Anything that only *reads* the
/// file can leave it alone: no index depends on the function, so the database
/// stays readable without it.
pub fn register_fold_function(connection: &Connection) -> Result<(), AppError> {
    use rusqlite::functions::FunctionFlags;

    connection
        .create_scalar_function(
            crate::services::search::FOLD_FUNCTION,
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |context| {
                let text: String = context.get(0)?;
                Ok(crate::services::search::fold(&text))
            },
        )
        .and_then(|()| {
            connection.create_scalar_function(
                crate::services::search::MATCH_FUNCTION,
                2,
                FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
                |context| {
                    let fields = context.get_raw(0).as_str()?;
                    let wanted = context.get_raw(1).as_str()?;
                    Ok(crate::services::search::matches(fields, wanted))
                },
            )
        })
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Die Suche ließ sich nicht vorbereiten.",
                    "The search could not be prepared.",
                )
                .with_detail(format!("register_fold {}", technical(&error)))
        })
}

/// Confirms the file really is a database before anything else touches it.
fn verify_readable(connection: &Connection) -> Result<(), AppError> {
    connection
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|_| ())
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_CORRUPT)
                .with_reason_en(
                    "Die ausgewählte Datei ist keine gültige Sammlung.",
                    "The chosen file is not a valid collection.",
                )
                .with_detail(format!("verify {}", technical(&error)))
        })
}

fn read_version(connection: &Connection) -> Result<u32, AppError> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .map(|value| value.max(0) as u32)
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_CORRUPT)
                .with_reason_en(
                    "Der Datenstand Ihrer Sammlung ließ sich nicht bestimmen.",
                    "The schema version of your collection could not be determined.",
                )
                .with_detail(format!("user_version {}", technical(&error)))
        })
}

/// Klärt, was eine Datenbank mit Datenstand 0 eigentlich ist (#110).
///
/// Drei Fälle, und nur der erste ist der Normalfall:
///
/// * **Leer** — eine frisch angelegte Datei. Die Migrationen laufen von vorn.
/// * **Unser Schema, ungestempelt** — der ausgelieferte Schaden. Die Anwendung
///   wurde zwischen dem Commit des Schemas und dem Stempeln beendet. Was
///   geschehen ist, ist damit eindeutig; der Stand wird nachgetragen, statt den
///   Nutzer mit einer Datenbank stehen zu lassen, die nie wieder startet.
/// * **Etwas anderes** — eine fremde Datei unter unserem Namen. Sie wird nicht
///   angerührt (docs/Architektur.md), und der Nutzer bekommt einen Satz, mit dem er etwas
///   anfangen kann.
fn adopt_or_reject(
    connection: &Connection,
    current: u32,
    migrations: &[Migration],
) -> Result<u32, AppError> {
    if current != 0 {
        return Ok(current);
    }

    let vorhanden = user_tables(connection)?;
    if vorhanden.is_empty() {
        return Ok(0);
    }

    let Some(erste) = migrations.first() else {
        return Ok(0);
    };

    // Namen **und** Spalten (#225). Vorher wurde nur die Menge der
    // Tabellennamen verglichen: eine fremde SQLite-Datei, in der zufällig
    // Tabellen dieser Namen stehen, wurde auf Version 1 gestempelt und
    // anschließend migriert — also verändert, entgegen der Zusage aus docs/Architektur.md
    // und entgegen dem Text von `EBV-DB-0004`, der dem Nutzer sagt, seine Datei
    // sei unangetastet geblieben.
    let erwartet = tables_created_by(erste.sql);
    let vollstaendig = !erwartet.is_empty()
        && erwartet.iter().all(|name| vorhanden.contains(name))
        && erwartet
            .iter()
            .all(|name| spalten_passen(connection, erste.sql, name));

    if !vollstaendig {
        return Err(AppError::new(&catalog::DATABASE_NOT_OURS)
            .with_reason_en(
                "Die Datei enthält etwas anderes als eine Sammlung dieser Anwendung. \
                 Sie wurde nicht verändert.",
                "The file holds something other than a collection of this application. \
                 It was left unchanged.",
            )
            .with_detail(format!("foreign_database tables={}", vorhanden.len())));
    }

    connection
        .pragma_update(None, "user_version", i64::from(erste.version))
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Der Datenstand Ihrer Sammlung ließ sich nicht nachtragen.",
                    "The schema version of your collection could not be recorded.",
                )
                .with_detail(format!("adopt_stamp {}", technical(&error)))
        })?;

    tracing::warn!(
        version = erste.version,
        "Datenstand nachgetragen: Schema stand, Stempel fehlte (#110)"
    );
    Ok(erste.version)
}

/// Die Tabellen, die in der Datei stehen — ohne die von SQLite selbst.
fn user_tables(connection: &Connection) -> Result<std::collections::HashSet<String>, AppError> {
    let mut stmt = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Der Inhalt Ihrer Sammlung ließ sich nicht lesen.",
                    "The contents of your collection could not be read.",
                )
                .with_detail(format!("list_tables {}", technical(&error)))
        })?;

    let namen = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .and_then(|zeilen| zeilen.collect::<Result<std::collections::HashSet<_>, _>>())
        .map_err(|error| {
            AppError::new(&catalog::DATABASE_UNREACHABLE)
                .with_reason_en(
                    "Der Inhalt Ihrer Sammlung ließ sich nicht lesen.",
                    "The contents of your collection could not be read.",
                )
                .with_detail(format!("read_tables {}", technical(&error)))
        })?;

    Ok(namen)
}

/// Die Tabellennamen, die ein Migrationsschritt anlegt.
///
/// Aus dem SQL gelesen und nicht danebengeschrieben: eine zweite Liste würde
/// beim nächsten Schema-Zusatz vergessen, und dann hielte die Anwendung ihre
/// eigene Datenbank für fremd.
fn tables_created_by(sql: &str) -> Vec<String> {
    sql.split(';')
        .filter_map(|anweisung| {
            let getrimmt = anweisung.trim_start();
            let rest = getrimmt.strip_prefix("CREATE TABLE ")?;
            let name = rest.split_whitespace().next()?;
            Some(name.trim_matches('"').trim_matches('`').to_owned())
        })
        .collect()
}

/// Ob eine vorgefundene Tabelle die Spalten hat, die unser Schema anlegt.
///
/// Verglichen wird, ob **jede erwartete Spalte da ist** — nicht, ob die Mengen
/// gleich sind. Eine Datei, die zusätzlich eine Spalte trägt, stammt womöglich
/// aus einer Fassung, die es noch nicht gab; sie deshalb abzulehnen hieße, dem
/// Nutzer seine eigene Sammlung zu verweigern. Eine, der Spalten **fehlen**,
/// ist etwas anderes.
fn spalten_passen(connection: &Connection, schema_sql: &str, tabelle: &str) -> bool {
    let erwartet = columns_declared_for(schema_sql, tabelle);
    if erwartet.is_empty() {
        return true;
    }

    let Ok(mut stmt) = connection.prepare(&format!("PRAGMA table_info(\"{tabelle}\")")) else {
        return false;
    };
    let Ok(vorhanden) = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .and_then(std::iter::Iterator::collect::<Result<std::collections::HashSet<_>, _>>)
    else {
        return false;
    };

    erwartet.iter().all(|spalte| vorhanden.contains(spalte))
}

/// Die Spaltennamen, die `CREATE TABLE <tabelle>` im Schema deklariert.
///
/// Bewusst einfach gehalten und dafür vorsichtig: Was nicht sicher als
/// Spaltenname zu erkennen ist — Bedingungen, Fremdschlüssel, Indizes —, wird
/// weggelassen. Eine Prüfung, die zu viel verlangt, lehnt echte Sammlungen ab;
/// das wäre schlimmer als der Fehler, den sie verhindern soll.
fn columns_declared_for(schema_sql: &str, tabelle: &str) -> Vec<String> {
    let gesucht = format!("CREATE TABLE {tabelle} (");
    let Some(start) = schema_sql.find(&gesucht) else {
        return Vec::new();
    };
    let rumpf = &schema_sql[start + gesucht.len()..];
    let Some(ende) = rumpf.find("\n);") else {
        return Vec::new();
    };

    rumpf[..ende]
        .lines()
        .filter_map(|zeile| {
            let getrimmt = zeile.trim();
            // Kommentare, Bedingungen und Fremdschlüssel sind keine Spalten.
            if getrimmt.is_empty() || getrimmt.starts_with("--") {
                return None;
            }
            let erstes = getrimmt.split_whitespace().next()?;
            let obere = erstes.to_ascii_uppercase();
            if matches!(
                obere.as_str(),
                "CHECK" | "UNIQUE" | "PRIMARY" | "FOREIGN" | "CONSTRAINT"
            ) {
                return None;
            }
            let name = erstes.trim_matches('"').trim_matches('`').trim_matches(',');
            name.chars()
                .all(|zeichen| zeichen.is_ascii_alphanumeric() || zeichen == '_')
                .then(|| name.to_owned())
        })
        .collect()
}

fn run_migrations(
    connection: &Connection,
    migrations: &[Migration],
    from: u32,
) -> Result<(), AppError> {
    for migration in migrations.iter().filter(|m| m.version > from) {
        // One transaction per migration: a failure rolls back that step
        // completely rather than leaving a half-changed schema behind.
        // Schema **und** Datenstand in einer Transaktion.
        //
        // Vorher wurde erst das Schema committet und der Stand danach in einem
        // eigenen Schritt gestempelt. Zwischen beiden lag ein Fenster, in dem
        // die Datenbank vollständig aufgebaut, aber ungestempelt war — wer die
        // Anwendung dort beendete, hatte sie dauerhaft unbrauchbar gemacht:
        // jeder weitere Start versuchte `CREATE TABLE` ein zweites Mal (#110).
        //
        // `PRAGMA user_version` steht im Dateikopf und ist transaktional; beides
        // kann also gemeinsam wirksam werden.
        connection
            .execute_batch(&format!(
                "BEGIN; {} PRAGMA user_version = {}; COMMIT;",
                migration.sql, migration.version
            ))
            .map_err(|error| {
                let _ = connection.execute_batch("ROLLBACK;");
                AppError::new(&catalog::DATABASE_MIGRATION_FAILED)
                    .with_reason_en(
                        format!(
                            "Der Schritt „{}“ auf Datenstand {} ließ sich nicht ausführen.",
                            migration.name, migration.version
                        ),
                        format!(
                            "Step “{}” to schema {} could not be carried out.",
                            migration.name, migration.version
                        ),
                    )
                    .with_detail(format!(
                        "migration version={} name={} {}",
                        migration.version,
                        migration.name,
                        technical(&error)
                    ))
            })?;

        tracing::info!(
            version = migration.version,
            name = migration.name,
            "Migration ausgeführt"
        );
    }

    Ok(())
}
