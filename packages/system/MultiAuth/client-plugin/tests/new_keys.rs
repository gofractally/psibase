//! A NEW KEY, A KEY THAT STAYS, AND WHAT COULD NOT BE READ: the plugin
//! against a played host (no node, no broker), and its pure parts directly.
//!
//! A NEW KEY is handed in with no checker. No page works out a hash: the
//! plugin gives the key the hash of the code that the checker account of its
//! type holds now, from the node's list (`host::key_checkers`, read by the
//! library's reader), by the library's one function for a key no auth
//! service has stored yet (`psibase::Checkers::for_key`). A KEY THAT STAYS
//! is handed back with the 32 bytes the record holds for it and is taken as
//! it was read: never replaced. The list is asked only where a key is new.
//!
//! A HASH OF 32 ZERO BYTES names no code: the reader of a record refuses it,
//! and so does the packing of a member.
//!
//! A RECORD THAT COULD NOT BE READ while a send is wrapped does not stop
//! the send (it goes by proposal either way), and is not passed over: the
//! page that asks the person is told (`WrapAsk::unread`), and so is the
//! host (`Wrapped::reason`).

use auth_multi_client_plugin::__dispatcher as plugin;
use auth_multi_client_plugin::api::{Act, Member, WrapAsk, Wrapped};
use auth_multi_client_plugin::{
    is_new_key, read_record, set_record_args, settle_new_keys, wrap_id, PackedMember,
};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};

const APP: &str = "auth-multi";
const VIEW: &str = "auth-multi/view";

/// What a node answers `GET /common/checkers` in the named case of the
/// vectors that hold every reader of it
/// (doc/consensus/vectors/checkers.json): the bytes.
fn list_bytes(case: &str) -> Vec<u8> {
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/checkers.json"
    ))
    .expect("the vector file");
    let case = file["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|one| one["name"] == case)
        .unwrap_or_else(|| panic!("no case {case:?} in the vectors"));
    let packed = case["packed"].as_str().expect("packed");
    (0..packed.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&packed[at..at + 2], 16).unwrap())
        .collect()
}

fn list(case: &str) -> psibase::Checkers {
    psibase::Checkers::of_bytes(&list_bytes(case)).unwrap()
}

/// The list in which each key type's default checker account holds code
/// of its own, and what `verify-r1` and `verify-k1` hold in it.
const THREE: &str =
    "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
const R1_NOW: [u8; 32] = [
    0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72, 0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04, 0x39,
    0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a, 0xc1, 0x72, 0x84, 0x02, 0x18, 0xec, 0x82, 0x11,
];
const K1_NOW: [u8; 32] = [
    0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21, 0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1, 0x43,
    0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62, 0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f, 0x94, 0x76,
];
/// The hash a record holds for a key that stays: code no checker account
/// of the list holds.
const STORED: [u8; 32] = [
    0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8, 0x20,
    0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80, 0x3f, 0xb6,
];

/// A key's DER SubjectPublicKeyInfo: the type's fixed head, and a point
/// (which no reader here examines).
fn der(head: &[u8]) -> Vec<u8> {
    let mut der = head.to_vec();
    der.push(0x04);
    der.extend([0x5a; 64]);
    der
}

fn p256() -> Vec<u8> {
    der(&[
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ])
}

fn k1() -> Vec<u8> {
    der(&[
        0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
        0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
    ])
}

fn person(name: &str) -> Member {
    Member {
        account: name.to_string(),
        level: "approve".to_string(),
        ..Member::default()
    }
}

fn key(checker: &[u8], key: Vec<u8>) -> Member {
    Member {
        checker: checker.to_vec(),
        key,
        level: "approve".to_string(),
        ..Member::default()
    }
}

type SetRecord = (psibase::AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);
type Propose = (
    psibase::AccountNumber,
    Vec<psibase::Action>,
    String,
    Option<u32>,
);

/// The keys of a packed `setRecord`: (the hash each claim names, the key).
fn claimed(set_record: &[u8]) -> Vec<([u8; 32], Vec<u8>)> {
    let (_, packed, ..) = psio::from_pssz::<SetRecord>(set_record).unwrap();
    packed
        .iter()
        .filter_map(|member| member.key.as_ref())
        .map(|claim| (claim.verifier.into(), claim.rawData.clone()))
        .collect()
}

/// THE FAULT: a new key (handed in with no checker) refused, packed under
/// a made-up hash (zeros, the checker account's number, another type's
/// entry), or under one a page worked out. It is given the hash of the
/// code that the checker account of ITS type holds now in the node's list,
/// by the library's one function; and what is then packed is the key as a
/// claim under exactly that hash.
#[test]
fn a_new_key_is_given_the_hash_of_the_code_its_types_checker_account_holds_now() {
    let checkers = list(THREE);
    let mut members = vec![person("alice"), key(&[], p256()), key(&[], k1())];
    assert_eq!(
        members.iter().map(is_new_key).collect::<Vec<_>>(),
        [false, true, true]
    );
    settle_new_keys(&mut members, &checkers).unwrap();
    assert!(
        members[0].checker.is_empty(),
        "an account is given no checker"
    );
    assert_eq!(members[1].checker, R1_NOW);
    assert_eq!(members[2].checker, K1_NOW);
    // The library's function, and no other rule: the same hashes.
    assert_eq!(checkers.for_key(&p256()), Ok(R1_NOW.into()));
    assert_eq!(checkers.for_key(&k1()), Ok(K1_NOW.into()));
    assert!(!members.iter().any(is_new_key));
    let sent = set_record_args("acme-llc", &members, 1, 1, false, 86_400).unwrap();
    assert_eq!(claimed(&sent), [(R1_NOW, p256()), (K1_NOW, k1())]);
}

/// THE FAULT: the checker of a key that STAYS replaced by the hash of the
/// code its type's checker account holds now (the service takes a key
/// under other 32 bytes for a new key, and the key could never be given
/// back the hash it had). A key that came with 32 bytes is taken as it was
/// read, whatever the list says of its type.
#[test]
fn a_key_that_came_with_its_checker_is_taken_as_it_was_read_and_never_replaced() {
    let checkers = list(THREE);
    assert_ne!(STORED, R1_NOW);
    let mut members = vec![key(&STORED, p256()), key(&[], p256())];
    assert_eq!(
        members.iter().map(is_new_key).collect::<Vec<_>>(),
        [false, true]
    );
    settle_new_keys(&mut members, &checkers).unwrap();
    assert_eq!(members[0].checker, STORED);
    assert_eq!(members[1].checker, R1_NOW);
    // Where no member is new, the list is not looked at: an empty one changes nothing.
    let mut stays = vec![key(&STORED, p256())];
    settle_new_keys(&mut stays, &psibase::Checkers::default()).unwrap();
    assert_eq!(stays[0].checker, STORED);
}

/// THE FAULT: a new key given a made-up hash where the list has no checker
/// for its type, or the other members settled while one could not be.
/// Nothing is settled, and the words say why, in the library's words.
#[test]
fn a_new_key_is_refused_in_words_where_the_list_has_no_checker_for_its_type() {
    // Only `verify-r1` is listed: a secp256k1 key has no checker on this chain.
    let one = list("one entry");
    let mut members = vec![key(&[], p256()), key(&[], k1())];
    let before = members.clone();
    assert_eq!(
        settle_new_keys(&mut members, &one).unwrap_err().text(),
        "a new key cannot be made a member: this chain has no checker for that type of key (its \
         node lists no code for `verify-k1`): no transaction can be signed with such a key here"
    );
    assert_eq!(
        members, before,
        "nothing is settled where one key cannot be"
    );
    assert!(settle_new_keys(&mut members, &psibase::Checkers::default()).is_err());
    assert!(settle_new_keys(&mut members, &list("the empty list")).is_err());
    // Bytes that are no key of a type any checker takes.
    let mut not_a_key = vec![key(&[], vec![4, 5, 6])];
    assert_eq!(
        settle_new_keys(&mut not_a_key, &list(THREE))
            .unwrap_err()
            .text(),
        "a new key cannot be made a member: no verify service takes this kind of key"
    );
    assert!(not_a_key[0].checker.is_empty());
}

/// THE FAULT: a stored hash of 32 zero bytes read as a key's checker (in a
/// claim they mean "no code": the node's list is refused for such an
/// entry by its reader), or packed as one. The record is not read, and the
/// member is not packed; each says so in words.
#[test]
fn a_checker_of_32_zero_bytes_is_refused_where_a_record_is_read_and_where_a_member_is_packed() {
    let record = |checker: serde_json::Value| {
        serde_json::json!({
            "account": "acme-llc",
            "members": [
                { "account": "alice", "checker": null, "key": null, "level": "approve", "label": "" },
                { "account": null, "checker": checker, "key": "0aff10", "level": "approve", "label": "safe" },
            ],
        })
    };
    assert_eq!(
        read_record(&record(serde_json::json!(vec![0; 32])))
            .unwrap_err()
            .text(),
        "the shared-account service's answer: a checker of 32 zero bytes, which name no code"
    );
    // (Any other 32 bytes are a hash, also with zeros among them: here all but the last.)
    let mut nearly = [0u8; 32];
    nearly[31] = 1;
    let read = read_record(&record(serde_json::json!(nearly))).unwrap();
    assert_eq!(read.members[1].checker, nearly);

    assert_eq!(
        set_record_args("acme-llc", &[key(&[0; 32], p256())], 1, 1, false, 0)
            .unwrap_err()
            .text(),
        "a key's checker is 32 zero bytes, which name no code"
    );
}

// ---------------------------------------------------------------------------
// The plugin, called as the broker would stamp a call, with the host played.

/// What the played host answers.
struct Host<'a> {
    /// The node's list of checkers: its bytes, or the words the call fails with.
    list: Result<&'a [u8], &'a str>,
    /// A query whose text holds the first is answered the second (an
    /// answer's text), or fails with its words. The first that fits.
    queries: Vec<(&'a str, Result<&'a str, &'a str>)>,
}

/// What the played host saw of one call.
#[derive(Default)]
struct Seen {
    /// What the plugin asked of the host, in order (queries by the text
    /// that picked their answer).
    asked: Vec<String>,
    /// The actions it handed over to be signed and sent, if it did.
    submitted: Option<Vec<psibase_client_plugin::host::Action>>,
}

impl Host<'_> {
    /// Delivers a call and serves the host's part until it is answered. A
    /// `submit` is taken down and ends in a failure of its own (nothing is
    /// sent anywhere): what was handed over is what the test reads.
    fn call(
        &self,
        from: &str,
        origin: &str,
        request: u64,
        method: &str,
        body: Vec<u8>,
    ) -> (Result<Vec<u8>, String>, Seen) {
        let mut seen = Seen::default();
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        for _ in 0..100 {
            for envelope in broker::sent() {
                if envelope.in_reply_to == Some(request) {
                    let answer = if envelope.method == OK {
                        Ok(envelope.body)
                    } else {
                        Err(String::from_utf8_lossy(&envelope.body).to_string())
                    };
                    return (answer, seen);
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let fail = |words: &str| {
                    broker::reply(
                        plugin,
                        envelope.request,
                        ERROR,
                        psio::to_pssz(&words.to_string()),
                    )
                };
                match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "query") => {
                        let asked = String::from_utf8_lossy(&envelope.body).to_string();
                        let (which, answer) = self
                            .queries
                            .iter()
                            .find(|(text, _)| asked.contains(text))
                            .unwrap_or_else(|| panic!("the plugin asked the service: {asked}"));
                        seen.asked.push(format!("query {which}"));
                        match answer {
                            Ok(answer) => broker::reply(
                                plugin,
                                envelope.request,
                                OK,
                                psio::to_pssz(&answer.as_bytes().to_vec()),
                            ),
                            Err(words) => fail(words),
                        }
                    }
                    (HOST, "key_checkers") => {
                        seen.asked.push("key_checkers".to_string());
                        match self.list {
                            Ok(bytes) => broker::reply(
                                plugin,
                                envelope.request,
                                OK,
                                psio::to_pssz(&bytes.to_vec()),
                            ),
                            Err(words) => fail(words),
                        }
                    }
                    (HOST, "submit") => {
                        seen.asked.push("submit".to_string());
                        seen.submitted = Some(
                            psio::from_pssz::<(Vec<psibase_client_plugin::host::Action>,)>(
                                &envelope.body,
                            )
                            .unwrap()
                            .0,
                        );
                        fail("the played host sends nothing");
                    }
                    // (Neither has a result: the reply carries no bytes.)
                    (HOST, "present") | (HOST, "dismiss") => {
                        seen.asked.push(envelope.method.clone());
                        broker::reply(plugin, envelope.request, OK, Vec::new());
                    }
                    // (The service's events, followed from the login on.)
                    (HOST, "subscribe") | (HOST, "sleep") => {}
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                }
            }
        }
        panic!("no answer to {method} from {from}");
    }
}

fn signed_in() {
    broker::reset();
    broker::login(plugin, "alice", APP, "c0ffee");
    broker::sent();
}

/// `propose_set_record` for acme-llc with `members`, called by the app's
/// own view.
fn propose(host: &Host, request: u64, members: Vec<Member>) -> (Result<Vec<u8>, String>, Seen) {
    host.call(
        VIEW,
        APP,
        request,
        "propose_set_record",
        psio::to_pssz(&(
            "acme-llc".to_string(),
            members,
            1u8,
            1u8,
            false,
            86_400u32,
            "a key".to_string(),
        )),
    )
}

/// The keys of the `setRecord` inside the one `propose` handed over.
fn keys_submitted(seen: &Seen) -> Vec<([u8; 32], Vec<u8>)> {
    let actions = seen
        .submitted
        .as_ref()
        .expect("a transaction was handed over");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, psibase_client_plugin::method!("propose"));
    let (_, held, ..) = psio::from_pssz::<Propose>(&actions[0].data).unwrap();
    assert_eq!(held.len(), 1);
    claimed(&held[0].rawData)
}

/// THE FAULT: the plugin's `propose_set_record` sending a new key under
/// anything but the hash the node lists for its type's checker NOW (it did
/// not read the list, or read it and did not use it); or reading the list
/// for a record with no new key, or replacing a key that stays.
#[test]
fn a_proposed_record_carries_a_new_key_under_the_lists_hash_and_a_kept_key_as_it_was_read() {
    signed_in();
    let bytes = list_bytes(THREE);
    let host = Host {
        list: Ok(bytes.as_slice()),
        queries: Vec::new(),
    };
    // A new key beside a key that stays: the list is asked once, before anything is handed over.
    let (_, seen) = propose(
        &host,
        11,
        vec![person("alice"), key(&STORED, p256()), key(&[], k1())],
    );
    assert_eq!(seen.asked, ["key_checkers", "submit"]);
    assert_eq!(keys_submitted(&seen), [(STORED, p256()), (K1_NOW, k1())]);

    // No new key: the list is not asked, and the key goes as it was read.
    let (_, seen) = propose(&host, 12, vec![person("alice"), key(&STORED, p256())]);
    assert_eq!(seen.asked, ["submit"]);
    assert_eq!(keys_submitted(&seen), [(STORED, p256())]);
}

/// THE FAULT: a record with a new key handed over to be signed where the
/// key's checker could not be had: the list has no checker for its type,
/// the list could not be read, or the reader refuses it. Nothing is handed
/// over, and the person is told why: in the library's words, in the host's
/// own, in the reader's.
#[test]
fn nothing_is_sent_where_a_new_key_cannot_be_given_its_checker() {
    signed_in();
    let members = || vec![person("alice"), key(&[], k1())];
    let said = |list: Result<&[u8], &str>, request: u64| {
        let host = Host {
            list,
            queries: Vec::new(),
        };
        let (answer, seen) = propose(&host, request, members());
        assert_eq!(seen.asked, ["key_checkers"], "nothing is handed over");
        answer.unwrap_err()
    };
    // Only `verify-r1` is listed.
    assert_eq!(
        said(Ok(list_bytes("one entry").as_slice()), 21),
        "a new key cannot be made a member: this chain has no checker for that type of key (its \
         node lists no code for `verify-k1`): no transaction can be signed with such a key here"
    );
    // The node's own empty list: this chain has no checker of keys.
    assert_eq!(
        said(Ok(&[][..]), 22),
        "a new key cannot be made a member: this chain has no checker for that type of key (its \
         node lists no code for `verify-k1`): no transaction can be signed with such a key here"
    );
    // The list could not be read: the host's words, as they came.
    assert_eq!(
        said(
            Err("the node did not say which code checks a key (503): busy"),
            23
        ),
        "the node did not say which code checks a key (503): busy"
    );
    // The reader refuses the answer.
    assert_eq!(
        said(Ok(list_bytes("one byte short").as_slice()), 24),
        "the node's list of this chain's checkers cannot be read: \
         its 119 bytes are no whole number of 40-byte entries"
    );
}

fn send() -> Vec<Act> {
    vec![Act {
        sender: "acme-llc".to_string(),
        service: "union-vote".to_string(),
        method: "vote".to_string(),
        data: vec![7, 0, 0, 0, 1],
    }]
}

const MAY_APPROVE: &str = r#"{"data":{"mayAct":"approve"}}"#;
const RECORD: &str = r#"{"data":{"record":{"account":"acme-llc","status":"ok","members":[],"membersHidden":true,"invited":[],"definedBy":null,"approvalsNeeded":2,"approvers":3,"public":false,"controlNeeded":3,"lifetime":604800,"changes":1,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}"#;

/// A send of acme-llc wrapped for the host, the person's word given on the
/// own page, and the send asked once more: what the page was told while it
/// waited, and what the host is answered in the end.
///
/// `record`: the service's answer to the record, or the words that read
/// fails with. `standing`: its answer to how the person stands to the
/// account, or the words that read fails with; none: it must not be asked
/// (it is asked only where the record did not come).
fn wrap_and_say(
    record: Result<&str, &str>,
    standing: Option<Result<&str, &str>>,
) -> (WrapAsk, Wrapped) {
    signed_in();
    let mut queries = vec![("mayAct(", Ok(MAY_APPROVE)), ("record(", record)];
    queries.extend(standing.map(|standing| ("standing(", standing)));
    let host = Host {
        list: Err("the list is not asked while a send is wrapped"),
        queries,
    };
    let args = || psio::to_pssz(&("acme-llc".to_string(), String::new(), send()));
    let (answer, seen) = host.call(HOST, "home", 31, "wrap", args());
    assert!(
        answer
            .as_ref()
            .is_err_and(|said| said.starts_with("needs-user: auth-multi ")),
        "{answer:?}"
    );
    let mut asked = vec!["query mayAct(", "query record("];
    asked.extend(standing.map(|_| "query standing("));
    asked.push("present");
    assert_eq!(seen.asked, asked);
    let id = wrap_id("acme-llc", "alice", &send());
    let (waiting, _) = host.call(VIEW, APP, 32, "pending_wrap", psio::to_pssz(&(id.clone(),)));
    let ask = psio::from_pssz::<Option<WrapAsk>>(&waiting.unwrap())
        .unwrap()
        .expect("the send that waits");
    let (said, _) = host.call(
        VIEW,
        APP,
        33,
        "answer_wrap",
        psio::to_pssz(&(id, true, "posters".to_string(), 0u32)),
    );
    said.expect("the person's word is taken");
    let (answer, _) = host.call(HOST, "home", 34, "wrap", args());
    let wrapped = psio::from_pssz::<Wrapped>(&answer.expect("the send, wrapped")).unwrap();
    (ask, wrapped)
}

/// THE FAULT: a record that could not be read while a send was wrapped
/// dropped: the page then shows "0 of 0" as if that were the account's
/// rule, and nobody is told that anything failed. The send still becomes
/// the one `propose`; the words of the failed read go to the page that
/// asks the person and, with the answer, to the host.
#[test]
fn a_record_that_could_not_be_read_goes_with_the_wrapped_send_in_the_reads_words() {
    let (ask, wrapped) = wrap_and_say(
        Err("the node did not answer (504)"),
        Some(Err("the node did not answer (504)")),
    );
    let unread = "acme-llc's record could not be read: the node did not answer (504)";
    assert_eq!(ask.unread, unread);
    assert_eq!(
        (ask.approvals_needed, ask.approvers, ask.lifetime),
        (0, 0, 0)
    );
    // The route is kept: one `propose`, the person's.
    assert_eq!(wrapped.kind, "parent-actions");
    assert_eq!(wrapped.actions.len(), 1);
    assert_eq!(
        (
            wrapped.actions[0].sender.as_str(),
            wrapped.actions[0].method.as_str()
        ),
        ("alice", "propose")
    );
    assert_eq!(wrapped.reason, unread);
}

/// THE FAULT: TWO STATES IN ONE SENTENCE. A record that WAS ANSWERED and
/// cannot be read (here: a member that is a key without its checker) went
/// with the send as "acme-llc's record could not be read: ...", the
/// sentence of a read that FAILED. Whoever is told that asks again; this
/// record comes again as it is. Each has a sentence of its own, also where
/// what follows the colon is the same words.
#[test]
fn a_record_that_was_answered_and_cannot_be_read_is_not_said_as_a_read_that_failed() {
    const HALF_A_KEY: &str = r#"{"data":{"record":{"account":"acme-llc","status":"ok","members":[{"account":"","checker":null,"key":"02ab","level":"approve","label":""}],"membersHidden":false,"invited":[],"definedBy":null,"approvalsNeeded":2,"approvers":3,"public":false,"controlNeeded":3,"lifetime":604800,"changes":1,"changed":"2026-12-14T02:15:00Z","yourLevel":"approve"}}}"#;
    let why = "the shared-account service's answer: a key without its checker, or a checker \
               without a key";

    // The record came, and the standing is not asked: nothing failed.
    let (ask, wrapped) = wrap_and_say(Ok(HALF_A_KEY), None);
    let broken = format!("acme-llc's record was answered and cannot be read: {why}");
    assert_eq!(ask.unread, broken);
    assert_eq!(wrapped.reason, broken);
    // No number of half a record is shown as the rule, and the route is kept.
    assert_eq!(
        (ask.approvals_needed, ask.approvers, ask.lifetime),
        (0, 0, 0)
    );
    assert_eq!(wrapped.kind, "parent-actions");

    // A read that FAILED with the same words.
    let (ask, wrapped) = wrap_and_say(Err(why), Some(Err(why)));
    let failed = format!("acme-llc's record could not be read: {why}");
    assert_eq!(ask.unread, failed);
    assert_eq!(wrapped.reason, failed);
}

/// What the service answers to `standing(account)`.
const NOT_MEMBER: &str = r#"{"data":{"standing":"not-member"}}"#;
const NO_SESSION: &str = r#"{"data":{"standing":"no-session"}}"#;
const NO_RECORD: &str = r#"{"data":{"standing":"no-record"}}"#;
const MEMBER: &str = r#"{"data":{"standing":"member"}}"#;
/// Its refusal of a record to somebody who is not one of the account's
/// people, as an answer's text.
const REFUSED: &str = r#"{"errors":[{"message":"not authorized: only a member of the account"}]}"#;

/// The cases nothing is said of, because nothing failed: the record was
/// read (its numbers are the page's, and nothing more is asked), or the
/// service does not show it to this person, BY ITS OWN ANSWER to how the
/// person stands to the account.
#[test]
fn nothing_is_said_of_a_record_that_was_read_or_is_not_shown() {
    let (ask, wrapped) = wrap_and_say(Ok(RECORD), None);
    assert_eq!(ask.unread, "");
    assert_eq!(
        (ask.approvals_needed, ask.approvers, ask.lifetime),
        (2, 3, 604_800)
    );
    assert_eq!(
        (wrapped.kind.as_str(), wrapped.reason.as_str()),
        ("parent-actions", "")
    );

    let (ask, wrapped) = wrap_and_say(Ok(REFUSED), Some(Ok(NOT_MEMBER)));
    assert_eq!(ask.unread, "");
    assert_eq!((ask.approvals_needed, ask.approvers), (0, 0));
    assert_eq!(wrapped.reason, "");
}

/// THE FAULT: "NOT SHOWN" TAKEN FROM THE WORDS OF A FAILURE. The refusal's
/// sentence was looked for in what the read failed with; a read that
/// failed for another reason and carried the phrase, and a query that
/// arrived with nobody's session (which the service refused in that same
/// sentence), then said nothing: the page showed "0 of 0" and the person
/// went on untold. Only the service's answer `not-member` says nothing.
/// The same refusal with any other standing, and a failure that holds the
/// phrase, go with the send as what they are.
#[test]
fn a_refusal_or_a_failure_that_holds_the_phrase_is_said_unless_the_service_says_not_a_member() {
    // NOBODY SIGNED IN where the service was asked.
    let (ask, wrapped) = wrap_and_say(Ok(REFUSED), Some(Ok(NO_SESSION)));
    let unread = "acme-llc's record could not be read: the shared-account service was asked with \
                  nobody signed in";
    assert_eq!(ask.unread, unread);
    assert_eq!(wrapped.reason, unread);
    assert_eq!((ask.approvals_needed, ask.approvers), (0, 0));

    // THE SERVICE HAS NO RECORD OF THE ACCOUNT.
    let (ask, wrapped) = wrap_and_say(Ok(REFUSED), Some(Ok(NO_RECORD)));
    let unread = "The shared-account service has no record of acme-llc.";
    assert_eq!(ask.unread, unread);
    assert_eq!(wrapped.reason, unread);

    // A FAILURE THAT HOLDS THE PHRASE, and no answer to the standing.
    let carries = "the node answered 500: service 'board-rules' aborted with message: not \
                   authorized: only a member of the account";
    let (ask, wrapped) = wrap_and_say(Err(carries), Some(Err(carries)));
    let unread = format!("acme-llc's record could not be read: {carries}");
    assert_eq!(ask.unread, unread);
    assert_eq!(wrapped.reason, unread);

    // The refusal itself, where the service says the person IS one of the
    // account's people, or does not say: the read failed.
    let refusal = "acme-llc's record could not be read: not authorized: only a member of the \
                   account";
    for standing in [
        Ok(MEMBER),
        Ok(REFUSED),
        Ok(r#"{"data":{"standing":"shown"}}"#),
    ] {
        let (ask, wrapped) = wrap_and_say(Ok(REFUSED), Some(standing));
        assert_eq!(ask.unread, refusal, "{standing:?}");
        assert_eq!(wrapped.reason, refusal, "{standing:?}");
    }
}
