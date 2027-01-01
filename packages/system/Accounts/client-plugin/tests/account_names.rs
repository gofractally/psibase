//! What an account given by its number is called (`accountNames`): the
//! field of the plugin's live schema that is answered by the HOST'S word.
//! The plugin reads no name of the chain itself: it asks its host
//! (`account_names`, the one way from a number to a name) and believes
//! what comes only where it is a name of the number asked.
//!
//! Against a played host whose answers about names are the plugin
//! library's own played host (tests/common: the rule every host keeps, over
//! the accounts a case registers), which notes every call the plugin makes.

mod common;

use accounts_client_plugin::api::live::MAX_ACCOUNT_NAMES;
use common::*;
use psibase::AccountNumber;
use psio::pssz::RawString;
use psio::PsszPack;
use serde_json::{json, Value};

/// A name whose number does not give it back (every name this long is
/// hashed), and another.
const LONG: &str = "abcdefghijklmnopqrstuvwx";
const OTHER: &str = "zyxwvutsrqponmlkjihgfedc";

fn number(text: &str) -> AccountNumber {
    AccountNumber::from_exact(text).unwrap_or_else(|_| panic!("`{text}` is no account"))
}

/// The query's variables: the accounts of these numbers, in this order.
/// (A number is written as its own text: the name, or `#` and 13
/// characters; the null account's is the empty text.)
fn numbered(numbers: &[AccountNumber]) -> String {
    let texts: Vec<String> = numbers.iter().map(AccountNumber::text).collect();
    json!({ "accounts": texts }).to_string()
}

fn values(numbers: &[AccountNumber]) -> Vec<u64> {
    numbers.iter().map(|number| number.value).collect()
}

/// The bytes kept beside this file for the tests of a page that asks the
/// field (`tests/fixtures/`, written again with `PSIO_WRITE_FIXTURES=1`):
/// that page's own prepared request is held to the request kept here, and
/// its reader reads the answer kept here.
fn kept(name: &str, bytes: &[u8]) {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let file = format!("{folder}/{name}.bin");
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin is asked or says changed; write the file again and run the dock's tests"
    );
}

/// THE REQUEST AND THE ANSWER THE DOCK'S TESTS READ: the field asked about
/// a registered long name, a name its number gives back and a long name
/// nobody registered, in that order, and what the plugin answers (the
/// first's spelling, the second's own name, null: the dock's test reads the
/// kept answer as that).
#[test]
fn the_request_and_the_answer_kept_for_a_pages_tests_are_the_plugins_own() {
    let mut host = Host::start();
    let asked = [host.names.register(LONG), number("alice1"), number(OTHER)];
    let request = Prepared::new(ACCOUNT_NAMES).request(&numbered(&asked));
    kept("account-names.request", &request);
    let open = host.open(request);
    kept("account-names.answer", &host.item(open).answer);
}

#[test]
fn each_account_is_named_at_the_place_it_was_asked_at_and_null_where_no_name_is_registered() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    // (Nobody registered the other long name: its number has no name.)
    let (_, said) = host.now_with(
        ACCOUNT_NAMES,
        &numbered(&[number(OTHER), number("alice"), long]),
    );
    // The host answers the text of the number (`#...`) for an account with
    // no registered name: that is no name, and the field says null.
    assert_eq!(
        said,
        json!({ "data": { "accountNames": [null, "alice", LONG] } })
    );
}

#[test]
fn the_host_is_asked_once_for_all_the_numbers_that_do_not_give_their_name_back() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    let other = host.names.register(OTHER);
    let asked = [long, number("alice"), other, long, number("bob")];
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&asked));
    assert_eq!(
        said,
        json!({ "data": { "accountNames": [LONG, "alice", OTHER, LONG, "bob"] } })
    );
    // ONE call of the host: the two numbers that need asking, each once,
    // in the order met. A number that gives its own name back is asked of
    // nobody.
    assert_eq!(host.name_calls, [values(&[long, other])]);
    // And the plugin read nothing of the node itself.
    assert!(host.node_reads.is_empty(), "{:?}", host.node_reads);
}

#[test]
fn a_numbered_account_is_its_primarys_name_and_its_number() {
    let mut host = Host::start();
    host.names.register(LONG);
    let third = number(&format!("{LONG}+3"));
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&[third, number("alice+2")]));
    assert_eq!(
        said,
        json!({ "data": { "accountNames": [format!("{LONG}+3"), "alice+2"] } })
    );
    // The host is asked about the numbered account itself.
    assert_eq!(host.name_calls, [values(&[third])]);
}

#[test]
fn what_the_host_says_is_believed_only_where_it_is_a_name_of_the_number_asked() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    let other = host.names.register(OTHER);
    let third = number("thirdthirdthirdthird0003");
    // A host that does not keep the rule: another account's name that a
    // number gives back, another account's registered name, and text that
    // is no name at all.
    host.names.host_says(long.value, Some("alice"));
    host.names.host_says(other.value, Some(LONG));
    host.names.host_says(third.value, Some("Not A Name"));
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&[long, other, third]));
    // None of it is said of the account asked about.
    assert_eq!(
        said,
        json!({ "data": { "accountNames": [null, null, null] } })
    );
}

#[test]
fn the_null_account_has_no_name_and_nobody_is_asked_about_it() {
    let mut host = Host::start();
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&[AccountNumber::new(0)]));
    assert_eq!(said, json!({ "data": { "accountNames": [null] } }));
    assert!(host.name_calls.is_empty(), "{:?}", host.name_calls);
}

/// Two selections of the field in one query (and a third for the cases
/// that want one), with more numbers between them than the host names in
/// one call.
const SEVERAL: &str = "query($first: [AccountNumber!]!, $second: [AccountNumber!]!, \
                       $third: [AccountNumber!]!) { \
                       first: accountNames(accounts: $first) \
                       second: accountNames(accounts: $second) \
                       third: accountNames(accounts: $third) }";

fn several(first: &[AccountNumber], second: &[AccountNumber], third: &[AccountNumber]) -> String {
    let texts = |numbers: &[AccountNumber]| -> Vec<String> {
        numbers.iter().map(AccountNumber::text).collect()
    };
    json!({ "first": texts(first), "second": texts(second), "third": texts(third) }).to_string()
}

/// So many registered accounts with long names: their names and numbers.
fn registered(host: &mut Host, many: usize) -> (Vec<String>, Vec<AccountNumber>) {
    let names: Vec<String> = (0..many)
        .map(|n| format!("shopshopshopshopshop{n:04}"))
        .collect();
    let numbers = names.iter().map(|name| host.names.register(name)).collect();
    (names, numbers)
}

#[test]
fn more_numbers_than_the_field_answers_about_is_its_failure_in_a_plain_sentence() {
    let mut host = Host::start();
    let (_, numbers) = registered(&mut host, MAX_ACCOUNT_NAMES + 1);
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&numbers));
    // The field fails: it is not answered for the first 64 of them.
    assert_eq!(
        (&said["data"]["accountNames"], &said["errors"][0]["message"]),
        (
            &json!(null),
            &json!("accountNames answers about at most 64 accounts in one query; 65 were named")
        )
    );
    assert!(
        host.name_calls.is_empty(),
        "the host is not asked for a query that is refused: {:?}",
        host.name_calls
    );
}

#[test]
fn more_numbers_across_selections_than_the_host_names_at_once_are_asked_in_several_calls() {
    let mut host = Host::start();
    let (names, first) = registered(&mut host, MAX_ACCOUNT_NAMES);
    let second = [host.names.register(LONG), host.names.register(OTHER)];
    let (_, said) = host.now_with(SEVERAL, &several(&first, &second, &[]));
    assert_eq!(
        said["data"],
        json!({ "first": names, "second": [LONG, OTHER], "third": [] })
    );
    // The most the host names in one call, then the rest, in the order
    // the query names them.
    assert_eq!(host.name_calls, [values(&first), values(&second)]);
}

/// The words of a host that could not read the node.
const NO_ANSWER: &str = "host: the names could not be read: the node did not answer";

#[test]
fn a_later_call_that_fails_fails_every_selection_that_needs_the_host_and_the_rest_is_not_asked() {
    let mut host = Host::start();
    // Three calls' worth of numbers, and the second call fails.
    let (_, numbers) = registered(&mut host, 2 * MAX_ACCOUNT_NAMES);
    let (first, second) = numbers.split_at(MAX_ACCOUNT_NAMES);
    let third = [host.names.register(LONG)];
    host.names_instead.insert(1, Err(NO_ANSWER.to_string()));
    let (_, said) = host.now_with(SEVERAL, &several(first, second, &third));
    // No selection is answered: not the first from the call that came,
    // and each fails in the host's words.
    let failures: Vec<&Value> = said["errors"]
        .as_array()
        .expect("the failures")
        .iter()
        .map(|failure| &failure["message"])
        .collect();
    assert_eq!(
        (&said["data"], failures),
        (
            &json!({ "first": null, "second": null, "third": null }),
            vec![&json!(NO_ANSWER); 3]
        )
    );
    assert_eq!(
        host.name_calls.len(),
        2,
        "after a call that failed the host is not asked for the rest"
    );
}

#[test]
fn a_selection_that_needs_nobody_is_answered_where_the_host_could_not_say() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    host.names_instead.insert(0, Err(NO_ANSWER.to_string()));
    let (_, said) = host.now_with(
        SEVERAL,
        &several(&[long], &[number("alice"), number("bob")], &[]),
    );
    // The numbers that give their own names back were asked of nobody.
    assert_eq!(
        said["data"],
        json!({ "first": null, "second": ["alice", "bob"], "third": [] })
    );
}

#[test]
fn a_host_that_could_not_say_is_the_fields_failure_in_words_and_never_nulls() {
    let no_such_call = psibase_client_plugin::Error::unknown_method("account_names")
        .message()
        .to_string();
    let cases: Vec<(Result<Vec<String>, String>, String)> = vec![
        // The host could not read the node.
        (Err(NO_ANSWER.to_string()), NO_ANSWER.to_string()),
        // A host without the call: it could not be asked, which is not
        // "no name is registered".
        (Err(no_such_call.clone()), no_such_call),
        // An answer of another number of names than were asked.
        (
            Ok(vec![LONG.to_string()]),
            "the host answered another number of account names than were asked".to_string(),
        ),
    ];
    // Each as it is seen: what the field says, the failure's words, and how
    // often the host was asked.
    let mut seen = Vec::new();
    let mut expected = Vec::new();
    for (host_says, words) in cases {
        let mut host = Host::start();
        let asked = [host.names.register(LONG), host.names.register(OTHER)];
        host.names_instead.insert(0, host_says);
        let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&asked));
        seen.push((
            said["data"]["accountNames"].clone(),
            said["errors"][0]["message"].clone(),
            host.name_calls.len(),
        ));
        expected.push((Value::Null, json!(words), 1));
    }
    assert_eq!(seen, expected);
}

#[test]
fn with_nobody_signed_in_the_field_fails_in_the_schemas_word_and_the_host_is_not_asked() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    host.sign_in("");
    let (_, said) = host.now_with(ACCOUNT_NAMES, &numbered(&[long]));
    assert_eq!(
        (&said["data"]["accountNames"], &said["errors"][0]["message"]),
        (&json!(null), &json!("not-signed-in"))
    );
    assert!(
        host.name_calls.is_empty(),
        "the host is not asked for nobody: {:?}",
        host.name_calls
    );
}

#[test]
fn what_the_host_said_when_the_query_was_opened_stands_while_it_is_open_and_a_later_query_asks_anew(
) {
    let mut host = Host::start();
    let names = Prepared::new(ACCOUNT_NAMES);
    let asked = names.request(&numbered(&[number(OTHER)]));
    let open = host.open(asked.clone());
    assert_eq!(
        names.read(&host.item(open).answer),
        json!({ "data": { "accountNames": [null] } })
    );
    // The name is registered, and the open query is evaluated again
    // (another app asks: a row of the plugin's own is written).
    host.names.register(OTHER);
    needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    // The open query is as of its opening: no item is sent, and the host
    // is not asked again.
    assert_eq!((host.items(open).len(), host.name_calls.len()), (0, 1));
    // A query opened now asks the host anew, and says the name: the plugin
    // keeps what the host said for no longer than the query that asked.
    let later = host.open(asked);
    assert_eq!(
        (names.read(&host.item(later).answer), host.name_calls.len()),
        (json!({ "data": { "accountNames": [OTHER] } }), 2)
    );
}

/// The field beside the one that is read of the chain, in one query.
const WITH_AUTH_SERVICES: &str = "query($numbers: [AccountNumber!]!, $names: [String!]!) { \
                                  accountNames(accounts: $numbers) \
                                  authServices(accounts: $names) }";

// The shape of what the accounts service answers the plugin's query of
// auth services, as tests/auth_services.rs holds it to the service's own
// vector.
#[derive(PsszPack)]
struct Account {
    auth_service: RawString,
}

#[derive(PsszPack)]
struct Data {
    get_accounts: Vec<Option<Account>>,
}

/// That answer about one account whose signing is done by `auth-sig`.
fn one_auth_service() -> Vec<u8> {
    let data = psio::to_pssz(&Data {
        get_accounts: vec![Some(Account {
            auth_service: b"auth-sig".as_slice().into(),
        })],
    });
    let mut answer = vec![0];
    answer.extend((data.len() as u32).to_le_bytes());
    answer.extend(data);
    answer
}

#[test]
fn names_alone_are_not_followed_and_of_no_block() {
    // Names the host was asked for: as of the query's opening, and the
    // host's word comes with no block.
    let mut host = Host::start();
    let long = host.names.register(LONG);
    let (item, _) = host.now_with(ACCOUNT_NAMES, &numbered(&[long]));
    assert_eq!((item.followed, item.block, item.pending), (false, 0, false));
    // Numbers that give their own names back: nobody was asked, and the
    // answer is marked the same (one rule for the field, whatever it names).
    let (item, _) = host.now_with(ACCOUNT_NAMES, &numbered(&[number("alice")]));
    assert_eq!((item.followed, item.block, item.pending), (false, 0, false));
}

#[test]
fn names_beside_a_read_of_the_chain_are_both_answered_and_of_that_reads_block() {
    let mut host = Host::start();
    let long = host.names.register(LONG);
    host.node.push_back(Ok((one_auth_service(), 7)));
    let (item, said) = host.now_with(
        WITH_AUTH_SERVICES,
        &json!({ "numbers": [long.text()], "names": ["alice"] }).to_string(),
    );
    assert_eq!(
        said,
        json!({ "data": { "accountNames": [LONG], "authServices": ["auth-sig"] } })
    );
    assert_eq!((item.followed, item.block, item.pending), (false, 7, false));
}
