//! THE PERSON'S OWN LIST OF THEIR TOKENS (gofractally/psibase#2848,
//! `own_list`): a name of their own for a token, their order, the groups
//! by issuer, and the search. The list is a live query of the wallet's
//! own page (`ui/src/queries/tokenList.graphql`, prepared against the
//! schema the plugin publishes); what the person changes is a call of the
//! page's, and the open query is answered again by itself.
//!
//! The host is played (`live_host`): what the plugin keeps with it is
//! looked at as the host holds it.

mod live_host;

use live_host::*;
use psibase::AccountNumber;
use serde_json::{json, Value};
use tokens_client_plugin::api::{self, own_list::*};
use tokens_client_plugin::own_list::{self, OwnList, OwnName};
use tokens_core::events::Event;
use tokens_core::ledger::Addr;

/// A name the chain's coder HASHES and one it keeps readable
/// (`long_names.rs` holds both to the coder's word).
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another hashed name, which no test registers: the host has no
/// spelling for its number.
const UNKNOWN: &str = "tkbznonkuu";

const LIST: &str = include_str!("../../ui/src/queries/tokenList.graphql");
const NAMES: &str = include_str!("../../ui/src/queries/ownNames.graphql");

/// The text of an account's NUMBER, as the service answers an account.
fn id_text(name: &str) -> String {
    AccountNumber::from_exact(name).unwrap().to_string()
}

/// A token as the node answers it: its issuer as the text of its number.
fn token(id: u32, issuer: &str, name: &str) -> String {
    format!(
        r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"{name}"}}"#,
        id_text(issuer)
    )
}

/// 5.0000 of a token at one address, as the node answers a row.
fn row(trustee: &str, beneficiary: &str, kind: u8, token: &str) -> String {
    let id = token
        .split(r#""id":"#)
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .unwrap();
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"0","amount":"50000","terms":3,"orders":0,"token":{token}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

/// The node answers the wallet's subscription with these rows of the
/// user's.
fn answered(subscription: u64, user: &str, rows: &[String]) {
    let _ = user;
    answer_with(
        subscription,
        40,
        &format!(
            r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
            rows.join(",")
        ),
    );
}

/// THREE TOKENS: psi (1) and gold of the hashed issuer (7) in the user's
/// own balance, and a bond of psi's (5) that psi keeps for the user (none
/// of it in the user's own balance).
fn three(subscription: u64, user: &str) {
    answered(
        subscription,
        user,
        &[
            row(user, user, 0, &token(1, "psi", "psi")),
            row("psi", user, 16, &token(5, "psi", "b2612201550")),
            row(user, user, 0, &token(7, HASHED, "gold")),
        ],
    );
}

/// TEN TOKENS, of five issuers: enough for the list to be searched.
fn ten(subscription: u64) {
    let mut rows = vec![
        row("alice", "alice", 0, &token(1, "psi", "psi")),
        row("psi", "alice", 16, &token(3, "psi", "b2612201530")),
        row("psi", "alice", 16, &token(5, "psi", "b2612201550")),
        row("alice", "alice", 0, &token(7, HASHED, "gold")),
        row("alice", "alice", 0, &token(8, UNKNOWN, "silver")),
        row("alice", "alice", 0, &token(9, READABLE, "coin")),
    ];
    for (id, name) in [(10, "aa"), (11, "bb"), (12, "cc"), (13, "dd")] {
        rows.push(row("alice", "alice", 0, &token(id, "bob", name)));
    }
    answered(subscription, "alice", &rows);
}

/// The wallet's own page calls one of the plugin's methods.
fn call(method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    call_as(900, VIEW, "tokens", method, body)
}

fn name_token(token: u32, name: &str) -> Result<Vec<u8>, String> {
    call("name_token", psio::to_pssz(&(token, name.to_string())))
}

fn move_token(token: u32, beside: u32, after: bool) -> Result<Vec<u8>, String> {
    call("move_token", psio::to_pssz(&(token, beside, after)))
}

fn group_by_issuer(on: bool) -> Result<Vec<u8>, String> {
    call("group_by_issuer", psio::to_pssz(&(on,)))
}

fn fold_issuer(issuer: &str, folded: bool) -> Result<Vec<u8>, String> {
    call("fold_issuer", psio::to_pssz(&(issuer.to_string(), folded)))
}

fn move_issuer(issuer: &str, down: bool) -> Result<Vec<u8>, String> {
    call("move_issuer", psio::to_pssz(&(issuer.to_string(), down)))
}

/// The list a page has open, as it was last answered.
struct Open {
    query: Prepared,
    request: u64,
    last: Value,
}

impl Open {
    fn new(request: u64, search: &str) -> Open {
        let query = Prepared::new(LIST);
        let request = open(
            request,
            query.request(&json!({ "search": search }).to_string()),
        );
        let mut list = Open {
            query,
            request,
            last: Value::Null,
        };
        list.again();
        list
    }

    /// Takes the answers that came since last asked; whether any did.
    fn again(&mut self) -> bool {
        match items(self.request).pop() {
            Some(item) => {
                self.last = self.query.read(&item.answer);
                assert_eq!(self.last["errors"], Value::Null, "{}", self.last);
                true
            }
            None => false,
        }
    }

    fn list(&self) -> &Value {
        &self.last["data"]["tokenList"]
    }

    /// The numbers of the listed tokens, group by group.
    fn ids(&self) -> Vec<Vec<u64>> {
        groups(self.list())
            .iter()
            .map(|group| {
                tokens(group)
                    .iter()
                    .map(|token| token["token"]["id"].as_u64().unwrap())
                    .collect()
            })
            .collect()
    }

    /// One listed token, by its number.
    fn token(&self, id: u64) -> Value {
        groups(self.list())
            .iter()
            .flat_map(tokens)
            .find(|token| token["token"]["id"] == id)
            .unwrap_or_else(|| panic!("token {id} is listed: {}", self.list()))
    }

    /// Each group's issuer and whether it is folded.
    fn heads(&self) -> Vec<(String, bool)> {
        groups(self.list())
            .iter()
            .map(|group| {
                (
                    group["issuer"].as_str().unwrap().to_string(),
                    group["folded"].as_bool().unwrap(),
                )
            })
            .collect()
    }
}

fn groups(list: &Value) -> Vec<Value> {
    list["groups"]
        .as_array()
        .unwrap_or_else(|| panic!("a list: {list}"))
        .clone()
}

fn tokens(group: &Value) -> Vec<Value> {
    group["tokens"].as_array().unwrap().clone()
}

/// The labels of a listed token's figures.
fn figure_labels(token: &Value) -> Vec<String> {
    token["figures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|figure| figure["label"].as_str().unwrap().to_string())
        .collect()
}

/// THE LIST AS IT COMES: by the tokens' numbers, no name of the person's
/// own, and A LINE ONLY FOR WHAT IS NOT ZERO. The faults this catches: a
/// "Yours 0.0000" line on a token the user has only in an app's keeping
/// (the owner: "If non are hld by your or for you or Yours... we can
/// simply eclude the 0"); a list that waits for something no page asked.
#[test]
fn the_list_has_a_line_only_for_what_is_not_zero() {
    let subscription = start();
    three(subscription, "alice");
    let list = Open::new(7, "");
    assert_eq!(list.ids(), vec![vec![1, 5, 7]]);
    assert_eq!(list.heads(), vec![(String::new(), false)]);
    assert_eq!(
        (
            &list.list()["byIssuer"],
            &list.list()["searchable"],
            &list.list()["more"],
            &list.list()["noMatch"]
        ),
        (&json!(false), &json!(false), &json!(false), &json!(""))
    );
    assert_eq!(figure_labels(&list.token(1)), vec!["Yours"]);
    // psi keeps the bond for alice: nothing of it is in her own balance.
    assert_eq!(figure_labels(&list.token(5)), vec!["Held for you"]);
    assert_eq!(list.token(5)["figures"][0]["figure"], "5.0000");
    assert_eq!(list.token(5)["ownName"], "");
    assert_eq!(list.token(5)["tokenName"], "psi.b2612201550");
    assert_eq!(list.token(5)["route"], "/token/5");
    // (The record the terminal view lists from still has the three.)
    let figures = Prepared::new(
        "{ figures(first: 100) { edges { node { token { id } figures { label zero } } } } }",
    );
    let terminal = open(8, figures.request("{}"));
    let said = figures.read(&item(terminal).answer);
    assert_eq!(
        said["data"]["figures"]["edges"][1]["node"]["figures"]
            .as_array()
            .unwrap()
            .len(),
        3,
        "{said}"
    );
}

/// A NAME OF THE PERSON'S OWN, AND THEIR ORDER. The faults this catches:
/// a name that takes the place of the token's unique name (it is BESIDE
/// it); a change the open list is not told of (the page would show the
/// old name until it was loaded again); a change of the chain's that puts
/// the list back in the order of the tokens' numbers; the row read from
/// the host again with every block.
#[test]
fn a_person_names_a_token_and_puts_the_list_in_an_order_and_the_open_list_follows() {
    let subscription = start();
    three(subscription, "alice");
    let mut list = Open::new(7, "");
    let names = Prepared::new(NAMES);
    let named = open(8, names.request(r#"{"tokens":[7,5,99]}"#));
    assert_eq!(
        names.read(&item(named).answer)["data"]["ownNames"],
        json!(["", "", ""])
    );

    // The spaces around a name are dropped.
    name_token(5, "  Roof fund ").expect("named");
    assert!(list.again(), "the open list is answered again by itself");
    assert_eq!(list.token(5)["ownName"], "Roof fund");
    assert_eq!(
        list.token(5)["tokenName"],
        "psi.b2612201550",
        "the unique name stays beside the person's own"
    );
    assert_eq!(list.token(1)["ownName"], "");
    assert_eq!(
        names.read(&item(named).answer)["data"]["ownNames"],
        json!(["", "Roof fund", ""]),
        "in the order asked; none: empty"
    );

    // The same name again changes nothing: nothing is said again.
    name_token(5, "Roof fund").expect("named");
    assert!(!list.again(), "what did not change is not said again");

    // gold before psi; then the bond after gold.
    move_token(7, 1, false).expect("moved");
    assert!(list.again());
    assert_eq!(list.ids(), vec![vec![7, 1, 5]]);
    move_token(5, 7, true).expect("moved");
    assert!(list.again());
    assert_eq!(list.ids(), vec![vec![7, 5, 1]]);

    // bob pays alice: her figure changes, HER ORDER AND HER NAME STAY, and
    // the row the host keeps is not read again for it.
    let read_before = table_gets("OwnList");
    let (alice, bob) = (account("alice"), account("bob"));
    block(
        subscription,
        41,
        vec![Event::Transferred {
            token: 1,
            seq: next_seq(),
            from: Addr::own(bob),
            from_terms: 0,
            to: Addr::own(alice),
            amount: 25000,
            to_terms: 0,
            flags: 0,
            memo: "hi".into(),
            data: vec![],
            by: bob,
        }],
    );
    assert!(list.again(), "the figure changed");
    assert_eq!(list.token(1)["figures"][0]["figure"], "7.5000");
    assert_eq!(list.ids(), vec![vec![7, 5, 1]]);
    assert_eq!(list.token(5)["ownName"], "Roof fund");
    assert_eq!(
        table_gets("OwnList"),
        read_before,
        "a block of the chain's is no reason to read what the device keeps"
    );

    // An empty name takes the name away.
    name_token(5, "").expect("taken away");
    assert!(list.again());
    assert_eq!(list.token(5)["ownName"], "");
}

/// WHERE IT IS KEPT: one row of the plugin's kept table, BY THE NUMBER OF
/// THE ACCOUNT, with the host; another account of the same device has its
/// own; and it is there again when the plugin starts again. The faults
/// this catches: a row keyed by the account's text (a hashed account has
/// two texts); one account's names shown to another signed in on the same
/// device; names lost with the page.
#[test]
fn what_a_person_made_of_the_list_is_kept_by_the_accounts_number_and_is_theirs_alone() {
    // A hashed account: its number's text is not its spelling.
    let subscription = start_as(HASHED);
    register(HASHED);
    three(subscription, HASHED);
    let mut list = Open::new(7, "");
    name_token(1, "Savings").expect("named");
    move_token(7, 1, false).expect("moved");
    assert!(list.again());
    assert_eq!(list.ids(), vec![vec![7, 1, 5]]);

    let rows = kept_rows("OwnList");
    assert_eq!(rows.len(), 1, "one row an account");
    let number = AccountNumber::from_exact(HASHED).unwrap().value;
    assert_eq!(rows[0].0, psio::to_key(&number), "the key is the number");
    assert_eq!(
        psio::from_pssz::<OwnList>(&rows[0].1).unwrap(),
        OwnList {
            user: number,
            names: vec![OwnName {
                token: 1,
                name: "Savings".to_string()
            }],
            order: vec![7, 1, 5],
            ..OwnList::default()
        }
    );

    // Another account signs in on the same device (the plugin as newly
    // loaded: a change of user is a new instance; the host's store stays).
    tokens_client_plugin::state::as_new();
    let subscription = start_as("alice");
    three(subscription, "alice");
    let other = Open::new(7, "");
    assert_eq!(other.ids(), vec![vec![1, 5, 7]], "her own order: none yet");
    assert_eq!(other.token(1)["ownName"], "");
    name_token(1, "Mine").expect("named");
    assert_eq!(kept_rows("OwnList").len(), 2);

    // The first account again: the plugin is new, the host kept the row.
    tokens_client_plugin::state::as_new();
    let subscription = start_as(HASHED);
    register(HASHED);
    three(subscription, HASHED);
    let list = Open::new(7, "");
    assert_eq!(list.ids(), vec![vec![7, 1, 5]]);
    assert_eq!(list.token(1)["ownName"], "Savings");
}

/// BY ISSUER. A group is of one ACCOUNT, whichever text a row or a view
/// has it as. The faults this catches: two groups for one hashed issuer
/// (its spelling and the `#` text of its number are two texts); a fold or
/// a move asked by the issuer's SPELLING (as the list shows it) that
/// finds no group; a token listed under another issuer's head.
#[test]
fn the_list_is_grouped_by_issuer_and_an_issuer_is_one_account_whatever_it_is_written_as() {
    let subscription = start();
    register(HASHED);
    register(READABLE);
    ten(subscription);
    let mut list = Open::new(7, "");
    assert_eq!(list.ids(), vec![vec![1, 3, 5, 7, 8, 9, 10, 11, 12, 13]]);

    group_by_issuer(true).expect("grouped");
    assert!(list.again());
    assert_eq!(list.list()["byIssuer"], json!(true));
    let unknown = id_text(UNKNOWN);
    assert_eq!(
        list.heads(),
        vec![
            ("psi".to_string(), false),
            // (The host has its spelling.)
            (HASHED.to_string(), false),
            // (The host has none: the `#` text of its number.)
            (unknown.clone(), false),
            (READABLE.to_string(), false),
            ("bob".to_string(), false),
        ]
    );
    assert_eq!(
        list.ids(),
        vec![
            vec![1, 3, 5],
            vec![7],
            vec![8],
            vec![9],
            vec![10, 11, 12, 13]
        ]
    );

    // Folded by the SPELLING the list showed; the other by its `#` text.
    fold_issuer(HASHED, true).expect("folded");
    fold_issuer(&unknown, true).expect("folded");
    assert!(list.again());
    assert_eq!(
        list.heads()
            .into_iter()
            .filter(|(_, folded)| *folded)
            .map(|(issuer, _)| issuer)
            .collect::<Vec<_>>(),
        vec![HASHED.to_string(), unknown.clone()]
    );
    // (A folded group still has its tokens: a view draws none of them.)
    assert_eq!(list.ids()[1], vec![7]);
    fold_issuer(&unknown, false).expect("opened");

    // bob's group one place up, twice; the hashed issuer's down, to the end.
    move_issuer("bob", false).expect("moved");
    move_issuer("bob", false).expect("moved");
    assert!(list.again());
    assert_eq!(
        list.heads().into_iter().map(|(i, _)| i).collect::<Vec<_>>(),
        vec!["psi", HASHED, "bob", unknown.as_str(), READABLE]
    );
    for _ in 0..3 {
        move_issuer(HASHED, true).expect("moved");
    }
    // (At the end: one more changes nothing, and is no failure.)
    move_issuer(HASHED, true).expect("nothing to move");
    assert!(list.again());
    assert_eq!(
        list.heads(),
        vec![
            ("psi".to_string(), false),
            ("bob".to_string(), false),
            (unknown.clone(), false),
            (READABLE.to_string(), false),
            (HASHED.to_string(), true),
        ]
    );

    // A token moved within its issuer's group stays under its issuer.
    move_token(13, 10, false).expect("moved");
    assert!(list.again());
    assert_eq!(list.ids()[1], vec![13, 10, 11, 12]);
    assert_eq!(list.ids()[0], vec![1, 3, 5]);

    // An account that issues none of the listed tokens.
    assert_eq!(
        fold_issuer("carol", true).unwrap_err(),
        own_list::NOT_AN_ISSUER
    );
    assert_eq!(
        move_issuer("carol", true).unwrap_err(),
        own_list::NOT_AN_ISSUER
    );

    // One list again: the tokens in the person's order of TOKENS, which
    // the order of the groups is no part of.
    group_by_issuer(false).expect("one list");
    assert!(list.again());
    assert_eq!(list.heads(), vec![(String::new(), false)]);
    assert_eq!(list.ids(), vec![vec![1, 3, 5, 7, 8, 9, 13, 10, 11, 12]]);
}

/// THE SEARCH: by the person's own name, by the unique name AS SHOWN, and
/// by the issuer AS TYPED (by its number). The faults this catches: a
/// token of a hashed issuer the host has no spelling for, which nothing a
/// person can type would find; a search that looks only at the unique
/// name, or only in the case typed; a folded group hiding what was found.
#[test]
fn a_long_list_is_searched_by_own_name_by_the_name_shown_and_by_the_issuer_typed() {
    let subscription = start();
    register(HASHED);
    register(READABLE);
    ten(subscription);
    name_token(12, "Roof Fund").expect("named");
    group_by_issuer(true).expect("grouped");
    fold_issuer("bob", true).expect("folded");

    let found = |search: &str| {
        let list = Open::new(7, search);
        let found: Vec<u64> = list.ids().into_iter().flatten().collect();
        (found, list)
    };
    let (all, list) = found("");
    assert_eq!(all.len(), 10);
    assert_eq!(list.list()["searchable"], json!(true));

    // The person's own name, in whatever case; the group it is in was
    // folded, and is shown open with what was found.
    let (ids, list) = found("  roof f");
    assert_eq!(ids, vec![12]);
    assert_eq!(list.heads(), vec![("bob".to_string(), false)]);
    // The unique name as shown.
    assert_eq!(found("b26122015").0, vec![3, 5]);
    assert_eq!(found("GOLD").0, vec![7]);
    // A hashed issuer by its spelling: as shown (the host gave it)...
    assert_eq!(found(HASHED).0, vec![7]);
    assert_eq!(found(READABLE).0, vec![9]);
    // ...and the one the host has no spelling for, shown as the `#` text
    // of its number: by the NAME typed, which is that number, and by the
    // text shown.
    assert_eq!(found(UNKNOWN).0, vec![8]);
    assert_eq!(found(&id_text(UNKNOWN)).0, vec![8]);
    // An issuer's every token.
    assert_eq!(found("psi").0, vec![1, 3, 5]);

    // Nothing found: the list says so, in the plugin's words.
    let (ids, list) = found("zinc");
    assert!(ids.is_empty());
    assert_eq!(list.list()["noMatch"], NO_MATCH);
    assert_eq!(list.list()["groups"], json!([]));
}

/// A SHORT LIST IS NOT SEARCHED: it has no search box, and what a page
/// sends as `search` narrows nothing.
#[test]
fn a_list_of_eight_tokens_or_fewer_is_not_narrowed() {
    let subscription = start();
    three(subscription, "alice");
    let list = Open::new(7, "gold");
    assert_eq!(list.list()["searchable"], json!(false));
    assert_eq!(list.ids(), vec![vec![1, 5, 7]]);
    assert_eq!(SEARCH_FROM, 8);
}

/// WHAT IS REFUSED, in the wallet's words, with nothing kept.
#[test]
fn a_name_too_long_or_not_text_and_a_move_of_what_is_not_listed_are_refused() {
    let subscription = start();
    three(subscription, "alice");
    let twenty_four = "a".repeat(24);
    assert_eq!(
        name_token(1, &format!("{twenty_four}b")).unwrap_err(),
        own_list::NAME_TOO_LONG
    );
    assert_eq!(
        name_token(1, "two\nlines").unwrap_err(),
        own_list::NAME_NOT_TEXT
    );
    assert_eq!(move_token(1, 99, false).unwrap_err(), own_list::NOT_LISTED);
    assert_eq!(move_token(99, 1, false).unwrap_err(), own_list::NOT_LISTED);
    assert_eq!(move_token(1, 1, true).unwrap_err(), own_list::NOT_LISTED);
    assert!(
        kept_rows("OwnList").is_empty(),
        "what was refused kept nothing"
    );
    // Twenty-four characters are a name, counted as characters, not bytes.
    name_token(1, &twenty_four).expect("named");
    name_token(1, &"é".repeat(24)).expect("named");
    assert_eq!(NAME_MAX, 24);
}

/// IT IS THE WALLET'S OWN VIEW'S ALONE. The faults this catches: another
/// app's plugin reading what a person calls their tokens or how they
/// arranged them (it says something of the person that is nowhere on
/// chain), or changing it.
#[test]
fn another_apps_plugin_is_told_nothing_of_the_list_and_changes_nothing_of_it() {
    let subscription = start();
    three(subscription, "alice");
    name_token(5, "Roof fund").expect("named");
    let was = kept_rows("OwnList");

    for (text, values, field) in [
        (LIST, r#"{"search":""}"#, "tokenList"),
        (NAMES, r#"{"tokens":[5]}"#, "ownNames"),
    ] {
        let query = Prepared::new(text);
        let asked = open_as(11, "exchange", "exchange", query.request(values));
        let said = query.read(&item(asked).answer);
        assert_eq!(said["data"][field], Value::Null, "{said}");
        assert!(
            said["errors"]
                .to_string()
                .contains("this is for the wallet's own view"),
            "{said}"
        );
        assert!(!said.to_string().contains("Roof fund"), "{said}");
    }

    for (method, body) in [
        ("name_token", psio::to_pssz(&(5u32, "theirs".to_string()))),
        ("move_token", psio::to_pssz(&(7u32, 1u32, false))),
        ("group_by_issuer", psio::to_pssz(&(true,))),
        ("fold_issuer", psio::to_pssz(&("psi".to_string(), true))),
        ("move_issuer", psio::to_pssz(&("psi".to_string(), true))),
    ] {
        // Its plugin, for its own page; and its page itself.
        for from in ["exchange", "exchange/view"] {
            call_as(901, from, "exchange", method, body.clone())
                .expect_err("another app is not answered");
        }
    }
    assert_eq!(kept_rows("OwnList"), was, "and nothing was changed");
}

// ---------------------------------------------------------------------
// What needs no host

fn figures(id: u32, issuer: &str, yours: u64, for_you: u64) -> api::TokenFigures {
    let figure = |id: &str, label: &str, units: u64| api::Figure {
        id: id.to_string(),
        label: label.to_string(),
        figure: units.to_string(),
        zero: units == 0,
    };
    api::TokenFigures {
        token: api::TokenInfo {
            id,
            issuer: issuer.to_string(),
            label: format!("{issuer}.t{id}"),
            ..api::TokenInfo::default()
        },
        token_name: format!("{issuer}.t{id}"),
        route: format!("/token/{id}"),
        figures: vec![
            figure(api::group::YOURS, "Yours", yours),
            figure(api::group::HELD_FOR_YOU, "Held for you", for_you),
            figure(api::group::HELD_BY_YOU, "Held by you", 0),
        ],
        ..api::TokenFigures::default()
    }
}

fn ids(list: &api::TokenList) -> Vec<Vec<u32>> {
    list.groups
        .iter()
        .map(|group| group.tokens.iter().map(|t| t.token.id).collect())
        .collect()
}

/// A TOKEN THAT IS NEW TO THE LIST APPEARS AT ITS END, and one that left
/// and comes back is where it was. The fault this catches: an order that
/// forgets a token while it is not listed (a bond redeemed and bought
/// again would jump to the end).
#[test]
fn a_new_token_is_listed_at_the_end_and_one_that_comes_back_where_it_was() {
    let own = OwnList {
        order: vec![9, 4, 2],
        ..OwnList::default()
    };
    let rows = |tokens: &[u32]| tokens.iter().map(|id| figures(*id, "bob", 1, 0)).collect();
    // 6 and 3 were never placed: after the placed ones, by their numbers.
    let list = own_list::arrange(rows(&[2, 3, 4, 6, 9]), false, &own);
    assert_eq!(ids(&list), vec![vec![9, 4, 2, 3, 6]]);
    // 4 is not listed now; 3 is moved to the front: 4 keeps a place.
    let order = own_list::moved(&[2, 3, 6, 9], &own.order, 3, 9, false).unwrap();
    assert_eq!(order, vec![3, 9, 2, 6, 4]);
    let own = OwnList { order, ..own };
    let list = own_list::arrange(rows(&[2, 3, 4, 6, 9]), false, &own);
    assert_eq!(ids(&list), vec![vec![3, 9, 2, 6, 4]]);
    // Nothing listed: no group at all.
    assert!(own_list::arrange(Vec::new(), false, &own).groups.is_empty());
}

/// The same for the groups: an issuer that is new comes after those the
/// person placed, where its first token is.
#[test]
fn a_new_issuers_group_comes_after_those_the_person_placed() {
    let number = |name: &str| AccountNumber::from_exact(name).unwrap().value;
    let own = OwnList {
        by_issuer: true,
        issuers: vec![number("carol"), number("bob")],
        folded: vec![number("bob")],
        ..OwnList::default()
    };
    let list = own_list::arrange(
        vec![
            figures(1, "alice", 1, 0),
            figures(2, "bob", 0, 3),
            figures(3, "carol", 1, 0),
            figures(4, "bob", 1, 0),
            // (Nothing of it is the person's now: no figure at all.)
            figures(5, "dave", 0, 0),
        ],
        true,
        &own,
    );
    assert_eq!(ids(&list), vec![vec![3], vec![2, 4], vec![1], vec![5]]);
    assert_eq!(
        list.groups
            .iter()
            .map(|g| (g.issuer.as_str(), g.folded))
            .collect::<Vec<_>>(),
        vec![
            ("carol", false),
            ("bob", true),
            ("alice", false),
            ("dave", false)
        ]
    );
    assert!(list.more && list.by_issuer && !list.searchable);
    let labels = |id: u32| -> Vec<String> {
        list.groups
            .iter()
            .flat_map(|g| &g.tokens)
            .find(|t| t.token.id == id)
            .unwrap()
            .figures
            .iter()
            .map(|f| f.label.clone())
            .collect()
    };
    assert_eq!(labels(2), vec!["Held for you"]);
    assert_eq!(labels(4), vec!["Yours"]);
    assert!(labels(5).is_empty());
}

#[test]
fn a_name_is_kept_trimmed_and_held_to_twenty_four_characters_of_one_line() {
    assert_eq!(
        own_list::checked_name("  Roof fund\u{a0}"),
        Ok("Roof fund".to_string())
    );
    assert_eq!(own_list::checked_name("   "), Ok(String::new()));
    assert_eq!(
        own_list::checked_name(&"x".repeat(25)),
        Err(own_list::NAME_TOO_LONG)
    );
    assert_eq!(own_list::checked_name("a\tb"), Err(own_list::NAME_NOT_TEXT));
    assert_eq!(
        own_list::checked_name("a\u{0}b"),
        Err(own_list::NAME_NOT_TEXT)
    );
}
