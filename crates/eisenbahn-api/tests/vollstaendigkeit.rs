//! The list of names and what is really answered must agree.
//!
//! `BEFEHLE` decides what the local interface lets through. A name in it that
//! nobody answers is a promise without anything behind it; an arm that is not
//! in it can never be called from outside and nobody notices.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use eisenbahn_api::BEFEHLE;

/// Answered by the bridge, because they replace the open collection.
///
/// They stay in `BEFEHLE` so the interface can say "never over the wire"
/// instead of "unknown" — and `server::NIE` has to list every one of them.
const REPLACES_THE_COLLECTION: &[&str] = &[
    "backup_restore",
    "profile_leave",
    "profile_open",
    "profile_unlock",
];

/// They manage the interface or the lock itself. The key must not fit through
/// the door it opens, so the dispatcher does not even know them.
const ONLY_IN_THE_WINDOW: &[&str] = &[
    "api_state",
    "api_enable",
    "api_disable",
    "api_new_key",
    "api_set_scope",
    "api_set_port",
    "api_commands",
    "app_ready",
    "collection_lock_state",
    "collection_unlock",
    "collection_lock",
    "collection_unlock_permanently",
];

fn answered() -> BTreeSet<String> {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
        .expect("die Verteilung muss lesbar sein");
    let (_, body) = source
        .split_once("pub fn dispatch(")
        .expect("dispatch muss es geben");

    body.lines()
        // Arms of the outer match only; inner ones are indented further.
        .filter_map(|line| line.strip_prefix("        \""))
        .filter_map(|rest| rest.split_once('"'))
        .filter(|(_, after)| after.trim_start().starts_with("=>"))
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[test]
fn every_listed_command_is_answered_and_every_answer_is_listed() {
    let listed: BTreeSet<String> = BEFEHLE
        .iter()
        .filter(|name| !REPLACES_THE_COLLECTION.contains(name))
        .map(|name| (*name).to_owned())
        .collect();
    let answered = answered();
    assert!(
        answered.len() > 100,
        "Der Auszug greift ins Leere: {answered:?}"
    );

    assert_eq!(
        listed.difference(&answered).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "Diese Befehle stehen in der Liste, aber niemand beantwortet sie"
    );
    assert_eq!(
        answered.difference(&listed).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "Diese Befehle werden beantwortet, stehen aber nicht in der Liste"
    );
}

#[test]
fn what_replaces_the_collection_never_goes_over_the_wire() {
    for name in REPLACES_THE_COLLECTION {
        assert!(
            eisenbahn_api::server::NIE.contains(name),
            "„{name}“ tauscht die offene Sammlung aus und muss in NIE stehen"
        );
    }
}

#[test]
fn the_interface_does_not_manage_itself() {
    for name in ONLY_IN_THE_WINDOW {
        assert!(
            !BEFEHLE.contains(name) && !answered().contains(*name),
            "„{name}“ darf nicht über die Schnittstelle gehen: Ein Programm mit \
             Lesekennwort verschaffte sich damit Schreibrecht."
        );
    }
}
