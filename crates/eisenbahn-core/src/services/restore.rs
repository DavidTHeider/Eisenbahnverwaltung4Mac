//! Eine Sicherung zurückspielen — alles oder nichts.
//!
//! # Die Reihenfolge ist die ganze Sorgfalt
//!
//! 1. **Bereitlegen**: entschlüsseln, auspacken, prüfen, ob sich der neue Stand
//!    überhaupt öffnen lässt. Alles neben den echten Ordnern. Scheitert es hier,
//!    ist nichts geschehen, und die Sammlung blieb die ganze Zeit offen.
//! 2. **Sichern**, was gleich ersetzt wird. Erst jetzt: Bis 1.5.2 kam das Netz
//!    vor der Prüfung, und jedes vertippte Kennwort schob eine gute Sicherung
//!    aus der Aufbewahrung (#593).
//! 3. **Tauschen**: Sammlung, Schreibprotokoll, Schlüsselablage, Bilder und
//!    Unterlagen gemeinsam (#339), mit einem Vermerk auf der Platte. Endet die
//!    Anwendung mittendrin, nimmt der nächste Start den Tausch zurück.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::backup::{
    file_name_of, is_bare_database, not_an_archive, safe_entry_path, schlichter_name, timestamp,
    BackupContents, BackupService, ANHAENGE, DATABASE_ENTRY, DATABASE_FILE, RING_ENTRY, SHM_SUFFIX,
    WAL_SUFFIX,
};
use super::schluesselbund::{Schluesselbund, ABLAGE};
use crate::db::Database;
use crate::error::{catalog, AppError};

/// Der Ordner, in dem der neue Stand entsteht. Neben den echten Ordnern, damit
/// das Hereinholen ein Umbenennen ist.
const AUSLAGE: &str = ".wiederherstellung";

/// Steht auf der Platte, solange getauscht wird.
const VERMERK: &str = ".austausch.json";

/// Bis zu dieser Größe wird jedes Archiv ausgepackt.
///
/// A few megabytes of ZIP can unpack to gigabytes. Without a ceiling, opening
/// a prepared file fills the user's disk.
const MAX_RESTORE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Wie groß ein **einzelner** Eintrag im Archiv in jedem Fall werden darf (#224).
const MAX_ENTRY_BYTES: u64 = 1024 * 1024 * 1024;

/// Darüber entscheidet das Verhältnis zur gepackten Größe.
///
/// Eine feste Obergrenze allein machte Sammlungen mit vielen Bildern zu
/// Sicherungen, die sich anlegen, aber nicht zurückspielen ließen. Bilder lassen
/// sich kaum packen, eine Datenbank auf ein Fünftel; ein präpariertes Archiv auf
/// ein Tausendstel. Dazwischen liegt viel Platz.
const MAX_RATIO: u64 = 20;

/// Wie viel aus so vielen gepackten Bytes höchstens werden darf.
fn hoechstens(immer: u64, gepackt: u64) -> u64 {
    immer.max(gepackt.saturating_mul(MAX_RATIO))
}

/// Ob ein Eintrag die Größe hat, die eine echte Sicherung haben kann.
pub(super) fn eintrag_zulaessig<R: Read>(entry: &zip::read::ZipFile<'_, R>) -> bool {
    entry.size() <= hoechstens(MAX_ENTRY_BYTES, entry.compressed_size())
}

/// Schreibt einen Eintrag in die Datei — gestückelt, und nie mehr als angesagt.
///
/// Die Größe im Kopf ist eine Behauptung; ein Archiv, das darin lügt, darf weder
/// den Speicher noch die Platte füllen.
pub(super) fn entpacke<R: Read>(
    entry: &mut zip::read::ZipFile<'_, R>,
    out: &mut std::fs::File,
) -> Result<(), AppError> {
    let announced = entry.size();
    let mut limited = entry.take(announced.saturating_add(1));
    let mut chunk = vec![0_u8; 256 * 1024];
    let mut written: u64 = 0;
    loop {
        let count = limited.read(&mut chunk).map_err(|_| not_an_archive())?;
        let Some(part) = chunk.get(..count).filter(|part| !part.is_empty()) else {
            return Ok(());
        };
        written = written.saturating_add(count as u64);
        if written > announced {
            return Err(AppError::new(&catalog::BACKUP_TOO_LARGE)
                .with_detail("restore_entry_larger_than_announced"));
        }
        out.write_all(part)
            .map_err(|error| nicht_entpackt(&error))?;
    }
}

pub(super) fn nicht_entpackt(error: &std::io::Error) -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Die Sicherung ließ sich nicht entpacken.",
            "The backup could not be unpacked.",
        )
        .with_detail(format!("restore_write kind={:?}", error.kind()))
}

/// Der ausgepackte Stand. Verschwindet auf jedem Weg hinaus: Ein Fehlschlag bei
/// voller Platte ließe sonst genau die Gigabytes liegen, an denen es fehlte.
#[derive(Debug)]
struct Auslage(PathBuf);

impl Auslage {
    fn neu(data_dir: &Path) -> Result<Self, AppError> {
        let ordner = data_dir.join(AUSLAGE);
        let _ = std::fs::remove_dir_all(&ordner);
        crate::paths::ensure_dir(&ordner)?;
        Ok(Self(ordner))
    }

    fn pfad(&self, eintrag: &str) -> PathBuf {
        self.0.join(eintrag)
    }
}

impl Drop for Auslage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ein geprüfter Stand, der nur noch hereingeholt werden muss.
#[derive(Debug)]
struct Bereit {
    auslage: Auslage,
    inhalt: BackupContents,
    /// Eine Kopie vor einer Aktualisierung kennt keine Bilder. Die vorhandenen
    /// bleiben dann, wo sie sind (#196).
    nur_sammlung: bool,
}

impl BackupService<'_> {
    /// Replaces the current collection with the contents of an archive.
    ///
    /// The caller must have closed the database first — the file is replaced on
    /// disk. What is being overwritten is itself backed up beforehand, so a
    /// restore chosen by mistake is not the end of the story.
    pub fn restore(&self, path: &Path, safety_net: Option<&Database>) -> Result<(), AppError> {
        self.restore_mit(path, safety_net, None)
    }

    /// Spielt eine verschlüsselte Sicherung zurück (#374).
    pub fn restore_verschluesselt(
        &self,
        path: &Path,
        safety_net: Option<&Database>,
        kennwort: &str,
    ) -> Result<(), AppError> {
        self.restore_mit(path, safety_net, Some(kennwort))
    }

    fn restore_mit(
        &self,
        path: &Path,
        safety_net: Option<&Database>,
        kennwort: Option<&str>,
    ) -> Result<(), AppError> {
        let bereit = self.lege_bereit(path, kennwort)?;
        if let Some(db) = safety_net {
            self.create_net(db)?;
        }
        self.hole_herein(bereit)
    }

    /// Entschlüsselt, packt aus und prüft. Ändert an der Sammlung nichts.
    fn lege_bereit(&self, path: &Path, kennwort: Option<&str>) -> Result<Bereit, AppError> {
        let auslage = Auslage::neu(&self.data_dir)?;
        let nur_sammlung = is_bare_database(path);

        let inhalt = if nur_sammlung {
            let inhalt = self.inspect(path)?;
            kopiere(path, &auslage.pfad(DATABASE_ENTRY))?;
            let ablage = ablage_neben(path);
            if ablage.exists() {
                kopiere(&ablage, &auslage.pfad(RING_ENTRY))?;
            }
            inhalt
        } else if self.ist_verschluesselt(path) {
            let Some(kennwort) = kennwort else {
                return Err(AppError::new(&catalog::BACKUP_PASSWORD_EMPTY)
                    .with_detail("restore_password_missing"));
            };
            let verschlossen = std::fs::read(path).map_err(|error| nicht_zu_oeffnen(&error))?;
            // Im Speicher und nicht als Datei: der Klartext einer Sicherung, die
            // jemand verschlüsselt hat, soll nirgends liegen bleiben können.
            let klartext = crate::services::tresor::oeffnen(&verschlossen, kennwort)?;
            self.packe_aus(path, std::io::Cursor::new(klartext), &auslage)?
        } else {
            let datei = std::fs::File::open(path).map_err(|error| nicht_zu_oeffnen(&error))?;
            self.packe_aus(path, datei, &auslage)?
        };

        if inhalt.verschlossene_sammlung {
            self.finde_schluessel(&auslage)?;
        }
        Ok(Bereit {
            auslage,
            inhalt,
            nur_sammlung,
        })
    }

    fn packe_aus<R: Read + Seek>(
        &self,
        path: &Path,
        quelle: R,
        auslage: &Auslage,
    ) -> Result<BackupContents, AppError> {
        let mut archive = zip::ZipArchive::new(quelle).map_err(|_| not_an_archive())?;
        let inhalt = self.inspect_archive(path, &mut archive)?;
        if !inhalt.is_restorable() {
            return Err(
                AppError::new(&catalog::BACKUP_WITHOUT_DATABASE).with_detail("restore_no_database")
            );
        }

        let grenze = hoechstens(MAX_RESTORE_BYTES, inhalt.bytes);
        let mut unpacked: u64 = 0;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|_| not_an_archive())?;
            if !entry.is_file() {
                continue;
            }
            let relative = entry.name().ok().and_then(|name| safe_entry_path(&name));
            let Some(relative) = relative else {
                return Err(AppError::new(&catalog::PATH_OUTSIDE_DATA_DIRECTORY)
                    .with_reason_en(
                        "Die Sicherungsdatei enthält einen unzulässigen Pfad.",
                        "The backup file contains a path that is not allowed.",
                    )
                    .with_detail("restore_zip_slip"));
            };
            unpacked = unpacked.saturating_add(entry.size());
            if !eintrag_zulaessig(&entry) || unpacked > grenze {
                return Err(AppError::new(&catalog::BACKUP_TOO_LARGE)
                    .with_detail(format!("restore_too_large bytes={unpacked}")));
            }

            let target = auslage.0.join(&relative);
            if let Some(parent) = target.parent() {
                crate::paths::ensure_dir(parent)?;
            }
            let mut out = std::fs::File::create(&target).map_err(|error| nicht_entpackt(&error))?;
            entpacke(&mut entry, &mut out)?;
            out.sync_all().map_err(|error| nicht_entpackt(&error))?;
        }
        Ok(inhalt)
    }

    /// Sorgt dafür, dass neben dem neuen Stand die Ablage liegt, die ihn öffnet.
    ///
    /// Sicherungen bis 1.5.2 enthalten keine. Welche zu ihnen gehört, sagt das
    /// Salz am Anfang der Datei: Es bleibt gleich, solange das Schloss dasselbe
    /// ist. Gibt es keine, wird abgewiesen — hereingeholt ließe sich der Stand
    /// mit keinem Kennwort und mit keinem Code mehr öffnen.
    fn finde_schluessel(&self, auslage: &Auslage) -> Result<(), AppError> {
        let sammlung = auslage.pfad(DATABASE_ENTRY);
        let ablage = auslage.pfad(RING_ENTRY);
        if ablage.exists() {
            // Lesbar muss sie sein; die Meldung sagt sonst das Richtige.
            return Schluesselbund::laden(&sammlung)
                .map(|_| ())
                .map_err(|_| ohne_schluessel("restore_keyring_unreadable"));
        }

        let salz = Schluesselbund::salz(&sammlung);
        if salz.is_some() && salz == Schluesselbund::salz(&self.database_path) {
            let hiesige = self.data_dir.join(ABLAGE);
            // Ohne Ablage ist die Sammlung unmittelbar mit dem Kennwort
            // verschlossen — die Sicherung dann ebenso.
            return if hiesige.exists() {
                kopiere(&hiesige, &ablage)
            } else {
                Ok(())
            };
        }
        match salz.map(|salz| Schluesselbund::aufgehoben(&self.database_path, &salz)) {
            Some(alte) if alte.exists() => kopiere(&alte, &ablage),
            _ => Err(ohne_schluessel("restore_keyring_missing")),
        }
    }

    fn hole_herein(&self, bereit: Bereit) -> Result<(), AppError> {
        let auslage = &bereit.auslage;
        if self.database_path.is_dir() {
            return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Sammlung ließ sich nicht zurückschreiben.",
                    "The collection could not be written back.",
                )
                .with_detail("restore_target_is_a_folder"));
        }

        Schluesselbund::aufheben(&self.database_path)?;

        // Was in der Auslage fehlt, fehlt danach auch hier: ein altes
        // Schreibprotokoll würde über den neuen Stand abgespielt, und eine
        // Ablage ohne Schloss gehört zu nichts.
        let mut paare: Vec<(PathBuf, PathBuf)> = vec![
            (self.database_path.clone(), auslage.pfad(DATABASE_ENTRY)),
            (self.data_dir.join(WAL_SUFFIX), auslage.pfad(WAL_SUFFIX)),
            (self.data_dir.join(SHM_SUFFIX), auslage.pfad(SHM_SUFFIX)),
            (self.data_dir.join(ABLAGE), auslage.pfad(RING_ENTRY)),
        ];
        if !bereit.nur_sammlung {
            for ordner in ANHAENGE {
                crate::paths::ensure_dir(&auslage.pfad(ordner))?;
                paare.push((self.data_dir.join(ordner), auslage.pfad(ordner)));
            }
        }
        tausche_bestandteile(&paare)?;

        for datei in [DATABASE_FILE, ABLAGE] {
            let datei = self.data_dir.join(datei);
            if datei.exists() {
                crate::paths::ensure_private_file(&datei)?;
            }
        }
        tracing::info!(
            items = bereit.inhalt.items.unwrap_or(-1),
            images = bereit.inhalt.images,
            "Sicherung wiederhergestellt"
        );
        Ok(())
    }

    /// Räumt auf, was ein abgebrochenes Zurückspielen hinterlassen hat.
    ///
    /// **Vor jedem Öffnen der Sammlung.** SQLite legt eine fehlende Datei
    /// wortlos leer an; der Nutzer sähe eine leere Sammlung, während seine
    /// beiseitegelegt danebenliegt.
    pub fn raeume_abgebrochenes_auf(&self) -> Result<(), AppError> {
        let _ = std::fs::remove_dir_all(self.data_dir.join(AUSLAGE));

        let vermerk = self.data_dir.join(VERMERK);
        if let Ok(inhalt) = std::fs::read(&vermerk) {
            tracing::warn!("Ein Zurückspielen wurde unterbrochen und wird zurückgenommen");
            let eintraege: Vec<Eintrag> = serde_json::from_slice(&inhalt).unwrap_or_default();
            zuruecklegen(&self.data_dir, &eintraege)?;
            return entferne(&vermerk);
        }

        // Frühere Fassungen führten keinen Vermerk. Eindeutig ist dort nur der
        // Fall, in dem die Sammlung fehlt und die beiseitegelegte da ist.
        let sammlung = Path::new(DATABASE_FILE);
        if !self.database_path.exists() && self.data_dir.join(beiseite(sammlung)).exists() {
            tracing::warn!("Beiseitegelegte Sammlung wird zurückgeholt");
            let eintraege: Vec<Eintrag> = std::iter::once(DATABASE_FILE)
                .chain(ANHAENGE)
                .map(|name| Eintrag {
                    name: PathBuf::from(name),
                    hatte_bestand: true,
                })
                .collect();
            zuruecklegen(&self.data_dir, &eintraege)?;
        }
        Ok(())
    }
}

/// Die Ablage neben einer Kopie, die vor einer Aktualisierung entstand.
pub(super) fn ablage_neben(kopie: &Path) -> PathBuf {
    kopie.with_extension("schluessel")
}

fn kopiere(von: &Path, nach: &Path) -> Result<(), AppError> {
    if let Some(parent) = nach.parent() {
        crate::paths::ensure_dir(parent)?;
    }
    std::fs::copy(von, nach)
        .and_then(|_| std::fs::File::open(nach)?.sync_all())
        .map_err(|error| nicht_entpackt(&error))
}

fn nicht_zu_oeffnen(error: &std::io::Error) -> AppError {
    AppError::new(&catalog::FILE_NOT_READABLE)
        .with_reason_en(
            "Die Sicherungsdatei ließ sich nicht öffnen.",
            "The backup file could not be opened.",
        )
        .with_detail(format!("restore_open kind={:?}", error.kind()))
}

fn ohne_schluessel(detail: &'static str) -> AppError {
    AppError::new(&catalog::BACKUP_KEYS_MISSING).with_detail(detail)
}

// --- Der Ablauf -------------------------------------------------------------

/// Wie ein Zurückspielen ausgegangen ist (#340).
///
/// Ein `Result` reichte hier nicht. Der schlimme Fall ist nicht „gelungen oder
/// nicht", sondern: **nicht gelungen — und wie steht die Anwendung jetzt da?**
/// Jeder Ausgang verlangt vom Fenster etwas anderes.
#[derive(Debug)]
pub enum Ausgang {
    /// Alles zurückgespielt. Die Sammlung ist zu öffnen wie beim Start.
    Wiederhergestellt,

    /// Es ging schief, bevor irgendetwas angefasst wurde. Eine offene Sammlung
    /// ist weiterhin offen, eine verschlossene musste niemand neu aufschließen.
    Unveraendert { grund: AppError },

    /// Es ging beim Tausch schief; der bisherige Bestand liegt wieder an seinem
    /// Platz und ist wieder offen.
    AlterBestandWiederGeoeffnet { grund: AppError, db: Box<Database> },

    /// Es ging beim Tausch schief, und der bisherige Bestand lässt sich nicht
    /// öffnen — er war schon vorher nicht zu öffnen, oder das Wiederöffnen
    /// scheiterte.
    Geschlossen { grund: AppError },
}

/// Der ganze Ablauf des Zurückspielens, als Dienst (#340).
#[derive(Debug)]
pub struct RestoreService {
    data_dir: PathBuf,
}

impl RestoreService {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn zurueckspielen(&self, db: &Database, dateiname: &str) -> Ausgang {
        self.zurueckspielen_mit(db, dateiname, None)
    }

    /// Mit Kennwort, für eine verschlüsselte Sicherung.
    pub fn zurueckspielen_mit(
        &self,
        db: &Database,
        dateiname: &str,
        kennwort: Option<&str>,
    ) -> Ausgang {
        self.zurueckspielen_intern(Some(db), dateiname, kennwort)
    }

    /// Ohne offene Sammlung — weil sie sich nicht öffnen lässt (#477).
    ///
    /// Nur für diesen Fall. Eine **verschlossene** Sammlung ist in Ordnung, und
    /// sie hierüber zu ersetzen wäre ein Weg am Schloss vorbei; das prüft der
    /// Aufrufer mit [`crate::error::ist_rettungsfall`].
    pub fn zurueckspielen_ohne_sammlung(&self, dateiname: &str, kennwort: Option<&str>) -> Ausgang {
        self.zurueckspielen_intern(None, dateiname, kennwort)
    }

    fn zurueckspielen_intern(
        &self,
        db: Option<&Database>,
        dateiname: &str,
        kennwort: Option<&str>,
    ) -> Ausgang {
        let sicherungen = BackupService::new(&self.data_dir);
        let bereit = schlichter_name(dateiname).and_then(|name| {
            sicherungen.lege_bereit(&sicherungen.backup_dir().join(name), kennwort)
        });
        let bereit = match bereit {
            Ok(bereit) => bereit,
            Err(grund) => return Ausgang::Unveraendert { grund },
        };

        // Das Netz — und der eine Fall, in dem es selbst zur Falle wird (#476).
        //
        // Eine beschädigte Sammlung wird nicht zur Sicherung (#104). Sie wird
        // stattdessen **beiseitegelegt**: Die Datei bleibt erhalten, sie heißt
        // nur nicht Sicherung, und niemand bekommt sie zum Zurückspielen
        // angeboten.
        //
        // Nur dieser eine Grund. Reißt das Netz aus einem anderen — kein Platz,
        // kein Schreibrecht —, wird nicht getauscht. Ohne offene Sammlung gibt
        // es nichts zu sichern (#477).
        let beschaedigt = match db.map(|db| sicherungen.create_net(db)) {
            None => true,
            Some(Ok(())) => false,
            Some(Err(grund)) if grund.code() == catalog::DATABASE_CORRUPT.code => true,
            Some(Err(grund)) => return Ausgang::Unveraendert { grund },
        };

        if let Some(db) = db {
            db.close();
        }
        let rettung = if beschaedigt {
            match self.beiseitelegen() {
                Ok(ziel) => Some(ziel),
                Err(grund) => return self.wieder_auf(db, grund),
            }
        } else {
            None
        };

        match sicherungen.hole_herein(bereit) {
            Ok(()) => {
                tracing::info!("Sicherung zurückgespielt");
                Ausgang::Wiederhergestellt
            }
            Err(grund) => {
                tracing::error!(error = %grund, "Zurückspielen fehlgeschlagen");
                // Die verschobenen Anhänge zurück: ein gescheiterter
                // Rettungsversuch darf nicht die Bilder kosten.
                if let Some(ziel) = &rettung {
                    self.rettung_zuruecklegen(ziel);
                }
                self.wieder_auf(db, grund)
            }
        }
    }

    /// Hebt den beschädigten Stand auf, bevor er ersetzt wird (#476).
    ///
    /// Die Sammlung wird kopiert, die Anhänge werden **verschoben**: Sie zu
    /// kopieren verdoppelte bei einer großen Sammlung den Platzbedarf in genau
    /// dem Moment, in dem ohnehin etwas schiefging.
    fn beiseitelegen(&self) -> Result<PathBuf, AppError> {
        let ziel = self.freier_rettungsordner()?;

        // Was im Schreibprotokoll steht, gehört zum Stand — und ohne die Ablage
        // ließe sich ein verschlossener auch später nicht mehr ansehen.
        for name in [DATABASE_FILE, WAL_SUFFIX, SHM_SUFFIX, ABLAGE] {
            let quelle = self.data_dir.join(name);
            if !quelle.exists() {
                continue;
            }
            std::fs::copy(&quelle, ziel.join(name)).map_err(|error| {
                AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_reason_en(
                        "Der bisherige Stand ließ sich nicht beiseitelegen. Es wurde nichts \
                         verändert.",
                        "The previous state could not be set aside. Nothing was changed.",
                    )
                    .with_detail(format!("set_aside kind={:?}", error.kind()))
            })?;
            crate::paths::ensure_private_file(&ziel.join(name))?;
        }

        for ordner in ANHAENGE {
            let quelle = self.data_dir.join(ordner);
            if !quelle.exists() {
                continue;
            }
            if let Err(error) = std::fs::rename(&quelle, ziel.join(ordner)) {
                // Der andere Ordner ist womöglich schon umgezogen.
                self.rettung_zuruecklegen(&ziel);
                return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_reason_en(
                        "Ihre Bilder und Unterlagen ließen sich nicht beiseitelegen. Es \
                         wurde nichts verändert.",
                        "Your pictures and documents could not be set aside. Nothing was \
                         changed.",
                    )
                    .with_detail(format!("set_aside_attachments kind={:?}", error.kind())));
            }
        }

        tracing::warn!("Bisheriger Stand beiseitegelegt");
        Ok(ziel)
    }

    /// Ein Ordner, den es noch nicht gibt.
    ///
    /// `create_dir` und nicht `create_dir_all`: Letzteres gelingt auch, wenn der
    /// Ordner schon da ist, und zwei Rettungsversuche in derselben Sekunde
    /// überschrieben einander.
    fn freier_rettungsordner(&self) -> Result<PathBuf, AppError> {
        let stempel = timestamp();
        for lauf in 0..100 {
            let name = if lauf == 0 {
                format!("beschaedigt-{stempel}")
            } else {
                format!("beschaedigt-{stempel}-{lauf}")
            };
            let ziel = self.data_dir.join(name);
            match std::fs::create_dir(&ziel) {
                Ok(()) => {
                    crate::paths::ensure_dir(&ziel)?;
                    return Ok(ziel);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(kein_rettungsordner(format!(
                        "rescue_dir kind={:?}",
                        error.kind()
                    )))
                }
            }
        }
        Err(kein_rettungsordner("rescue_dir_exhausted".to_owned()))
    }

    /// Holt die beiseitegelegten Anhänge zurück, wenn der Tausch misslang.
    ///
    /// Die Sammlung selbst liegt noch da — sie wurde kopiert, nicht verschoben.
    fn rettung_zuruecklegen(&self, ziel: &Path) {
        for ordner in ANHAENGE {
            let beiseite = ziel.join(ordner);
            let zurueck = self.data_dir.join(ordner);
            if beiseite.exists() && !zurueck.exists() {
                if let Err(error) = std::fs::rename(&beiseite, &zurueck) {
                    tracing::error!(
                        kind = ?error.kind(),
                        "Beiseitegelegte Anhänge ließen sich nicht zurücklegen"
                    );
                }
            }
        }
    }

    fn wieder_auf(&self, db: Option<&Database>, grund: AppError) -> Ausgang {
        match db.map(Database::wieder_oeffnen) {
            Some(Ok(db)) => Ausgang::AlterBestandWiederGeoeffnet {
                grund,
                db: Box::new(db),
            },
            Some(Err(zweiter)) => {
                tracing::error!(error = %zweiter, "Sammlung ließ sich nicht wieder öffnen");
                Ausgang::Geschlossen { grund }
            }
            None => Ausgang::Geschlossen { grund },
        }
    }
}

fn kein_rettungsordner(detail: String) -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Für den bisherigen Stand ließ sich kein Ordner anlegen. Es wurde nichts \
             verändert.",
            "No folder could be created for the previous state. Nothing was changed.",
        )
        .with_detail(detail)
}

// --- Der Tausch -------------------------------------------------------------

/// Ein Bestandteil im Vermerk: sein Platz im Datenordner, und ob dort vorher
/// etwas lag.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Eintrag {
    name: PathBuf,
    hatte_bestand: bool,
}

/// Wohin der alte Bestand während des Tauschs rückt: `.name-alt` daneben.
fn beiseite(name: &Path) -> PathBuf {
    name.with_file_name(format!(".{}-alt", file_name_of(name)))
}

/// Tauscht mehrere Bestandteile **gemeinsam** aus — oder keinen (#339).
///
/// Je Paar: der Platz im Datenordner und das Neue. Gibt es das Neue nicht, ist
/// der Platz danach leer. Zuerst wird alles Alte beiseitegelegt, dann alles Neue
/// hereingeholt; geht etwas schief, wandert alles Alte zurück.
///
/// Solange der Vermerk liegt, gilt der alte Stand. Sein Verschwinden ist der
/// eine Augenblick, in dem der neue gilt — davor nimmt
/// [`BackupService::raeume_abgebrochenes_auf`] alles zurück, danach nichts mehr.
///
/// Öffentlich, damit sich der Austausch einzeln prüfen lässt (#340).
pub fn tausche_bestandteile(paare: &[(PathBuf, PathBuf)]) -> Result<(), AppError> {
    let Some(ordner) = paare.first().and_then(|(live, _)| live.parent()) else {
        return Ok(());
    };
    let tausch = Tausch::vormerken(ordner, paare)?;
    let ergebnis = tausch
        .beiseitelegen()
        .and_then(|()| tausch.hereinholen(paare))
        .and_then(|()| entferne(&ordner.join(VERMERK)));
    match ergebnis {
        Ok(()) => {
            tausch.altes_entfernen();
            Ok(())
        }
        Err(fehler) => {
            // Misslingt auch das, bleibt der Vermerk liegen, und der nächste
            // Start versucht es noch einmal.
            if let Err(zweiter) = zuruecklegen(ordner, &tausch.eintraege)
                .and_then(|()| entferne(&ordner.join(VERMERK)))
            {
                tracing::error!(error = %zweiter, "Alter Bestand nicht vollständig zurückgelegt");
            }
            Err(fehler)
        }
    }
}

struct Tausch<'a> {
    ordner: &'a Path,
    eintraege: Vec<Eintrag>,
}

impl<'a> Tausch<'a> {
    fn vormerken(ordner: &'a Path, paare: &[(PathBuf, PathBuf)]) -> Result<Self, AppError> {
        let eintraege: Vec<Eintrag> = paare
            .iter()
            .map(|(live, _)| Eintrag {
                name: live.strip_prefix(ordner).unwrap_or(live).to_owned(),
                hatte_bestand: live.exists(),
            })
            .collect();
        let tausch = Self { ordner, eintraege };
        // **Vor** dem Vermerk: ein Überbleibsel unter diesem Namen käme sonst
        // beim Zurücknehmen an die Stelle des lebenden Bestands.
        tausch.altes_entfernen();

        let json = serde_json::to_vec(&tausch.eintraege).map_err(|_| misslungen("swap_note"))?;
        let ziel = ordner.join(VERMERK);
        let (neben, mut datei) = crate::paths::reserve_sidecar(&ziel)?;
        let geschrieben = datei
            .write_all(&json)
            .and_then(|()| datei.sync_all())
            .and_then(|()| std::fs::rename(&neben, &ziel));
        if geschrieben.is_err() {
            let _ = std::fs::remove_file(&neben);
            return Err(misslungen("swap_note"));
        }
        Ok(tausch)
    }

    fn beiseitelegen(&self) -> Result<(), AppError> {
        for eintrag in self.eintraege.iter().filter(|e| e.hatte_bestand) {
            let live = self.ordner.join(&eintrag.name);
            std::fs::rename(&live, self.ordner.join(beiseite(&eintrag.name)))
                .map_err(|_| misslungen("swap_aside_failed"))?;
        }
        Ok(())
    }

    fn hereinholen(&self, paare: &[(PathBuf, PathBuf)]) -> Result<(), AppError> {
        for (live, neu) in paare {
            if neu.exists() {
                bewege(neu, live).map_err(|error| {
                    AppError::new(&catalog::FILE_NOT_WRITABLE)
                        .with_reason_en(
                            "Die Sammlung ließ sich nicht zurückschreiben.",
                            "The collection could not be written back.",
                        )
                        .with_detail(format!("swap_move kind={:?}", error.kind()))
                })?;
            }
        }
        Ok(())
    }

    fn altes_entfernen(&self) {
        for eintrag in &self.eintraege {
            let _ = entferne(&self.ordner.join(beiseite(&eintrag.name)));
        }
    }
}

/// Stellt den alten Stand her. Beliebig oft hintereinander, auch nachdem ein
/// früherer Versuch auf halbem Weg endete.
fn zuruecklegen(ordner: &Path, eintraege: &[Eintrag]) -> Result<(), AppError> {
    let mut ergebnis = Ok(());
    for eintrag in eintraege {
        let live = ordner.join(&eintrag.name);
        let alt = ordner.join(beiseite(&eintrag.name));
        let schritt = if alt.exists() {
            entferne(&live).and_then(|()| {
                std::fs::rename(&alt, &live).map_err(|_| misslungen("swap_back_failed"))
            })
        } else if eintrag.hatte_bestand {
            // Noch nicht beiseitegelegt, oder schon zurück.
            Ok(())
        } else {
            entferne(&live)
        };
        // Weiter mit den übrigen: jeder gerettete Teil zählt.
        ergebnis = ergebnis.and(schritt);
    }
    ergebnis
}

fn misslungen(detail: &'static str) -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Der bisherige Bestand ließ sich nicht beiseitelegen.",
            "The existing data could not be moved aside.",
        )
        .with_detail(detail)
}

/// Entfernt Datei oder Ordner. Was nicht da ist, ist entfernt.
fn entferne(pfad: &Path) -> Result<(), AppError> {
    let ergebnis = match std::fs::symlink_metadata(pfad) {
        Ok(daten) if daten.is_dir() => std::fs::remove_dir_all(pfad),
        Ok(_) => std::fs::remove_file(pfad),
        Err(error) => Err(error),
    };
    match ergebnis {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(misslungen("swap_remove_failed"))
        }
        _ => Ok(()),
    }
}

/// Umbenennen, und Kopieren nur, wo Umbenennen nicht geht — wenn etwa der
/// Bilderordner ein Verweis auf eine andere Platte ist.
fn bewege(von: &Path, nach: &Path) -> std::io::Result<()> {
    if std::fs::rename(von, nach).is_ok() {
        return Ok(());
    }
    if von.is_file() {
        return std::fs::copy(von, nach).map(|_| ());
    }
    std::fs::create_dir_all(nach)?;
    for eintrag in std::fs::read_dir(von)? {
        let eintrag = eintrag?;
        bewege(&eintrag.path(), &nach.join(eintrag.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    struct Feld {
        ordner: PathBuf,
        paare: Vec<(PathBuf, PathBuf)>,
    }

    impl Drop for Feld {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.ordner);
        }
    }

    /// Sammlung und Bilder sind da, eine Ablage kommt neu hinzu.
    fn feld(label: &str) -> Feld {
        let ordner =
            std::env::temp_dir().join(format!("ebv-tausch-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ordner);
        let neu = ordner.join(AUSLAGE);
        for (basis, text) in [(&ordner, "alt"), (&neu, "neu")] {
            std::fs::create_dir_all(basis.join("media")).unwrap();
            std::fs::write(basis.join(DATABASE_FILE), text).unwrap();
            std::fs::write(basis.join("media/Lok.jpg"), text).unwrap();
        }
        std::fs::write(neu.join(ABLAGE), "neu").unwrap();
        let paare = [DATABASE_FILE, ABLAGE, "media"]
            .map(|name| (ordner.join(name), neu.join(name)))
            .to_vec();
        Feld { ordner, paare }
    }

    impl Feld {
        fn stand(&self) -> (String, bool, String) {
            (
                std::fs::read_to_string(self.ordner.join(DATABASE_FILE)).unwrap(),
                self.ordner.join(ABLAGE).exists(),
                std::fs::read_to_string(self.ordner.join("media/Lok.jpg")).unwrap(),
            )
        }

        fn naechster_start(&self) {
            BackupService::new(&self.ordner)
                .raeume_abgebrochenes_auf()
                .unwrap();
        }

        fn alt(&self) {
            assert_eq!(self.stand(), ("alt".to_owned(), false, "alt".to_owned()));
            assert!(!self.ordner.join(VERMERK).exists());
        }
    }

    #[test]
    fn ein_abbruch_an_jeder_stelle_fuehrt_zum_alten_stand() {
        for schritte in 0..=5 {
            let f = feld(&format!("abbruch-{schritte}"));
            let tausch = Tausch::vormerken(&f.ordner, &f.paare).unwrap();
            // Zwei Teile liegen beiseite, danach kommen drei herein.
            for (nummer, eintrag) in tausch
                .eintraege
                .iter()
                .filter(|e| e.hatte_bestand)
                .enumerate()
            {
                if nummer < schritte {
                    std::fs::rename(
                        f.ordner.join(&eintrag.name),
                        f.ordner.join(beiseite(&eintrag.name)),
                    )
                    .unwrap();
                }
            }
            for (nummer, (live, neu)) in f.paare.iter().enumerate() {
                if nummer + 2 < schritte {
                    bewege(neu, live).unwrap();
                }
            }

            f.naechster_start();
            f.alt();
            f.naechster_start();
            f.alt();
        }
    }

    /// Nach dem Vermerk gilt der neue Stand, auch wenn das Alte noch daliegt.
    #[test]
    fn ein_abbruch_beim_wegraeumen_laesst_den_neuen_stand_stehen() {
        let f = feld("wegraeumen");
        let tausch = Tausch::vormerken(&f.ordner, &f.paare).unwrap();
        tausch.beiseitelegen().unwrap();
        tausch.hereinholen(&f.paare).unwrap();
        entferne(&f.ordner.join(VERMERK)).unwrap();

        f.naechster_start();
        assert_eq!(f.stand(), ("neu".to_owned(), true, "neu".to_owned()));
    }

    #[test]
    fn ein_ueberbleibsel_von_frueher_kommt_nicht_an_die_stelle_des_bestands() {
        let f = feld("ueberbleibsel");
        std::fs::write(f.ordner.join(beiseite(Path::new(DATABASE_FILE))), "uralt").unwrap();
        Tausch::vormerken(&f.ordner, &f.paare).unwrap();
        f.naechster_start();
        f.alt();
    }

    /// Was sich anlegen lässt, muss sich auch zurückspielen lassen.
    #[test]
    fn viele_bilder_sind_keine_bombe() {
        const GB: u64 = 1024 * 1024 * 1024;
        // 30 GB Bilder in einem 29-GB-Archiv.
        assert!(hoechstens(MAX_RESTORE_BYTES, 29 * GB) >= 30 * GB);
        // Zehn Megabyte, die zu zehn Gigabyte werden wollen.
        assert!(hoechstens(MAX_RESTORE_BYTES, 10 * 1024 * 1024) < 10 * GB);
        assert_eq!(hoechstens(MAX_ENTRY_BYTES, 0), MAX_ENTRY_BYTES);
    }
}
