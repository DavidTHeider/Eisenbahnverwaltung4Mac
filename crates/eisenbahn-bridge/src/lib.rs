//! What stands between the Rust core and the Swift interface.
//!
//! Business rules live in `eisenbahn-core`, the mapping from command names to
//! services in `eisenbahn-api`. This crate holds what neither of them can: the
//! **state** of the running application — which collection is open, whether the
//! local interface listens, what still runs in the background.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod commands;
pub mod ffi;
pub mod housekeeping;
pub mod logging;
pub mod startup;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread::JoinHandle;
use std::time::SystemTime;

use eisenbahn_api::server::{Dienst, Umgebung, Zugang};
use eisenbahn_api::Kontext;
use eisenbahn_core::db::Database;
use eisenbahn_core::error::{catalog, AppError};
use eisenbahn_core::instance::InstanceLock;
use eisenbahn_core::paths;
use eisenbahn_core::services::backup::BackupService;
use eisenbahn_core::services::profile::{ProfileService, Startbefund};
use eisenbahn_core::services::schluesselbund::Schluesselbund;

use crate::housekeeping::Housekeeping;
use crate::startup::StartupClock;

/// The open collection together with the folder it lives in.
///
/// Both or neither: the folder comes from the process-wide active profile, and
/// whoever asks for it a moment later may already get another profile's.
#[derive(Debug, Clone)]
struct Collection {
    db: Arc<Database>,
    dir: PathBuf,
}

impl Collection {
    fn context(&self) -> Kontext {
        Kontext {
            db: Arc::clone(&self.db),
            data_dir: self.dir.clone(),
        }
    }
}

type Slot = Arc<RwLock<Result<Collection, AppError>>>;

/// Everything the running application shares.
#[derive(Debug)]
pub struct Application {
    /// The open collection — or the reason why none is open. The reason is
    /// kept so the first command can hand the user a proper explanation (Z-5).
    ///
    /// Behind an `Arc` because the local interface reads the same slot: a
    /// profile change or a lock applies to it in the same moment (#375).
    slot: Slot,

    /// Ordinary commands share it, commands that replace the collection hold
    /// it alone. Without it a search could start on one collection and read
    /// its pictures from the folder of the next.
    gate: RwLock<()>,

    /// The local interface. Off by default; dropping it frees the socket.
    interface: Mutex<Option<Dienst>>,

    /// The backup and the trash after opening. Files are only replaced once it
    /// has ended.
    housekeeping: Mutex<Option<JoinHandle<()>>>,

    clock: StartupClock,

    /// Last on purpose: fields drop in order, and the folder may only be
    /// released once nothing works in it any more.
    _instance: InstanceLock,
}

/// A poisoned lock means another thread panicked while holding it. The state
/// behind it is replaced as a whole, never half-way, so it is still good.
fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_slot(slot: &Slot) -> Result<Collection, AppError> {
    slot.read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

impl Application {
    /// Opens the collection the user last worked with.
    ///
    /// Only a second running instance is an error here. A collection that
    /// cannot be opened is kept as the reason and reported by the first
    /// command that needs it.
    pub fn start() -> Result<Self, AppError> {
        let clock = StartupClock::started_now();
        let root = paths::root_dir()?;
        let instance = InstanceLock::acquire(&root)?;

        let application = Self {
            slot: Arc::new(RwLock::new(Err(closed("not_opened_yet")))),
            gate: RwLock::new(()),
            interface: Mutex::new(None),
            housekeeping: Mutex::new(None),
            clock,
            _instance: instance,
        };
        application.open_remembered_profile();

        // Only when switched on. A failure — usually a port in use — must not
        // keep anyone from their collection (#375).
        let access = Zugang::laden(&root);
        if access.eingeschaltet {
            if let Err(error) = application.set_interface(&access) {
                tracing::warn!(error = %error, "Schnittstelle nicht gestartet");
            }
        }
        Ok(application)
    }

    fn collection(&self) -> Result<Collection, AppError> {
        read_slot(&self.slot)
    }

    fn fill(&self, value: Result<Collection, AppError>) {
        *self
            .slot
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = value;
    }

    /// Finds the profile to open and opens its collection.
    ///
    /// Used at the start and by every profile change, so both leave the same
    /// state behind. The finding is remembered because asking again would move
    /// the data folder of the running process (#489).
    fn open_remembered_profile(&self) {
        paths::set_active_profile(None);
        let finding = ProfileService::startbefund();
        ProfileService::befund_merken(&finding);

        if let Startbefund::Verschlossen(_) = finding {
            self.fill(Err(
                AppError::new(&catalog::PROFILE_LOCKED).with_detail("profile_locked")
            ));
            return;
        }
        self.open_collection();
    }

    /// Opens the collection of the active profile, or keeps why it cannot.
    fn open_collection(&self) {
        let opened = open_active();
        match opened {
            Ok((collection, modified)) => self.install(collection, modified),
            Err(error) => {
                if error.code() == catalog::DATABASE_LOCKED.code {
                    tracing::info!("Sammlung ist verschlossen");
                } else {
                    tracing::error!(error = %error, "Sammlung konnte nicht geöffnet werden");
                }
                self.fill(Err(error));
            }
        }
    }

    /// The only way an opened collection gets into the slot — and therefore
    /// the one place the automatic backup hangs on (#475).
    fn install(&self, collection: Collection, modified_before_opening: Option<SystemTime>) {
        let task = Housekeeping::new(
            Arc::clone(&collection.db),
            collection.dir.clone(),
            modified_before_opening,
        );
        self.fill(Ok(collection));

        self.wait_for_housekeeping();
        // In a thread of its own: backing up a collection with pictures takes
        // seconds, and nobody should have to wait for it (Z-2).
        *held(&self.housekeeping) = Some(std::thread::spawn(move || task.run()));
    }

    /// Puts a collection back that never changed — nothing to back up.
    fn reinstall(&self, db: Database, dir: PathBuf) {
        self.fill(Ok(Collection {
            db: Arc::new(db),
            dir,
        }));
    }

    /// Waits until backup and trash are done. Before files are replaced, and
    /// before the application quits.
    pub fn wait_for_housekeeping(&self) {
        let running = held(&self.housekeeping).take();
        if let Some(running) = running {
            if running.join().is_err() {
                tracing::error!("Hauswirtschaft unerwartet abgebrochen");
            }
        }
    }

    /// Restarts the local interface with new settings — or turns it off.
    ///
    /// Always off first: otherwise the new one meets the port the old one still
    /// holds, and the user reads "in use" about their own server.
    fn set_interface(&self, access: &Zugang) -> Result<u16, AppError> {
        let mut interface = held(&self.interface);
        if let Some(running) = interface.take() {
            running.abschalten();
        }
        if !access.eingeschaltet {
            return Ok(0);
        }

        // Asked for with every request instead of captured here: after a
        // profile change it would otherwise go on serving the previous one.
        let slot = Arc::clone(&self.slot);
        let environment: Umgebung =
            Arc::new(move || read_slot(&slot).map(|collection| collection.context()));
        let service = Dienst::starten(access.clone(), environment)?;
        let port = service.port();
        *interface = Some(service);
        Ok(port)
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        if let Some(running) = held(&self.interface).take() {
            running.abschalten();
        }
        self.wait_for_housekeeping();
    }
}

fn closed(detail: &'static str) -> AppError {
    AppError::new(&catalog::DATABASE_LOCKED).with_detail(detail)
}

/// Opens the file of the active profile.
///
/// The modification time is taken **before** opening: that creates the
/// write-ahead log, and whoever asks afterwards hears "changed just now" and
/// makes a backup on every start (#330).
fn open_active() -> Result<(Collection, Option<SystemTime>), AppError> {
    let dir = paths::data_dir()?;
    let file = paths::database_file()?;
    let backups = BackupService::new(&dir);
    // Before anything opens the file: SQLite creates a missing one without a
    // word, and the user would look at an empty collection.
    backups.raeume_abgebrochenes_auf()?;
    let modified = backups.database_modified();

    // A locked file is perfectly fine and must not be reported as damaged. One
    // that only looks like it is: without a key ring no password opens it, and
    // asking for one would hide the way to the backups.
    if Database::ist_verschluesselt(&file) {
        return Err(if Schluesselbund::vorhanden(&file) {
            closed("db_locked_at_start")
        } else {
            AppError::new(&catalog::DATABASE_CORRUPT).with_detail("db_unreadable_without_keyring")
        });
    }
    let db = Arc::new(Database::open(&file)?);
    Ok((Collection { db, dir }, modified))
}
