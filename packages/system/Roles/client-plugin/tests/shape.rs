//! THE REGISTRY'S UI EVENTS ARE THE BYTES THEY WERE, and the plugin reads
//! them to the fields the service packed.
//!
//! The enum `RolesUi` is declared in `roles-core`; the service names it
//! `roles::RolesUi` and emits by it. The plugin has no chain crate in it
//! and reads an event's data by records of its own (`src/events.rs`).
//!
//! The bytes below were written by the service's type BEFORE the
//! declaration was moved out of the service's crate (2026-12-18, at
//! 3caffdd8b4): a `Set` and a `Removed` packed by the service's type today
//! are those bytes, and the plugin's reader of a subscriber's body gives
//! back the same fields. Move, add, remove or retype a member in
//! `roles-core` or in the plugin's records, or change an event's number in
//! either, and this fails: deployed plugins know an event by its number
//! and its record.

mod common;

use common::{account, body};
use psibase::UiEvents;
use roles_client_plugin::events::{self, event, Event, Removed, Set};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `Set { alice, larimerllc, auth-multi, slot 3, level 2, owned }`.
const SET: &str = "1b00b82a1b83aedf04004f49376936cb0900bb52027b44fd04030201";
/// `Removed { alice, larimerllc, auth-delg }`.
const REMOVED: &str = "1800b82a1b83aedf04004f49376936cb090066f2f47944fd04";

#[test]
fn the_services_events_are_the_bytes_they_were_and_the_plugin_reads_the_same_fields() {
    let registry = account("roles").value;

    let set = roles::RolesUi::Set {
        user: account("alice"),
        account: account("larimerllc"),
        authService: account("auth-multi"),
        slot: 3,
        level: 2,
        owned: true,
    };
    // Its number and its bytes, as they were; the plugin knows it by that number.
    assert_eq!((set.ui_event_bit(), roles::RolesUi::MASK), (0, 0b11));
    assert_eq!(events::SET, set.ui_event_bit());
    assert_eq!(hex(&set.clone().into_data()), SET);
    assert_eq!(
        event(&body("roles", set), registry),
        Some(Event::Set(Set {
            user: account("alice").value,
            account: account("larimerllc").value,
            auth_service: account("auth-multi").value,
            slot: 3,
            level: 2,
            owned: true,
        }))
    );

    let removed = roles::RolesUi::Removed {
        user: account("alice"),
        account: account("larimerllc"),
        authService: account("auth-delg"),
    };
    assert_eq!(removed.ui_event_bit(), 1);
    assert_eq!(events::REMOVED, removed.ui_event_bit());
    assert_eq!(hex(&removed.clone().into_data()), REMOVED);
    assert_eq!(
        event(&body("roles", removed.clone()), registry),
        Some(Event::Removed(Removed {
            user: account("alice").value,
            account: account("larimerllc").value,
            auth_service: account("auth-delg").value,
        }))
    );

    // What another service emits is not the registry's, whatever it looks like.
    assert_eq!(event(&body("tokens", removed), registry), None);
    // An account's number is the chain's, a sub-account's too; no name, no number.
    for name in ["alice", "roles", "roles+1", "auth-multi"] {
        assert_eq!(events::account(name), Some(account(name).value));
    }
    // (`roles+0` and `roles+01` have a number, and it is not their name's.)
    for name in [
        "",
        "Alice",
        "a--b",
        "roles+",
        "roles+256",
        "roles+0",
        "roles+01",
        "abcdefghijklmnopqrstuvwxyz",
    ] {
        assert_eq!(events::account(name), None, "{name:?}");
    }
}
