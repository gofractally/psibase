//! THE READER OF AUTH-SIG'S EVENT (gofractally/psibase#2712).
//!
//! auth-sig emits one UI event, `Changed { account }`, bit 0 of its
//! events: what is stored of `account` changed. This crate has the one
//! reader of what a subscriber is sent for it ([`changed_account`]), and
//! here it is held two ways.
//!
//! TO THE SERVICE'S OWN BYTES: `../test/vectors/ui-changed.json` has, for
//! two accounts, the whole body a subscriber is sent, written by the
//! service's own test from the running service. The reader must read each
//! as its account. Neither side is bent to the other here: a case the
//! reader does not read as the file says is a finding about one of them.
//!
//! TO THE RULES OF WHAT IT TAKES, with bodies that are written here, byte
//! by byte, by the layout the node documents (psibase/UiEvent.hpp) and by
//! nothing of the reader: what another service emitted, another of this
//! service's events, an event that is no UI event and a body that was cut
//! short are no event of an account.
//!
//! An account's number is taken from its name by the client plugins' own
//! codec, which has no part in the bytes of the file.

mod common;

use auth_sig_record::changed_account;
use common::{member, number, text, unhex};
use serde_json::Value;

const VECTOR: &str = include_str!("../../test/vectors/ui-changed.json");

const SERVICE: &str = "auth-sig";
const USER: &str = "keyholder";
/// (its number is a hash of its spelling)
const HASHED: &str = "abcdefghijklmnopqrstuvwx";

/// The bits of a type that the node writes for the kind of an event: a UI
/// event, a history event. Below them, the low 56 bits, is the one bit
/// that says which of the service's events it is; `Changed` is bit 0.
const UI: u64 = 1 << 56;
const HISTORY: u64 = 1 << 57;
const CHANGED: u64 = 1;

/// What a subscriber is sent for an event, written by its layout: the size
/// of the fixed part (18), the emitting service, the type, where the data
/// starts (18), the data.
fn body(service: u64, r#type: u64, data: &[u8]) -> Vec<u8> {
    let mut out = vec![18, 0];
    out.extend(service.to_le_bytes());
    out.extend(r#type.to_le_bytes());
    out.extend([18, 0]);
    out.extend(data);
    out
}

/// The data of `Changed { account }`, written by its layout: the record of
/// one member, its size (8) and the account's number. The size is ONE
/// byte: a record that is never longer than 255 bytes has its size in one,
/// and only a longer one (the body, with up to 2048 bytes of data) in two.
fn data(account: u64) -> Vec<u8> {
    let mut out = vec![8];
    out.extend(account.to_le_bytes());
    out
}

/// THE FAULTS THIS CATCHES: a reader that reads the body the service
/// emits as another account than the one the event names, or as no event
/// (the type's bits or the data's layout read otherwise than the node and
/// the service write them); one that takes the service from elsewhere than
/// the body.
#[test]
#[ignore = "needs the cases' bytes from the Linux run"]
fn the_event_is_read_as_auth_sigs_own_vector_has_it() {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    let cases = member(&file, "cases").as_array().expect("`cases`");
    let accounts: Vec<&str> = cases.iter().map(|case| text(case, "account")).collect();
    assert_eq!(accounts, [USER, HASHED], "the cases of the file");
    for case in cases {
        let said = text(case, "name");
        let account = number(text(case, "account"));
        let sent = unhex(text(case, "body"));
        assert_eq!(
            changed_account(&sent, number(SERVICE)),
            Some(account),
            "the body of: {said}"
        );
        // The same bytes, had another service been asked for: not its event
        assert_eq!(
            changed_account(&sent, number("auth-multi")),
            None,
            "{said}, read as another service's"
        );
    }
}

/// THE FAULTS THIS CATCHES: a reader that reads the event of the service
/// as nothing, or as another account than the one it names (a short name,
/// and one whose number is a hash of its spelling: the number is not read
/// as a name); one that stops reading the event when the service marks it
/// as worth telling its readers of (the mark is in the top byte of the
/// type, above the kinds, and is neither a kind nor an event).
#[test]
fn the_services_event_names_its_account() {
    let service = number(SERVICE);
    assert!(
        common::name(number(HASHED)).starts_with('#'),
        "a hashed number"
    );
    for account in [USER, HASHED] {
        let account = number(account);
        assert_eq!(
            changed_account(&body(service, UI | CHANGED, &data(account)), service),
            Some(account)
        );
        // The notify mark (bit 58) with a how-soon step (bits 60 to 63)
        let marked = UI | CHANGED | (1 << 58) | (3 << 60);
        assert_eq!(
            changed_account(&body(service, marked, &data(account)), service),
            Some(account)
        );
    }
}

/// THE FAULTS THIS CATCHES: a reader that takes another service's event
/// for auth-sig's (any service may emit the same bit with the same data,
/// and name any account in it); one that takes another of the service's
/// events, or two at once, or none, for `Changed`; one that takes what is
/// no UI event (a history event of the same bit) for it.
#[test]
fn what_is_not_the_services_event_names_no_account() {
    let service = number(SERVICE);
    let user = data(number(USER));
    let read = |emitter: u64, r#type: u64| changed_account(&body(emitter, r#type, &user), service);
    assert_eq!(read(service, UI | CHANGED), Some(number(USER)));
    // Another service, and no service
    assert_eq!(read(number("auth-multi"), UI | CHANGED), None);
    assert_eq!(read(number(USER), UI | CHANGED), None);
    assert_eq!(read(0, UI | CHANGED), None);
    // Another of the service's events; two at once; none
    assert_eq!(read(service, UI | (1 << 1)), None);
    assert_eq!(read(service, UI | (1 << 55)), None);
    assert_eq!(read(service, UI | CHANGED | (1 << 1)), None);
    assert_eq!(read(service, UI), None);
    // Not a UI event: a history event, and a type with no kind
    assert_eq!(read(service, HISTORY | CHANGED), None);
    assert_eq!(read(service, CHANGED), None);
}

/// THE FAULTS THIS CATCHES: a reader that makes an account of a body that
/// was cut short (in the body's own members, or in the event's data), or
/// of no bytes: it would name an account that no event named, or end the
/// module on bytes it was sent.
#[test]
fn a_body_that_was_cut_short_names_no_account() {
    let service = number(SERVICE);
    let whole = body(service, UI | CHANGED, &data(number(USER)));
    assert_eq!(whole.len(), 29);
    assert_eq!(changed_account(&whole, service), Some(number(USER)));
    for cut in 0..whole.len() {
        assert_eq!(changed_account(&whole[..cut], service), None, "{cut}");
    }
}
