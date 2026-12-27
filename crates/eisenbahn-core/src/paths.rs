//! Where the application keeps things on disk (Z-7).
//!
//! User data lives at the platform's own location — never inside the
//! application bundle — so an update can replace the app without touching the
//! collection.

use std::path::PathBuf;

use crate::error::{catalog, AppError};

/// Overrides every directory below. Set by the end-to-end suite so tests write
/// into a throwaway profile instead of the real user's collection.
pub const DATA_DIR_ENV: &str = "EISENBAHN_DATA_DIR";

/// Folder name used under the platform's application-data location.
const FOLDER: &str = "Eisenbahnverwaltung";

fn missing_home() -> AppError {
    AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Ihr persönlicher Ordner konnte nicht gefunden werden.",
            "Your home folder could not be found.",
        )
        .with_detail("home_directory_unavailable")
}

fn override_root() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn home() -> Result<PathBuf, AppError> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(missing_home)
}

/// Der Ordner der Anwendung — die Wurzel über allen Profilen.
///
/// * macOS — `~/Library/Application Support/Eisenbahnverwaltung`
///
/// Hier liegt, was allen Profilen gemeinsam ist: das Verzeichnis der Profile
/// selbst. Und hier lag bis 1.4.3 die Sammlung — wer kein Profil anlegt, für
/// den bleibt das so (#361).
pub fn root_dir() -> Result<PathBuf, AppError> {
    if let Some(root) = override_root() {
        return Ok(root.join("data"));
    }

    Ok(home()?
        .join("Library")
        .join("Application Support")
        .join(FOLDER))
}

/// Wo die Profile liegen.
///
/// Ein eigener Zwischenordner, damit die Sammlung ohne Profil und die Profile
/// nicht nebeneinander in derselben Ebene stehen — sonst hieße ein Profil
/// namens „media" plötzlich dasselbe wie der Bilderordner.
pub fn profiles_root() -> Result<PathBuf, AppError> {
    Ok(root_dir()?.join(PROFILE_FOLDER))
}

const PROFILE_FOLDER: &str = "Profile";

/// Das für diesen Lauf gewählte Profil.
///
/// Prozessweit und nicht als Parameter durch jede Signatur gereicht: der Wechsel
/// geschieht **einmal** beim Start, bevor die Datenbank geöffnet wird, und
/// danach nie wieder. Ein Parameter an sechzig Stellen wäre eine Einladung,
/// eine davon zu vergessen — und diese eine Stelle läge dann im falschen Profil.
static AKTIVES_PROFIL: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// Wählt das Profil, dessen Daten von jetzt an gemeint sind.
///
/// `None` heißt: der Ordner ohne Profil, also der Stand bis 1.4.3.
pub fn set_active_profile(slug: Option<&str>) {
    let mut gewaehlt = match AKTIVES_PROFIL.write() {
        Ok(schloss) => schloss,
        Err(vergiftet) => vergiftet.into_inner(),
    };
    *gewaehlt = slug.map(str::to_owned);
}

/// Welches Profil gerade gemeint ist.
pub fn active_profile() -> Option<String> {
    match AKTIVES_PROFIL.read() {
        Ok(schloss) => schloss.clone(),
        Err(vergiftet) => vergiftet.into_inner().clone(),
    }
}

/// Database, media, documents and backups.
///
/// Ohne Profil ist das der Wurzelordner — genau wie bis 1.4.3. Mit Profil der
/// Ordner dieses Profils. Eine Fassung, die den Bestand beim ersten Start
/// verschöbe, verlöre ihn für jeden, der danach eine ältere Fassung öffnet oder
/// eine Sicherung zurückspielt (#361).
pub fn data_dir() -> Result<PathBuf, AppError> {
    match active_profile() {
        Some(slug) => Ok(profiles_root()?.join(slug)),
        None => root_dir(),
    }
}

/// Rotating log files, kept apart from user data so a diagnostics export never
/// risks picking up the collection itself.
///
/// **Für alle Profile gemeinsam** (#361). Logs tragen keine Nutzerdaten (Z-6),
/// und ein Supportfall betrifft die Anwendung, nicht ein Profil. Ein Logordner
/// je Profil hieße, dass die Diagnose die Hälfte nicht sieht.
///
/// * macOS — `~/Library/Logs/Eisenbahnverwaltung`
pub fn log_dir() -> Result<PathBuf, AppError> {
    if let Some(root) = override_root() {
        return Ok(root.join("logs"));
    }

    Ok(home()?.join("Library").join("Logs").join(FOLDER))
}

/// Managed image files.
pub fn media_dir() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("media"))
}

/// Managed document files.
pub fn documents_dir() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("documents"))
}

/// Automatic and manual backups.
pub fn backups_dir() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("backups"))
}

/// The single SQLite file holding every collection.
pub fn database_file() -> Result<PathBuf, AppError> {
    Ok(data_dir()?.join("eisenbahnverwaltung.db"))
}

/// Creates the directory, reporting failure in the user's terms.
///
/// Und zieht die Rechte auf „nur der Besitzer" ein (#104). Gemessen im echten
/// Datenordner stand dort `drwxr-xr-x`: jedes andere Konto auf demselben
/// Rechner konnte die Sammlung lesen, kopieren und verschicken. Dagegen hilft
/// keine Festplattenverschlüsselung — im angemeldeten Zustand ist die Platte
/// entschlüsselt.
///
/// Bei jedem Aufruf, nicht nur beim Anlegen: ältere Installationen haben die
/// alten Rechte, und eine Änderung, die nur für neue Sammlungen gilt, hilft
/// genau denen nicht, die schon Daten haben.
pub fn ensure_dir(path: &std::path::Path) -> Result<(), AppError> {
    std::fs::create_dir_all(path).map_err(|error| {
        AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_reason_en(
                "Der Ordner für Ihre Daten konnte nicht angelegt werden.",
                "The folder for your data could not be created.",
            )
            .with_detail(format!("create_dir_all kind={:?}", error.kind()))
    })?;
    restrict(path, 0o700);
    Ok(())
}

/// Endung der Datei, in die geschrieben wird, bevor das Ziel entsteht.
const SIDECAR_SUFFIX: &str = ".imbau";

/// Reserviert den Namen der Nebendatei zu `target` und legt sie leer an.
///
/// Export und Sicherungskopie schreiben erst daneben und benennen dann um —
/// damit am Ziel nie eine halbe Datei liegt, die aussieht wie eine ganze (#227,
/// #257). Der Name dafür wurde bisher aus dem Ziel abgeleitet, ohne
/// nachzusehen, ob es ihn schon gibt. Zwei Wege in dieselbe Falle:
///
/// - `with_extension("imbau")` **ersetzt** die Endung: aus `sicherung.zip`
///   wurde `sicherung.imbau`, und wer eine eigene Datei dieses Namens hatte,
///   verlor sie wortlos.
/// - Auch das bloße Anhängen entfernte eine vorhandene `…​.imbau` vorher.
///
/// Beides ist stiller Datenverlust, den Z-4 ausschließt. Deshalb hier:
/// **anhängen**, nie ersetzen — und bei Kollision `.imbau2`, `.imbau3` und so
/// fort.
///
/// Angelegt wird mit `create_new`: es scheitert, wenn die Datei schon da ist.
/// Damit entscheidet nicht ein `exists()` von vorhin über das Schreiben von
/// gleich, sondern das Dateisystem im selben Handgriff — zwei Läufe
/// nebeneinander können sich so nicht denselben Namen greifen. Auch ein
/// vorhandener **Symlink** ist damit belegt: `create_new` folgt ihm nicht,
/// sondern weicht auf den nächsten Namen aus.
///
/// Zurück kommt der Pfad **und die offene Datei**. Wer schreiben kann, schreibt
/// in diese Datei und nicht noch einmal in den Pfad: sonst öffnete er einen
/// Namen, der inzwischen etwas anderes bezeichnen kann. Für Schreiber, die nur
/// einen Pfad annehmen — `rust_xlsxwriter` etwa —, bleibt das Fenster offen;
/// das ist der Rest, den #363 behandelt.
pub fn reserve_sidecar(target: &std::path::Path) -> Result<(PathBuf, std::fs::File), AppError> {
    for versuch in 0..100_u32 {
        let mut name = target.as_os_str().to_owned();
        if versuch == 0 {
            name.push(SIDECAR_SUFFIX);
        } else {
            name.push(format!("{SIDECAR_SUFFIX}{versuch}"));
        }
        let kandidat = PathBuf::from(name);

        match std::fs::File::create_new(&kandidat) {
            Ok(datei) => return Ok((kandidat, datei)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                // Die Ursache steht im Log, bevor der Aufrufer den Fehler auf
                // seinen fachlichen umschreibt: Schreibrecht, volle Platte und
                // ungültiger Pfad sind sonst nicht mehr unterscheidbar.
                tracing::warn!(kind = ?error.kind(), "Nebendatei ließ sich nicht anlegen");
                return Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_reason_en(
                        "Am gewählten Ort ließ sich nicht schreiben.",
                        "Nothing could be written at the chosen location.",
                    )
                    .with_detail(format!("sidecar_create kind={:?}", error.kind())));
            }
        }
    }

    tracing::warn!("Hundert Namen für die Nebendatei sind belegt");
    Err(AppError::new(&catalog::FILE_NOT_WRITABLE)
        .with_reason_en(
            "Am gewählten Ort liegen zu viele halbfertige Dateien.",
            "There are too many half-finished files at the chosen location.",
        )
        .with_detail("sidecar_exhausted"))
}

/// Nimmt einer Datei mit Nutzerdaten die Rechte für alle anderen (#104).
pub fn ensure_private_file(path: &std::path::Path) -> Result<(), AppError> {
    restrict(path, 0o600);
    Ok(())
}

/// Setzt die Rechte.
///
/// Ein Fehlschlag wird bewusst geschluckt: auf einem Dateisystem ohne
/// Unix-Rechte (etwa ein FAT-Stick als Datenordner) ist das kein Grund, die
/// Anwendung nicht zu starten. Wer dort seine Sammlung ablegt, hat andere
/// Sorgen — und die Warnung dazu steht in der Sicherheitsdokumentation.
#[allow(unused_variables)]
fn restrict(path: &std::path::Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn mode(path: &std::path::Path) -> u32 {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn a_new_data_directory_is_private() {
        // Gemessen im echten Datenordner: `drwxr-xr-x` — jedes andere Konto auf
        // demselben Rechner konnte die Sammlung lesen (#104).
        let base = std::env::temp_dir().join(format!("ebv-rechte-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        ensure_dir(&base).unwrap();

        assert_eq!(mode(&base), 0o700, "Der Datenordner steht anderen offen");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_directory_is_tightened() {
        // Ältere Installationen haben die alten Rechte. Sie werden bei jedem
        // Start nachgezogen, sonst hilft die Änderung nur neuen Sammlungen.
        use std::os::unix::fs::PermissionsExt as _;
        let base = std::env::temp_dir().join(format!("ebv-weit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();

        ensure_dir(&base).unwrap();

        assert_eq!(mode(&base), 0o700);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_file_with_user_data_is_private() {
        let base = std::env::temp_dir().join(format!("ebv-datei-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        ensure_dir(&base).unwrap();
        let datei = base.join("probe.db");
        std::fs::write(&datei, b"x").unwrap();

        ensure_private_file(&datei).unwrap();

        assert_eq!(mode(&datei), 0o600);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn media_documents_and_backups_live_under_the_data_directory() {
        let data = data_dir().unwrap();
        for dir in [
            media_dir().unwrap(),
            documents_dir().unwrap(),
            backups_dir().unwrap(),
            database_file().unwrap(),
        ] {
            assert!(dir.starts_with(&data), "{dir:?} liegt nicht unter {data:?}");
        }
    }

    #[test]
    fn the_three_managed_folders_are_distinct() {
        // A shared folder would make backup, restore and cleanup ambiguous.
        let media = media_dir().unwrap();
        let documents = documents_dir().unwrap();
        let backups = backups_dir().unwrap();

        assert_ne!(media, documents);
        assert_ne!(media, backups);
        assert_ne!(documents, backups);
    }

    #[test]
    fn error_when_the_home_directory_is_unknown_is_actionable() {
        let error = missing_home();
        let shown = error.to_user_error();

        assert!(shown.code.starts_with("EBV-"));
        assert!(!shown.remedy.is_empty());
        // Z-6: the log line names the condition, not the user's paths.
        assert_eq!(
            error.to_string(),
            "EBV-IO-0002 file_not_writable: home_directory_unavailable"
        );
    }
}
