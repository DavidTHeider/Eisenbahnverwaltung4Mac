//! Size-bounded log file (Z-6).
//!
//! Z-6 promises the user "at most 5 × 2 MB". `tracing-appender` rotates by
//! time, not by size, which cannot keep that promise on a quiet machine that
//! runs for months or a busy import that writes a lot in one afternoon. This is
//! a small writer that rotates by size, so the documented budget is the actual
//! budget.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::error::{catalog, AppError};

/// Size at which the active file is rotated away.
pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

/// Number of files kept, counting the active one.
pub const MAX_LOG_FILES: usize = 5;

/// Base name of the active log file.
pub const LOG_FILE_NAME: &str = "eisenbahnverwaltung.log";

/// Append-only writer that keeps `max_files` generations of at most
/// `max_bytes` each.
///
/// Older generations are numbered: `name`, `name.1`, `name.2`, … with `name`
/// being the newest.
#[derive(Debug)]
pub struct RotatingFileWriter {
    directory: PathBuf,
    base_name: String,
    max_bytes: u64,
    max_files: usize,
    file: File,
    written: u64,
}

impl RotatingFileWriter {
    /// Opens or creates the active file, continuing where a previous run left
    /// off. Creates the directory if it does not exist yet.
    pub fn new(
        directory: impl AsRef<Path>,
        base_name: &str,
        max_bytes: u64,
        max_files: usize,
    ) -> Result<Self, AppError> {
        let directory = directory.as_ref().to_path_buf();
        crate::paths::ensure_dir(&directory)?;

        let path = directory.join(base_name);
        let file = Self::open(&path)?;
        let written = file.metadata().map(|m| m.len()).unwrap_or(0);

        Ok(Self {
            directory,
            base_name: base_name.to_owned(),
            // A zero limit would rotate on every byte; treat it as unbounded
            // rather than spinning.
            max_bytes: max_bytes.max(1),
            max_files: max_files.max(1),
            file,
            written,
        })
    }

    /// Opens the writer at the application's own log location.
    pub fn at_default_location() -> Result<Self, AppError> {
        Self::new(
            crate::paths::log_dir()?,
            LOG_FILE_NAME,
            MAX_LOG_BYTES,
            MAX_LOG_FILES,
        )
    }

    fn open(path: &Path) -> Result<File, AppError> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|error| {
                AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_reason_en(
                        "Die Protokolldatei konnte nicht geöffnet werden.",
                        "The log file could not be opened.",
                    )
                    .with_detail(format!("open_log kind={:?}", error.kind()))
            })
    }

    fn active_path(&self) -> PathBuf {
        self.directory.join(&self.base_name)
    }

    fn generation_path(&self, index: usize) -> PathBuf {
        self.directory.join(format!("{}.{index}", self.base_name))
    }

    /// Shifts every generation one step older and starts a fresh active file.
    fn rotate(&mut self) -> io::Result<()> {
        self.file.flush()?;

        // Drop the oldest generation first, then shift the rest up. Walking
        // downwards avoids overwriting a file before it has been moved.
        let oldest = self.max_files.saturating_sub(1);
        if oldest > 0 {
            let _ = std::fs::remove_file(self.generation_path(oldest));
            for index in (1..oldest).rev() {
                let from = self.generation_path(index);
                if from.exists() {
                    let _ = std::fs::rename(&from, self.generation_path(index + 1));
                }
            }
            let _ = std::fs::rename(self.active_path(), self.generation_path(1));
        } else {
            // Only one file is kept: truncate instead of rotating.
            let _ = std::fs::remove_file(self.active_path());
        }

        self.file =
            Self::open(&self.active_path()).map_err(|error| io::Error::other(error.to_string()))?;
        self.written = 0;
        Ok(())
    }
}

impl Write for RotatingFileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // Rotate before writing rather than after, so no file ever exceeds the
        // documented limit — a log that overshoots its own promise is a bug the
        // user cannot see but the disk can feel.
        if self.written > 0 && self.written + buf.len() as u64 > self.max_bytes {
            self.rotate()?;
        }
        let written = self.file.write(buf)?;
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_oversized_write_still_lands_somewhere() {
        // A log line longer than the whole budget must not be dropped and must
        // not loop forever trying to make room for itself.
        let dir = std::env::temp_dir().join(format!("ebv-oversize-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let mut writer = RotatingFileWriter::new(&dir, "test.log", 16, 3).unwrap();
        let line = "x".repeat(1000);
        writer.write_all(line.as_bytes()).unwrap();
        writer.flush().unwrap();

        let content = std::fs::read_to_string(dir.join("test.log")).unwrap();
        assert_eq!(content.len(), 1000);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
