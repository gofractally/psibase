//! THE LIVE QUERY OF AUTH-SIG'S PLUGIN (`live(query)`,
//! gofractally/psibase#2712): `status(account)`, `partnerOf` and `waiting`,
//! answered from what the plugin holds and again when the service's event
//! says that something a query selects changed. Against a played host: no
//! node and no broker.
//!
//! Held here:
//! - WHAT IS ANSWERED, member by member: the values the service's own file
//!   says are stored (packages/system/AuthSig/test/vectors/record-pql.json,
//!   `recovery.records`: plain values, written beside the bytes the
//!   service answered). The host answers the file's bytes;
//! - WHAT MAKES THE SERVICE BE ASKED: the first query that selects a part;
//!   an event that names an account, at the event's block; a query that is
//!   opened on what no event keeps. And what never does: blocks, time,
//!   another service's event, a second query on what is held;
//! - WHAT AN ITEM SAYS OF ITSELF: the block, and whether changes made
//!   elsewhere arrive by themselves;
//! - A FAILURE is the field's, in words, and never an empty list;
//! - WHO MAY OPEN ONE: auth-sig's own view.
//!
//! A TIME is compared as the chain's text of it and a key's CHECKER as
//! lower-case hex, as the file writes both ([`told`]): the answer has a
//! time as seconds since 1970 and a checker as bytes. Bytes are written
//! ONE way in the text of a response: an array of numbers, one a byte, as
//! the published schema says of a checker, a list of `Int` ([`bytes`]
//! takes nothing else).

mod common;

use auth_sig_record::List;
use common::{
    at, body, changed, checker_list, list_case, list_request, member, named, no_record, now,
    own_answer, own_request, pages_of, recovery, refusal_of, text, unhex, Host, Prepared, Says,
    CHANGED, SERVICE, UI, VIEW,
};
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::kind;
use psibase_client_plugin::AccountNumber;
use serde_json::{json, Value};

// ------------------------------------------------------------ the queries

const KEY: &str = "checker checkerAccount sequence ending";

/// Every member of a status, as a view that shows all of it selects them.
fn members() -> String {
    format!(
        "account state since until signIn {{ {KEY} }} owner {{ {KEY} }} partner \
         pauseSeconds freezeSeconds \
         pending {{ kind owner {{ {KEY} }} signIn {{ {KEY} }} partner pauseSeconds \
         freezeSeconds requested }} \
         priorOwners {{ key {{ {KEY} }} expires paused }} \
         recoveryRequests {{ id owner {{ {KEY} }} signIn {{ {KEY} }} requested }}"
    )
}

/// `status(account)`, every member.
fn status_query() -> Prepared {
    Prepared::new(&format!(
        "query ($account: String!) {{ status(account: $account) {{ {} }} }}",
        members()
    ))
}

/// One of the two lists, every member of each account.
fn list_query(field: &str) -> Prepared {
    Prepared::new(&format!("{{ {field} {{ {} }} }}", members()))
}

/// The values of `status_query`: the signed-in account's own.
const OWN: &str = r#"{"account": ""}"#;
/// The same, of the file's frozen account.
const FRANK: &str = r#"{"account": "frank"}"#;

// ------------------------------------------- what the file says is stored

/// The hash of the code that checks the keys of the file's records, and of
/// the first of `frank`'s two sets of new keys.
const CHECKER: &str = "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";
/// The hash of OTHER code, which checks the keys of `frank`'s second set of
/// new keys. No account of a list these tests give the node holds it.
const OTHER_CHECKER: &str = "191c49b64864b6bae37c2a7fbb0251431b9f430d6b729697ef690b036898e7ad";

/// The hash of code that checks no key of the file's records.
const K1: &str = "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476";

/// The node's list of checkers in these tests: `verify-r1` holds the code
/// of [`CHECKER`], and `verify-k1` code that checks no key of the file.
fn checkers() -> Vec<u8> {
    checker_list(&[("verify-k1", K1), ("verify-r1", CHECKER)])
}

/// The name the file's keys' checker is shown under with that list.
fn r1() -> Value {
    json!("verify-r1")
}

/// The names of the file's cases of the two lists.
const ALL_ON_ONE_PAGE: &str = "every account of the partner, on one page";
const WAITING: &str =
    "the accounts that wait for the partner: one paused, one frozen with two sets of new keys";
const NOTHING_WAITS: &str = "nothing waits for the partner";

/// The one page of a case of the file that has one.
fn page(list: List, case: &str) -> Vec<u8> {
    let pages = pages_of(&list_case(list, case));
    assert_eq!(pages.len(), 1, "{case}");
    pages[0].clone()
}

/// The names of the accounts a case of the file lists, in its order.
fn listed(list: List, case: &str) -> Vec<String> {
    member(&list_case(list, case), "accounts")
        .as_array()
        .expect("`accounts`")
        .iter()
        .map(|account| account.as_str().expect("a name").to_string())
        .collect()
}

/// What the file says is stored of `account`: its record, and its sets of
/// new keys.
fn stored(account: &str) -> Value {
    member(&recovery(), "records")
        .as_array()
        .expect("`records`")
        .iter()
        .find(|of| of["record"]["account"] == account)
        .unwrap_or_else(|| panic!("the file stores nothing of `{account}`"))
        .clone()
}

/// The last 8 characters of the base64 text of a key the file has as hex,
/// without padding: what a screen shows to tell two keys apart. Worked out
/// here from the file's bytes, by no code of the plugin.
fn ending(key: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in unhex(key).chunks(3) {
        let bits = chunk
            .iter()
            .fold(0u32, |bits, byte| bits << 8 | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            text.push(char::from(ALPHABET[(bits >> (18 - 6 * at) & 63) as usize]));
        }
    }
    text[text.len().saturating_sub(8)..].to_string()
}

/// A key the file has (`checker`, `key`, `seq`) as the live schema says
/// one. Null: the file has none there.
///
/// `checker`: what the code of [`CHECKER`] is shown under. A key that the
/// file's other code checks ([`OTHER_CHECKER`]) has no name, whatever
/// `checker` is: no account of the tests' lists holds that code.
fn key(of: &Value, checker: &Value) -> Value {
    if of.is_null() {
        return Value::Null;
    }
    let shown = match text(of, "checker") {
        CHECKER => checker.clone(),
        OTHER_CHECKER => Value::Null,
        other => panic!("a key of the file is checked by code these tests do not know: {other}"),
    };
    json!({
        "checker": of["checker"],
        "checkerAccount": shown,
        "sequence": of["seq"],
        "ending": ending(text(of, "key")),
    })
}

/// How the sets of new keys of an account were read.
#[derive(Clone, Copy)]
enum Sets {
    /// By their ids alone: `status`.
    Ids,
    /// Whole: an account of a partner's list.
    Whole,
}

/// What the live schema says of `account`, from what the file says is
/// stored of it; the code of [`CHECKER`] shown under `checker` ([`key`]).
fn status(account: &str, sets: Sets, checker: &Value) -> Value {
    let stored = stored(account);
    let record = &stored["record"];
    let pending = match &record["pending"] {
        Value::Null => Value::Null,
        pending => json!({
            "kind": pending["kind"],
            "owner": key(&pending["owner"], checker),
            "signIn": key(&pending["active"], checker),
            "partner": pending["partner"],
            "pauseSeconds": pending["pauseSeconds"],
            "freezeSeconds": pending["freezeSeconds"],
            "requested": pending["requested"],
        }),
    };
    let prior: Vec<Value> = member(record, "priorOwners")
        .as_array()
        .expect("`priorOwners`")
        .iter()
        .map(|prior| {
            json!({
                "key": key(prior, checker),
                "expires": prior["expires"],
                "paused": prior["paused"],
            })
        })
        .collect();
    let requests: Vec<Value> = member(&stored, "recoveryRequests")
        .as_array()
        .expect("`recoveryRequests`")
        .iter()
        .map(|set| match sets {
            Sets::Ids => json!({
                "id": set["id"], "owner": null, "signIn": null, "requested": null,
            }),
            Sets::Whole => json!({
                "id": set["id"],
                "owner": key(&set["owner"], checker),
                "signIn": key(&set["active"], checker),
                "requested": set["time"],
            }),
        })
        .collect();
    json!({
        "account": record["account"],
        "state": record["state"],
        "since": record["stateSince"],
        "until": record["stateUntil"],
        "signIn": key(&record["active"], checker),
        "owner": key(&record["owner"], checker),
        "partner": record["partner"],
        "pauseSeconds": record["pauseSeconds"],
        "freezeSeconds": record["freezeSeconds"],
        "pending": pending,
        "priorOwners": prior,
        "recoveryRequests": requests,
    })
}

/// An answer's data as it is compared with the file: a time as the chain's
/// text of it, a checker as lower-case hex. Everything else as it is.
fn told(value: &Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .iter()
                .map(|(name, member)| {
                    let member = match name.as_str() {
                        "since" | "until" | "requested" | "expires" => time(member),
                        "checker" => bytes(member),
                        _ => told(member),
                    };
                    (name.clone(), member)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(told).collect()),
        other => other.clone(),
    }
}

/// Seconds since 1970 as the chain writes that time. (Null stays null.)
fn time(seconds: &Value) -> Value {
    match seconds.as_i64() {
        Some(seconds) => json!(auth_sig_record::Time::of_seconds(seconds)
            .expect("a time that has a text")
            .text()),
        None => seconds.clone(),
    }
}

/// Bytes as lower-case hex. The text of a response writes bytes one way:
/// an array of numbers, one a byte. Anything else (a string of hex, a
/// number that is no byte, null) is not that form and fails here.
fn bytes(written: &Value) -> Value {
    let numbers = written
        .as_array()
        .unwrap_or_else(|| panic!("bytes are an array of numbers: {written}"));
    json!(numbers
        .iter()
        .map(|number| {
            let byte = number
                .as_u64()
                .filter(|byte| *byte <= 255)
                .unwrap_or_else(|| panic!("{number} is no byte: {written}"));
            format!("{byte:02x}")
        })
        .collect::<String>())
}

// --------------------------------------------------------------- the hosts

fn answer(request: &[u8], answer: Vec<u8>) -> (Vec<u8>, Says) {
    (request.to_vec(), Says::Answer(answer))
}

/// `account` signed in, whose record the service answers as the file has
/// it. The host, and the request of the own record.
fn signed_in(account: &str) -> (Host, Vec<u8>) {
    let own = own_request(account);
    let mut host = Host::start_as(account, &[answer(&own, own_answer(account))]);
    host.checker_list = checkers();
    (host, own)
}

/// `pat` signed in, the recovery partner of the file's three accounts: the
/// service holds no record of `pat` itself, answers its two lists with the
/// file's pages, and `frank`'s record to whoever asks. The host, and the
/// requests of the two lists and of `frank`'s record.
fn pat() -> (Host, [Vec<u8>; 3]) {
    let own = own_request("pat");
    let accounts = list_request(List::Accounts, "pat");
    let waiting = list_request(List::Waiting, "pat");
    let frank = own_request("frank");
    let mut host = Host::start_as(
        "pat",
        &[
            answer(&own, no_record()),
            answer(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE)),
            answer(&waiting, page(List::Waiting, WAITING)),
            answer(&frank, own_answer("frank")),
        ],
    );
    host.checker_list = checkers();
    (host, [accounts, waiting, frank])
}

// --------------------------------------------------------------- the tests

/// THE FAULTS THIS CATCHES: a member told from another member of the
/// record (the sign-in key as the owner's, a replaced key as the current
/// one, the freeze window as the pause); a set of new keys left out, or
/// told with keys that were not read; a key's checker told as a name, or
/// under the name of an account that does not hold its code; the own
/// record asked of the service again though the sign-in's subscription
/// answered it; the node's list of checkers asked once for every query;
/// anything read because blocks passed.
#[test]
fn the_own_status_is_what_the_sign_in_read_member_by_member() {
    let (mut host, _) = signed_in("frank");
    let all = status_query();
    let page = host.watch(&all, OWN);
    let item = host.item(page);
    assert_eq!(all.failure(&item.answer), None);
    let said = all.data(&item.answer);
    assert_eq!(
        told(&said),
        json!({ "status": status("frank", Sets::Ids, &r1()) })
    );
    // (What that comparison is with, so that it is not two times nothing:
    // frank is frozen, has a replaced owner key, and two sets of new keys
    // wait, whose ids are not in a row.)
    let frank = &said["status"];
    assert_eq!(
        (&frank["state"], &frank["until"], &frank["partner"]),
        (&json!("frozen"), &Value::Null, &json!("pat"))
    );
    assert_eq!(
        (&frank["owner"]["ending"], &frank["signIn"]["ending"]),
        (&json!("RUVFRUVA"), &json!("RkZGRkZA"))
    );
    assert_eq!(frank["priorOwners"][0]["key"]["ending"], "R0dHR0dA");
    assert_eq!(
        frank["recoveryRequests"],
        json!([
            {"id": 1, "owner": null, "signIn": null, "requested": null},
            {"id": 3, "owner": null, "signIn": null, "requested": null},
        ])
    );
    assert_eq!(stored("frank")["record"]["owner"]["checker"], CHECKER);
    // (And as the response's text has those 32 bytes: 32 numbers.)
    assert_eq!(frank["owner"]["checker"], json!(unhex(CHECKER)));
    assert_eq!(unhex(CHECKER).len(), 32);
    // As of the block the sign-in's subscription was answered at; changes
    // arrive by themselves; nothing of it waits for the chain.
    assert_eq!((item.block, item.pending, item.followed), (40, false, true));
    // The service was asked nothing beside that subscription, and the node
    // for its list of checkers once.
    let asked = |host: &Host| {
        (
            host.subscriptions.len(),
            host.reads.len(),
            host.queries.len(),
            host.checkers,
        )
    };
    assert_eq!(asked(&host), (1, 0, 0, 1));

    // The same query from a second page, and the account asked by its
    // name: the same answer from what is held.
    let second = host.watch(&all, OWN);
    assert_eq!(host.item(second).answer, item.answer);
    let by_name = host.watch(&all, FRANK);
    assert_eq!(host.item(by_name).answer, item.answer);
    // A query that selects less is answered from the same record.
    let less = Prepared::new(r#"{ status(account: "") { state recoveryRequests { id } } }"#);
    let third = host.watch(&less, "{}");
    assert_eq!(
        less.data(&host.item(third).answer),
        json!({"status": {"state": "frozen", "recoveryRequests": [{"id": 1}, {"id": 3}]}})
    );
    assert_eq!(asked(&host), (1, 0, 0, 1));

    // Blocks pass, with nothing of the service in them: nothing is read
    // and nothing more is said to anybody.
    host.next_block(vec![]);
    host.next_block(vec![]);
    for open in [page, second, by_name, third] {
        assert!(host.items(open).is_empty());
    }
    assert_eq!(asked(&host), (1, 0, 0, 1));
}

/// THE FAULTS THIS CATCHES: an event that names the account and has
/// nothing read (the page shows the keys from before a change of keys), or
/// has it read at no block (a node that is behind answers the record from
/// before); two events of one block read twice; "no record" told as a
/// failure, or the record from before shown under it; the node's list of
/// checkers kept as it was when a record with other keys arrives; another
/// service's event, or one that names another account, taken for it.
#[test]
fn an_event_that_names_the_account_has_its_status_answered_again_as_of_that_block() {
    let (mut host, own) = signed_in("heidi");
    let all = status_query();
    let page = host.watch(&all, OWN);
    let first = host.item(page);
    let heidi = json!({ "status": status("heidi", Sets::Ids, &r1()) });
    assert_eq!(told(&all.data(&first.answer)), heidi);
    assert_eq!(
        all.data(&first.answer)["status"]["owner"]["ending"],
        "QUFBQUFA"
    );
    assert_eq!(host.checkers, 1);
    assert!(host.read_since().is_empty());

    // The service holds no record of her any more, and says so.
    host.answers(&own, no_record());
    let block = host.next_block(vec![changed("heidi")]);
    assert_eq!(host.read_since(), [at(&own, block)]);
    let item = host.item(page);
    assert_eq!(all.failure(&item.answer), None);
    assert_eq!(all.data(&item.answer), json!({ "status": null }));
    assert_eq!((item.block, item.followed), (block, true));
    // (No key is shown: the node's list is not asked for.)
    assert_eq!(host.checkers, 1);

    // The record is there again. Two events of one block that name her are
    // one read; and what is held of a record is another than before, so
    // the node's list of checkers is read again with it.
    host.answers(&own, own_answer("heidi"));
    let block = host.next_block(vec![changed("heidi"), changed("heidi")]);
    assert_eq!(host.read_since(), [at(&own, block)]);
    let item = host.item(page);
    assert_eq!(told(&all.data(&item.answer)), heidi);
    assert_eq!((item.block, item.followed), (block, true));
    assert_eq!(host.checkers, 2);

    // Not the service's event of her: another service's with the same bit
    // and data, another bit of the service's, an event that names another
    // account. Nothing is read, and nothing is said.
    host.next_block(vec![
        body("tokens", UI | CHANGED, &named("heidi")),
        body(SERVICE, UI | (CHANGED << 1), &named("heidi")),
        changed("grace"),
    ]);
    assert!(host.read_since().is_empty());
    assert!(host.items(page).is_empty());
    assert_eq!(host.checkers, 2);
}

/// THE FAULTS THIS CATCHES: a list read at the sign-in for everybody, or
/// both lists read for a query that selects one; an account of a list told
/// with another account's record, or without the sets of new keys that
/// wait, or with their keys left out (a partner could not tell which set
/// to let in); an event that names one of the partner's accounts and has
/// no list read, or only the one the account was in; a list read for an
/// event that names the partner itself.
#[test]
fn a_list_is_read_when_a_query_first_selects_it_and_again_when_an_event_names_an_account() {
    let (mut host, [accounts, waiting, _]) = pat();
    assert!(host.read_since().is_empty());

    // Every account pat is the recovery partner of.
    let partner_of = list_query("partnerOf");
    let first = host.watch(&partner_of, "{}");
    let item = host.item(first);
    assert_eq!(host.read_since(), [now(&accounts)]);
    assert_eq!(partner_of.failure(&item.answer), None);
    let all: Vec<Value> = listed(List::Accounts, ALL_ON_ONE_PAGE)
        .iter()
        .map(|account| status(account, Sets::Whole, &r1()))
        .collect();
    assert_eq!(all.len(), 3);
    assert_eq!(
        told(&partner_of.data(&item.answer)),
        json!({ "partnerOf": all })
    );
    assert_eq!((item.block, item.followed), (host.block, true));
    assert_eq!(host.checkers, 1);

    // Those of them that wait: grace, paused, with what she asked for; and
    // frank, frozen, with two sets of new keys, each with its own keys.
    let waits = list_query("waiting");
    let second = host.watch(&waits, "{}");
    let item = host.item(second);
    assert_eq!(host.read_since(), [now(&waiting)]);
    let said = waits.data(&item.answer);
    assert_eq!(
        told(&said),
        json!({ "waiting": [
            status("grace", Sets::Whole, &r1()),
            status("frank", Sets::Whole, &r1()),
        ] })
    );
    let (grace, frank) = (&said["waiting"][0], &said["waiting"][1]);
    assert_eq!(
        (
            &grace["state"],
            &grace["pending"]["kind"],
            &grace["pending"]["pauseSeconds"]
        ),
        (&json!("paused"), &json!("delays"), &json!(172800))
    );
    assert_eq!(
        told(grace)["until"],
        stored("grace")["record"]["stateUntil"]
    );
    assert!(grace["until"].is_number(), "{grace}");
    assert_eq!(
        (
            &frank["recoveryRequests"][0]["id"],
            &frank["recoveryRequests"][0]["owner"]["ending"],
            &frank["recoveryRequests"][0]["signIn"]["ending"],
            &frank["recoveryRequests"][1]["id"],
            &frank["recoveryRequests"][1]["owner"]["ending"],
            &frank["recoveryRequests"][1]["signIn"]["ending"],
        ),
        (
            &json!(1),
            &json!("SEhISEhA"),
            &json!("SUlJSUlA"),
            &json!(3),
            &json!("SkpKSkpA"),
            &json!("S0tLS0tA"),
        )
    );
    // The second set's keys are checked by other code than every other key
    // of the file, and no account of the node's list holds that code: the
    // checker is told, its 32 bytes, and it has no name.
    assert_eq!(
        (
            &frank["recoveryRequests"][0]["owner"]["checkerAccount"],
            &frank["recoveryRequests"][1]["owner"]["checkerAccount"],
            &frank["recoveryRequests"][1]["signIn"]["checkerAccount"],
            &told(frank)["recoveryRequests"][1]["owner"]["checker"],
        ),
        (&r1(), &Value::Null, &Value::Null, &json!(OTHER_CHECKER))
    );
    // (Another list than what was held: the node's list is read with it.)
    assert_eq!(host.checkers, 2);
    assert!(host.items(first).is_empty());

    // grace's pause is ended and frank is let back in, in one block:
    // nothing waits any more. Both lists are read again, once each, at
    // that block, and each open query is answered once.
    host.answers(&waiting, page(List::Waiting, NOTHING_WAITS));
    let block = host.next_block(vec![changed("grace"), changed("frank")]);
    // (Each by the query that selects it: in whichever order they ask.)
    let reads = host.read_since();
    assert_eq!(reads.len(), 2, "{reads:?}");
    assert!(
        reads.contains(&at(&accounts, block)) && reads.contains(&at(&waiting, block)),
        "{reads:?}"
    );
    let item = host.item(second);
    assert_eq!(waits.failure(&item.answer), None);
    assert_eq!(waits.data(&item.answer), json!({ "waiting": [] }));
    assert_eq!((item.block, item.followed), (block, true));
    let item = host.item(first);
    assert_eq!(
        told(&partner_of.data(&item.answer)),
        json!({ "partnerOf": all })
    );
    assert_eq!(item.block, block);

    // An event that names pat itself is of its own record, which no open
    // query selects: nothing is read. And blocks pass.
    host.next_block(vec![changed("pat")]);
    host.next_block(vec![]);
    assert!(host.read_since().is_empty());
    assert!(host.items(first).is_empty() && host.items(second).is_empty());
}

/// THE FAULTS THIS CATCHES: the record of an account whose recovery
/// partner the person is told as "not followed" though the service tells
/// the partner of it, or not read again when the service does; the two
/// lists read for it; a second query on it reading it again though it is
/// kept; and the record held on after the last query on it was let go, so
/// that a query opened later shows it as it was.
#[test]
fn the_record_of_an_account_the_person_is_the_partner_of_is_followed_while_a_query_is_open() {
    let (mut host, [_, _, frank]) = pat();
    let all = status_query();
    let page = host.watch(&all, FRANK);
    let item = host.item(page);
    assert_eq!(host.read_since(), [now(&frank)]);
    assert_eq!(all.failure(&item.answer), None);
    assert_eq!(
        told(&all.data(&item.answer)),
        json!({ "status": status("frank", Sets::Ids, &r1()) })
    );
    // frank's recovery partner is pat: the service tells pat of frank.
    assert_eq!((item.block, item.followed), (host.block, true));

    // It does: frank's record is read again at that block, and no list
    // (none is selected by an open query).
    let block = host.next_block(vec![changed("frank")]);
    assert_eq!(host.read_since(), [at(&frank, block)]);
    let item = host.item(page);
    assert_eq!((item.block, item.followed), (block, true));
    // An event that names another account of pat's is not of frank.
    host.next_block(vec![changed("grace")]);
    assert!(host.read_since().is_empty());
    assert!(host.items(page).is_empty());

    // A second query on frank is answered from what is held.
    let second = host.watch(&all, FRANK);
    assert_eq!(host.item(second).answer, item.answer);
    assert!(host.read_since().is_empty());

    // Both are let go: frank's record is held no longer, and no event
    // that names frank has anything read.
    host.withdraw(page);
    host.withdraw(second);
    host.next_block(vec![changed("frank")]);
    assert!(host.read_since().is_empty());
    // A query that is opened later reads it.
    let third = host.watch(&all, FRANK);
    assert_eq!(host.read_since(), [now(&frank)]);
    assert_eq!(host.item(third).block, host.block);
}

/// THE FAULTS THIS CATCHES: the record of an account the service tells the
/// person nothing of shown as "followed" (a page would show a frozen
/// account as it was, for good, and say it is live); that record never
/// read again, also when the person navigates to it anew; or read again
/// with every block, or with every event that names somebody else.
#[test]
fn the_record_of_any_other_account_is_read_when_a_query_is_opened_and_says_it_is_not_followed() {
    let (mut host, own) = signed_in("heidi");
    let frank = own_request("frank");
    host.answers(&frank, own_answer("frank"));
    let all = status_query();

    // heidi is not frank's recovery partner: no event will come.
    let page = host.watch(&all, FRANK);
    let item = host.item(page);
    assert_eq!(host.read_since(), [now(&frank)]);
    assert_eq!(
        told(&all.data(&item.answer)),
        json!({ "status": status("frank", Sets::Ids, &r1()) })
    );
    assert_eq!((item.block, item.followed), (host.block, false));
    // Her own, beside it, is followed.
    let mine = host.watch(&all, OWN);
    assert!(host.item(mine).followed);

    // Blocks, and an event that names heidi: her own record is read, and
    // frank's is not.
    host.next_block(vec![]);
    let block = host.next_block(vec![changed("heidi")]);
    assert_eq!(host.read_since(), [at(&own, block)]);
    assert_eq!(host.item(mine).block, block);
    assert!(host.items(page).is_empty());

    // NAVIGATION: a query on frank that is opened reads frank again, once,
    // and both queries on frank say what was read, as of its block.
    let again = host.watch(&all, FRANK);
    assert_eq!(host.read_since(), [now(&frank)]);
    let item = host.item(again);
    assert_eq!((item.block, item.followed), (host.block, false));
    assert_eq!(host.item(page).answer, item.answer);
    assert!(host.items(mine).is_empty());
}

/// THE FAULTS THIS CATCHES: an open query that goes on saying "followed"
/// after the connection was lost; a plugin that reads to make up for the
/// events it does not get; a query that is opened then and shows what was
/// held from before the break as if it were current; and, when following
/// begins again, a list kept as it was held through the break.
#[test]
fn while_the_events_are_not_followed_an_item_says_so_and_a_query_that_is_opened_reads() {
    let (mut host, [accounts, _, _]) = pat();
    let partner_of = list_query("partnerOf");
    let page = host.watch(&partner_of, "{}");
    let first = host.item(page);
    assert!(first.followed);
    assert_eq!(
        (host.read_since(), host.checkers),
        (vec![now(&accounts)], 1)
    );

    // The connection is lost; the host holds the next subscription. The
    // open query says so, with what was held, and nothing is read.
    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    let item = host.item(page);
    assert_eq!(
        (item.followed, item.block, &item.answer),
        (false, first.block, &first.answer)
    );
    assert!(host.read_since().is_empty());

    // A query that is opened now reads the list it selects, once, and
    // says the same of itself. (The node's list of checkers has no event
    // at any time, and is not read for it.)
    let second = host.watch(&partner_of, "{}");
    assert_eq!(host.read_since(), [now(&accounts)]);
    assert!(!host.item(second).followed);
    assert_eq!(host.checkers, 1);
    host.items(page);

    // The node answers the new subscription, and its events begin: the
    // list is read once at the block of that answer, and each open query
    // says that it is followed again.
    host.block += 10;
    host.answer_subscription();
    let from = host.block;
    assert!(host.read_since().is_empty());
    host.next_block(vec![]);
    assert_eq!(host.read_since(), [at(&accounts, from)]);
    for open in [page, second] {
        let item = host.item(open);
        assert_eq!((item.followed, item.block), (true, host.block));
    }
    assert_eq!(host.checkers, 2);
}

/// THE FAULTS THIS CATCHES: a list the chain refuses told as an empty list
/// (a partner is shown that nothing waits); the refusal in the service's
/// words, or without its kind; a failed read asked again with every block;
/// a failure that stays for good, also for a query that is opened later;
/// and a key shown with its checker's name missing, as if no account held
/// the code, where the node's list could not be read.
#[test]
fn a_read_that_fails_is_the_fields_failure_and_a_query_that_is_opened_has_it_read_again() {
    let (mut host, [_, waiting, _]) = pat();
    // The chain refuses the list (it answers it to the partner's own
    // session alone): the file's refusal.
    host.answers(&waiting, refusal_of(List::Waiting));
    let waits = list_query("waiting");
    let first = host.watch(&waits, "{}");
    let item = host.item(first);
    assert_eq!(host.read_since(), [now(&waiting)]);
    assert_eq!(waits.data(&item.answer), json!({ "waiting": null }));
    assert_eq!(
        waits.failure(&item.answer).as_deref(),
        Some("not-signed-in: You are not signed in as pat.")
    );
    // (No key was to be shown.)
    assert_eq!(host.checkers, 0);
    // Blocks pass: it is not asked again.
    host.next_block(vec![]);
    assert!(host.read_since().is_empty() && host.items(first).is_empty());

    // The node's list of checkers cannot be read: 15 bytes are no list.
    host.answers(&waiting, page(List::Waiting, WAITING));
    host.checker_list = vec![7; 15];
    let second = host.watch(&waits, "{}");
    assert_eq!(host.read_since(), [now(&waiting)]);
    let item = host.item(second);
    assert_eq!(waits.data(&item.answer), json!({ "waiting": null }));
    assert_eq!(
        waits.failure(&item.answer).as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             its 15 bytes are no whole number of 16-byte entries"
        )
    );
    assert_eq!(host.checkers, 1);
    assert_eq!(host.item(first).answer, item.answer);

    // The node's list is one in which no account holds the keys' code:
    // the accounts are told, and each key's checker has no name.
    host.checker_list = checker_list(&[("verify-k1", K1)]);
    let third = host.watch(&waits, "{}");
    assert!(host.read_since().is_empty());
    assert_eq!(host.checkers, 2);
    let item = host.item(third);
    assert_eq!(waits.failure(&item.answer), None);
    assert_eq!(
        told(&waits.data(&item.answer)),
        json!({ "waiting": [
            status("grace", Sets::Whole, &Value::Null),
            status("frank", Sets::Whole, &Value::Null),
        ] })
    );
    for open in [first, second] {
        assert_eq!(host.item(open).answer, item.answer);
    }
}

/// THE FAULTS THIS CATCHES: an account whose name is hashed that a view
/// cannot open the status of (a list names it by the text of its number,
/// `#...`, and that is what a view asks with); that text read as another
/// account's number; text that is no account asked of the service as some
/// number, or failing without words.
#[test]
fn the_status_of_an_account_is_asked_by_its_name_or_by_the_text_of_its_number() {
    const HASHED: &str = "abcdefghijklmnopqrstuvwx";
    let as_listed = AccountNumber::from_text(HASHED).unwrap().text();
    assert!(as_listed.starts_with('#'), "{as_listed}");
    let (mut host, _) = signed_in("heidi");
    // (The request is made here from the spelling. The service holds no
    // record of that account.)
    let request = own_request(HASHED);
    host.answers(&request, no_record());
    let state = Prepared::new("query ($account: String!) { status(account: $account) { state } }");

    for asked in [as_listed.as_str(), HASHED] {
        let page = host.watch(&state, &json!({ "account": asked }).to_string());
        let item = host.item(page);
        assert_eq!(host.read_since(), [now(&request)], "{asked}");
        assert_eq!(state.failure(&item.answer), None, "{asked}");
        assert_eq!(
            state.data(&item.answer),
            json!({ "status": null }),
            "{asked}"
        );
        host.withdraw(page);
    }

    // Text that is no account: the field fails in words, and nothing is
    // asked of the service.
    for none in ["#frank", "Not A Name", "frank,grace"] {
        let page = host.watch(&state, &json!({ "account": none }).to_string());
        let item = host.item(page);
        assert_eq!(
            state.data(&item.answer),
            json!({ "status": null }),
            "{none}"
        );
        assert_eq!(
            state.failure(&item.answer),
            Some(format!("{none:?} is not an account")),
            "{none}"
        );
    }
    assert!(host.read_since().is_empty());
}

/// WHAT A CALLER THE LIVE QUERY IS NOT FOR IS ANSWERED: this sentence and
/// no other. It is written out here, not taken from what is tested.
const RULE: &str = "this is for auth-sig's own view: the account's sign-in and security page";

/// THE FAULT THIS CATCHES: a live query opened for another app (its plugin
/// or its view, in whatever chain of requests), which would be told the
/// person's keys, their recovery partner and which accounts wait for them,
/// and again with every change; or anything asked of the node on such a
/// caller's behalf.
#[test]
fn only_auth_sigs_own_view_opens_a_live_query() {
    let (mut host, [_, _, _]) = pat();
    let partner_of = list_query("partnerOf");
    for (from, origin, who) in [
        (
            "shop",
            "shop",
            "another app's plugin, asked by its own page",
        ),
        (
            "shop",
            SERVICE,
            "another app's plugin, in a chain auth-sig's own view began",
        ),
        ("shop/view", "shop", "another app's view"),
        (SERVICE, SERVICE, "a plugin that is no view, of this app"),
        (SERVICE, "shop", "this app's plugin, for another app's page"),
        (HOST, SERVICE, "the host"),
    ] {
        let open = host.open(origin, from, partner_of.request("{}"));
        assert_eq!(host.ended(open).as_deref(), Some(RULE), "{who}");
        assert!(host.items(open).is_empty(), "{who}");
    }
    assert!(host.reads.is_empty() && host.queries.is_empty() && host.other.is_empty());
    assert_eq!((host.subscriptions.len(), host.checkers), (1, 0));

    // The view it is for is answered.
    let open = host.open(SERVICE, VIEW, partner_of.request("{}"));
    assert_eq!(host.ended(open), None);
    assert_eq!(partner_of.failure(&host.item(open).answer), None);
}

/// THE FAULT THIS CATCHES: something asked of the host, or followed, for
/// a query with nobody signed in; such a query left without an answer; or
/// its failure told as "no record" or as an empty list.
#[test]
fn with_nobody_signed_in_every_field_fails_as_not_signed_in_and_nothing_is_asked() {
    let mut host = Host::held("", &[]);
    let status = status_query();
    for (query, values, field) in [
        (&status, OWN, "status"),
        (&status, FRANK, "status"),
        (&list_query("partnerOf"), "{}", "partnerOf"),
        (&list_query("waiting"), "{}", "waiting"),
    ] {
        let open = host.watch(query, values);
        let item = host.item(open);
        assert_eq!(query.data(&item.answer)[field], Value::Null, "{field}");
        assert_eq!(
            query.failure(&item.answer).as_deref(),
            Some("not-signed-in"),
            "{field}"
        );
        assert_eq!((item.block, item.pending, item.followed), (0, false, false));
    }
    assert!(host.subscriptions.is_empty() && host.reads.is_empty() && host.queries.is_empty());
    assert!(host.other.is_empty());
    assert_eq!(host.checkers, 0);
}
