//! What has to happen once after a collection was opened (#475, #480).
//!
//! The folder travels with the task and is never looked up again. It comes from
//! the process-wide active profile, and that may change while the thread still
//! runs: profile A's backup would then hold B's files, and emptying A's trash
//! would delete pictures of B that happen to have the same relative path.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use eisenbahn_core::db::Database;
use eisenbahn_core::services::backup::BackupService;
use eisenbahn_core::services::media::MediaService;
use eisenbahn_core::services::ItemService;

#[derive(Debug)]
pub struct Housekeeping {
    db: Arc<Database>,
    dir: PathBuf,
    /// State **before** opening; `None` means "unknown" and leads to a backup.
    modified: Option<SystemTime>,
}

impl Housekeeping {
    pub fn new(db: Arc<Database>, dir: PathBuf, modified: Option<SystemTime>) -> Self {
        Self { db, dir, modified }
    }

    pub fn run(&self) {
        // Deleting for good only with a backup underneath. "Not due" counts:
        // then nothing changed since the last one, and that one is there.
        if self.back_up_if_due() {
            self.empty_expired_trash();
        } else {
            tracing::warn!("Papierkorb bleibt stehen, weil die Sicherung nicht durchkam");
        }
    }

    fn back_up_if_due(&self) -> bool {
        match BackupService::new(&self.dir).create_if_due(&self.db, self.modified) {
            Ok(Some(file)) => {
                tracing::info!(bytes = file.bytes, "Automatische Sicherung angelegt");
                true
            }
            Ok(None) => true,
            Err(error) => {
                tracing::warn!(error = %error, "Automatische Sicherung fehlgeschlagen");
                false
            }
        }
    }

    fn empty_expired_trash(&self) {
        let media = MediaService::new(&self.db, &self.dir);
        match ItemService::new(&self.db).purge_expired_trash(&media) {
            Ok(0) => {}
            Ok(count) => tracing::info!(count, "Abgelaufene Datensätze endgültig entfernt"),
            Err(error) => tracing::warn!(error = %error, "Papierkorb ließ sich nicht leeren"),
        }
    }
}
