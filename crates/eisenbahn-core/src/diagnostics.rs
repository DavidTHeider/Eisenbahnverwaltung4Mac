//! The "Diagnose exportieren" bundle (Z-6).
//!
//! When something goes wrong, the user needs to hand over enough for someone
//! else to understand it — and nothing more. That balance is the whole point of
//! this module: logs, version and machine facts go in; the collection, the
//! media files and the field contents stay out.

use std::io::{Cursor, Write};
use std::path::Path;

use serde::Serialize;

use crate::error::{catalog, AppError};

/// Facts about the installation, gathered for the support case.
///
/// Everything here is about the machine and the build. Nothing identifies the
/// user or reveals what they collected.
#[derive(Debug, Clone, Serialize)]
pub struct SystemReport {
    pub app_name: &'static str,
    pub app_identifier: &'static str,
    pub app_version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub log_files: usize,
    pub log_bytes: u64,
}

impl SystemReport {
    pub fn gather(log_dir: &Path) -> Self {
        let (log_files, log_bytes) = summarise_logs(log_dir);
        Self {
            app_name: crate::APP_NAME,
            app_identifier: crate::APP_IDENTIFIER,
            app_version: crate::VERSION,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            log_files,
            log_bytes,
        }
    }

    fn to_readable_text(&self) -> String {
        format!(
            "Eisenbahnverwaltung — Diagnosebericht\n\
             =====================================\n\
             \n\
             Anwendung:     {}\n\
             Kennung:       {}\n\
             Version:       {}\n\
             Betriebssystem:{}\n\
             Architektur:   {}\n\
             Protokolle:    {} Dateien, {} Bytes\n\
             \n\
             Dieser Bericht enthält keine Inhalte Ihrer Sammlung.\n\
             Weder Datensätze noch Bilder, Dokumente oder Notizen sind enthalten.\n",
            self.app_name,
            self.app_identifier,
            self.app_version,
            self.os,
            self.arch,
            self.log_files,
            self.log_bytes,
        )
    }
}

fn summarise_logs(dir: &Path) -> (usize, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .fold((0, 0), |(count, bytes), meta| {
            (count + 1, bytes + meta.len())
        })
}

/// True for files this bundle is allowed to contain.
///
/// An allow-list, not a deny-list: a new file type appearing in the log folder
/// must be considered deliberately rather than shipped by accident.
fn is_includable(name: &str) -> bool {
    name.starts_with(crate::logging::LOG_FILE_NAME)
}

/// Builds the diagnostics archive in memory and returns its bytes.
///
/// Kept in memory rather than streamed to disk so the caller decides where it
/// lands — and so this stays testable without touching the user's folders.
pub fn build_bundle(log_dir: &Path) -> Result<Vec<u8>, AppError> {
    let report = SystemReport::gather(log_dir);

    let mut buffer = Cursor::new(Vec::new());
    let mut archive = zip::ZipWriter::new(&mut buffer);
    let options: zip::write::SimpleFileOptions =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let write_failed = |detail: &str| {
        let detail = detail.to_owned();
        move |_error: zip::result::ZipError| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Diagnosedatei konnte nicht erstellt werden.",
                    "The diagnostics file could not be created.",
                )
                .with_detail(format!("zip_write step={detail}"))
        }
    };

    archive
        .start_file("Diagnosebericht.txt", options)
        .map_err(write_failed("start_report"))?;
    archive
        .write_all(report.to_readable_text().as_bytes())
        .map_err(|error| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Diagnosedatei konnte nicht erstellt werden.",
                    "The diagnostics file could not be created.",
                )
                .with_detail(format!("write_report kind={:?}", error.kind()))
        })?;

    archive
        .start_file("Diagnosebericht.json", options)
        .map_err(write_failed("start_report_json"))?;
    let json = serde_json::to_vec_pretty(&report).unwrap_or_else(|_| b"{}".to_vec());
    archive.write_all(&json).map_err(|error| {
        AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_reason_en(
                "Die Diagnosedatei konnte nicht erstellt werden.",
                "The diagnostics file could not be created.",
            )
            .with_detail(format!("write_report_json kind={:?}", error.kind()))
    })?;

    if let Ok(entries) = std::fs::read_dir(log_dir) {
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter(|entry| is_includable(&entry.file_name().to_string_lossy()))
            .collect();
        // Stable order so two exports of the same state are identical.
        files.sort_by_key(std::fs::DirEntry::file_name);

        for entry in files {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(content) = std::fs::read(entry.path()) else {
                // A log we cannot read is not worth failing the whole export
                // over — the user is already trying to report a problem.
                continue;
            };
            archive
                .start_file(format!("logs/{name}"), options)
                .map_err(write_failed("start_log"))?;
            archive.write_all(&content).map_err(|error| {
                AppError::new(&catalog::FILE_NOT_WRITABLE)
                    .with_reason_en(
                        "Die Diagnosedatei konnte nicht erstellt werden.",
                        "The diagnostics file could not be created.",
                    )
                    .with_detail(format!("write_log kind={:?}", error.kind()))
            })?;
        }
    }

    // `finish` consumes the writer and hands back the borrowed cursor, which
    // releases the borrow on `buffer`.
    archive.finish().map_err(write_failed("finish"))?;

    Ok(buffer.into_inner())
}

/// Writes the archive next to the other backups and returns its path.
pub fn write_bundle(
    log_dir: &Path,
    target_dir: &Path,
    file_name: &str,
) -> Result<std::path::PathBuf, AppError> {
    crate::paths::ensure_dir(target_dir)?;
    let bytes = build_bundle(log_dir)?;
    let path = target_dir.join(file_name);

    // **Erst daneben, dann tauschen** (#481).
    //
    // Hier stand `fs::write` unmittelbar auf dem endgültigen Namen. Der Name
    // ist fest, damit ein zweiter Export den ersten ersetzt statt den Ordner zu
    // füllen — und genau deshalb zerstörte ein Fehlschlag mittendrin die
    // vorhandene, brauchbare Diagnosedatei und ließ eine halbe zurück. Wer sie
    // dann mitschickt, schickt nichts.
    //
    // Dieselbe Reihenfolge wie überall sonst im Bestand: `paths.rs:216-282`,
    // `services/backup.rs`, `db/mod.rs`.
    let (nebendatei, mut datei) = crate::paths::reserve_sidecar(&path)?;

    let geschrieben = std::io::Write::write_all(&mut datei, &bytes)
        .and_then(|()| datei.sync_all())
        .map_err(|error| {
            AppError::new(&catalog::FILE_NOT_WRITABLE)
                .with_reason_en(
                    "Die Diagnosedatei konnte nicht gespeichert werden.",
                    "The diagnostics file could not be saved.",
                )
                .with_detail(format!("write_bundle kind={:?}", error.kind()))
        });
    drop(datei);

    if let Err(fehler) = geschrieben {
        let _ = std::fs::remove_file(&nebendatei);
        return Err(fehler);
    }

    std::fs::rename(&nebendatei, &path).map_err(|error| {
        let _ = std::fs::remove_file(&nebendatei);
        AppError::new(&catalog::FILE_NOT_WRITABLE)
            .with_reason_en(
                "Die Diagnosedatei konnte nicht gespeichert werden.",
                "The diagnostics file could not be saved.",
            )
            .with_detail(format!("write_bundle_rename kind={:?}", error.kind()))
    })?;

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_log_files_are_included() {
        assert!(is_includable("eisenbahnverwaltung.log"));
        assert!(is_includable("eisenbahnverwaltung.log.3"));

        // The collection itself must never travel with a support request.
        assert!(!is_includable("eisenbahnverwaltung.db"));
        assert!(!is_includable("Lok 01.jpg"));
        assert!(!is_includable("Rechnung.pdf"));
        assert!(!is_includable("backup-2026-07-30.zip"));
    }

    #[test]
    fn report_states_plainly_that_no_collection_data_is_included() {
        let text = SystemReport::gather(Path::new("/nonexistent")).to_readable_text();
        assert!(text.contains("keine Inhalte Ihrer Sammlung"));
    }

    #[test]
    fn report_survives_a_missing_log_directory() {
        let report = SystemReport::gather(Path::new("/nonexistent-log-dir"));
        assert_eq!(report.log_files, 0);
        assert_eq!(report.log_bytes, 0);
    }
}
