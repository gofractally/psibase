//! THE REGISTRY'S UI EVENTS ARE THEIR NUMBERS AND THESE BYTES, and the
//! plugin reads them to the fields the service packed.
//!
//! The enum `RolesUi` is declared once, in `roles-core`; the service names
//! it `roles::RolesUi` and emits by it, and the plugin decodes a
//! subscriber's body by it (`picture::event`).
//!
//! The bytes below are the ones the registry's own suite holds the
//! service's type to (packages/system/Roles/service/src/tests.rs,
//! `an_event_is_its_number_and_these_bytes`), where they were written
//! while the declaration was still in the service's crate: a `Set` and a
//! `Removed` packed by the service's type are those bytes, and the
//! plugin's reader of a subscriber's body gives back the same case with
//! the same fields. Move, add, remove or retype a member in `roles-core`,
//! change an event's number there, or have the plugin take one event's
//! number for another's, and this fails: deployed plugins know an event by
//! its number and its record.

mod common;

use common::{account, body};
use psibase::UiEvents;
use roles_client_plugin::picture::{self, event};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `Set { alice, larimerllc, auth-multi, level 2, owned }`.
const SET: &str = "1a00b82a1b83aedf04004f49376936cb0900bb52027b44fd040201";
/// `Removed { alice, larimerllc, auth-delg }`.
const REMOVED: &str = "1800b82a1b83aedf04004f49376936cb090066f2f47944fd04";

#[test]
fn the_services_events_are_these_bytes_and_the_plugin_reads_the_same_fields() {
    let registry = account("roles").value;

    let set = roles::RolesUi::Set {
        user: account("alice"),
        account: account("larimerllc"),
        authService: account("auth-multi"),
        level: 2,
        owned: true,
    };
    // Its number and its bytes, as the registry's own suite holds them.
    assert_eq!((set.ui_event_bit(), roles::RolesUi::MASK), (0, 0b11));
    assert_eq!(hex(&set.clone().into_data()), SET);
    // The plugin reads the body a subscriber is sent to the same case and fields.
    match event(&body("roles", set), registry) {
        Some(roles_core::RolesUi::Set {
            user,
            account,
            authService,
            level,
            owned,
        }) => assert_eq!(
            (
                user.to_string().as_str(),
                account.to_string().as_str(),
                authService.to_string().as_str(),
                level,
                owned
            ),
            ("alice", "larimerllc", "auth-multi", 2, true)
        ),
        other => panic!("not read as a Set: {other:?}"),
    }

    let removed = roles::RolesUi::Removed {
        user: account("alice"),
        account: account("larimerllc"),
        authService: account("auth-delg"),
    };
    assert_eq!(removed.ui_event_bit(), 1);
    assert_eq!(hex(&removed.clone().into_data()), REMOVED);
    match event(&body("roles", removed.clone()), registry) {
        Some(roles_core::RolesUi::Removed {
            user,
            account,
            authService,
        }) => assert_eq!(
            (
                user.to_string().as_str(),
                account.to_string().as_str(),
                authService.to_string().as_str()
            ),
            ("alice", "larimerllc", "auth-delg")
        ),
        other => panic!("not read as a Removed: {other:?}"),
    }

    // What another service emits is not the registry's, whatever it looks like.
    assert_eq!(event(&body("tokens", removed), registry), None);
}

#[test]
fn only_a_name_as_the_chain_writes_one_is_an_account() {
    // A sub-account's name is one.
    for name in ["alice", "roles", "roles+1", "auth-multi"] {
        assert_eq!(picture::account(name), Some(account(name)));
    }
    // (`roles+0` and `roles+01` have a number, and it is not their name's.)
    for name in [
        "",
        "+1",
        "Alice",
        "a--b",
        "roles+",
        "roles+256",
        "roles+0",
        "roles+01",
        "abcdefghijklmnopqrstuvwxyz",
    ] {
        assert_eq!(picture::account(name), None, "{name:?}");
    }
}
