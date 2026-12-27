//! The only place where memory crosses the C boundary.
//!
//! Three functions, JSON in and out. No panic may leave this module: unwinding
//! into Swift is undefined behaviour, and a crash would take unsaved input
//! with it. A caught panic becomes an ordinary user error instead.
#![allow(unsafe_code)]

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use eisenbahn_core::error::{catalog, AppError};
use serde_json::Value;

use crate::{commands, Application};

static APPLICATION: OnceLock<Application> = OnceLock::new();

const OK: i32 = 0;
const FAILED: i32 = 1;
const RELOADED: i32 = 2;

/// Mirrors `EbvReply` in `include/eisenbahn.h`.
#[repr(C)]
#[derive(Debug)]
pub struct Reply {
    data: *mut u8,
    length: usize,
    status: i32,
}

impl Reply {
    fn new(bytes: Vec<u8>, status: i32) -> Self {
        let boxed = bytes.into_boxed_slice();
        let length = boxed.len();
        Self {
            data: Box::into_raw(boxed).cast::<u8>(),
            length,
            status,
        }
    }

    fn of(result: Result<commands::Outcome, AppError>) -> Self {
        match result.and_then(|outcome| {
            serde_json::to_vec(&outcome.value)
                .map(|bytes| (bytes, outcome.reloaded))
                .map_err(|_| AppError::new(&catalog::APP_UNEXPECTED).with_detail("bridge_encode"))
        }) {
            Ok((bytes, reloaded)) => Self::new(bytes, if reloaded { RELOADED } else { OK }),
            Err(error) => {
                // Logged once, at the boundary: code and technical label go to
                // the log, the explanation stays with the user (Z-6).
                tracing::warn!(error = %error, "Befehl fehlgeschlagen");
                Self::new(
                    serde_json::to_vec(&error.to_user_error()).unwrap_or_default(),
                    FAILED,
                )
            }
        }
    }
}

fn guarded(work: impl FnOnce() -> Result<commands::Outcome, AppError>) -> Reply {
    Reply::of(catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err(AppError::new(&catalog::APP_UNEXPECTED).with_detail("bridge_panic"))
    }))
}

/// # Safety
/// `data` must be null or point to `length` readable bytes.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if data.is_null() || length == 0 {
        return &[];
    }
    // SAFETY: guaranteed by the caller, see above.
    unsafe { std::slice::from_raw_parts(data, length) }
}

#[no_mangle]
pub extern "C" fn ebv_start() -> Reply {
    guarded(|| {
        if APPLICATION.get().is_none() {
            crate::logging::init();
            let application = Application::start()?;
            // Losing this race means somebody else started it — fine as well.
            let _ = APPLICATION.set(application);
        }
        Ok(commands::Outcome::value(Value::Null))
    })
}

/// # Safety
/// Both pointers must be null or valid for their given length for the duration
/// of the call. Nothing is kept after it returns.
#[no_mangle]
pub unsafe extern "C" fn ebv_call(
    command: *const u8,
    command_length: usize,
    arguments: *const u8,
    arguments_length: usize,
) -> Reply {
    // SAFETY: passed through from the caller's guarantee.
    let (command, arguments) = unsafe {
        (
            bytes(command, command_length),
            bytes(arguments, arguments_length),
        )
    };
    guarded(|| {
        let malformed =
            |detail: &'static str| AppError::new(&catalog::APP_UNEXPECTED).with_detail(detail);
        let application = APPLICATION
            .get()
            .ok_or_else(|| malformed("bridge_not_started"))?;
        let name = std::str::from_utf8(command).map_err(|_| malformed("bridge_command_utf8"))?;
        let arguments = if arguments.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(arguments).map_err(|_| malformed("bridge_arguments_json"))?
        };
        commands::call(application, name, &arguments)
    })
}

/// # Safety
/// `reply` must come from `ebv_start` or `ebv_call` and be freed only once.
#[no_mangle]
pub unsafe extern "C" fn ebv_free(reply: Reply) {
    if reply.data.is_null() {
        return;
    }
    // SAFETY: `data` and `length` describe the boxed slice from `Reply::new`.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(reply.data, reply.length)) });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(reply: &Reply) -> String {
        // SAFETY: the reply was just created and not freed yet.
        String::from_utf8(unsafe { bytes(reply.data, reply.length) }.to_vec()).unwrap()
    }

    #[test]
    fn a_panic_becomes_a_user_error_instead_of_unwinding_into_swift() {
        let reply = guarded(|| panic!("absichtlich"));
        assert_eq!(reply.status, FAILED);
        assert!(text(&reply).contains("EBV-APP-0002"));
        unsafe { ebv_free(reply) };
    }

    #[test]
    fn an_empty_result_survives_the_round_trip() {
        let reply = Reply::new(Vec::new(), OK);
        assert_eq!(reply.length, 0);
        unsafe { ebv_free(reply) };
    }

    #[test]
    fn a_replaced_collection_is_announced() {
        let reply = guarded(|| Ok(commands::Outcome::reloaded()));
        assert_eq!(reply.status, RELOADED);
        assert_eq!(text(&reply), "null");
        unsafe { ebv_free(reply) };
    }
}
