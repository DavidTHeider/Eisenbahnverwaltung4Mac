//! How long the application takes before the user can work (Z-2).
//!
//! A budget nobody measures is a wish. The clock starts with the first
//! statement of [`crate::Application::start`] and stops when the window reports
//! itself, so it covers the span the user waits through: opening the collection,
//! migrating it if needed and drawing the first screen.
//!
//! It cannot see what happens before Rust runs — `exec`, the dynamic linker,
//! signature validation. `tools/measure-startup.sh` brackets the whole process
//! from the outside and therefore reports the larger, honest number; this one
//! says how much of it the application itself accounts for.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Z-2, Zeile „Kaltstart bis bedienbares Fenster".
pub const COLD_START_BUDGET: Duration = Duration::from_millis(1500);

/// Pinned wording: `tools/measure-startup.sh` searches the log for this line,
/// and `docs/Performance.md` tells the reader to do the same by hand.
pub const READY_MESSAGE: &str = "Fenster bedienbar";

/// Pinned for the same reason.
pub const OVER_BUDGET_MESSAGE: &str = "Start langsamer als das Budget aus Z-2";

/// Measures the way to the first usable screen and reports it once.
#[derive(Debug)]
pub struct StartupClock {
    started: Instant,
    reported: AtomicBool,
}

impl StartupClock {
    /// Starts the clock. Belongs in the first line of the process.
    pub fn started_now() -> Self {
        Self::started_at(Instant::now())
    }

    /// Same clock with an explicit origin, so the budget branch can be checked
    /// without a test that has to wait a second and a half.
    pub fn started_at(started: Instant) -> Self {
        Self {
            started,
            reported: AtomicBool::new(false),
        }
    }

    /// Writes the elapsed time to the log and returns it — the first time only.
    ///
    /// The window reports after every reload of the collection too. A second, much shorter number in the log would
    /// look like a fast start that never happened.
    pub fn report(&self) -> Option<Duration> {
        // Swap rather than check-then-set: two calls arriving together would
        // otherwise both get through and log two different start times.
        if self.reported.swap(true, Ordering::SeqCst) {
            return None;
        }

        let elapsed = self.started.elapsed();
        let duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);

        // A duration is a number, not user data — Z-6 allows it into the log.
        tracing::info!(duration_ms, "{READY_MESSAGE}");

        if elapsed > COLD_START_BUDGET {
            tracing::warn!(
                duration_ms,
                budget_ms = u64::try_from(COLD_START_BUDGET.as_millis()).unwrap_or(u64::MAX),
                "{OVER_BUDGET_MESSAGE}"
            );
        }

        Some(elapsed)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Collects whatever `tracing` writes while a closure runs.
    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Recorder {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Recorder {
        type Writer = Self;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    fn captured(action: impl FnOnce()) -> String {
        let recorder = Recorder::default();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(recorder.clone())
            .finish();

        tracing::subscriber::with_default(subscriber, action);

        let written = recorder.0.lock().unwrap().clone();
        String::from_utf8_lossy(&written).into_owned()
    }

    #[test]
    fn the_duration_until_the_window_appears_reaches_the_log() {
        let clock = StartupClock::started_now();
        let log = captured(|| {
            clock.report();
        });

        assert!(
            log.contains(READY_MESSAGE),
            "Der Start muss eine Dauer protokollieren (Z-2). Protokoll: {log}"
        );
        assert!(
            log.contains("duration_ms"),
            "Ohne Dauer ist die Meldung wertlos. Protokoll: {log}"
        );
    }

    #[test]
    fn a_start_over_the_budget_is_named_as_such() {
        let clock = StartupClock::started_at(
            Instant::now()
                .checked_sub(COLD_START_BUDGET + Duration::from_millis(1))
                .unwrap(),
        );

        let log = captured(|| {
            clock.report();
        });

        assert!(
            log.contains(OVER_BUDGET_MESSAGE),
            "Ein Start über 1500 ms muss im Protokoll auffallen (Z-2). Protokoll: {log}"
        );
    }

    #[test]
    fn a_start_within_the_budget_stays_quiet() {
        let clock = StartupClock::started_now();
        let log = captured(|| {
            clock.report();
        });

        assert!(
            !log.contains(OVER_BUDGET_MESSAGE),
            "Ein schneller Start darf keine Warnung erzeugen. Protokoll: {log}"
        );
    }

    #[test]
    fn the_duration_is_reported_only_once() {
        let clock = StartupClock::started_now();

        assert!(clock.report().is_some(), "Die erste Meldung zählt");

        let log = captured(|| {
            assert!(
                clock.report().is_none(),
                "Ein zweiter Aufruf darf keine zweite Startdauer melden"
            );
        });

        assert!(
            log.is_empty(),
            "Der zweite Aufruf darf nichts protokollieren. Protokoll: {log}"
        );
    }
}
