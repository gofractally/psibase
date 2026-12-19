//! THE DIRECTORY'S UI EVENT IS THE BYTES STATED HERE, and the plugin
//! reads them to the members the service packed.
//!
//! The enum `KeyRootsUi` is declared once, in `key-roots-core`; the
//! service names it `key_roots::KeyRootsUi` and emits by it, and the
//! plugin decodes a subscriber's body by it (`picture::event`).
//!
//! The bytes below are what the service's type packs (written when the
//! event was added, 2026-12-18). Move, add, remove or retype a member in
//! `key-roots-core`, change the event's number there, or have the plugin
//! read another service's event as the directory's, and this fails:
//! deployed plugins know an event by its number and its record.
//!
//! THE TWO ACCOUNTS' NUMBERS FOLLOW LONG NAMES (2026-12-19): the record is
//! as it was (its length, the two accounts, the kind, on or off); `alice`
//! is 0x09178f0000000000 and `chat` 0x4dade00000000000 in the coding of
//! account names that head has since train/10, taken from
//! `doc/consensus/vectors/account-names.json` (alice) and from the Python
//! coder `programs/psinode/tests/name.py` (both), not from the coder this
//! test runs. Before, the bytes held the two numbers of the older coding.

mod common;

use common::{account, body, hex};
use key_roots_client_plugin::picture::event;
use psibase::UiEvents;

/// `KeyPublished { alice, chat, kind 2, on }`.
const PUBLISHED: &str = "1200000000008f17090000000000e0ad4d0201";
/// `KeyPublished { alice, chat, kind 1, off }`.
const REMOVED: &str = "1200000000008f17090000000000e0ad4d0100";

#[test]
fn the_services_event_is_the_bytes_stated_and_the_plugin_reads_the_same_members() {
    let directory = account("key-roots").value;
    for (kind, on, bytes) in [(2u8, true, PUBLISHED), (1u8, false, REMOVED)] {
        let said = key_roots::KeyRootsUi::KeyPublished {
            account: account("alice"),
            app: account("chat"),
            kind,
            on,
        };
        // Its number, the service's whole set, and its bytes.
        assert_eq!((said.ui_event_bit(), key_roots::KeyRootsUi::MASK), (0, 0b1));
        assert_eq!(hex(&said.clone().into_data()), bytes);
        assert_eq!(
            said.clone().into_data().len(),
            key_roots_core::KEY_PUBLISHED_DATA
        );
        // The plugin reads the body a subscriber is sent to the same members.
        match event(&body("key-roots", said.clone()), directory) {
            Some(key_roots_core::ui::KeyRootsUi::KeyPublished {
                account,
                app,
                kind: read_kind,
                on: read_on,
            }) => assert_eq!(
                (
                    account.to_string().as_str(),
                    app.to_string().as_str(),
                    read_kind,
                    read_on
                ),
                ("alice", "chat", kind, on)
            ),
            other => panic!("not read as a KeyPublished: {other:?}"),
        }
        // The same record from another service is not the directory's event.
        assert_eq!(event(&body("roles", said.clone()), directory), None);
        // An event number the declaration does not know is no event.
        let mut unknown = body("key-roots", said);
        unknown[10..18].copy_from_slice(&((1u64 << 56) | (1u64 << 1)).to_le_bytes());
        assert_eq!(event(&unknown, directory), None);
    }
    // The kinds the service names are the declaration's.
    assert_eq!(
        (key_roots::KIND_PLAIN, key_roots::KIND_EXTENDED),
        (key_roots_core::KIND_PLAIN, key_roots_core::KIND_EXTENDED)
    );
}
