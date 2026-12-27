//! Business logic of the Eisenbahnverwaltung.
//!
//! This crate deliberately knows nothing about windows or the user interface. Every domain rule can be exercised with a plain `cargo test`,
//! which is what keeps the test pyramid affordable. See `docs/Architektur.md` § 2.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod db;
pub mod diagnostics;
pub mod error;
pub mod instance;
pub mod logging;
pub mod paths;
pub mod services;

pub use error::{AppError, ErrorSpec, UserError};

/// Version of the core, surfaced in diagnostics and the about dialog.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Name used for the platform data directory and the log subsystem.
pub const APP_NAME: &str = "Eisenbahnverwaltung";

/// Reverse-DNS identifier shared by the bundle and the macOS log subsystem.
///
/// The data folder does **not** hang on it, so changing it moved nobody's
/// collection.
pub const APP_IDENTIFIER: &str = "io.github.eisenbahnverwaltung4mac";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_is_reverse_dns_and_matches_logging_subsystem() {
        // Z-6 pins this exact string in the log predicate. Changing it silently
        // would make every documented diagnostics command stop working.
        assert_eq!(APP_IDENTIFIER, "io.github.eisenbahnverwaltung4mac");
    }

    #[test]
    fn version_is_not_empty() {
        assert!(!VERSION.is_empty());
    }
}
