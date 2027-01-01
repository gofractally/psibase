//! The query service on a tester chain: what a reader is answered, and
//! who is answered.
//!
//! Run by `cargo-psibase --manifest-path <this crate's Cargo.toml> test`.
//! The services the chain runs are the ones of the Producers package in
//! the package set the tester is given, not these crates as they are
//! being tested: the package is built from them first.
//!
//! A question is asked as a client asks it: psio's client fetches the
//! schema the service publishes (`GET /pql-schema`), compiles the text
//! against it, posts the compiled query (`POST /pql`) and writes the
//! answer out as a GraphQL response. In that text an account is its name
//! and bytes are a list of numbers, one a byte; in the answer itself they
//! are a number and bytes. Each test names in its comment the fault of
//! the service it is there to catch.
#![allow(non_snake_case)]

use crate::release_fixture::*;
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use producers_core::{AccountRelease, Card, Change, Release, APPLIED, NO, REFUSED, WITHDRAWN, YES};
use producers_service::Wrapper as Producers;
use psibase::services::accounts::{self, NewAccountMode};
use psibase::services::transact;
use psibase::*;
use psio::pssz::{BoundedList, BoundedString};
use serde_json::{json, Value};

/// The service's own account, and the name its queries are asked at.
const PRODUCERS: AccountNumber = account!("producers");

/// The producer a tester chain is booted with: an open account with no
/// block key, never a registered candidate.
const A: AccountNumber = PRODUCER_ACCOUNT;
const B: AccountNumber = account!("bob");
const C: AccountNumber = account!("carol");
const D: AccountNumber = account!("dave");
const X: AccountNumber = account!("xavier");
const Y: AccountNumber = account!("yolanda");
const STRANGER: AccountNumber = account!("stranger");

// What the service says when it refuses.
const SIGN_IN: &str = "not authorized: sign in to read the producers";
const FOR_PRODUCERS: &str = "not authorized: for the producers";

// ---------------------------------------------------------------------
// The chain.

fn status(chain: &Chain) -> StatusRow {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
}

/// The producers in force.
fn in_force(chain: &Chain) -> Vec<AccountNumber> {
    let current = status(chain).consensus.current;
    current.data.producers().iter().map(|p| p.name).collect()
}

/// The block being built, in which the next transaction runs: its number
/// and its time in seconds.
fn here(chain: &Chain) -> (u32, u32) {
    let status = status(chain);
    (status.current.blockNum, status.current.time.ticks())
}

/// Finishes blocks until no decided set is waiting to take over.
fn settle(chain: &Chain) {
    for _ in 0..20 {
        chain.start_block();
        if status(chain).consensus.next.is_none() {
            return;
        }
    }
    panic!("a decided set did not take over in 20 blocks");
}

// ---------------------------------------------------------------------
// What is sent: each action in a transaction and a block of its own.

fn address(account: AccountNumber) -> String {
    format!("https://{account}.example")
}

/// `account` registers with no block key.
fn register(chain: &Chain, account: AccountNumber) {
    Producers::push_from(chain, account)
        .regCandidate(address(account), Claim::default(), Vec::new())
        .get()
        .unwrap();
    chain.start_block();
}

/// A new open account, registered as a candidate with no block key.
fn candidate(chain: &Chain, account: AccountNumber) {
    chain.new_account(account).unwrap();
    register(chain, account);
}

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}

/// A new open account, registered as a candidate with a block key it
/// has proven: the claim it registered.
fn keyed_candidate(chain: &Chain, account: AccountNumber, key: &SigningKey) -> Claim {
    let public = key
        .verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec();
    // (A claim names the code that checks it by the code's hash, read
    // on the chain: the code the key type's checker account holds.)
    let claim = chain.key_claim(&public);
    let signature: Signature = key
        .sign_prehash(&candidate_key_digest(account, &claim)[..])
        .unwrap();
    // The verifiers only accept the low-S form.
    let proof = signature
        .normalize_s()
        .unwrap_or(signature)
        .to_bytes()
        .to_vec();
    chain.new_account(account).unwrap();
    Producers::push_from(chain, account)
        .regCandidate(address(account), claim.clone(), proof)
        .get()
        .unwrap();
    chain.start_block();
    claim
}

/// `sender` proposes `change`: the number of the decision.
fn propose(chain: &Chain, sender: AccountNumber, change: Change) -> u32 {
    let id = Producers::push_from(chain, sender)
        .propose(change)
        .get()
        .unwrap();
    chain.start_block();
    id
}

fn vote(chain: &Chain, sender: AccountNumber, id: u32, vote: u8) {
    Producers::push_from(chain, sender)
        .vote(id, vote)
        .get()
        .unwrap();
    chain.start_block();
}

fn set_of(bft: bool, producers: &[AccountNumber]) -> Change {
    Change::Set {
        bft,
        producers: BoundedList(producers.to_vec()),
    }
}

/// Makes the chain's producers `prod` and `others`, in that order, under
/// BFT or else CFT: the others register, the one producer decides the
/// set (decision 1), and blocks are finished until it is in force.
fn network(chain: &Chain, others: &[AccountNumber], bft: bool) {
    settle(chain);
    let mut all = vec![A];
    for account in others {
        candidate(chain, *account);
        all.push(*account);
    }
    assert_eq!(propose(chain, A, set_of(bft, &all)), 1);
    settle(chain);
    assert_eq!(in_force(chain), all, "the set did not take over");
}

// ---------------------------------------------------------------------
// What is asked.

/// How a question reaches the query service.
#[derive(Clone, Copy)]
enum Way {
    /// Asked of the service's own host.
    Own,
    /// Asked of the service's own host by a client that writes itself the
    /// header by which the node marks a request another app's page made
    /// through it. The node takes the header off whatever a client sent.
    ForgedMark,
    /// Asked through another app's host (`/proxy/producers/...` there),
    /// which is all a page of that app can do with its user's sign-in.
    /// The node hands it on as a request from nobody, and marks it.
    Through(AccountNumber),
}

/// One request of the query service's doors with `login` (empty: as
/// nobody): the reply's bytes.
fn door(
    chain: &Chain,
    login: &str,
    way: Way,
    post: psio::graphql::Post,
) -> Result<Vec<u8>, String> {
    let mut headers = Vec::new();
    if !login.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {login}")));
    }
    if matches!(way, Way::ForgedMark) {
        headers.push(HttpHeader::new("X-Psibase-Via", "another-app"));
    }
    let (host, prefix) = match way {
        Way::Through(app) => (app, format!("/proxy/{PRODUCERS}")),
        Way::Own | Way::ForgedMark => (PRODUCERS, String::new()),
    };
    let (method, target, content_type, body) = match post {
        psio::graphql::Post::Schema => ("GET", "/pql-schema", "", Vec::new()),
        psio::graphql::Post::Query(body) => {
            ("POST", "/pql", "application/octet-stream", body.to_vec())
        }
    };
    let reply = chain
        .http(&HttpRequest {
            host: format!("{host}.psibase.io"),
            method: method.into(),
            target: format!("{prefix}{target}").into(),
            contentType: content_type.into(),
            body: body.into(),
            headers,
        })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`), signed in at the host the
/// question is asked of: the whole reply, `data` and, for the fields
/// that were refused, `errors`.
fn ask_by(chain: &Chain, user: Option<AccountNumber>, way: Way, query: &str) -> Value {
    let host = match way {
        Way::Through(app) => app,
        Way::Own | Way::ForgedMark => PRODUCERS,
    };
    let login = user
        .map(|user| chain.login(user, host).unwrap())
        .unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| door(chain, &login, way, post),
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Value {
    ask_by(chain, user, Way::Own, query)
}

/// The reply's data, which must have come without an error.
#[track_caller]
fn answer(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

/// The one field of `query` was refused, in these words, and nothing of
/// it was answered.
#[track_caller]
fn refused(reply: Value, words: &str) {
    assert_eq!(reply["errors"][0]["message"], words, "{reply}");
    assert_eq!(reply["errors"].as_array().map(Vec::len), Some(1), "{reply}");
    let answered = reply["data"]
        .as_object()
        .is_some_and(|data| data.values().any(|field| !field.is_null()));
    assert!(!answered, "{reply}");
}

/// Bytes as an answer in text shows them: a list of numbers, one a byte.
fn bytes(bytes: &[u8]) -> Value {
    json!(bytes)
}

/// The id of a key, as an answer in text shows it: the SHA-256 of its
/// packed claim.
fn key_id(claim: &Claim) -> Value {
    bytes(&sha256(&psio::to_pssz(claim))[..])
}

/// A producer's seat that has no key, as an answer in text shows it.
fn keyless_seat(account: AccountNumber) -> Value {
    json!({
        "account": account.to_string(),
        "keyVerifier": bytes(&[0; 32]),
        "keyId": key_id(&Claim::default()),
        "key": bytes(&[]),
    })
}

const DECISION: &str = "id kind proposer proposed expires yes no needed change { __typename \
    ... on Admit { account } ... on Remove { account } ... on Set { bft producers } \
    ... on MaxProducers { most } ... on SnapshotInterval { seconds } }";

fn decision(id: u32) -> String {
    format!("{{ decision(id: {id}) {{ {DECISION} }} }}")
}

fn decisions() -> String {
    format!("{{ decisions {{ {DECISION} }} }}")
}

fn names(accounts: &[AccountNumber]) -> Value {
    json!(accounts
        .iter()
        .map(|account| account.to_string())
        .collect::<Vec<_>>())
}

/// `accounts` in the order of their numbers: the order the service keeps
/// a decision's votes in.
fn by_number(accounts: &[AccountNumber]) -> Vec<AccountNumber> {
    let mut sorted = accounts.to_vec();
    sorted.sort_by_key(|account| account.value);
    sorted
}

// The client plugin against this chain: the audit of its picture.
mod picture;

// ---------------------------------------------------------------------
// The tests.

/// Q1. THE OPEN DECISIONS ARE FOR THE PRODUCERS IN FORCE. A producer is
/// answered the list, by number, and one decision by its number (none
/// for a number that is not open). An account that is signed in and is
/// no producer is refused both, in words, and so is a producer that has
/// left; neither is told an empty list, nor whether a number is open.
///
/// Fault it catches: the check of the asker dropped (anybody reads who
/// voted how on what is still open).
#[psibase::test_case(packages("Producers"))]
fn decisions_are_for_the_producers(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C], false);
    chain.new_account(STRANGER)?;
    let (_, at) = here(&chain);
    let first = propose(&chain, A, Change::MaxProducers(20));
    let second = propose(&chain, B, Change::MaxProducers(30));
    assert_eq!((first, second), (2, 3));

    let open = answer(&chain, Some(C), &decisions());
    let expected = json!({
        "id": first,
        "kind": 3,
        "proposer": A.to_string(),
        "proposed": at,
        "expires": at + 604_800,
        "yes": names(&[A]),
        "no": [],
        "needed": 2,
        "change": {"__typename": "MaxProducers", "most": 20},
    });
    assert_eq!(open["decisions"][0], expected);
    assert_eq!(
        open["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| (
                one["id"].clone(),
                one["proposer"].clone(),
                one["change"]["most"].clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (json!(first), json!(A.to_string()), json!(20)),
            (json!(second), json!(B.to_string()), json!(30)),
        ]
    );
    assert_eq!(
        answer(&chain, Some(B), &decision(first))["decision"],
        expected
    );
    assert_eq!(
        answer(&chain, Some(A), &decision(999))["decision"],
        Value::Null
    );

    // Signed in, and no producer.
    refused(ask(&chain, Some(STRANGER), &decisions()), FOR_PRODUCERS);
    refused(ask(&chain, Some(STRANGER), &decision(first)), FOR_PRODUCERS);
    refused(ask(&chain, Some(STRANGER), &decision(999)), FOR_PRODUCERS);

    // A producer that left: C is removed by A and B.
    answer(&chain, Some(C), &decision(second));
    let leave = propose(&chain, A, Change::Remove(C));
    vote(&chain, B, leave, YES);
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, B]);
    refused(ask(&chain, Some(C), &decisions()), FOR_PRODUCERS);
    refused(ask(&chain, Some(C), &decision(second)), FOR_PRODUCERS);
    answer(&chain, Some(B), &decision(second));
    Ok(())
}

/// Q2. A CANDIDATE SEES THE DECISION TO ADMIT IT, with its votes, and
/// nothing else of the producers' open decisions: not the decision to
/// admit another, not a decision of another kind, not the list.
///
/// Fault it catches: every candidate answered every admission (the check
/// asks "is the asker a candidate" where it must ask "is the asker the
/// candidate this decision admits").
#[psibase::test_case(packages("Producers"))]
fn a_candidate_sees_its_own_admission(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B], false);
    candidate(&chain, X);
    candidate(&chain, Y);
    let (_, at) = here(&chain);
    let own = propose(&chain, B, Change::Admit(X));
    let anothers = propose(&chain, B, Change::Admit(Y));
    let other = propose(&chain, A, Change::MaxProducers(20));
    assert_eq!(
        answer(&chain, Some(X), &decision(own))["decision"],
        json!({
            "id": own,
            "kind": 0,
            "proposer": B.to_string(),
            "proposed": at,
            "expires": at + 604_800,
            "yes": names(&[B]),
            "no": [],
            "needed": 2,
            "change": {"__typename": "Admit", "account": X.to_string()},
        })
    );
    refused(ask(&chain, Some(X), &decision(anothers)), FOR_PRODUCERS);
    refused(ask(&chain, Some(X), &decision(other)), FOR_PRODUCERS);
    refused(ask(&chain, Some(X), &decision(999)), FOR_PRODUCERS);
    refused(ask(&chain, Some(X), &decisions()), FOR_PRODUCERS);
    // (each candidate its own)
    assert_eq!(
        answer(&chain, Some(Y), &decision(anothers))["decision"]["change"],
        json!({"__typename": "Admit", "account": Y.to_string()})
    );
    // Once it has ended there is nothing of it to see: a no of the other
    // of two producers closes it.
    vote(&chain, A, own, NO);
    refused(ask(&chain, Some(X), &decision(own)), FOR_PRODUCERS);
    Ok(())
}

/// Q3. NOBODY IS REFUSED: a request with no signed-in account is
/// answered no field, and neither is one that another app's page passed
/// on (asked through that app's host), whoever is signed in there. The
/// same questions asked of the service's own host by an account that is
/// signed in are answered, so the refusals are of nobody and of nothing
/// else; and a client that writes the node's mark of a passed-on request
/// itself is answered as who it is, no less.
///
/// Fault it catches: a field answered without asking who asks (the
/// network pays for the reads of visitors).
#[psibase::test_case(packages("Producers"))]
fn nobody_is_refused(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B], false);
    chain.new_account(STRANGER)?;
    let open = propose(&chain, A, Change::MaxProducers(20));
    let for_anybody = [
        "{ network { bft } }".to_string(),
        format!("{{ candidate(account: \"{B}\") {{ account }} }}"),
        "{ candidates { candidates { account } } }".to_string(),
        "{ results { id } }".to_string(),
        "{ me { producer } }".to_string(),
        "{ releases { id } }".to_string(),
        format!("{{ release(id: {}) {{ id }} }}", bytes_arg(&[7; 32])),
        "{ upgrade(result: 1) { result } }".to_string(),
        format!("{{ running(account: \"{B}\") {{ account }} }}"),
        format!("{{ card(account: \"{B}\") {{ operator }} }}"),
        "{ settings { maxProducers { value } } }".to_string(),
        format!("{{ frozen(account: \"{B}\") {{ account }} }}"),
    ];
    let for_producers = [
        format!("{{ decision(id: {open}) {{ id }} }}"),
        "{ decisions { id } }".to_string(),
    ];
    // (an app every chain has, and no page of the producers)
    let another_app = Way::Through(account!("accounts"));
    for query in for_anybody.iter().chain(&for_producers) {
        refused(ask(&chain, None, query), SIGN_IN);
        refused(ask_by(&chain, Some(A), another_app, query), SIGN_IN);
    }
    let answered = |user: AccountNumber, way: Way, query: &str| {
        let reply = ask_by(&chain, Some(user), way, query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
    };
    for query in &for_anybody {
        answered(STRANGER, Way::Own, query);
        answered(STRANGER, Way::ForgedMark, query);
    }
    for query in &for_producers {
        answered(A, Way::Own, query);
        answered(A, Way::ForgedMark, query);
    }
    Ok(())
}

/// Q4. THE CANDIDATES ARE PAGED BY ACCOUNT: in the order of the
/// accounts' numbers (the table's key), as many as asked for and 100 at
/// most, with the account to continue after while there are more. Pages
/// that follow each other answer every candidate once.
///
/// Fault it catches: a page that begins AT the account it was told to
/// continue after (a reader that follows the pages has that candidate
/// twice), or a page with no bound.
#[psibase::test_case(packages("Producers"))]
fn candidates_are_paged_by_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    // 101 candidates, registered in an order that is not their numbers'.
    let mut all: Vec<AccountNumber> = (0..101u32)
        .map(|n| {
            let name = format!(
                "c{}{}{}",
                (b'a' + (n * 7 % 26) as u8) as char,
                (b'a' + (n / 26) as u8) as char,
                (b'a' + (n % 26) as u8) as char
            );
            name.parse::<AccountNumber>().unwrap()
        })
        .collect();
    for (n, account) in all.iter().enumerate() {
        chain.new_account(*account)?;
        Producers::push_from(&chain, *account)
            .regCandidate(address(*account), Claim::default(), Vec::new())
            .get()?;
        if n % 10 == 9 {
            chain.start_block();
        }
    }
    chain.start_block();
    all.sort_by_key(|account| account.value);
    assert_eq!(all.len(), 101);

    let page = |arguments: &str| {
        let query = format!("{{ candidates{arguments} {{ candidates {{ account }} next }} }}");
        let page = answer(&chain, Some(A), &query)["candidates"].clone();
        let accounts: Vec<String> = page["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["account"].as_str().unwrap().to_string())
            .collect();
        (accounts, page["next"].clone())
    };
    let named = |accounts: &[AccountNumber]| -> Vec<String> {
        accounts.iter().map(|account| account.to_string()).collect()
    };

    // As many as asked for, and where to continue.
    let (first, next) = page("(first: 2)");
    assert_eq!(first, named(&all[..2]));
    assert_eq!(next, json!(all[1].to_string()));
    let (second, next) = page(&format!("(first: 3, after: \"{}\")", all[1]));
    assert_eq!(second, named(&all[2..5]));
    assert_eq!(next, json!(all[4].to_string()));

    // Not asked how many: 100, and one more page with the last.
    let (whole, next) = page("");
    assert_eq!(whole, named(&all[..100]));
    assert_eq!(next, json!(all[99].to_string()));
    let (rest, next) = page(&format!("(after: \"{}\")", all[99]));
    assert_eq!(rest, named(&all[100..]));
    assert_eq!(next, Value::Null);
    let (exactly, next) = page(&format!("(first: 1, after: \"{}\")", all[99]));
    assert_eq!(exactly, named(&all[100..]));
    assert_eq!(next, Value::Null);
    let (none, next) = page(&format!("(after: \"{}\")", all[100]));
    assert_eq!((none, next), (Vec::new(), Value::Null));

    // More than 100 in one page is refused, not cut short.
    refused(
        ask(
            &chain,
            Some(A),
            "{ candidates(first: 101) { candidates { account } } }",
        ),
        "at most 100 candidates in one query",
    );
    Ok(())
}

/// Q5. THE COUNTS ARE THE SERVICE'S: a decision's `yes`, `no` and
/// `needed` are counted against the producers in force at the answer,
/// by the function the service counts with, not read from the record. A
/// yes of an account that has left since is in the record until the next
/// count and is not answered; `needed` is of the set now in force; and
/// the next vote decides exactly as the answer said it would.
///
/// Fault it catches: the record's lists answered as they lie (a page
/// shows a vote that does not count, and one yes too many).
#[psibase::test_case(packages("Producers"))]
fn counts_equal_the_services(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B, C, D], false);
    let id = propose(&chain, A, Change::MaxProducers(20));
    vote(&chain, B, id, YES);
    let counts = |chain: &Chain| {
        let one = answer(chain, Some(A), &decision(id))["decision"].clone();
        (one["yes"].clone(), one["no"].clone(), one["needed"].clone())
    };
    let both = by_number(&[A, B]);
    assert_eq!(counts(&chain), (names(&both), json!([]), json!(3)));

    // B leaves: A, C and D decide it.
    let leave = propose(&chain, A, Change::Remove(B));
    vote(&chain, C, leave, YES);
    vote(&chain, D, leave, YES);
    settle(&chain);
    assert_eq!(in_force(&chain), vec![A, C, D]);
    // The record still holds B's yes ...
    let row = chain
        .kv_get_bytes(DbId::Service, &psio::to_key(&(PRODUCERS, 3u16, 0u8, id)))
        .expect("the open decision");
    let row: producers_service::tables::Decision = psio::from_pssz(&row).unwrap();
    assert_eq!(row.yes, both);
    // ... and the answer does not: one yes of the two that three need.
    assert_eq!(counts(&chain), (names(&[A]), json!([]), json!(2)));

    // The next yes is the second, and decides.
    vote(&chain, C, id, YES);
    assert_eq!(
        answer(&chain, Some(A), &decision(id))["decision"],
        Value::Null
    );
    let results = answer(&chain, Some(A), "{ results { id outcome yes no } }");
    let ended = results["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|result| result["id"] == id);
    assert_eq!(
        ended,
        Some(&json!({"id": id, "outcome": APPLIED, "yes": 2, "no": 0}))
    );
    Ok(())
}

/// Q6. THE NETWORK IS THE SET IN FORCE, AND THE PENDING ONE BESIDE IT.
/// `network` answers the producers in force in their order, each with
/// the key in force for it (its service, its id and its bytes), the form
/// of consensus, how many yes a change needs and the most producers a
/// set may name. A set that is
/// decided and has not taken over is answered as `pending`, with the
/// block it is pending from and its own form, and changes nothing of
/// the rest until it is in force.
///
/// Fault it catches: the pending set answered as the one in force (a
/// page shows producers, a form and a number needed that the service
/// does not count by yet).
#[psibase::test_case(packages("Producers"))]
fn the_network_is_the_set_in_force_and_the_pending_one(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(STRANGER)?;
    let network = |chain: &Chain| {
        answer(
            chain,
            Some(STRANGER),
            "{ network { bft needed maxProducers producers { account keyVerifier keyId key } \
             pending { sinceBlock bft producers { account keyVerifier keyId key } } } }",
        )["network"]
            .clone()
    };
    assert_eq!(
        network(&chain),
        json!({
            "bft": false,
            "needed": 1,
            "maxProducers": 13,
            "producers": [keyless_seat(A)],
            "pending": null,
        })
    );

    let claim = keyed_candidate(&chain, B, &key(2));
    candidate(&chain, C);
    let keyed_seat = json!({
        "account": B.to_string(),
        "keyVerifier": bytes(&claim.verifier[..]),
        "keyId": key_id(&claim),
        "key": bytes(&claim.rawData),
    });
    let (block, _) = here(&chain);
    propose(&chain, A, set_of(true, &[A, B, C]));
    assert_eq!(
        network(&chain),
        json!({
            "bft": false,
            "needed": 1,
            "maxProducers": 13,
            "producers": [keyless_seat(A)],
            "pending": {
                "sinceBlock": block,
                "bft": true,
                "producers": [keyless_seat(A), keyed_seat, keyless_seat(C)],
            },
        })
    );

    settle(&chain);
    assert_eq!(
        network(&chain),
        json!({
            "bft": true,
            "needed": 3,
            "maxProducers": 13,
            "producers": [keyless_seat(A), keyed_seat, keyless_seat(C)],
            "pending": null,
        })
    );

    // The most producers, once the producers have decided it.
    let most = propose(&chain, A, Change::MaxProducers(20));
    vote(&chain, B, most, YES);
    assert_eq!(network(&chain)["maxProducers"], 13);
    vote(&chain, C, most, YES);
    assert_eq!(network(&chain)["maxProducers"], 20);
    Ok(())
}

/// Q7. A CANDIDATE IS ANSWERED WHOLE: its node's address, its key (the
/// service that checks it, the key's bytes, and the id the service's
/// events carry for it: the SHA-256 of the packed claim), whether the
/// key is proven, whether it has a finality key, and whether it is a
/// producer in force. An account that is not registered is none, the
/// chain's first producer among them.
///
/// Fault it catches: a key's id that is not the one the events carry (a
/// reader that holds the events cannot match the answer to them).
#[psibase::test_case(packages("Producers"))]
fn a_candidate_is_answered_whole(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(STRANGER)?;
    let claim = keyed_candidate(&chain, B, &key(2));
    candidate(&chain, C);
    let one = |chain: &Chain, account: AccountNumber| {
        let query = format!(
            "{{ candidate(account: \"{account}\") {{ account endpoint keyVerifier keyId key \
             proven finality producer }} }}"
        );
        answer(chain, Some(STRANGER), &query)["candidate"].clone()
    };
    let keyed = |producer: bool| {
        json!({
            "account": B.to_string(),
            "endpoint": address(B),
            "keyVerifier": bytes(&claim.verifier[..]),
            "keyId": key_id(&claim),
            "key": bytes(&claim.rawData),
            "proven": true,
            "finality": false,
            "producer": producer,
        })
    };
    assert_eq!(one(&chain, B), keyed(false));
    assert_eq!(
        one(&chain, C),
        json!({
            "account": C.to_string(),
            "endpoint": address(C),
            "keyVerifier": bytes(&[0; 32]),
            "keyId": key_id(&Claim::default()),
            "key": bytes(&[]),
            "proven": false,
            "finality": false,
            "producer": false,
        })
    );
    assert_eq!(one(&chain, STRANGER), Value::Null);
    assert_eq!(one(&chain, A), Value::Null);

    // Admitted: a producer once the set is in force, not before.
    propose(&chain, A, Change::Admit(B));
    assert_eq!(one(&chain, B), keyed(false));
    settle(&chain);
    assert_eq!(one(&chain, B), keyed(true));
    Ok(())
}

/// Q8. THE RESULTS ARE ANSWERED NEWEST FIRST, to anybody who is signed
/// in: how each of the last decisions ended, with its change, the
/// counts, the block and the time. No account is in a result.
///
/// Fault it catches: the results in the order of the table (the oldest
/// first: a page that shows the first few shows the stalest).
#[psibase::test_case(packages("Producers"))]
fn results_are_answered_newest_first(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(STRANGER)?;
    candidate(&chain, B);
    let (set_block, set_at) = here(&chain);
    assert_eq!(propose(&chain, A, set_of(false, &[A, B])), 1);
    settle(&chain);
    let refused_one = propose(&chain, A, Change::MaxProducers(20));
    let (refused_block, refused_at) = here(&chain);
    vote(&chain, B, refused_one, NO);
    let taken_back = propose(&chain, B, Change::MaxProducers(21));
    let (back_block, back_at) = here(&chain);
    Producers::push_from(&chain, B).withdraw(taken_back).get()?;
    chain.start_block();

    let results = answer(
        &chain,
        Some(STRANGER),
        "{ results { id kind outcome yes no block at change { __typename \
         ... on Set { bft producers } ... on MaxProducers { most } } } }",
    );
    assert_eq!(
        results["results"],
        json!([
            {
                "id": taken_back, "kind": 3, "outcome": WITHDRAWN, "yes": 1, "no": 0,
                "block": back_block, "at": back_at,
                "change": {"__typename": "MaxProducers", "most": 21},
            },
            {
                "id": refused_one, "kind": 3, "outcome": REFUSED, "yes": 1, "no": 1,
                "block": refused_block, "at": refused_at,
                "change": {"__typename": "MaxProducers", "most": 20},
            },
            {
                "id": 1, "kind": 2, "outcome": APPLIED, "yes": 1, "no": 0,
                "block": set_block, "at": set_at,
                "change": {"__typename": "Set", "bft": false, "producers": names(&[A, B])},
            },
        ])
    );
    Ok(())
}

/// Q9. `me` IS ABOUT THE ASKER: whether the account that asks is a
/// producer in force, and whether it is a registered candidate. The two
/// are answered apart: the chain's first producer was never a
/// candidate, and a candidate is no producer until a set with it is in
/// force.
///
/// Fault it catches: `producer` answered from the candidates' table (a
/// candidate is shown the producers' views, which then refuse it).
#[psibase::test_case(packages("Producers"))]
fn me_is_about_the_asker(chain: psibase::Chain) -> Result<(), psibase::Error> {
    network(&chain, &[B], false);
    candidate(&chain, X);
    chain.new_account(STRANGER)?;
    let me = |account: AccountNumber| {
        let me = answer(&chain, Some(account), "{ me { producer candidate } }")["me"].clone();
        (me["producer"].clone(), me["candidate"].clone())
    };
    assert_eq!(me(A), (json!(true), json!(false)));
    assert_eq!(me(B), (json!(true), json!(true)));
    assert_eq!(me(X), (json!(false), json!(true)));
    assert_eq!(me(STRANGER), (json!(false), json!(false)));
    // (admitted, and not in force yet)
    let admit = propose(&chain, A, Change::Admit(X));
    vote(&chain, B, admit, YES);
    assert_eq!(me(X), (json!(false), json!(true)));
    settle(&chain);
    assert_eq!(me(X), (json!(true), json!(true)));
    Ok(())
}

/// Q11. `me` SAYS WHEN THE ASKER MAY TAKE A KEY OF ITS OWN AGAIN. A
/// producer takes the block key it registered alone, once in a day at
/// most (`takeKey`). `ownKeyNotBefore` is null for an account that never
/// took one, whatever it has registered: a first key waits for nothing.
/// After one it is a time in seconds, the first at which the service
/// takes the next: one second before it the service still refuses, at it
/// the key is taken, and the answer is then a day after that. Each
/// account is answered its own.
///
/// Fault it catches: the time the key was taken answered as it is stored
/// (a page says "now", and the producer is refused for a day).
#[psibase::test_case(packages("Producers"))]
fn me_says_when_a_key_may_be_taken_again(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const DAY: u32 = producers_core::OWN_KEY_INTERVAL;
    network(&chain, &[B], false);
    let not_before = |account: AccountNumber| {
        answer(&chain, Some(account), "{ me { ownKeyNotBefore } }")["me"]["ownKeyNotBefore"].clone()
    };
    let at = |seconds: u32| block_time_from_seconds(i64::from(seconds)).unwrap();
    assert_eq!(not_before(A), Value::Null);
    assert_eq!(not_before(B), Value::Null);
    keyed_candidate(&chain, B, &key(5));
    assert_eq!(not_before(B), Value::Null);

    let (_, taken) = here(&chain);
    Producers::push_from(&chain, B).takeKey().get()?;
    assert_eq!(not_before(B), json!(taken + DAY));
    assert_eq!(not_before(A), Value::Null);

    // The service agrees with the answer, to the second: refused in the
    // block one second before it, taken in the block at it. (The tester
    // begins the next block, one second on, after what it pushed; and
    // nothing is asked between the two, since a question finishes
    // blocks too.)
    settle(&chain);
    keyed_candidate(&chain, B, &key(6));
    assert_eq!(not_before(B), json!(taken + DAY));
    chain.start_block_at(at(taken + DAY - 1));
    assert_eq!(here(&chain).1, taken + DAY - 1);
    Producers::push_from(&chain, B)
        .takeKey()
        .match_error("at most once a day")?;
    let (_, again) = here(&chain);
    assert_eq!(again, taken + DAY);
    Producers::push_from(&chain, B).takeKey().get()?;
    assert_eq!(not_before(B), json!(again + DAY));
    Ok(())
}

/// Q10. A SCRIPT ASKS IN TEXT. A script has no host that compiles its
/// question: it posts GraphQL text to the service's `/graphql`, which
/// the node's HTTP service answers, as JSON, for a service that
/// publishes a pql schema. The questions the tree's scripts ask are
/// answered so to an account that is signed in, in the shape each
/// script reads; nobody is refused each, with the field as null and the
/// reason, which no script may take for "no producers" or "no change
/// pending".
///
/// The texts are the scripts' own: when one changes there, it changes
/// here.
///
/// Fault it catches: a field of the schema renamed under the scripts,
/// which nothing compiles (a seat's `account` answered under another
/// name).
#[psibase::test_case(packages("Producers"))]
fn a_script_asks_in_text(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // programs/psinode/tests/psinode.py, `get_producers`; and
    // rust/node/psinode-http/live/http_diff.py
    const SETS: &str = "{ network { producers { account } pending { producers { account } } } }";
    // rust/node/psinode/live/sync_live.py: the code of a seat's key, and
    // then the account the chain's record lists that code under (the
    // hash as a query's text gives bytes: hex digits)
    const KEYS: &str = "{ network { producers { account keyVerifier } } }";
    let code_account = |hash: &[u8]| format!("{{ codeAccount(hash: {}) }}", bytes_arg(hash));
    // packages/user/Bridge/live/demo.sh
    const PENDING: &str = "query { network { pending { sinceBlock } } }";

    settle(&chain);
    let claim = keyed_candidate(&chain, B, &key(2));
    let text = |query: &str, user: Option<AccountNumber>| -> Value {
        let login = user
            .map(|user| chain.login(user, PRODUCERS).unwrap())
            .unwrap_or_default();
        let reply = chain
            .post_auth(PRODUCERS, "/graphql", HttpBody::graphql(query), &login)
            .unwrap();
        let body = String::from_utf8_lossy(&reply.body).to_string();
        assert_eq!(reply.status, 200, "{query}: {body}");
        serde_json::from_str(&body).unwrap_or_else(|error| panic!("{query}: {error}: {body}"))
    };
    let seat = |account: AccountNumber| json!({"account": account.to_string()});

    assert_eq!(
        text(SETS, Some(A))["data"],
        json!({"network": {"producers": [seat(A)], "pending": null}})
    );
    assert_eq!(
        text(PENDING, Some(A))["data"],
        json!({"network": {"pending": null}})
    );

    let (block, _) = here(&chain);
    propose(&chain, A, set_of(false, &[A, B]));
    assert_eq!(
        text(SETS, Some(A))["data"],
        json!({"network": {
            "producers": [seat(A)],
            "pending": {"producers": [seat(A), seat(B)]},
        }})
    );
    assert_eq!(
        text(PENDING, Some(A))["data"],
        json!({"network": {"pending": {"sinceBlock": block}}})
    );

    settle(&chain);
    assert_eq!(
        text(KEYS, Some(B))["data"]["network"]["producers"],
        json!([
            {"account": A.to_string(), "keyVerifier": bytes(&[0; 32])},
            {"account": B.to_string(), "keyVerifier": bytes(&claim.verifier[..])},
        ])
    );
    assert_eq!(
        text(&code_account(&claim.verifier[..]), Some(B))["data"],
        json!({"codeAccount": verifier_for(&claim.rawData).unwrap().to_string()})
    );

    for query in [SETS, KEYS, PENDING] {
        let reply = text(query, None);
        assert_eq!(reply["errors"][0]["message"], SIGN_IN, "{query}: {reply}");
        assert!(reply["data"]["network"].is_null(), "{query}: {reply}");
    }
    Ok(())
}

/// Q18. THE TREE'S OWN READER THAT ASKS IN TEXT. The walk of the node's
/// admin page reads the producer and its block key by GraphQL text
/// posted to `/graphql` with a chain token. It asks in the schema this
/// service publishes and is answered in the shape it reads. (The pages
/// and plugins of the model before the client plugins that asked so
/// are gone: the list of producers the pages shared, the Config app's
/// list of candidates, the Explorer's views of the producers, the older
/// Producers plugin.)
///
/// THE TEXT IS THE READER'S OWN, AND IS HELD TO ITS FILE: the file is
/// read when this test is compiled, and must hold the text as it is
/// here. A reader that is removed takes its line out of this test with
/// it.
///
/// A key is a list of numbers in such an answer, never text: a reader
/// that shows one to a person writes it out itself.
///
/// Faults it catches: a reader left on a field the service no longer
/// answers (`producers { name }`), which nothing compiles; a field of
/// the schema renamed under the reader.
#[psibase::test_case(packages("Producers"))]
fn the_trees_readers_ask_in_text(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const WALK: &str = include_str!("../../../../local/XAdmin/ui/e2e/production-walk.mjs");

    // The walk of the node's admin page: the producer and its block key.
    const KEYS: &str = "{ network { producers { account keyVerifier key } } }";

    for (reader, file, text) in [("the walk of the admin page", WALK, KEYS)] {
        assert!(file.contains(text), "{reader} does not ask: {text}");
    }

    settle(&chain);
    let claim = keyed_candidate(&chain, B, &key(2));
    let text = |query: &str, user: Option<AccountNumber>| -> Value {
        let login = user
            .map(|user| chain.login(user, PRODUCERS).unwrap())
            .unwrap_or_default();
        let reply = chain
            .post_auth(PRODUCERS, "/graphql", HttpBody::graphql(query), &login)
            .unwrap();
        let body = String::from_utf8_lossy(&reply.body).to_string();
        assert_eq!(reply.status, 200, "{query}: {body}");
        serde_json::from_str(&body).unwrap_or_else(|error| panic!("{query}: {error}: {body}"))
    };

    // One producer, with no key.
    assert_eq!(
        text(KEYS, Some(B))["data"],
        json!({"network": {"producers": [
            {"account": A.to_string(), "keyVerifier": bytes(&[0; 32]), "key": []},
        ]}})
    );

    // Two, and the second one's key as numbers.
    propose(&chain, A, set_of(false, &[A, B]));
    settle(&chain);
    assert_eq!(
        text(KEYS, Some(B))["data"],
        json!({"network": {"producers": [
            {"account": A.to_string(), "keyVerifier": bytes(&[0; 32]), "key": []},
            {"account": B.to_string(), "keyVerifier": bytes(&claim.verifier[..]), "key": bytes(&claim.rawData)},
        ]}})
    );

    // Nobody is refused, and told to sign in; the walk may not take that
    // for "no producers".
    let reply = text(KEYS, None);
    assert_eq!(reply["errors"][0]["message"], SIGN_IN, "{reply}");
    assert!(reply["data"]["network"].is_null(), "{reply}");
    Ok(())
}

// ---------------------------------------------------------------------
// What the mock's pages read beyond the decisions: releases, upgrades,
// what an account runs, the settings, cards, frozen accounts.

const ACCOUNT_RELEASE: &str = "account folder code { sub name hash }";

/// What a release says of one account, as an answer in text shows it.
fn account_release(of: &AccountRelease) -> Value {
    let code: Vec<Value> = of
        .code
        .0
        .iter()
        .map(|file| json!({"sub": file.sub, "name": file.name.0, "hash": bytes(&file.hash)}))
        .collect();
    json!({"account": of.account.to_string(), "folder": bytes(&of.folder), "code": code})
}

/// An argument of bytes in the TEXT of a query: one string of hex
/// digits, which is how a query's text gives bytes. (An answer in text
/// shows bytes as a list of numbers; a page gives and gets bytes.)
fn bytes_arg(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    format!("\"{digits}\"")
}

/// `sender` names `release`: its id.
fn name_release(chain: &Chain, sender: AccountNumber, release: &Release) -> [u8; 32] {
    let id = Producers::push_from(chain, sender)
        .nameRelease(release.clone())
        .get()
        .unwrap();
    chain.start_block();
    id.into()
}

/// A release of `accounts`, each with one code file of `mark`ed code,
/// published by `X` at `path`: the release, and each account's code.
fn published(chain: &Chain, path: &str, mark: &str, accounts: &[AccountNumber]) -> Release {
    let module = module_of(chain, account!("auth-none"));
    let mut tree = Vec::new();
    let mut code = Vec::new();
    for account in accounts {
        let module = marked(&module, format!("{account} {mark}").as_bytes());
        tree.extend(app_folder(
            *account,
            &[(&service_file(*account), &module)],
            &format!("<p>{account} {mark}</p>"),
        ));
        code.push((*account, module));
    }
    let out = publish(chain, X, path, &tree);
    let says = code
        .iter()
        .map(|(account, module)| {
            of_account(&out, *account, &[(0, &service_file(*account), module)])
        })
        .collect();
    release_of(&out, mark, says)
}

/// Q12. A NAMED RELEASE IS ANSWERED WHOLE, to anybody who is signed in:
/// its id, the folder it was published as, its label, the node software
/// it says it needs, who named it and when, and for each account its
/// folder and each code file with its hash: what a producer votes for,
/// to be held against the published folder. One is asked for by `id`
/// (none for an id that is not named), and all that are named (8 at
/// most) in the order of their ids. `until` is the time it is past
/// unless decided; while a decision for it is open it has none.
///
/// Fault it catches: the time a release is past answered while a
/// decision for it is open (the service keeps the largest number there,
/// and a page shows a day in the year 2106).
#[psibase::test_case(packages("Producers"))]
fn a_named_release_is_answered_whole(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const RELEASE: &str = "id folder label node by named until";
    network(&chain, &[B], false);
    chain.new_account(X)?;
    chain.new_account(STRANGER)?;
    let (wren, robin) = (account!("wren"), account!("robin"));
    owned_by_root(&chain, wren)?;
    owned_by_root(&chain, robin)?;
    let first = published(&chain, "/release-1", "1", &[wren, robin]);
    let mut second = published(&chain, "/release-2", "2", &[wren]);
    second.node = Some([0, 30, 1]);

    let (_, at_first) = here(&chain);
    let id_first = name_release(&chain, A, &first);
    let (_, at_second) = here(&chain);
    let id_second = name_release(&chain, B, &second);
    assert_eq!((id_first, id_second), (first.id(), second.id()));

    let as_answered =
        |id: &[u8; 32], release: &Release, by: AccountNumber, named: u32, until: Option<u32>| {
            let accounts: Vec<Value> = release.accounts.0.iter().map(account_release).collect();
            json!({
                "id": bytes(id),
                "folder": bytes(&release.folder),
                "label": release.label.0,
                "node": release.node,
                "by": by.to_string(),
                "named": named,
                "until": until,
                "accounts": accounts,
            })
        };
    let week = 604_800;
    let one = |id: &[u8]| {
        let query = format!(
            "{{ release(id: {}) {{ {RELEASE} accounts {{ {ACCOUNT_RELEASE} }} }} }}",
            bytes_arg(id)
        );
        answer(&chain, Some(STRANGER), &query)["release"].clone()
    };
    let all = || {
        let query = format!("{{ releases {{ {RELEASE} accounts {{ {ACCOUNT_RELEASE} }} }} }}");
        answer(&chain, Some(STRANGER), &query)["releases"].clone()
    };
    let first_named = as_answered(&id_first, &first, A, at_first, Some(at_first + week));
    let second_named = as_answered(&id_second, &second, B, at_second, Some(at_second + week));
    assert_eq!(one(&id_first), first_named);
    assert_eq!(one(&id_second), second_named);
    assert_eq!(one(&[7; 32]), Value::Null);
    let mut in_order = vec![(id_first, first_named), (id_second, second_named.clone())];
    in_order.sort_by_key(|(id, _)| *id);
    let in_order: Vec<Value> = in_order.into_iter().map(|(_, release)| release).collect();
    assert_eq!(all(), json!(in_order));

    // An id is 32 bytes: anything else is refused, not answered "none".
    let short = format!("{{ release(id: {}) {{ label }} }}", bytes_arg(&[7; 31]));
    refused(
        ask(&chain, Some(STRANGER), &short),
        "the id of a release is 32 bytes",
    );

    // WHILE A DECISION FOR IT IS OPEN it has no time at which it is past.
    propose(&chain, A, Change::Upgrade { release: id_first });
    assert_eq!(
        one(&id_first),
        as_answered(&id_first, &first, A, at_first, None)
    );
    assert_eq!(one(&id_second), second_named);
    Ok(())
}

/// Q13. AN UPGRADE THAT WAS MADE IS ANSWERED BY THE NUMBER OF ITS
/// DECISION, to anybody who is signed in: the release it made (none, and
/// no label: a going back), and for each account it moved what the
/// account ran before it, whole (nothing, where no decision had made
/// anything for the account). That is what a going back from it returns
/// to. And WHAT AN ACCOUNT RUNS by a decision is answered by the
/// account: its folder and code, and the folder it ran before that,
/// which its files still keep.
///
/// Fault it catches: what an account runs read for the account that
/// asks, not the account asked about (every reader is told of itself,
/// which is nothing).
#[psibase::test_case(packages("Producers"))]
fn an_upgrade_is_answered_by_its_number(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    chain.new_account(STRANGER)?;
    let wren = account!("wren");
    owned_by_root(&chain, wren)?;
    let first = published(&chain, "/release-1", "1", &[wren]);
    let second = published(&chain, "/release-2", "2", &[wren]);
    // (one producer: its proposal decides, and the upgrade is made)
    let mut made = Vec::new();
    for release in [&first, &second] {
        let id = name_release(&chain, A, release);
        made.push(propose(&chain, A, Change::Upgrade { release: id }));
    }
    let back = propose(&chain, A, Change::GoBack(made[1]));

    let upgrade = |result: u32| {
        let query = format!(
            "{{ upgrade(result: {result}) {{ result release label \
             before {{ account was {{ {ACCOUNT_RELEASE} }} }} }} }}"
        );
        answer(&chain, Some(STRANGER), &query)["upgrade"].clone()
    };
    let (of_first, of_second) = (&first.accounts.0[0], &second.accounts.0[0]);
    assert_eq!(
        upgrade(made[0]),
        json!({
            "result": made[0],
            "release": bytes(&first.id()),
            "label": "1",
            "before": [{"account": wren.to_string(), "was": null}],
        })
    );
    assert_eq!(
        upgrade(made[1]),
        json!({
            "result": made[1],
            "release": bytes(&second.id()),
            "label": "2",
            "before": [{"account": wren.to_string(), "was": account_release(of_first)}],
        })
    );
    assert_eq!(
        upgrade(back),
        json!({
            "result": back,
            "release": null,
            "label": "",
            "before": [{"account": wren.to_string(), "was": account_release(of_second)}],
        })
    );
    assert_eq!(upgrade(999), Value::Null);

    // What wren runs now: the first again, with the second kept.
    let running = |account: AccountNumber| {
        let query = format!(
            "{{ running(account: \"{account}\") {{ account folder before code {{ sub name hash }} }} }}"
        );
        answer(&chain, Some(STRANGER), &query)["running"].clone()
    };
    let mut expected = account_release(of_first);
    expected["before"] = bytes(&of_second.folder);
    assert_eq!(running(wren), expected);
    assert_eq!(running(STRANGER), Value::Null);
    assert_eq!(running(A), Value::Null);
    Ok(())
}

/// Q14. THE SETTINGS ARE ANSWERED WITH THEIR BOUNDS, to anybody who is
/// signed in: for the most producers and for each limit of the chain a
/// decision sets, the value in force, and the least and the most a
/// decision may set, as the service holds a proposal to them. A page
/// that offers a change shows these and keeps no number of its own.
/// The bounds that move are answered as they are now: the least of the
/// most producers is the number in force, and the most UI events is
/// what the history events the chain allows leave.
///
/// Fault it catches: a bound answered from a copy (the most UI events
/// as the node's whole bound: a page offers a value the service then
/// refuses).
#[psibase::test_case(packages("Producers"))]
fn settings_are_answered_with_their_bounds(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const SETTINGS: &str = "{ settings { maxProducers { value least most } \
        maxBlockSize { value least most } maxCallDepth { value least most } \
        maxServices { value least most } maxUiEvents { value least most } } }";
    settle(&chain);
    chain.new_account(STRANGER)?;
    let settings = || answer(&chain, Some(STRANGER), SETTINGS)["settings"].clone();
    let limit =
        |value: u32, least: u32, most: u32| json!({"value": value, "least": least, "most": most});
    let history = 57_344;

    // A chain that decided nothing.
    assert_eq!(
        settings(),
        json!({
            "maxProducers": limit(13, 1, 128),
            "maxBlockSize": limit(4 << 20, 65_536, 8 << 20),
            "maxCallDepth": limit(14, 8, 14),
            "maxServices": limit(32, 16, 64),
            "maxUiEvents": limit(8_192, 1_024, (1 << 20) - history),
        })
    );

    // Each is decided (one producer: its proposal decides).
    for change in [
        Change::MaxProducers(20),
        Change::MaxBlockSize(1 << 20),
        Change::MaxCallDepth(10),
        Change::MaxServices(40),
        Change::MaxUiEvents(2_048),
    ] {
        propose(&chain, A, change);
    }
    // The bounds that move: a second producer, and one more history
    // event allowed (set as Transact, through `root`).
    candidate(&chain, B);
    propose(&chain, A, set_of(false, &[A, B]));
    settle(&chain);
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(
            transact::Wrapper::pack_from(account!("producers+3")).runAs(
                transact::Wrapper::pack_from(transact::SERVICE).setMaxHistoryEvents(history + 1),
                vec![],
            ),
            vec![],
        )
        .get()?;
    chain.start_block();
    assert_eq!(
        settings(),
        json!({
            "maxProducers": limit(20, 2, 128),
            "maxBlockSize": limit(1 << 20, 65_536, 8 << 20),
            "maxCallDepth": limit(10, 8, 14),
            "maxServices": limit(40, 16, 64),
            "maxUiEvents": limit(2_048, 1_024, (1 << 20) - history - 1),
        })
    );
    Ok(())
}

/// Q15. A CARD IS ANSWERED WITH ITS ACCOUNT, to anybody who is signed
/// in: what an account says of the node it offers or runs, by the
/// account, and beside each candidate and each producer in force.
/// Nothing for an account that has set none. A member that is not said
/// is empty (no country: no letters; no software: three zeros).
///
/// Fault it catches: the seats answered with no card (the page of the
/// producers shows no operator for any of them).
#[psibase::test_case(packages("Producers"))]
fn a_card_is_answered_with_its_account(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const CARD: &str = "peer operator country site contact software";
    network(&chain, &[B], false);
    candidate(&chain, C);
    chain.new_account(STRANGER)?;
    let set = |account: AccountNumber, card: Card| {
        Producers::push_from(&chain, account)
            .setCard(card)
            .get()
            .unwrap();
        chain.start_block();
    };
    set(
        B,
        Card {
            peer: BoundedString("bob.example:8090".into()),
            operator: BoundedString("Bob and Sons".into()),
            country: *b"US",
            site: BoundedString("https://bob.example".into()),
            contact: BoundedString("ops@bob.example".into()),
            software: [0, 30, 1],
        },
    );
    set(
        C,
        Card {
            operator: BoundedString("Carol".into()),
            ..Card::default()
        },
    );
    let of_bob = json!({
        "peer": "bob.example:8090",
        "operator": "Bob and Sons",
        "country": "US",
        "site": "https://bob.example",
        "contact": "ops@bob.example",
        "software": [0, 30, 1],
    });
    let of_carol = json!({
        "peer": "",
        "operator": "Carol",
        "country": "",
        "site": "",
        "contact": "",
        "software": [0, 0, 0],
    });
    let card = |account: AccountNumber| {
        let query = format!("{{ card(account: \"{account}\") {{ {CARD} }} }}");
        answer(&chain, Some(STRANGER), &query)["card"].clone()
    };
    assert_eq!(card(B), of_bob);
    assert_eq!(card(C), of_carol);
    assert_eq!(card(A), Value::Null);
    assert_eq!(card(STRANGER), Value::Null);

    // Beside each candidate, one and paged.
    let one = format!("{{ candidate(account: \"{C}\") {{ account card {{ {CARD} }} }} }}");
    assert_eq!(
        answer(&chain, Some(STRANGER), &one)["candidate"],
        json!({"account": C.to_string(), "card": of_carol})
    );
    let paged = format!("{{ candidates {{ candidates {{ account card {{ {CARD} }} }} }} }}");
    let mut expected = vec![(B, of_bob.clone()), (C, of_carol.clone())];
    expected.sort_by_key(|(account, _)| account.value);
    let expected: Vec<Value> = expected
        .into_iter()
        .map(|(account, card)| json!({"account": account.to_string(), "card": card}))
        .collect();
    assert_eq!(
        answer(&chain, Some(STRANGER), &paged)["candidates"]["candidates"],
        json!(expected)
    );

    // Beside each producer in force: the first has set none.
    let seats = format!("{{ network {{ producers {{ account card {{ {CARD} }} }} }} }}");
    assert_eq!(
        answer(&chain, Some(STRANGER), &seats)["network"]["producers"],
        json!([
            {"account": A.to_string(), "card": null},
            {"account": B.to_string(), "card": of_bob},
        ])
    );
    Ok(())
}

/// Q16. FROZEN IS THE RECORD OF A DECISION. An account the producers
/// froze is answered so, to anybody who is signed in, until a decision
/// unfreezes it. An account nobody can act as that no decision froze
/// (one made so) is not answered as frozen: no decision of the
/// producers gives it an auth service, and a page must not offer to
/// unfreeze it. The answer says the account and no more: the hold
/// itself is a mark in the account's row, which is the accounts
/// service's to answer. That service's own query side answers it as a
/// paged list of all the frozen accounts
/// (`frozenAccounts(first: N) { edges { node { account authService } } }`)
/// and has no read by one account yet.
///
/// Faults it catches: the record of the account that asks answered for
/// the account asked about; an account answered as frozen from what
/// nobody can do as it, where no decision froze it.
#[psibase::test_case(packages("Producers"))]
fn frozen_is_the_record_of_a_decision(chain: psibase::Chain) -> Result<(), psibase::Error> {
    settle(&chain);
    chain.new_account(X)?;
    chain.new_account(STRANGER)?;
    let made_so = account!("madeso");
    accounts::Wrapper::push(&chain)
        .newAccount(made_so, account!("auth-none"), NewAccountMode::RequireNew)
        .get()?;
    chain.start_block();
    let frozen = |account: AccountNumber| {
        let query = format!("{{ frozen(account: \"{account}\") {{ account }} }}");
        answer(&chain, Some(STRANGER), &query)["frozen"].clone()
    };
    assert_eq!(frozen(X), Value::Null);
    propose(&chain, A, Change::Freeze(X));
    assert_eq!(frozen(X), json!({"account": X.to_string()}));
    assert_eq!(frozen(made_so), Value::Null);
    assert_eq!(frozen(STRANGER), Value::Null);
    propose(&chain, A, Change::Unfreeze(X));
    assert_eq!(frozen(X), Value::Null);
    Ok(())
}

/// Q19. THE ACCOUNT OF A KEY'S CODE IS READ FROM THE CHAIN'S RECORD,
/// WHEN IT IS ASKED. What is answered of a key names its code by the 32
/// bytes its claim holds (`keyVerifier`), which never change while the
/// claim stands. Under which account the record lists that code is
/// another question, with an answer of its time: `codeAccount`.
///
/// B registers a key. Its code is listed under the key type's checker
/// account. That account then loses its mark: once the record no longer
/// lists the code, `codeAccount` answers none for it, and what is
/// answered of B's key is what it was, byte for byte. A hash no code has
/// is answered none; one that is not 32 bytes is refused; nobody is
/// told to sign in.
///
/// Faults it catches: the account of a key's code answered from
/// anything but the record at the time (a name kept from the
/// registration, which the record no longer has); a key's code answered
/// as something that changes with the record.
#[psibase::test_case(packages("Producers"))]
fn the_account_of_a_keys_code_is_the_records_at_the_time(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::setcode;
    settle(&chain);
    chain.new_account(STRANGER)?;
    let claim = keyed_candidate(&chain, B, &key(2));
    let checker = verifier_for(&claim.rawData).unwrap();
    let account_of = |hash: &[u8]| {
        let query = format!("{{ codeAccount(hash: {}) }}", bytes_arg(hash));
        ask(&chain, Some(STRANGER), &query)
    };
    let key_of_b = || {
        let query = format!("{{ candidate(account: \"{B}\") {{ keyVerifier keyId key proven }} }}");
        answer(&chain, Some(STRANGER), &query)["candidate"].clone()
    };
    let registered = key_of_b();
    assert_eq!(registered["keyVerifier"], bytes(&claim.verifier[..]));

    assert_eq!(
        account_of(&claim.verifier[..])["data"],
        json!({"codeAccount": checker.to_string()})
    );
    assert_eq!(account_of(&[9; 32])["data"], json!({"codeAccount": null}));
    refused(
        account_of(&claim.verifier[..31]),
        "the hash of code is 32 bytes",
    );
    let query = format!(
        "{{ codeAccount(hash: {}) }}",
        bytes_arg(&claim.verifier[..])
    );
    refused(ask(&chain, None, &query), SIGN_IN);

    // THE LISTING CHANGES AFTER THE REGISTRATION: the checker's account
    // loses its mark (no producer's seat has a key of it, so the node
    // lets it go), and the record that follows does not list its code.
    setcode::Wrapper::push_from(&chain, setcode::SERVICE)
        .setFlags(checker, 0)
        .get()?;
    settle(&chain);
    settle(&chain);
    assert_eq!(
        account_of(&claim.verifier[..])["data"],
        json!({"codeAccount": null})
    );
    assert_eq!(key_of_b(), registered, "what is answered of the key");
    Ok(())
}

/// Q17. ONE SCHEMA FOR THE SERVICE AND ITS APP'S PLUGIN. The file the
/// Producers app's client plugin is built against
/// (`../client-plugin/api/schema.bin`: its own queries, a terminal
/// view's and a page's are compiled for it, and the plugin's own test
/// holds the root it answers by to it) is the schema this service
/// publishes, byte for byte.
///
/// Fault it catches: a field or a record of the query service changed
/// and the file left as it was. Every query compiled against the file is
/// then answered "other definitions" by a chain that runs this service,
/// and what the plugin answers from its memory is no longer what the
/// service would answer.
#[psibase::test_case(packages("Producers"))]
fn the_schema_the_plugin_is_built_against_is_the_one_published(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const FILE: &[u8] = include_bytes!("../../client-plugin/api/schema.bin");
    let published = door(&chain, "", Way::Own, psio::graphql::Post::Schema).unwrap();
    assert!(
        published == FILE,
        "the service publishes a schema of {} bytes and the plugin's file has {}: \
         make the plugin's root agree and write the file again \
         (PSIO_WRITE_FIXTURES=1, the plugin's tests/schema.rs)",
        published.len(),
        FILE.len()
    );
    Ok(())
}

/// Q18. EACH ADDRESS OF THE PAGE IS THE PAGE, AND A QUERY'S ADDRESS NEVER
/// IS. The app's page is one document, which draws the view its address
/// names (`_spa` in its site folder). The node gives an account that has
/// a server the files of its site and nothing more, so the server answers
/// the document where an address names no file. The test publishes a
/// site of two files as the package's build does for the page, and asks
/// as a browser loads a page. `/pql`, `/pql-schema` and `/graphql` are
/// answered as they were: by the query, by the node's own `/graphql`, or
/// not found.
///
/// Faults it catches: the service answers pql alone, so a view's address
/// opened as a document (a link, a reload, a bookmark) is a 404 and Home
/// says that the app cannot open; and the service hands every other
/// request to the site, so a query's address asked with the wrong method
/// is answered with the page.
#[psibase::test_case(packages("Producers"))]
fn each_address_of_the_page_is_the_page(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const PAGE: &[u8] = b"<!doctype html><title>Producers</title>";
    let site = publish(
        &chain,
        PRODUCERS,
        "/site",
        &[
            (
                "index.html".to_string(),
                PAGE.to_vec(),
                files_format::OBJECTIVE,
            ),
            ("_spa".to_string(), b"\n".to_vec(), files_format::OBJECTIVE),
        ],
    );
    let mut publishing = Transaction {
        tapos: Default::default(),
        actions: publish_actions(PRODUCERS, &files_format::Cid::node(site.folder)).to_vec(),
        claims: vec![],
    };
    chain.fill_tapos(&mut publishing, 2);
    let published = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&publishing).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    assert_eq!(published.error_text(), None, "publishing the site");
    chain.start_block();

    let ask = |method: &str, target: &str, body: &[u8]| {
        chain
            .http(&HttpRequest {
                host: format!("{PRODUCERS}.psibase.io"),
                method: method.into(),
                target: target.into(),
                contentType: "".into(),
                body: body.to_vec().into(),
                headers: vec![HttpHeader::new(
                    "Accept",
                    "text/html,application/xhtml+xml,*/*;q=0.8",
                )],
            })
            .unwrap()
    };
    let front = ask("GET", "/", b"");
    assert_eq!(front.status, 200, "/");
    assert!(&front.body[..] == PAGE, "/");

    // A query's address is never the page: asked in a way the query does
    // not answer, it is not found, or it is the node's own `/graphql`.
    assert_eq!(ask("GET", "/pql", b"").status, 404, "GET /pql");
    for (method, target) in [
        ("HEAD", "/pql"),
        ("HEAD", "/pql-schema"),
        ("HEAD", "/graphql"),
        ("POST", "/pql-schema"),
    ] {
        let reply = ask(method, target, b"");
        assert!(reply.status >= 400, "{method} {target}: {}", reply.status);
    }
    for method in ["GET", "POST"] {
        assert!(
            &ask(method, "/graphql", b"{}").body[..] != PAGE,
            "{method} /graphql"
        );
    }
    let no_query = ask("POST", "/pql", b"no query");
    assert_eq!(
        (no_query.status, no_query.contentType.as_str()),
        (200, "application/octet-stream"),
        "POST /pql with a body that is no query"
    );
    let schema = ask("GET", "/pql-schema", b"");
    assert_eq!(
        (schema.status, schema.contentType.as_str()),
        (200, "application/octet-stream"),
        "GET /pql-schema"
    );

    // An address that names no file is the page.
    for target in [
        "/settings",
        "/decision/1",
        "/producer/alice",
        "/about/votes",
    ] {
        let page = ask("GET", target, b"");
        assert_eq!(page.status, 200, "{target}");
        assert!(page.contentType.starts_with("text/html"), "{target}");
        assert!(&page.body[..] == PAGE, "{target}");
    }
    assert_eq!(ask("GET", "/assets/nothing.js", b"").status, 404);
    Ok(())
}
