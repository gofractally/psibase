//! Whom an account's signing is done by (`authServices`): the one field of
//! the plugin's live schema that is of the chain, and of no decision of
//! the person's. Against a played host that notes every read of the node
//! the plugin makes (tests/common).
//!
//! THE MAKER AND THE READER ARE HELD TO THE ACCOUNTS SERVICE'S OWN VECTOR
//! (`../test/vectors/accounts-pql.json`): what the query service's own test
//! wrote from the running service. The file is read here; no case carries a
//! copy of its bytes. THE PAIR THIS PLUGIN IS HELD TO IS `prepared`: the
//! query whose text names no account, the names its parameter, so that the
//! query is the same bytes for every account. The case's first pair
//! (`request`, `answer`) is the same selection with the names written in
//! the text, which this plugin does not ask.

mod common;

use accounts_client_plugin::api::live::MAX_AUTH_SERVICES;
use accounts_client_plugin::chain;
use common::*;
use psibase_client_plugin::host::PQL;
use psio::pssz::RawString;
use psio::PsszPack;
use serde_json::{json, Value};

/// The query's variables: these accounts, in this order.
fn named(accounts: &[String]) -> String {
    json!({ "accounts": accounts }).to_string()
}

fn names(of: &[&str]) -> Vec<String> {
    of.iter().map(|name| name.to_string()).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

/// The pair of the vector's one case that this plugin is held to: its
/// `prepared`, with the names it is asked with, its `request` and `answer`.
fn pair() -> Value {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../test/vectors/accounts-pql.json"
    );
    let text = std::fs::read_to_string(file).unwrap_or_else(|_| panic!("{file}"));
    let whole: Value = serde_json::from_str(&text).expect("the vector is JSON");
    let cases = whole["cases"].as_array().expect("`cases`");
    let name = "the auth service of two accounts and of a name that is no account's";
    let case = cases
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("{file} has no case named `{name}`"));
    case["prepared"].clone()
}

fn member<'a>(of: &'a Value, name: &str) -> &'a str {
    of[name]
        .as_str()
        .unwrap_or_else(|| panic!("the pair has no `{name}`"))
}

/// The accounts the vector's case asks about, in its order, and what its
/// rule says of them: alice's auth service, none for a name no account
/// has, bob's.
const ASKED: [&str; 3] = ["alice", "nobody", "bob"];
const SAID: [Option<&str>; 3] = [Some("auth-any"), None, Some("auth-delg")];

/// The body of the vector's answer.
fn the_answer() -> Vec<u8> {
    unhex(member(&pair(), "answer"))
}

/// The request the plugin's one maker writes for `accounts`.
fn request_for(accounts: &[String]) -> Vec<u8> {
    chain::request(accounts).expect("the names fit a request")
}

/// THE FAULTS THIS CATCHES: a request that is not, byte for byte, the one
/// the accounts service's own test sent for the names of the file, in the
/// file's order (the names handed on in another order, one left out, the
/// names written into the query where the file gives them as its
/// parameter, another selection).
#[test]
fn the_request_for_the_vectors_accounts_is_the_vectors_request_byte_for_byte() {
    let pair = pair();
    // The names the file's request was asked with, in the file's order.
    let accounts: Vec<String> = pair["values"]["accountNames"]
        .as_array()
        .expect("`values.accountNames`")
        .iter()
        .map(|name| name.as_str().expect("a name").to_string())
        .collect();
    assert_eq!(hex(&request_for(&accounts)), member(&pair, "request"));
}

// An answer of the test's own writing, for the cases that ask about other
// accounts than the vector's: the shape of what the accounts service
// answers the plugin's query. It is held to the vector where the vector's
// answer is read: it writes the file's answer for the file's case, byte
// for byte.
#[derive(PsszPack)]
struct Account {
    auth_service: RawString,
}

#[derive(PsszPack)]
struct Data {
    get_accounts: Vec<Option<Account>>,
}

/// The answer that names these auth services, each in the bytes given.
fn answer_in_bytes(auth_services: &[Option<&[u8]>]) -> Vec<u8> {
    let data = psio::to_pssz(&Data {
        get_accounts: auth_services
            .iter()
            .map(|named| {
                named.map(|auth_service| Account {
                    auth_service: auth_service.into(),
                })
            })
            .collect(),
    });
    let mut answer = vec![0];
    answer.extend((data.len() as u32).to_le_bytes());
    answer.extend(data);
    answer
}

fn answer_of(auth_services: &[Option<&str>]) -> Vec<u8> {
    let bytes: Vec<Option<&[u8]>> = auth_services
        .iter()
        .map(|named| named.map(str::as_bytes))
        .collect();
    answer_in_bytes(&bytes)
}

/// An answer that says the field at the query's first place failed: no
/// data, and the error.
fn failed(message: &str) -> Vec<u8> {
    let errors = vec![psio::graphql::FieldError {
        message: message.to_string(),
        path: vec![0],
    }];
    let mut answer = vec![0, 0, 0, 0, 0];
    answer.extend(psio::to_pssz(&errors));
    answer
}

/// THE FAULTS THIS CATCHES: a reader that reads the service's answer
/// otherwise than the file's rule says (the place of a name no account has
/// dropped, or filled; the two services swapped; another member read).
#[test]
fn the_vectors_answer_is_read_as_the_vector_says() {
    let said: Vec<Option<String>> = SAID.iter().map(|named| named.map(str::to_string)).collect();
    assert_eq!(chain::read(&the_answer()), Ok(said));
    // (And the test's own writing of an answer is the file's, for the
    // file's case.)
    assert_eq!(hex(&answer_of(&SAID)), member(&pair(), "answer"));
}

#[test]
fn the_accounts_named_are_asked_about_in_one_request_and_answered_in_the_order_asked() {
    let mut host = Host::start();
    host.node.push_back(Ok((the_answer(), 7)));
    let (item, said) = host.now_with(AUTH_SERVICES, &named(&names(&ASKED)));
    // Each at the place it was asked at: null where no account has the name.
    assert_eq!(
        said,
        json!({ "data": { "authServices": ["auth-any", null, "auth-delg"] } })
    );
    // ONE read of the node for all three: the compiled query the plugin's
    // one maker writes, and no text.
    assert_eq!(
        host.node_reads,
        [(PQL.to_string(), request_for(&names(&ASKED)))]
    );
    // As of the block it was read at, and nothing of it waits.
    assert_eq!((item.block, item.pending), (7, false));
}

#[test]
fn a_decision_written_while_the_query_is_open_reads_nothing_again_and_sends_no_item() {
    let mut host = Host::start();
    host.node.push_back(Ok((the_answer(), 7)));
    let of_chain = host.open(Prepared::new(AUTH_SERVICES).request(&named(&names(&ASKED))));
    host.item(of_chain);
    let read = host.node_reads.len();
    // Another app asks: a row of the plugin's own is written, and every
    // open query is evaluated again.
    needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    // What the open query read of the chain is its own: it is not read
    // again, and what it says is what it said.
    assert!(host.items(of_chain).is_empty());
    assert_eq!(host.node_reads.len(), read, "{:?}", host.node_reads);
}

#[test]
fn a_query_opened_later_reads_anew_and_each_answer_is_of_its_own_read() {
    let mut host = Host::start();
    let query = Prepared::new(AUTH_SERVICES);
    let asked = query.request(&named(&names(&ASKED)));
    host.node.push_back(Ok((the_answer(), 7)));
    let first = host.open(asked.clone());
    let one = host.item(first);
    // Bob's signing is done by another service by the time the second
    // query is opened.
    host.node.push_back(Ok((
        answer_of(&[Some("auth-any"), None, Some("auth-sig")]),
        9,
    )));
    let second = host.open(asked);
    let two = host.item(second);
    assert_eq!(host.node_reads.len(), 2, "each query has a read of its own");
    assert_eq!(
        [
            query.read(&one.answer)["data"]["authServices"].clone(),
            query.read(&two.answer)["data"]["authServices"].clone()
        ],
        [
            json!(["auth-any", null, "auth-delg"]),
            json!(["auth-any", null, "auth-sig"])
        ]
    );
    // Each as of the block of its own read.
    assert_eq!([one.block, two.block], [7, 9]);
    // The first is not told what the second read: it is as of its opening.
    assert!(host.items(first).is_empty());
}

#[test]
fn a_node_that_was_not_read_or_gave_no_answer_is_the_fields_failure_in_words_and_never_nulls() {
    let answer = the_answer();
    let mut refused = vec![1];
    refused.extend(b"the query is too large");
    let cut = answer[..answer.len() - 1].to_vec();
    let not_text: [Option<&[u8]>; 3] = [Some(b"auth-any"), None, Some(&[0xff, 0xfe])];
    let cases: Vec<(Result<(Vec<u8>, u32), String>, &str)> = vec![
        // The host could not read the node.
        (
            Err("failed: the node did not answer".to_string()),
            "failed: the node did not answer",
        ),
        // The service refused the request; it has other definitions than
        // the plugin is built for; it could not answer the field.
        (
            Ok((refused, 7)),
            "the accounts service refused the request: the query is too large",
        ),
        (
            Ok((vec![2], 7)),
            "the accounts service's schema is not the one this plugin was built for",
        ),
        (
            Ok((failed("the table could not be read"), 7)),
            "the accounts service could not answer getAccounts: the table could not be read",
        ),
        // Bytes that are no answer: none, the answer cut short, and an
        // answer with neither data nor a field that failed.
        (
            Ok((Vec::new(), 7)),
            "the accounts service's answer is no answer: the answer is not a pql response",
        ),
        (
            Ok((cut, 7)),
            "the accounts service's answer is no answer: the answer is not a pql response",
        ),
        (
            Ok((vec![0, 0, 0, 0, 0], 7)),
            "the accounts service's answer has no data",
        ),
        // An auth service named in bytes that are no text.
        (
            Ok((answer_in_bytes(&not_text), 7)),
            "the accounts service named an auth service in bytes that are no text",
        ),
        // An answer about another number of accounts than were asked about.
        (
            Ok((answer_of(&[Some("auth-any"), None]), 7)),
            "the accounts service answered about 2 accounts where 3 were asked about",
        ),
    ];
    // Each as it is seen: what the field says, the failure's words, and how
    // often the node was asked.
    let mut seen = Vec::new();
    let mut expected = Vec::new();
    for (node, words) in cases {
        let mut host = Host::start();
        host.node.push_back(node);
        let (_, said) = host.now_with(AUTH_SERVICES, &named(&names(&ASKED)));
        seen.push((
            said["data"]["authServices"].clone(),
            said["errors"][0]["message"].clone(),
            host.node_reads.len(),
        ));
        expected.push((json!(null), json!(words), 1));
    }
    assert_eq!(seen, expected);
}

#[test]
fn what_is_no_accounts_name_goes_into_no_request_and_is_null_at_its_place() {
    let mut host = Host::start();
    host.node.push_back(Ok((the_answer(), 7)));
    // Among the three: text with a space and a capital, and the empty text.
    let accounts = names(&["alice", "Not A Name", "nobody", "", "bob"]);
    let (_, said) = host.now_with(AUTH_SERVICES, &named(&accounts));
    assert_eq!(
        said,
        json!({ "data": { "authServices": ["auth-any", null, null, null, "auth-delg"] } })
    );
    // The accounts service was asked about the three names.
    assert_eq!(
        host.node_reads,
        [(PQL.to_string(), request_for(&names(&ASKED)))]
    );
}

#[test]
fn an_account_named_twice_is_asked_about_once_and_answered_at_both_places() {
    let mut host = Host::start();
    host.node.push_back(Ok((the_answer(), 7)));
    let accounts = names(&["alice", "nobody", "bob", "alice", "bob"]);
    let (_, said) = host.now_with(AUTH_SERVICES, &named(&accounts));
    assert_eq!(
        said,
        json!({ "data": { "authServices": ["auth-any", null, "auth-delg", "auth-any", "auth-delg"] } })
    );
    assert_eq!(
        host.node_reads,
        [(PQL.to_string(), request_for(&names(&ASKED)))]
    );
}

#[test]
fn what_is_of_the_chain_is_not_followed_even_where_nothing_was_read_for_it() {
    // Nothing but text that is no account's: nothing is asked of the node.
    let mut host = Host::start();
    let (item, said) = host.now_with(AUTH_SERVICES, &named(&names(&["Not A Name", ""])));
    assert_eq!(said, json!({ "data": { "authServices": [null, null] } }));
    assert!(host.node_reads.is_empty(), "{:?}", host.node_reads);
    // The field is of the chain all the same: nothing tells the plugin
    // when what it says changes, and the answer says so.
    assert!(!item.followed);
}

/// Two selections of the field in one query, with more names between them
/// than one request of the accounts service is made for.
const TWICE: &str = "query($first: [String!]!, $second: [String!]!) { \
                     first: authServices(accounts: $first) second: authServices(accounts: $second) }";

/// The most names one request is for, and what the node answers about them.
fn the_most() -> (Vec<String>, Vec<u8>) {
    let accounts = (0..MAX_AUTH_SERVICES).map(|n| format!("shop{n}")).collect();
    let every: Vec<Option<&str>> = vec![Some("auth-sig"); MAX_AUTH_SERVICES];
    (accounts, answer_of(&every))
}

#[test]
fn more_accounts_across_selections_than_one_request_is_for_are_read_in_several() {
    let (first, every) = the_most();
    let second = names(&ASKED);
    let mut host = Host::start();
    host.node.push_back(Ok((every, 7)));
    host.node.push_back(Ok((the_answer(), 7)));
    let (_, said) = host.now_with(
        TWICE,
        &json!({ "first": first, "second": second }).to_string(),
    );
    assert_eq!(
        said["data"]["first"],
        json!(vec!["auth-sig"; MAX_AUTH_SERVICES])
    );
    assert_eq!(
        said["data"]["second"],
        json!(["auth-any", null, "auth-delg"])
    );
    // The most one request is for, then the rest, in the order the query
    // names them.
    assert_eq!(
        host.node_reads,
        [
            (PQL.to_string(), request_for(&first)),
            (PQL.to_string(), request_for(&second)),
        ]
    );
}

#[test]
fn what_was_read_in_several_requests_is_as_of_the_oldest_of_them() {
    let (first, every) = the_most();
    let second = names(&["alice", "bob"]);
    let mut host = Host::start();
    host.node.push_back(Ok((every, 9)));
    host.node
        .push_back(Ok((answer_of(&[Some("auth-any"), Some("auth-delg")]), 7)));
    let (item, said) = host.now_with(
        TWICE,
        &json!({ "first": first, "second": second }).to_string(),
    );
    assert_eq!(said["data"]["second"], json!(["auth-any", "auth-delg"]));
    assert_eq!(item.block, 7);
}

#[test]
fn a_later_request_that_fails_fails_every_selection_and_nothing_is_asked_again() {
    let (first, every) = the_most();
    let mut host = Host::start();
    host.node.push_back(Ok((every, 9)));
    host.node
        .push_back(Err("failed: the node did not answer".to_string()));
    let (_, said) = host.now_with(
        TWICE,
        &json!({ "first": first, "second": names(&ASKED) }).to_string(),
    );
    // Neither selection is answered from the first request alone.
    assert_eq!(said["data"], json!({ "first": null, "second": null }));
    assert_eq!(
        [&said["errors"][0]["message"], &said["errors"][1]["message"]],
        ["failed: the node did not answer"; 2]
    );
    assert_eq!(host.node_reads.len(), 2);
}

#[test]
fn names_that_do_not_fit_one_request_are_refused_in_words() {
    // (No query reaches this: the field answers about 64 accounts at most,
    // and an account's name is short. The maker says so for itself.)
    let long = vec!["a".repeat(1 << 16)];
    assert_eq!(
        chain::request(&long),
        Err(
            "the accounts named do not fit one request: the parameter values are larger than a request can carry"
                .to_string()
        )
    );
}

#[test]
fn more_accounts_than_the_field_answers_about_is_its_failure_in_a_plain_sentence() {
    let mut host = Host::start();
    let accounts: Vec<String> = (0..=MAX_AUTH_SERVICES)
        .map(|n| format!("shop{n}"))
        .collect();
    let (_, said) = host.now_with(AUTH_SERVICES, &named(&accounts));
    // The field fails: it is not answered for the first 64 of them.
    assert_eq!(said["data"]["authServices"], json!(null));
    assert_eq!(
        said["errors"][0]["message"],
        "authServices answers about at most 64 accounts in one query; 65 were named"
    );
    assert!(
        host.node_reads.is_empty(),
        "nothing is read for a query that is refused: {:?}",
        host.node_reads
    );
}

#[test]
fn with_nobody_signed_in_the_field_fails_in_the_schemas_word_and_nothing_is_read() {
    let mut host = Host::start();
    host.sign_in("");
    let (_, said) = host.now_with(AUTH_SERVICES, &named(&["alice".to_string()]));
    assert_eq!(said["data"]["authServices"], json!(null));
    assert_eq!(said["errors"][0]["message"], "not-signed-in");
    assert!(
        host.node_reads.is_empty(),
        "nothing is read for nobody: {:?}",
        host.node_reads
    );
}

#[test]
fn a_query_of_the_persons_decisions_alone_reads_nothing_of_the_node_and_is_followed() {
    let mut host = Host::start();
    let (item, said) = host.now_with(REQUESTS, "{}");
    assert_eq!(said["data"]["requests"], json!([]));
    // Of this device's rows: of no block, and every change of them arrives
    // by itself.
    assert_eq!((item.followed, item.block, item.pending), (true, 0, false));
    assert!(
        host.node_reads.is_empty(),
        "the node is not read for what the plugin holds itself: {:?}",
        host.node_reads
    );
}
