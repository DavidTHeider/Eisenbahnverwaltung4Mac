//! What happens around the open collection: start, lock, switch, restore.
//!
//! Until 1.5.2 a profile change and a restore ended in a restart of the whole
//! application, so none of this could be tested in one piece. Now the bridge
//! swaps the collection while running — and every way through it is here.
//!
//! Data folder and active profile belong to the **process**, hence the lock:
//! two of these tests at once would work in each other's folder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use eisenbahn_bridge::{commands, Application};
use eisenbahn_core::error::AppError;
use eisenbahn_core::paths;
use eisenbahn_core::services::mfa;
use serde_json::{json, Value};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Bench {
    root: PathBuf,
    app: Option<Application>,
    _turn: MutexGuard<'static, ()>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.app.take();
        paths::set_active_profile(None);
        std::env::remove_var(paths::DATA_DIR_ENV);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Bench {
    fn new(label: &str) -> Self {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        let root = std::env::temp_dir().join(format!("ebv-ablauf-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::env::set_var(paths::DATA_DIR_ENV, &root);
        paths::set_active_profile(None);
        let mut bench = Self {
            root,
            app: None,
            _turn: turn,
        };
        bench.restart();
        bench
    }

    /// Ends the process as far as a test can and starts it again.
    fn restart(&mut self) {
        self.app.take();
        paths::set_active_profile(None);
        self.app = Some(Application::start().unwrap());
    }

    fn app(&self) -> &Application {
        self.app.as_ref().unwrap()
    }

    fn run(&self, command: &str, args: Value) -> Result<commands::Outcome, AppError> {
        commands::call(self.app(), command, &args)
    }

    fn ok(&self, command: &str, args: Value) -> Value {
        self.run(command, args)
            .unwrap_or_else(|error| panic!("{command}: {error}"))
            .value
    }

    fn code(&self, command: &str, args: Value) -> &'static str {
        self.run(command, args)
            .map(|outcome| panic!("{command} hätte scheitern müssen: {:?}", outcome.value))
            .unwrap_err()
            .code()
    }

    fn reloaded(&self, command: &str, args: Value) {
        let outcome = self
            .run(command, args)
            .unwrap_or_else(|error| panic!("{command}: {error}"));
        assert!(outcome.reloaded, "{command} muss „neu laden“ melden");
    }

    fn collection(&self) -> i64 {
        self.ok("workspace", json!({}))["active_collection"]
            .as_i64()
            .unwrap()
    }

    fn add(&self, name: &str) {
        let collection = self.collection();
        self.ok(
            "item_create",
            json!({"collectionId": collection, "area": "Sammlung", "fields": {"name": name}}),
        );
    }

    fn names(&self) -> Vec<String> {
        let collection = self.collection();
        self.ok(
            "item_search",
            json!({"query": {"collection_id": collection, "area": null, "text": null,
                             "filters": [], "sort": []}}),
        )["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["name"].as_str().unwrap().to_owned())
            .collect()
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn backups(&self) -> usize {
        std::fs::read_dir(self.data().join("backups"))
            .map(|entries| entries.flatten().count())
            .unwrap_or(0)
    }
}

const PASSWORD: &str = "Ein gutes Kennwort";

#[test]
fn a_fresh_start_opens_a_usable_collection() {
    let bench = Bench::new("frisch");
    bench.add("BR 01");
    assert_eq!(bench.names(), ["BR 01"]);
}

#[test]
fn a_second_start_on_the_same_folder_is_refused() {
    let bench = Bench::new("doppelt");
    let error = Application::start().unwrap_err();
    assert_eq!(error.code(), "EBV-APP-0004");
    // And the first one goes on working.
    bench.add("BR 01");
}

#[test]
fn an_unknown_command_is_an_error_and_not_an_empty_answer() {
    let bench = Bench::new("unbekannt");
    assert_eq!(bench.code("gibt_es_nicht", json!({})), "EBV-API-0004");
}

// --- The locked collection --------------------------------------------------

#[test]
fn locking_unlocking_and_removing_the_lock() {
    let mut bench = Bench::new("schloss");
    bench.add("BR 01");

    let codes = bench.ok("collection_lock", json!({"password": PASSWORD}));
    let code = codes[0].as_str().unwrap().to_owned();
    // Locked on disk, still open in the window.
    assert_eq!(
        bench.ok("collection_lock_state", json!({}))["verschlossen"],
        true
    );
    assert_eq!(bench.names(), ["BR 01"]);

    bench.restart();
    assert_eq!(bench.code("workspace", json!({})), "EBV-DB-0005");
    assert_eq!(
        bench.code("collection_unlock", json!({"password": "falsch"})),
        "EBV-DB-0005"
    );
    assert_eq!(bench.code("collection_unlock", json!({})), "EBV-DB-0005");
    bench.reloaded("collection_unlock", json!({"password": PASSWORD}));
    assert_eq!(bench.names(), ["BR 01"]);

    bench.restart();
    bench.reloaded("collection_unlock", json!({"recoveryCode": code}));
    assert_eq!(bench.names(), ["BR 01"]);

    // A wrong password must leave the open collection alone.
    assert!(bench
        .run(
            "collection_unlock_permanently",
            json!({"password": "falsch"})
        )
        .is_err());
    assert_eq!(bench.names(), ["BR 01"]);

    bench.ok(
        "collection_unlock_permanently",
        json!({"password": PASSWORD}),
    );
    bench.restart();
    assert_eq!(bench.names(), ["BR 01"]);
}

#[test]
fn locking_without_a_password_changes_nothing() {
    let bench = Bench::new("leer");
    bench.add("BR 01");
    assert!(bench
        .run("collection_lock", json!({"password": "  "}))
        .is_err());
    assert_eq!(
        bench.ok("collection_lock_state", json!({}))["verschlossen"],
        false
    );
    assert_eq!(bench.names(), ["BR 01"]);
}

/// Whoever locks their collection has the strongest interest in backups — and
/// got none until 1.5.1, because the automatic one hung on the start (#475).
#[test]
fn unlocking_triggers_the_automatic_backup() {
    let mut bench = Bench::new("sicherung");
    bench.add("BR 01");
    bench.ok("collection_lock", json!({"password": PASSWORD}));
    bench.app().wait_for_housekeeping();
    let before = bench.backups();
    bench.add("BR 44");

    bench.restart();
    bench.app().wait_for_housekeeping();
    assert_eq!(
        bench.backups(),
        before,
        "Verschlossen gibt es nichts zu tun"
    );

    bench.reloaded("collection_unlock", json!({"password": PASSWORD}));
    bench.app().wait_for_housekeeping();
    assert_eq!(bench.backups(), before + 1);
}

/// The lock must not be avoidable by restoring an older, open backup over it.
#[test]
fn a_locked_collection_cannot_be_replaced_by_a_backup() {
    let mut bench = Bench::new("umgehen");
    bench.add("BR 01");
    let backup = bench.ok("backup_create", json!({}));
    bench.ok("collection_lock", json!({"password": PASSWORD}));
    bench.restart();

    assert_eq!(
        bench.code("backup_restore", json!({"filename": backup["filename"]})),
        "EBV-DB-0005"
    );
    assert_eq!(
        bench.ok("collection_lock_state", json!({}))["verschlossen"],
        true
    );
}

// --- Restoring --------------------------------------------------------------

#[test]
fn restoring_swaps_the_collection_without_a_restart() {
    let bench = Bench::new("zurueck");
    bench.add("BR 01");
    let backup = bench.ok("backup_create", json!({}));
    bench.add("BR 44");
    assert_eq!(bench.names().len(), 2);

    bench.reloaded("backup_restore", json!({"filename": backup["filename"]}));
    assert_eq!(bench.names(), ["BR 01"]);
    bench.add("V 200");
    assert_eq!(bench.names().len(), 2);
}

#[test]
fn a_failed_restore_leaves_the_collection_open() {
    let bench = Bench::new("fehlschlag");
    bench.add("BR 01");
    for name in ["gibt-es-nicht.zip", "../eisenbahnverwaltung.db", ""] {
        assert!(bench
            .run("backup_restore", json!({"filename": name}))
            .is_err());
        assert_eq!(bench.names(), ["BR 01"], "nach „{name}“");
    }
}

#[test]
fn a_damaged_collection_can_still_be_rescued() {
    let mut bench = Bench::new("rettung");
    bench.add("BR 01");
    let backup = bench.ok("backup_create", json!({}));
    bench.app.take();
    let file = bench.data().join("eisenbahnverwaltung.db");
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(bench.data().join(format!("eisenbahnverwaltung.db{suffix}")));
    }
    let mut bytes = std::fs::read(&file).unwrap();
    for byte in bytes.iter_mut().skip(100) {
        *byte = 0xAB;
    }
    std::fs::write(&file, bytes).unwrap();
    bench.restart();
    assert!(bench.run("workspace", json!({})).is_err());

    // Everything one reaches for now has to work without a collection.
    assert!(!bench
        .ok("backup_list", json!({}))
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        bench.ok("backup_inspect", json!({"filename": backup["filename"]}))["items"],
        1
    );
    let bundle = bench.ok("export_diagnostics", json!({}));
    assert!(std::path::Path::new(bundle.as_str().unwrap()).exists());

    bench.reloaded("backup_restore", json!({"filename": backup["filename"]}));
    assert_eq!(bench.names(), ["BR 01"]);
}

/// A rescue that fails must not take the next one away: until 1.5.2 only a
/// restart brought the way back (#593).
#[test]
fn after_a_failed_rescue_the_next_one_works() {
    let mut bench = Bench::new("zweite-rettung");
    bench.add("BR 01");
    let backup = bench.ok("backup_create", json!({}));
    bench.app.take();
    std::fs::write(
        bench.data().join("eisenbahnverwaltung.db"),
        b"das ist keine Sammlung, nur Text",
    )
    .unwrap();
    bench.restart();
    let reason = bench.code("workspace", json!({}));

    assert!(bench
        .run("backup_restore", json!({"filename": "gibt-es-nicht.zip"}))
        .is_err());
    assert_eq!(bench.code("workspace", json!({})), reason);

    bench.reloaded("backup_restore", json!({"filename": backup["filename"]}));
    assert_eq!(bench.names(), ["BR 01"]);
}

/// Whoever mistypes the password of a backup keeps working — also with a
/// locked collection, which used to close and ask for its own password.
#[test]
fn a_mistyped_backup_password_leaves_a_locked_collection_open() {
    let bench = Bench::new("vertippt");
    bench.add("BR 01");
    bench.ok("collection_lock", json!({"password": PASSWORD}));
    let backup = bench.ok("backup_create", json!({"password": "Tresor"}));
    let before = bench.backups();

    for _ in 0..2 {
        assert_eq!(
            bench.code(
                "backup_restore",
                json!({"filename": backup["filename"], "password": "tresor"})
            ),
            "EBV-BACK-0007"
        );
        assert_eq!(bench.names(), ["BR 01"]);
    }
    assert_eq!(bench.backups(), before, "Es gab nichts zu sichern");
}

/// The old backups stay locked with the key ring of their time.
#[test]
fn a_backup_from_under_the_lock_opens_after_the_lock_is_gone() {
    let mut bench = Bench::new("schluessel");
    bench.add("BR 01");
    bench.ok("collection_lock", json!({"password": PASSWORD}));
    let backup = bench.ok("backup_create", json!({}));
    bench.ok(
        "collection_unlock_permanently",
        json!({"password": PASSWORD}),
    );
    assert_eq!(
        bench.ok("collection_lock_state", json!({}))["hatAusweg"],
        false
    );

    bench.reloaded("backup_restore", json!({"filename": backup["filename"]}));
    assert_eq!(bench.code("workspace", json!({})), "EBV-DB-0005");
    bench.reloaded("collection_unlock", json!({"password": PASSWORD}));
    assert_eq!(bench.names(), ["BR 01"]);
    bench.restart();

    // Kept beside the collection, for backups that do not carry their own.
    let kept = std::fs::read_dir(bench.data())
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("eisenbahnverwaltung.schluessel-")
        })
        .count();
    assert_eq!(kept, 1);
}

/// The process ended in the middle of a restore. The next start must bring the
/// records back, not an empty collection.
#[test]
fn a_restore_cut_short_does_not_start_with_an_empty_collection() {
    let mut bench = Bench::new("abbruch");
    bench.add("BR 01");
    bench.app().wait_for_housekeeping();
    bench.app.take();
    let file = bench.data().join("eisenbahnverwaltung.db");
    std::fs::rename(&file, bench.data().join(".eisenbahnverwaltung.db-alt")).unwrap();

    bench.restart();
    assert_eq!(bench.names(), ["BR 01"]);
}

#[test]
fn backup_names_cannot_leave_the_folder() {
    let bench = Bench::new("pfad");
    let outside = json!({"filename": "../eisenbahnverwaltung.db", "target": "/dev/null"});
    for command in ["backup_inspect", "backup_copy_to", "backup_restore"] {
        assert_eq!(
            bench.code(command, outside.clone()),
            "EBV-IO-0003",
            "{command}"
        );
    }
}

// --- Profiles ---------------------------------------------------------------

#[test]
fn switching_profiles_swaps_the_collection_without_a_restart() {
    let mut bench = Bench::new("profile");
    bench.add("Aus der Wurzel");
    let slug = bench.ok("profile_create", json!({"name": "Werkstatt"}))["slug"].clone();

    bench.reloaded("profile_open", json!({"slug": slug}));
    assert_eq!(bench.names(), Vec::<String>::new());
    assert_eq!(bench.ok("profile_state", json!({}))["active"], slug);
    bench.add("Aus der Werkstatt");

    // Remembered for the next start.
    bench.restart();
    assert_eq!(bench.names(), ["Aus der Werkstatt"]);

    bench.reloaded("profile_leave", json!({}));
    assert_eq!(bench.names(), ["Aus der Wurzel"]);

    assert!(bench
        .run("profile_open", json!({"slug": "gibt-es-nicht"}))
        .is_err());
    assert_eq!(bench.names(), ["Aus der Wurzel"]);
}

#[test]
fn a_protected_profile_opens_only_with_a_code() {
    let mut bench = Bench::new("faktor");
    bench.add("Aus der Wurzel");
    let slug = bench.ok("profile_create", json!({"name": "Geheim"}))["slug"].clone();
    bench.reloaded("profile_open", json!({"slug": slug}));
    bench.add("Geschützt");
    let secret = bench.ok("profile_mfa_prepare", json!({"slug": slug}))["base32"].clone();
    let code = mfa::Totp::aus_base32(secret.as_str().unwrap())
        .unwrap()
        .code_zum_zeitpunkt(mfa::jetzt());
    let recovery = bench.ok(
        "profile_mfa_enable",
        json!({"slug": slug, "secret": secret, "code": code}),
    );

    bench.restart();
    assert_eq!(bench.code("workspace", json!({})), "EBV-PROF-0004");
    assert_eq!(
        bench.code("profile_open", json!({"slug": slug})),
        "EBV-PROF-0004"
    );
    bench.reloaded("profile_leave", json!({}));

    // A wrong code must not take the open collection away.
    assert!(bench
        .run("profile_unlock", json!({"slug": slug, "code": "000000x"}))
        .is_err());
    assert_eq!(bench.names(), ["Aus der Wurzel"]);

    bench.reloaded("profile_unlock", json!({"slug": slug, "code": recovery[0]}));
    assert_eq!(bench.names(), ["Geschützt"]);
}

/// A profile may hold a locked collection. Opening it is not a failure: the
/// window has to come back asking for the password.
#[test]
fn a_profile_with_a_locked_collection_asks_for_the_password() {
    let bench = Bench::new("beides");
    let slug = bench.ok("profile_create", json!({"name": "Tresor"}))["slug"].clone();
    bench.reloaded("profile_open", json!({"slug": slug}));
    bench.add("Verschlossen");
    bench.ok("collection_lock", json!({"password": PASSWORD}));
    bench.reloaded("profile_leave", json!({}));

    bench.reloaded("profile_open", json!({"slug": slug}));
    assert_eq!(bench.code("workspace", json!({})), "EBV-DB-0005");
    bench.reloaded("collection_unlock", json!({"password": PASSWORD}));
    assert_eq!(bench.names(), ["Verschlossen"]);
}

// --- Many callers at once ---------------------------------------------------

/// The window loads in the background while the user switches. Whatever comes
/// back must belong to one collection or be an error — never a mixture.
#[test]
fn switching_under_load_never_mixes_two_collections() {
    let bench = Bench::new("last");
    bench.add("Wurzel");
    let slug = bench.ok("profile_create", json!({"name": "Zwei"}))["slug"].clone();
    bench.reloaded("profile_open", json!({"slug": slug}));
    bench.add("Zwei");

    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..40 {
                    let names = bench.names();
                    assert_eq!(names.len(), 1, "{names:?}");
                }
            });
        }
        for _ in 0..5 {
            bench.reloaded("profile_leave", json!({}));
            bench.reloaded("profile_open", json!({"slug": slug}));
        }
    });
}
