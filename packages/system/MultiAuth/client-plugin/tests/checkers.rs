//! A KEY'S CHECKER BETWEEN A PAGE AND THE PLUGIN, against a played host: no
//! node and no broker.
//!
//! A key's checker is 32 bytes (the hash of the code that checks the key).
//!
//! WHAT A PAGE IS ANSWERED (`record`). A page is also given a NAME to show
//! for a checker: the account of the node's list of checkers that holds
//! that code now. The list is read only where a record has a key: the
//! plugin asks the host for the bytes of the node's answer
//! (`host::key_checkers`) and reads them through their one reader (the
//! crate `psibase_checker_list`, by the library's wrapper). The host here
//! answers what the file every reader is held to says a node may answer
//! (doc/consensus/vectors/checkers.json: the file itself, no copy of its
//! cases), a failure, and "no such method". Where the list cannot be read
//! the record is not answered at all: a key is never shown under a
//! missing name as if no account held its code, and never under a guessed
//! one.
//!
//! WHAT A PAGE HANDS IN (`propose_set_record`). The name goes one way
//! only. A page leaves it out, and the host reads the member all the same;
//! where a page hands a name in, nothing of it is sent.

use auth_multi_client_plugin::__dispatcher as plugin;
use auth_multi_client_plugin::api::{Member, Record};
use auth_multi_client_plugin::{set_record_args, PackedMember};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};

const APP: &str = "auth-multi";

/// A record of two accounts and no key, as `auth-multi+1` answers one.
const ACCOUNTS_ONLY: &str = r#"{"data":{"record":{"account":"acme-llc","status":"ok","members":[{"account":"alice","checker":null,"key":null,"level":"approve","label":""},{"account":"bob","checker":null,"key":null,"level":"view","label":""}],"membersHidden":false,"invited":[],"definedBy":null,"approvalsNeeded":1,"approvers":1,"public":false,"controlNeeded":1,"lifetime":604800,"changes":1,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}"#;

/// The hash of code that no case of the vector file lists: no checker
/// account holds it. And the same 32 bytes in hex, as a page hands them in.
const HELD_BY_NOBODY: [u8; 32] = [
    0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8, 0x20,
    0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80, 0x3f, 0xb6,
];
const HELD_BY_NOBODY_HEX: &str = "8f11c000ff017a3d52e906b41c77d820934a650ef138ac5b07c2196de4803fb6";

/// The same record with a key beside the accounts: its checker as the 32
/// bytes `checker`.
fn with_a_key(checker: &[u8; 32]) -> String {
    let checker: Vec<String> = checker.iter().map(|byte| byte.to_string()).collect();
    format!(
        r#"{{"data":{{"record":{{"account":"acme-llc","status":"ok","members":[{{"account":"alice","checker":null,"key":null,"level":"approve","label":""}},{{"account":null,"checker":[{}],"key":"0aff10","level":"approve","label":"safe"}}],"membersHidden":false,"invited":[],"definedBy":null,"approvalsNeeded":1,"approvers":2,"public":false,"controlNeeded":1,"lifetime":604800,"changes":2,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}}}}"#,
        checker.join(",")
    )
}

/// What the played host says to `key_checkers`.
#[derive(Clone, Copy)]
enum List<'a> {
    /// The node's answer, as the host hands it over.
    Bytes(&'a [u8]),
    /// The call fails, in these words.
    Fails(&'a str),
}

/// `record("acme-llc")` asked by the app's own view, the service's answer
/// being `answer` and the host's to `key_checkers` being `list`: what the
/// view is answered, and what the plugin asked of the host for it.
fn record(answer: &str, list: List) -> (Result<Option<Record>, String>, Vec<String>) {
    broker::reset();
    broker::login(plugin, "alice", APP, "c0ffee");
    broker::sent();
    let request = 11;
    let mut asked = Vec::new();
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: "auth-multi/view".to_string(),
            origin: Some(APP.to_string()),
            method: "record".to_string(),
            body: psio::to_pssz(&("acme-llc".to_string(),)),
            ..Envelope::default()
        },
        plugin,
    );
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answered = if envelope.method == OK {
                    Ok(psio::from_pssz::<Option<Record>>(&envelope.body).unwrap())
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
                return (answered, asked);
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    asked.push("query".to_string());
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&answer.as_bytes().to_vec()),
                    );
                }
                (HOST, "key_checkers") => {
                    asked.push("key_checkers".to_string());
                    // Asked with nothing: the call's record is empty.
                    assert_eq!(envelope.body, psio::to_pssz(&args::key_checkers {}));
                    match list {
                        List::Bytes(bytes) => broker::reply(
                            plugin,
                            envelope.request,
                            OK,
                            psio::to_pssz(&bytes.to_vec()),
                        ),
                        List::Fails(words) => broker::reply(
                            plugin,
                            envelope.request,
                            ERROR,
                            psio::to_pssz(&words.to_string()),
                        ),
                    }
                }
                // (The service's events, followed from the login on.)
                (HOST, "subscribe") | (HOST, "sleep") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer to record");
}

/// The cases of doc/consensus/vectors/checkers.json: each one's name, the
/// bytes of the answer, whether a reader takes it, and what it says (an
/// account's number and the hash of its code, in the answer's order).
fn cases() -> Vec<(String, Vec<u8>, bool, Vec<(u64, [u8; 32])>)> {
    let unhex = |text: &str| -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    };
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/checkers.json"
    ))
    .expect("the vector file");
    file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| {
            let text = |member: &str| case[member].as_str().expect(member).to_string();
            let taken = match text("outcome").as_str() {
                "accepted" => true,
                "refused" => false,
                outcome => panic!("outcome `{outcome}`"),
            };
            let entries = case["entries"]
                .as_array()
                .map(|entries| {
                    entries
                        .iter()
                        .map(|entry| {
                            (
                                entry["account"].as_str().unwrap().parse().unwrap(),
                                unhex(entry["codeHash"].as_str().unwrap())
                                    .try_into()
                                    .unwrap(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            (text("name"), unhex(&text("packed")), taken, entries)
        })
        .collect()
}

/// The bytes of the case of the file whose name is `name`.
fn packed_case(name: &str) -> Vec<u8> {
    cases()
        .into_iter()
        .find(|case| case.0 == name)
        .unwrap_or_else(|| panic!("the vector has no case `{name}`"))
        .1
}

/// The name the record's key is shown under, where the record was answered.
fn shown(answered: Result<Option<Record>, String>) -> Result<String, String> {
    let record = answered?.expect("a record");
    // (The name to show is always there in what a page is answered: empty for an account.)
    assert_eq!(record.members[0].checker_account.as_deref(), Some(""));
    Ok(record.members[1]
        .checker_account
        .clone()
        .expect("a name, or an empty one"))
}

/// What a host says where the node did not answer the list: the hosts'
/// own words, the same in every host, each a failure of the kind `host`.
const NOT_SAID: [&str; 3] = [
    "host: the node did not say which code checks a key (503): service unavailable",
    "host: the node did not say which code checks a key: its answer is not bytes (text/html)",
    "host: the node did not say which code checks a key: it was not reached (connection refused)",
];

/// THE FAULT THIS CATCHES: the list of checkers asked of the host for a
/// record that has no key to name a checker for (a request to the node
/// for nothing, and a record of accounts that cannot be read while the
/// list cannot). It is answered from the service's answer alone; the host
/// here would fail the call, and is not asked.
#[test]
fn a_record_with_no_key_is_answered_without_the_list_of_checkers() {
    let (answered, asked) = record(ACCOUNTS_ONLY, List::Fails(NOT_SAID[2]));
    let record = answered.unwrap().expect("a record");
    assert_eq!(asked, ["query"]);
    // (The name to show is always there in what a page is answered: empty for an account.)
    let members: Vec<(&str, usize, Option<&str>)> = record
        .members
        .iter()
        .map(|m| {
            (
                m.account.as_str(),
                m.checker.len(),
                m.checker_account.as_deref(),
            )
        })
        .collect();
    assert_eq!(members, [("alice", 0, Some("")), ("bob", 0, Some(""))]);
}

/// THE FAULT THIS CATCHES: a key shown under a name the node's list does
/// not give for its checker's hash (the first account of the list that
/// holds that code; no name where none does), a list the file says is
/// refused taken all the same (as a shorter list or as none: the key
/// would be shown as if no account held its code), or a list the file
/// says is accepted refused. Each case of the file is the host's answer
/// once for every hash the file lists and once for one it does not.
#[test]
fn a_key_is_shown_under_the_account_the_nodes_list_gives_for_its_checker() {
    let cases = cases();
    let mut hashes: Vec<[u8; 32]> = cases
        .iter()
        .flat_map(|case| case.3.iter().map(|entry| entry.1))
        .collect();
    hashes.sort();
    hashes.dedup();
    assert!(
        hashes.len() >= 3 && !hashes.contains(&HELD_BY_NOBODY),
        "{hashes:?}"
    );
    hashes.push(HELD_BY_NOBODY);

    let (mut named, mut unnamed, mut refused) = (0, 0, 0);
    for (name, packed, taken, entries) in &cases {
        for hash in &hashes {
            let (answered, asked) = record(&with_a_key(hash), List::Bytes(packed));
            // The service once, then the host once for the list.
            assert_eq!(asked, ["query", "key_checkers"], "{name}");
            if !*taken {
                let reader = psibase::Checkers::of_bytes(packed).unwrap_err();
                assert_eq!(
                    shown(answered),
                    Err(format!(
                        "the node's list of this chain's checkers cannot be read: {reader}"
                    )),
                    "{name}"
                );
                refused += 1;
                continue;
            }
            let holder = entries.iter().find(|entry| entry.1 == *hash);
            let expected = holder.map_or_else(String::new, |entry| {
                psibase::AccountNumber::new(entry.0).to_string()
            });
            assert_eq!(shown(answered), Ok(expected), "{name}, {hash:02x?}");
            match holder {
                Some(_) => named += 1,
                None => unnamed += 1,
            }
        }
    }
    // All three were there: the file was read, and not an empty one.
    assert!(
        named >= 8 && unnamed >= 5 && refused >= 6,
        "{named} named, {unnamed} unnamed, {refused} refused"
    );
}

/// THE FAULT THIS CATCHES: a refusal said in other words than the
/// reader's, or with the account written otherwise than a person reads an
/// account. One case of the file for each of the three refusals, by the
/// case's name.
#[test]
fn a_list_the_reader_refuses_is_said_in_the_readers_words() {
    let said = |case: &str| {
        record(
            &with_a_key(&HELD_BY_NOBODY),
            List::Bytes(&packed_case(case)),
        )
        .0
        .err()
    };
    assert_eq!(
        said("one byte short").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             its 119 bytes are no whole number of 40-byte entries"
        )
    );
    assert_eq!(
        said("a hash of 32 zero bytes").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             the hash it gives `verify-r1` is 32 zero bytes, which name no code"
        )
    );
    assert_eq!(
        said("the same account twice").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             it lists `verify-r1` twice"
        )
    );
}

/// THE FAULT THIS CATCHES: a record with a key answered while the list of
/// checkers could not be read, the key under an empty name. An empty name
/// says "no checker account holds this key's code any more", which nobody
/// read: the empty list is a NODE's answer (no bytes: this chain has no
/// checker of keys; the record is answered, the key under no name), and a
/// failed call is none. The record is refused instead, in the call's own
/// words; and a host without the call is said as that.
#[test]
fn a_record_with_a_key_is_not_answered_where_the_host_does_not_hand_over_the_list() {
    // (The node's own empty list, for the difference.)
    let (answered, _) = record(&with_a_key(&HELD_BY_NOBODY), List::Bytes(&[]));
    assert_eq!(shown(answered), Ok(String::new()));

    for words in NOT_SAID.into_iter().chain(["no such method: key_checkers"]) {
        let (answered, asked) = record(&with_a_key(&HELD_BY_NOBODY), List::Fails(words));
        assert_eq!(shown(answered), Err(words.to_string()));
        // The service once, the host once: a list that was not read is not asked for again.
        assert_eq!(asked, ["query", "key_checkers"]);
    }
}

/// THE FAULT THIS CATCHES: the name a page was shown for a key's checker
/// taking any part in what is sent, or a page having to hand it back.
///
/// The call is read as a host reads a page's call: by the plugin's own
/// schema. A member handed in WITHOUT `checker_account` is read (a member
/// that is left out is read only where it is optional), and a member
/// handed in WITH A WRONG NAME in it gives the same packed member: the key
/// under the 32 bytes of `checker`, and nothing of the name.
#[test]
fn the_name_shown_for_a_checker_is_left_out_or_ignored_where_a_member_is_handed_in() {
    let host =
        psibase_broker::reflect::Reflect::new(APP, &auth_multi_client_plugin::__schema()).unwrap();
    let call = |key_member: &str| {
        format!(
            r#"{{"account":"acme-llc","members":[{{"account":"alice","checker":"","key":"","level":"approve","label":""}},{key_member}],"needed":1,"control":1,"public":false,"lifetime":86400,"reason":"a key"}}"#
        )
    };
    let without = format!(
        r#"{{"account":"","checker":"{HELD_BY_NOBODY_HEX}","key":"0aff10","level":"approve","label":"safe"}}"#
    );
    let wrong_name = format!(
        r#"{{"account":"","checker":"{HELD_BY_NOBODY_HEX}","checker_account":"verify-r1","key":"0aff10","level":"approve","label":"safe"}}"#
    );

    type Call = (String, Vec<Member>, u8, u8, bool, u32, String);
    let handed_in = |key_member: &str| -> Call {
        let body = host
            .request_body("propose_set_record", &call(key_member))
            .unwrap_or_else(|e| panic!("the host does not read the call: {e:#}"));
        psio::from_pssz::<Call>(&body).unwrap()
    };
    let sent = |(account, members, needed, control, public, lifetime, _): &Call| {
        set_record_args(account, members, *needed, *control, *public, *lifetime).unwrap()
    };

    let left_out = handed_in(&without);
    let named = handed_in(&wrong_name);
    // The name is not there in the first, and did reach the plugin in the second.
    assert_eq!(left_out.1[1].checker_account, None);
    assert_eq!(named.1[1].checker_account.as_deref(), Some("verify-r1"));
    assert_eq!(sent(&named), sent(&left_out));

    // What is sent: the key as a claim under the 32 bytes handed in.
    type SetRecord = (psibase::AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);
    let (_, packed, ..) = psio::from_pssz::<SetRecord>(&sent(&left_out)).unwrap();
    let key = packed[1].key.as_ref().expect("the second member is a key");
    assert_eq!(key.verifier, HELD_BY_NOBODY);
    assert_eq!(key.rawData, [0x0a, 0xff, 0x10]);
}
