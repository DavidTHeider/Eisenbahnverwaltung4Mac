//! The commands that need the state of the running application.
//!
//! Everything else goes straight to `eisenbahn_api::dispatch`, the same way the
//! local interface takes.

use std::sync::Arc;

use eisenbahn_api::server::{Umfang, Zugang};
use eisenbahn_api::{arg, dispatch, without_collection};
use eisenbahn_core::db::{Database, Schluessel};
use eisenbahn_core::error::{catalog, ist_rettungsfall, AppError};
use eisenbahn_core::paths;
use eisenbahn_core::services::backup::{Ausgang, BackupKind, BackupService, RestoreService};
use eisenbahn_core::services::profile::ProfileService;
use eisenbahn_core::services::schluesselbund::{self, Schluesselbund};
use serde_json::{json, Value};

use crate::{closed, Application, Collection};

/// What a command returns to the window.
#[derive(Debug)]
pub struct Outcome {
    pub value: Value,
    /// The open collection was replaced. Everything on screen is stale.
    pub reloaded: bool,
}

impl Outcome {
    #[must_use]
    pub fn value(value: Value) -> Self {
        Self {
            value,
            reloaded: false,
        }
    }

    #[must_use]
    pub fn reloaded() -> Self {
        Self {
            value: Value::Null,
            reloaded: true,
        }
    }
}

type Answer = Result<Outcome, AppError>;

/// The commands that replace the open collection. They run alone.
const EXCLUSIVE: &[&str] = &[
    "backup_restore",
    "collection_lock",
    "collection_unlock",
    "collection_unlock_permanently",
    "profile_leave",
    "profile_open",
    "profile_unlock",
];

/// Runs one command from the window.
pub fn call(app: &Application, command: &str, args: &Value) -> Answer {
    if EXCLUSIVE.contains(&command) {
        let _alone = app.gate.write().unwrap_or_else(|p| p.into_inner());
        return exclusive(app, command, args);
    }

    let _shared = app.gate.read().unwrap_or_else(|p| p.into_inner());
    if let Some(value) = own(app, command, args)? {
        return Ok(Outcome::value(value));
    }
    if let Some(value) = without_collection(&paths::data_dir()?, command, args)? {
        return Ok(Outcome::value(value));
    }
    dispatch(&app.collection()?.context(), command, args).map(Outcome::value)
}

fn exclusive(app: &Application, command: &str, args: &Value) -> Answer {
    match command {
        "backup_restore" => restore(app, args),
        "collection_lock" => lock(app, args),
        "collection_unlock" => unlock(app, args),
        "collection_unlock_permanently" => remove_lock(app, args),
        "profile_open" => profile_open(app, args),
        "profile_leave" => {
            ProfileService::forget()?;
            switch(app);
            Ok(Outcome::reloaded())
        }
        "profile_unlock" => profile_unlock(app, args),
        _ => Err(AppError::new(&catalog::API_UNKNOWN_COMMAND).with_detail("exclusive_unknown")),
    }
}

/// Commands about the application itself. `None`: not one of them.
fn own(app: &Application, command: &str, args: &Value) -> Result<Option<Value>, AppError> {
    Ok(Some(match command {
        // The first screen is drawn. Returns the milliseconds, once.
        "app_ready" => json!(app
            .clock
            .report()
            .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))),
        // Before quitting: a backup that is still being written gets finished.
        "app_quit" => {
            app.wait_for_housekeeping();
            Value::Null
        }
        "collection_lock_state" => {
            let file = paths::database_file()?;
            json!({
                "verschlossen": Database::ist_verschluesselt(&file),
                "hatAusweg": Schluesselbund::vorhanden(&file),
            })
        }
        "api_state" => Zugang::laden(&paths::root_dir()?).ohne_kennwort(),
        "api_commands" => {
            let (reading, writing) = eisenbahn_api::server::eingeordnete_befehle();
            json!({ "lesend": reading, "schreibend": writing })
        }
        "api_enable" => api_enable(app, args)?,
        "api_disable" => api_change(app, |access| {
            // The password goes with it: switching on again must not bring an
            // old one back to life.
            access.eingeschaltet = false;
            access.token = String::new();
            Ok(())
        })?,
        "api_new_key" => api_new_key(app)?,
        "api_set_scope" => {
            let scope = scope(args);
            api_change(app, |access| {
                access.umfang = scope;
                Ok(())
            })?
        }
        "api_set_port" => {
            let port = arg(args, "port")
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                // Below 1024 a port needs administrator rights.
                .filter(|port| *port >= 1024)
                .ok_or_else(|| {
                    AppError::new(&catalog::API_PORT_BUSY).with_detail("api_port_unusable")
                })?;
            api_change(app, |access| {
                access.port = port;
                Ok(())
            })?
        }
        _ => return Ok(None),
    }))
}

/// A string argument, `None` when missing or blank.
fn text<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    arg(args, name)
        .as_str()
        .filter(|value| !value.trim().is_empty())
}

// --- The locked collection (#400) -------------------------------------------

fn unlock(app: &Application, args: &Value) -> Answer {
    let file = paths::database_file()?;
    let dir = paths::data_dir()?;
    // Before opening, see `open_active`.
    let modified = BackupService::new(&dir).database_modified();

    let db = match (text(args, "password"), text(args, "recoveryCode")) {
        (Some(password), _) => Database::mit_kennwort(&file, password)?,
        (None, Some(code)) => Database::mit_wiederherstellungscode(&file, code)?,
        (None, None) => return Err(closed("unlock_without_input")),
    };
    let db = Arc::new(db);
    app.install(Collection { db, dir }, modified);
    Ok(Outcome::reloaded())
}

fn lock(app: &Application, args: &Value) -> Answer {
    let password = text(args, "password").ok_or_else(|| {
        AppError::new(&catalog::BACKUP_PASSWORD_EMPTY).with_detail("lock_without_password")
    })?;
    let file = paths::database_file()?;

    // A backup first: whatever goes wrong here concerns the whole collection.
    let open = app.collection()?;
    app.wait_for_housekeeping();
    BackupService::new(&open.dir).create(&open.db, BackupKind::Automatic)?;

    let codes = converting(app, open, || {
        Database::umstellen_mit_ausweg(
            &file,
            &Schluessel::Offen,
            &Schluessel::Kennwort(password.to_owned()),
        )
    })?;

    // And open again right away — the user wants to go on working. Whatever goes
    // wrong here, the codes are handed out: they exist nowhere else, and the
    // collection is locked with them already.
    if let Err(error) = unlock(app, &json!({ "password": password })) {
        tracing::error!(error = %error, "Sammlung nach dem Verschließen nicht wieder offen");
        app.open_collection();
    }
    Ok(Outcome::value(json!(codes)))
}

fn remove_lock(app: &Application, args: &Value) -> Answer {
    let file = paths::database_file()?;
    // Checked while the collection is still open: a typo must cost nothing.
    let key =
        Schluesselbund::laden(&file)?.mit_kennwort(text(args, "password").unwrap_or_default())?;

    let open = app.collection()?;
    app.wait_for_housekeeping();
    // Every backup made until now is locked with this key ring.
    Schluesselbund::aufheben(&file)?;
    converting(app, open, || {
        Database::umstellen(&file, &Schluessel::Roh(key), &Schluessel::Offen)
    })?;
    // The key ring belongs to a collection that no longer exists in that form.
    let _ = std::fs::remove_file(file.with_file_name(schluesselbund::ABLAGE));

    app.open_collection();
    app.collection()?;
    Ok(Outcome::value(Value::Null))
}

/// Closes the collection, converts the file and leaves the window with
/// something usable even if that fails: the conversion is all or nothing, so
/// after a failure the file is what it was before.
fn converting<T>(
    app: &Application,
    open: Collection,
    convert: impl FnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    app.fill(Err(closed("db_locked_during_convert")));
    open.db.close();
    drop(open);
    convert().inspect_err(|_| app.open_collection())
}

// --- Restoring --------------------------------------------------------------

fn restore(app: &Application, args: &Value) -> Answer {
    let filename = arg(args, "filename").as_str().unwrap_or_default();
    let password = text(args, "password");
    let dir = paths::data_dir()?;
    let service = RestoreService::new(&dir);
    app.wait_for_housekeeping();

    let open = app.collection();
    let was_open = open.is_ok();
    let result = match open {
        Ok(open) => service.zurueckspielen_mit(&open.db, filename, password),
        // Without an open collection only when it is broken. A locked one is
        // fine, and replacing it would be a way around the lock (#477).
        Err(reason) if ist_rettungsfall(reason.code()) => {
            service.zurueckspielen_ohne_sammlung(filename, password)
        }
        Err(reason) => return Err(reason),
    };

    match result {
        Ausgang::Wiederhergestellt => {
            app.open_collection();
            Ok(Outcome::reloaded())
        }
        Ausgang::Unveraendert { grund } => Err(grund),
        Ausgang::AlterBestandWiederGeoeffnet { grund, db } => {
            app.reinstall(*db, dir);
            Err(grund)
        }
        Ausgang::Geschlossen { grund } => {
            // Looked at again rather than remembered as "restart needed": the
            // reason decides whether another backup may be tried (#593).
            app.open_collection();
            if !was_open || app.collection().is_ok() {
                return Err(grund);
            }
            tracing::error!(error = %grund, "Sammlung nach Fehlschlag nicht wieder offen");
            Err(AppError::new(&catalog::BACKUP_RESTART_NEEDED).with_detail("restore_reopen_failed"))
        }
    }
}

// --- Profiles (#361, #362) --------------------------------------------------

fn profile_open(app: &Application, args: &Value) -> Answer {
    let slug = arg(args, "slug").as_str().unwrap_or_default();
    if ProfileService::verlangt_mfa(slug)? {
        return Err(AppError::new(&catalog::PROFILE_LOCKED).with_detail("profile_open_locked"));
    }
    // Everything that can fail happens before the open collection is let go.
    ProfileService::remember(slug)?;
    switch(app);
    tracing::info!("Profil gewechselt");
    Ok(Outcome::reloaded())
}

fn profile_unlock(app: &Application, args: &Value) -> Answer {
    let slug = arg(args, "slug").as_str().unwrap_or_default();
    // Checked here once more, whatever the window asked before: a service that
    // relies on somebody having checked is not a lock.
    ProfileService::mfa_pruefen(slug, arg(args, "code").as_str().unwrap_or_default())?;
    ProfileService::remember(slug)?;

    app.fill(Err(closed("profile_switching")));
    ProfileService::open(slug)?;
    app.open_collection();
    tracing::info!("Profil aufgeschlossen");
    Ok(Outcome::reloaded())
}

/// Lets go of the open collection and opens the remembered one.
///
/// A backup of the old one may still be running. It keeps its own handle and
/// its own folder and ends undisturbed.
fn switch(app: &Application) {
    app.fill(Err(closed("profile_switching")));
    app.open_remembered_profile();
}

// --- The local interface (#375) ---------------------------------------------

fn scope(args: &Value) -> Umfang {
    // Anything unknown means the smaller right.
    match arg(args, "scope").as_str() {
        Some("schreiben") => Umfang::LesenUndSchreiben,
        _ => Umfang::NurLesen,
    }
}

/// Changes the settings, applies them and stores them — in that order, so a
/// port in use does not end up in the file.
fn api_change(
    app: &Application,
    change: impl FnOnce(&mut Zugang) -> Result<(), AppError>,
) -> Result<Value, AppError> {
    let root = paths::root_dir()?;
    let before = Zugang::laden(&root);
    let mut access = before.clone();
    change(&mut access)?;
    if access.eingeschaltet || before.eingeschaltet {
        if let Err(error) = app.set_interface(&access) {
            // The old one was working. Bring it back rather than leaving the
            // switch at "on" with nobody listening.
            if before.eingeschaltet {
                let _ = app.set_interface(&before);
            }
            return Err(error);
        }
    }
    access.sichern(&root)?;
    Ok(access.ohne_kennwort())
}

/// The password is returned here and nowhere else.
fn with_password(state: Value, password: String) -> Value {
    json!({ "zustand": state, "kennwort": password })
}

fn api_enable(app: &Application, args: &Value) -> Result<Value, AppError> {
    let scope = scope(args);
    let mut password = String::new();
    let state = api_change(app, |access| {
        let port = access.port;
        *access = Zugang::einschalten()?;
        access.port = port;
        access.umfang = scope;
        password.clone_from(&access.token);
        Ok(())
    })?;
    Ok(with_password(state, password))
}

fn api_new_key(app: &Application) -> Result<Value, AppError> {
    let mut password = String::new();
    let state = api_change(app, |access| {
        if !access.eingeschaltet {
            return Err(AppError::new(&catalog::API_UNAUTHORISED).with_detail("api_not_enabled"));
        }
        access.neues_kennwort()?;
        password.clone_from(&access.token);
        Ok(())
    })?;
    Ok(with_password(state, password))
}
