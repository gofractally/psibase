//! Replays what real connections to a node were sent.
//!
//! `programs/psinode/tests/test_tokens_live.py` runs the service on a
//! node, connects as several accounts and as nobody, and records for each
//! connection the answer to the query it sent on the socket with the block
//! the node said it was read at, every block of events it was sent after
//! it, and a query made over HTTP once the chain was quiet. This test
//! takes each recording through the code the plugin runs in the browser
//! and checks that the socket's answer with the events applied is the
//! last query.
//!
//! Set TOKENS_RECORDING to the recording's path; without it (and without
//! a recording at the default path) the test passes without checking
//! anything, and says so.

use std::collections::BTreeSet;
use tokens_plugin::logic::{account_value, apply_bodies, view_from_snapshot};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn recorded_events_take_the_first_query_to_the_last() {
    let path = std::env::var("TOKENS_RECORDING")
        .unwrap_or_else(|_| "/tmp/t2-proxies/tokens-recording.json".to_string());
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
        let me = if user.is_empty() {
            0
        } else {
            account_value(user).unwrap()
        };
        let watch: Vec<u32> = reader["watch"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u32)
            .collect();
        // `first`: the body of the socket's result message, as it came,
        // and the block that message carried. `last`: the `data` of an
        // HTTP answer read after the last event, which names no block.
        let first = reader["first"].as_str().unwrap();
        let first_block = reader["firstBlock"].as_u64().unwrap() as u32;
        let mut view = view_from_snapshot(first, me, first_block, &watch).unwrap();
        let last = format!("{{\"data\":{}}}", reader["last"].as_str().unwrap());
        let mut last = view_from_snapshot(&last, me, 0, &watch).unwrap();

        let mut applied = 0;
        for block in reader["blocks"].as_array().unwrap() {
            let number = block["block"].as_u64().unwrap() as u32;
            // The node sends a subscription nothing of the block its
            // query was answered at, or of one before.
            assert!(
                number > first_block,
                "{user}: block {number} is not after the answer"
            );
            let bodies: Vec<Vec<u8>> = block["bodies"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| hex(b.as_str().unwrap()))
                .collect();
            for body in &bodies {
                let (_, event) = tokens_core::events::unpack_body(body)
                    .unwrap_or_else(|| panic!("{user}: a body that is not an event"));
                kinds_seen.insert(event.index());
            }
            applied += bodies.len();
            assert!(
                apply_bodies(&mut view, number, &bodies),
                "{user}: block {number} did not fit"
            );
            // A token the view came to mention is read whole. The page
            // asks the node; here the last query has it.
            for id in view.missing_tokens() {
                let info = last.tokens.get(&id).unwrap_or_else(|| {
                    panic!("{user}: token {id} came and went within the recording")
                });
                view.supply_token(id, info.clone());
            }
        }
        assert!(applied > 0, "{user}: the recording holds no events");
        // The last query was read afresh: it names no block and has taken
        // no movement. In everything else the two are one view.
        last.block = view.block;
        last.since = view.since;
        last.moves = view.moves;
        assert_eq!(view, last, "reader {user:?} watching {watch:?}");
        eprintln!("{user:>8} watching {watch:?}: {applied} events applied, views agree");
    }
    // The recording has to have exercised the stream, not just sat there.
    // Of the twelve kinds: all but the two of an icon and the symbol
    // (a token created, its flags, a movement, supply, an offer, a state,
    // what an issuer recorded for an account, an address's orders, an
    // acceptance).
    assert!(
        kinds_seen.len() >= 9,
        "only these events were recorded: {kinds_seen:?}"
    );
}
