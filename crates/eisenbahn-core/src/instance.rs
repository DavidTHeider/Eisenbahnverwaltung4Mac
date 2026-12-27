//! One process per data folder (#501).
//!
//! Two windows on the same file are the main cause of `EBV-DB-0001`, and worse
//! while a backup is being restored: closing the collection only closes this
//! process's own connection. The other one keeps the replaced file open and
//! writes its state over it afterwards.
//!
//! The lock belongs to the open file, so the system releases it when the
//! process ends — even after a crash. A marker file would lock the user out
//! until someone deletes it by hand.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use crate::error::{catalog, AppError};

const FILE: &str = ".laeuft";

/// Held for as long as the process works on the folder.
#[derive(Debug)]
pub struct InstanceLock(#[allow(dead_code)] File);

impl InstanceLock {
    pub fn acquire(root: &Path) -> Result<Self, AppError> {
        crate::paths::ensure_dir(root)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join(FILE))
            .map_err(|error| {
                AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_detail(format!("instance_lock_open kind={:?}", error.kind()))
            })?;

        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(TryLockError::WouldBlock) => Err(AppError::new(&catalog::APP_ALREADY_RUNNING)
                .with_detail("instance_already_running")),
            // Some network volumes cannot lock at all. Refusing to open a
            // collection there would punish the wrong thing.
            Err(TryLockError::Error(error)) => {
                tracing::warn!(kind = ?error.kind(), "Ordner lässt sich nicht sperren");
                Ok(Self(file))
            }
        }
    }
}
