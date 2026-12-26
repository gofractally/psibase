//! A KEY'S CHECKER BETWEEN A PAGE AND THE PLUGIN, against a played host: no
//! node and no broker.
//!
//! A key's checker is 8 bytes (the id of the code that checks the key).
//!
//! WHAT A PAGE IS ANSWERED (`record`). A page is also given a NAME to show
//! for a checker: the account of the node's list of checkers that holds
//! that code now. The list is read only where a record has a key. Where it
//! cannot be read, the record is not answered at all: a key is never shown
//! under a missing name as if no account held its code, and never under a
//! guessed one. The read of the list is one function of the plugin
//! (`current_checkers`) and is NOT BUILT: it answers that the list could
//! not be read. The second test here is of exactly that, and is the one to
//! change when it is built.
//!
//! WHAT A PAGE HANDS IN (`propose_set_record`). The name goes one way
//! only. A page leaves it out, and the host reads the member all the same;
//! where a page hands a name in, nothing of it is sent.

use auth_multi_client_plugin::__dispatcher as plugin;
use auth_multi_client_plugin::api::{Member, Record};
use auth_multi_client_plugin::{set_record_args, PackedMember};
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};

const APP: &str = "auth-multi";

/// A record of two accounts and no key, as `auth-multi+1` answers one.
const ACCOUNTS_ONLY: &str = r#"{"data":{"record":{"account":"acme-llc","status":"ok","members":[{"account":"alice","checker":null,"key":null,"level":"approve","label":""},{"account":"bob","checker":null,"key":null,"level":"view","label":""}],"membersHidden":false,"invited":[],"definedBy":null,"approvalsNeeded":1,"approvers":1,"public":false,"controlNeeded":1,"lifetime":604800,"changes":1,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}"#;

/// The same record with a key beside the accounts: its checker as 8 bytes.
const WITH_A_KEY: &str = r#"{"data":{"record":{"account":"acme-llc","status":"ok","members":[{"account":"alice","checker":null,"key":null,"level":"approve","label":""},{"account":null,"checker":[143,17,192,0,255,1,122,61],"key":"0aff10","level":"approve","label":"safe"}],"membersHidden":false,"invited":[],"definedBy":null,"approvalsNeeded":1,"approvers":2,"public":false,"controlNeeded":1,"lifetime":604800,"changes":2,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}"#;

/// `record("acme-llc")` asked by the app's own view, the service's
/// answer being `answer`: what the view is answered, and what the plugin
/// asked of the host for it.
fn record(request: u64, answer: &str) -> (Result<Option<Record>, String>, Vec<String>) {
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
                // (The service's events, followed from the login on.)
                (HOST, "subscribe") | (HOST, "sleep") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer to record");
}

fn signed_in() {
    broker::reset();
    broker::login(plugin, "alice", APP, "c0ffee");
    broker::sent();
}

/// A record with no key needs no checker's name: it is answered from the
/// service's answer alone, whether or not the list of checkers can be read.
#[test]
fn a_record_with_no_key_is_answered_without_the_list_of_checkers() {
    signed_in();
    let (answered, asked) = record(11, ACCOUNTS_ONLY);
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

/// THE FAULT THIS CATCHES: a record with a key answered while the list of
/// checkers could not be read, the key under an empty name. An empty name
/// says "no checker account holds this key's code any more", which nobody
/// read. The record is refused instead, in the read's own words.
#[test]
fn a_record_with_a_key_is_not_answered_where_the_list_of_checkers_cannot_be_read() {
    signed_in();
    let (answered, asked) = record(12, WITH_A_KEY);
    assert_eq!(
        answered.err().as_deref(),
        Some("the list of this chain's checkers could not be read")
    );
    // The service was asked once; nothing else was asked of the host.
    assert_eq!(asked, ["query"]);
}

/// THE FAULT THIS CATCHES: the name a page was shown for a key's checker
/// taking any part in what is sent, or a page having to hand it back.
///
/// The call is read as a host reads a page's call: by the plugin's own
/// schema. A member handed in WITHOUT `checker_account` is read (a member
/// that is left out is read only where it is optional), and a member
/// handed in WITH A WRONG NAME in it gives the same packed member: the key
/// under the 8 bytes of `checker`, and nothing of the name.
#[test]
fn the_name_shown_for_a_checker_is_left_out_or_ignored_where_a_member_is_handed_in() {
    let host = psibase_broker::reflect::Reflect::new(APP, &auth_multi_client_plugin::__schema())
        .unwrap();
    let call = |key_member: &str| {
        format!(
            r#"{{"account":"acme-llc","members":[{{"account":"alice","checker":"","key":"","level":"approve","label":""}},{key_member}],"needed":1,"control":1,"public":false,"lifetime":86400,"reason":"a key"}}"#
        )
    };
    let without = r#"{"account":"","checker":"8f11c000ff017a3d","key":"0aff10","level":"approve","label":"safe"}"#;
    let wrong_name = r#"{"account":"","checker":"8f11c000ff017a3d","checker_account":"verify-r1","key":"0aff10","level":"approve","label":"safe"}"#;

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

    let left_out = handed_in(without);
    let named = handed_in(wrong_name);
    // The name is not there in the first, and did reach the plugin in the second.
    assert_eq!(left_out.1[1].checker_account, None);
    assert_eq!(named.1[1].checker_account.as_deref(), Some("verify-r1"));
    assert_eq!(sent(&named), sent(&left_out));

    // What is sent: the key as a claim under the 8 bytes handed in.
    type SetRecord = (psibase::AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);
    let (_, packed, ..) = psio::from_pssz::<SetRecord>(&sent(&left_out)).unwrap();
    let key = packed[1].key.as_ref().expect("the second member is a key");
    assert_eq!(
        psibase::claimed_code_id(key),
        [0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d]
    );
    assert_eq!(key.rawData, [0x0a, 0xff, 0x10]);
}
