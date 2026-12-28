//! THE VECTOR FILE AND ITS PLAIN MEMBERS, for the tests that hold this
//! crate to it (`../vector.rs`, `../lists.rs`): the file as it is, and what
//! its plain members say, in this crate's types. Nothing here reads a byte
//! the service answered.
//!
//! An account's number is taken from its name by the client plugins' own
//! codec, which has no part in the bytes of the file.

// Each of the tests uses some of this, none all of it.
#![allow(dead_code)]

use auth_sig_record::{ChangeKind, Key, Pending, PriorOwner, Record, State, Time};
use psibase_client_plugin::AccountNumber;
use serde_json::Value;

const VECTOR: &str = include_str!("../../../test/vectors/record-pql.json");

pub fn file() -> Value {
    serde_json::from_str(VECTOR).expect("the vector file is JSON")
}

/// A member that must be there: a case without it is not read as if it
/// were null.
pub fn member<'a>(of: &'a Value, name: &str) -> &'a Value {
    of.get(name)
        .unwrap_or_else(|| panic!("no member `{name}` in {of}"))
}

pub fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    member(of, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is not text in {of}"))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex: {text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

pub fn number(name: &str) -> u64 {
    AccountNumber::from_text(name)
        .unwrap_or_else(|| panic!("`{name}` is no account"))
        .value
}

pub fn name(number: u64) -> String {
    AccountNumber::new(number).text()
}

/// None: the member is null.
pub fn optional<'a>(of: &'a Value, name: &str) -> Option<&'a Value> {
    Some(member(of, name)).filter(|value| !value.is_null())
}

pub fn u32_of(value: &Value) -> u32 {
    u32::try_from(value.as_u64().expect("a number")).expect("32 bits")
}

pub fn key_of(key: &Value) -> Key {
    Key {
        checker: unhex(text(key, "checker"))
            .try_into()
            .expect("a checker is 32 bytes"),
        key: unhex(text(key, "key")),
        seq: member(key, "seq").as_u64().expect("`seq`"),
    }
}

/// A time of the file, read by psio's own reader of RFC 3339 text.
pub fn time_of(text: &str) -> Time {
    let point = psio::time::TimePoint::<psio::time::Seconds>::from_rfc3339(text).expect("a time");
    let time = Time::of_seconds(point.ticks()).expect("a time with a text");
    // The text the crate writes for it is the file's.
    assert_eq!(time.text(), text);
    time
}

pub fn state_of(name: &str) -> State {
    let state = match name {
        "normal" => State::Normal,
        "paused" => State::Paused,
        "frozen" => State::Frozen,
        other => panic!("the file has a state `{other}`"),
    };
    assert_eq!(state.name(), name);
    state
}

pub fn kind_of(name: &str) -> ChangeKind {
    let kind = match name {
        "ownerKeys" => ChangeKind::OwnerKeys,
        "partner" => ChangeKind::Partner,
        "delays" => ChangeKind::Delays,
        other => panic!("the file has a kind `{other}`"),
    };
    assert_eq!(kind.name(), name);
    kind
}

/// The record of a case, from its plain members; None: it has no record.
pub fn record_of(case: &Value) -> Option<Record> {
    let record = optional(case, "record")?;
    Some(Record {
        account: number(text(record, "account")),
        owner: key_of(member(record, "owner")),
        active: key_of(member(record, "active")),
        partner: optional(record, "partner").map(|p| number(p.as_str().expect("a name"))),
        pause_seconds: u32_of(member(record, "pauseSeconds")),
        freeze_seconds: u32_of(member(record, "freezeSeconds")),
        state: state_of(text(record, "state")),
        state_since: optional(record, "stateSince").map(|t| time_of(t.as_str().expect("a time"))),
        state_until: optional(record, "stateUntil").map(|t| time_of(t.as_str().expect("a time"))),
        pending: optional(record, "pending").map(|pending| Pending {
            kind: kind_of(text(pending, "kind")),
            owner: optional(pending, "owner").map(key_of),
            active: optional(pending, "active").map(key_of),
            partner: optional(pending, "partner").map(|p| number(p.as_str().expect("a name"))),
            pause_seconds: optional(pending, "pauseSeconds").map(u32_of),
            freeze_seconds: optional(pending, "freezeSeconds").map(u32_of),
            requested: time_of(text(pending, "requested")),
        }),
        prior_owners: member(record, "priorOwners")
            .as_array()
            .expect("`priorOwners`")
            .iter()
            .map(|prior| PriorOwner {
                key: key_of(prior),
                expires: time_of(text(prior, "expires")),
                paused: member(prior, "paused").as_bool().expect("`paused`"),
            })
            .collect(),
        next_request_id: u32_of(member(record, "nextRequestId")),
    })
}
