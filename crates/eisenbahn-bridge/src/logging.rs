//! Wiring the log to the platform (Z-6).
//!
//! Two sinks, always:
//!
//! * the **system log** (`os_log`), so the application behaves like software
//!   that belongs on the machine;
//! * a **rotating file**, because the user has to be able to attach something
//!   to an email, and `log show` is not a thing they will ever run.
//!
//! What is logged is deliberately narrow: codes, counts, durations and
//! identifiers. Never a field the user filled in.

use std::io;
use std::sync::{Arc, Mutex};

use eisenbahn_core::logging::RotatingFileWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;

/// Shares the rotating writer across threads for `tracing`'s writer trait.
#[derive(Clone)]
struct SharedWriter(Arc<Mutex<RotatingFileWriter>>);

impl io::Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.0.lock() {
            Ok(mut writer) => writer.write(buf),
            // A poisoned lock means another thread panicked mid-write. Dropping
            // the line is better than a second panic inside the logger.
            Err(_) => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0.lock() {
            Ok(mut writer) => writer.flush(),
            Err(_) => Ok(()),
        }
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for SharedWriter {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Default verbosity. `EISENBAHN_LOG` overrides it for a support case
/// (`EISENBAHN_LOG=debug`), which is far easier to talk someone through than a
/// hidden settings dialog.
fn filter() -> EnvFilter {
    EnvFilter::try_from_env("EISENBAHN_LOG").unwrap_or_else(|_| EnvFilter::new("info"))
}

/// Installs the log sinks. Safe to call once, at startup.
///
/// The four categories Z-6 names.
///
/// Written out rather than derived, because `log stream --predicate` in the
/// documentation names them literally: a renamed category silently breaks a
/// command a user may have written down.
pub const CATEGORY_APP: &str = "app";
pub const CATEGORY_DB: &str = "db";
pub const CATEGORY_IO: &str = "io";
pub const CATEGORY_UI: &str = "ui";

/// Which category an event belongs to, decided by where it comes from.
///
/// `app` is the fallback on purpose: a new module lands somewhere sensible
/// instead of disappearing.
pub fn category_for(target: &str) -> &'static str {
    if target.starts_with("eisenbahn_core::db") {
        return CATEGORY_DB;
    }

    // Everything that touches files: pictures, documents, tables, backups and
    // the diagnostics bundle.
    for io in [
        "eisenbahn_core::services::media",
        "eisenbahn_core::services::import_export",
        "eisenbahn_core::services::backup",
        "eisenbahn_core::services::legacy",
        "eisenbahn_core::diagnostics",
        "eisenbahn_core::paths",
        "eisenbahn_bridge::logging",
    ] {
        if target.starts_with(io) {
            return CATEGORY_IO;
        }
    }

    // What the window asked for. Commands are the only thing the interface can
    // reach, so this is exactly the boundary a user means by "what did the
    // application do when I clicked that".
    if target.starts_with("eisenbahn_bridge::commands") {
        return CATEGORY_UI;
    }

    CATEGORY_APP
}

fn logger_for(category: &'static str) -> tracing_oslog::OsLogger {
    tracing_oslog::OsLogger::new(eisenbahn_core::APP_IDENTIFIER, category)
}

/// Failure here is never fatal: an application that refuses to start because
/// it cannot write its own log would be worse than one that runs quietly.
pub fn init() {
    let file_layer = match RotatingFileWriter::at_default_location() {
        Ok(writer) => Some(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_target(true)
                .with_writer(SharedWriter(Arc::new(Mutex::new(writer)))),
        ),
        Err(_) => None,
    };

    let registry = tracing_subscriber::registry()
        .with(filter())
        .with(file_layer);

    // Subsystem and categories are pinned by Z-6 so the documented
    // `log stream --predicate` command keeps working. `tracing_oslog` binds
    // one logger to one category, so there is one layer per category and a
    // filter that sends each event to exactly one of them.
    let by_category = |category: &'static str| {
        tracing_subscriber::filter::filter_fn(move |metadata| {
            category_for(metadata.target()) == category
        })
    };

    // `try_init`: a second call is harmless, not a reason to stop.
    let _ = registry
        .with(logger_for(CATEGORY_APP).with_filter(by_category(CATEGORY_APP)))
        .with(logger_for(CATEGORY_DB).with_filter(by_category(CATEGORY_DB)))
        .with(logger_for(CATEGORY_IO).with_filter(by_category(CATEGORY_IO)))
        .with(logger_for(CATEGORY_UI).with_filter(by_category(CATEGORY_UI)))
        .try_init();
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_filter_is_info() {
        // Nobody sets EISENBAHN_LOG in normal use, so this is what ships.
        std::env::remove_var("EISENBAHN_LOG");
        assert_eq!(filter().to_string(), "info");
    }

    #[test]
    fn a_poisoned_lock_drops_the_line_instead_of_panicking() {
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("ebv-log-poison-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = Arc::new(Mutex::new(
            RotatingFileWriter::new(&dir, "test.log", 1024, 2).unwrap(),
        ));

        // Poison the mutex the way a panicking thread would.
        let poisoner = Arc::clone(&inner);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.lock().unwrap();
            panic!("absichtlich");
        })
        .join();

        let mut writer = SharedWriter(inner);
        assert!(writer.write(b"nach dem Panic\n").is_ok());
        assert!(writer.flush().is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
