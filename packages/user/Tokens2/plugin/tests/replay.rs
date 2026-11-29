//! Replays what real connections to a node were sent.
//!
//! `programs/psinode/tests/test_tokens2_live.py` runs the service on a
//! node, connects as several accounts and as nobody, and records for each
//! connection the query before, every block of events it was sent, and
//! the query after. This test takes each recording through the code the
//! plugin runs in the browser and checks that the first query with the
//! events applied is the second query.
//!
//! Set TOKENS2_RECORDING to the recording's path; without it (and without
//! a recording at the default path) the test passes without checking
//! anything, and says so.

use std::collections::BTreeSet;
use tokens2_plugin::logic::{account_value, apply_bodies, view_from_snapshot};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn recorded_events_take_the_first_query_to_the_last() {
    let path = std::env::var("TOKENS2_RECORDING")
        .unwrap_or_else(|_| "/tmp/tokens2-recording.json".to_string());
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("no recording at {path}: nothing was checked");
        return;
    };
    let recording: serde_json::Value = serde_json::from_str(&text).unwrap();
    let readers = recording["readers"].as_array().unwrap();
    assert!(!readers.is_empty());

    let mut kinds_seen = BTreeSet::new();
    for reader in readers {
        let user = reader["user"].as_str().unwrap();
        let me = if user.is_empty() { 0 } else { account_value(user).unwrap() };
        let watch: Vec<u32> =
            reader["watch"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
        let answer = |name: &str| format!("{{\"data\":{}}}", reader[name].as_str().unwrap());
        let mut view = view_from_snapshot(&answer("first"), me, &watch).unwrap();
        let last = view_from_snapshot(&answer("last"), me, &watch).unwrap();
        assert!(last.block > view.block, "{user}: the recording spans no blocks");

        let mut applied = 0;
        for block in reader["blocks"].as_array().unwrap() {
            let number = block["block"].as_u64().unwrap() as u32;
            if number > last.block {
                break;
            }
            let bodies: Vec<Vec<u8>> =
                block["bodies"].as_array().unwrap().iter().map(|b| hex(b.as_str().unwrap())).collect();
            for body in &bodies {
                let (_, event) = tokens2_core::events::unpack_body(body)
                    .unwrap_or_else(|| panic!("{user}: a body that is not an event"));
                kinds_seen.insert(event.index());
            }
            if number > view.block {
                applied += bodies.len();
            }
            assert!(apply_bodies(&mut view, number, &bodies), "{user}: block {number} did not fit");
            // A token the view came to mention is read whole. The page
            // asks the node; here the last query has it.
            for id in view.missing_tokens() {
                let info = last.tokens.get(&id).unwrap_or_else(|| {
                    panic!("{user}: token {id} came and went within the recording")
                });
                view.supply_token(id, info.clone());
            }
        }
        view.block = last.block;
        assert_eq!(view, last, "reader {user:?} watching {watch:?}");
        eprintln!("{user:>8} watching {watch:?}: {applied} events applied, views agree");
    }
    // The recording has to have exercised the stream, not just sat there.
    assert!(kinds_seen.len() >= 15, "only these events were recorded: {kinds_seen:?}");
}
