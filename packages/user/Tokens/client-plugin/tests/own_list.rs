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
use psibase_client_plugin::envelope::OK;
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
    // The one number of each: all of it that is alice's, wherever kept.
    assert_eq!(list.token(1)["total"], "5.000");
    assert_eq!(list.token(5)["total"], "5.000");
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
    assert_eq!(list.list()["searched"], json!(false));

    // The person's own name, in whatever case; the group it is in was
    // folded, and is shown open with what was found. THE ANSWER SAYS THAT
    // IT IS WHAT A SEARCH FOUND: a view offers no fold on it (a press on
    // an open head would fold a group the person never saw fold, to be
    // found folded when the box is emptied).
    let (ids, list) = found("  roof f");
    assert_eq!(ids, vec![12]);
    assert_eq!(list.heads(), vec![("bob".to_string(), false)]);
    assert_eq!(list.list()["searched"], json!(true));
    // (What is kept is untouched by a search: bob's group is still folded.)
    assert!(found("").1.heads().contains(&("bob".to_string(), true)));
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
    assert_eq!(list.list()["searched"], json!(true));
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
    assert_eq!(
        list.list()["searched"],
        json!(false),
        "and it does not say it did"
    );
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
    // (A right-to-left override; a zero-width space alone.)
    assert_eq!(
        name_token(1, "Sav\u{202E}ings").unwrap_err(),
        own_list::NAME_HIDDEN
    );
    assert_eq!(
        name_token(1, "\u{200B}").unwrap_err(),
        own_list::NAME_HIDDEN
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

/// THE ONE NUMBER OF A TOKEN IN THE LIST (the owner, 2026-12-22: "these
/// shoul be boiled down to 1 number with a fixed number of sig digites
/// util you open them"): four digits, CUT DOWN. The faults this catches:
/// a number rounded up (a list that says 10.00K of 9,999.9 says more
/// than there is); every decimal place of a small amount; a large amount
/// written out; places a token does not have; a count of digits under
/// three (which no scale can be written in).
#[test]
fn the_one_number_is_four_digits_cut_down_and_never_rounded_up() {
    use tokens_client_plugin::show::short_figure;
    for (units, precision, said) in [
        (0, 4, "0"),
        (980_000, 4, "98.00"),
        (1_500_000, 8, "0.01500"),
        (15, 8, "0.00000015"),
        (12_345_678, 4, "1,234"),
        (99_999, 1, "9,999"),
        (19_999_999, 4, "1,999"),
        (900_000_000, 4, "90.00K"),
        (999_999_999, 4, "99.99K"),
        (12_345_678_912, 4, "1.234M"),
        (1_234_567, 0, "1.234M"),
        (999_999_999_999, 0, "999.9B"),
        (5, 1, "0.5"),
        (98, 0, "98"),
        (u64::MAX, 0, "18.44Qi"),
        (u64::MAX, 18, "18.44"),
    ] {
        assert_eq!(
            short_figure(units, precision, TOTAL_DIGITS),
            said,
            "{units} units at {precision} places"
        );
    }
    // Another count of digits; under three is three.
    assert_eq!(short_figure(123_456, 0, 3), "123K");
    assert_eq!(short_figure(123_456, 0, 2), "123K");
    assert_eq!(short_figure(12_345_678_912, 4, 6), "1.23456M");
    assert_eq!(short_figure(1_234_567, 1, 6), "123,456");
    assert_eq!(short_figure(1_234_567, 1, 8), "123,456.7");
    assert_eq!(short_figure(1_234_567, 6, 8), "1.234567");
}

/// WHICH NUMBER IT IS: all of the token that is the person's, in their
/// own balance and in another's keeping together; what they keep for
/// others is not theirs and is not counted. The faults this catches: the
/// own balance alone (a bond psi keeps until it is due would read 0); a
/// sum of all three (an escrow kept for somebody would read as owned).
#[test]
fn a_listed_tokens_one_number_is_all_of_it_that_is_the_persons() {
    let row = |id: u32, yours: &str, for_you: &str, by_you: &str| {
        let figure = |id: &str, label: &str, figure: &str| api::Figure {
            id: id.to_string(),
            label: label.to_string(),
            figure: figure.to_string(),
            zero: figure.bytes().all(|b| !b.is_ascii_digit() || b == b'0'),
        };
        api::TokenFigures {
            token: api::TokenInfo {
                id,
                precision: 4,
                issuer: "bob".to_string(),
                label: format!("bob.t{id}"),
                ..api::TokenInfo::default()
            },
            figures: vec![
                figure(api::group::YOURS, "Yours", yours),
                figure(api::group::HELD_FOR_YOU, "Held for you", for_you),
                figure(api::group::HELD_BY_YOU, "Held by you", by_you),
            ],
            ..api::TokenFigures::default()
        }
    };
    let list = own_list::arrange(
        vec![
            row(1, "98.0000", "0.0000", "0.0000"),
            row(2, "0.0000", "90,000.0000", "0.0000"),
            row(3, "1.0000", "2.0000", "500.0000"),
            row(4, "0.0000", "0.0000", "7.0000"),
        ],
        false,
        &OwnList::default(),
    )
    .expect("a list");
    let said: Vec<(&str, Vec<&str>)> = list.groups[0]
        .tokens
        .iter()
        .map(|token| {
            let lines = token.figures.iter().map(|f| f.figure.as_str()).collect();
            (token.total.as_str(), lines)
        })
        .collect();
    assert_eq!(
        said,
        vec![
            ("98.00", vec!["98.0000"]),
            ("90.00K", vec!["90,000.0000"]),
            ("3.000", vec!["1.0000", "2.0000", "500.0000"]),
            ("0", vec!["7.0000"]),
        ]
    );
}

/// A TOKEN THAT IS NEW TO THE LIST APPEARS AT ITS END, and one that left
/// the list KEEPS ITS NEIGHBOURS while it is away: it comes back between
/// the two it stood between, whatever the person moved elsewhere
/// meanwhile. The faults this catches: an order that forgets a token
/// while it is not listed (a bond redeemed and bought again would jump to
/// the end); a move that rewrites the order as "what is listed, then the
/// rest", after which the token that was away comes back LAST, behind a
/// token that never had a place.
#[test]
fn a_new_token_is_listed_at_the_end_and_one_that_is_away_keeps_its_neighbours() {
    let own = OwnList {
        order: vec![9, 4, 2],
        ..OwnList::default()
    };
    let rows = |tokens: &[u32]| tokens.iter().map(|id| figures(*id, "bob", 1, 0)).collect();
    let arranged = |tokens: &[u32], own: &OwnList| {
        ids(&own_list::arrange(rows(tokens), false, own).expect("a list"))
    };
    // 6 and 3 were never placed: after the placed ones, by their numbers.
    assert_eq!(arranged(&[2, 3, 4, 6, 9], &own), vec![vec![9, 4, 2, 3, 6]]);
    // 4 is not listed now; 3 is moved to the front. 4 stays between 9 and
    // 2, and 6, which never had a place, is not put before it.
    let order = own_list::moved(&[2, 3, 6, 9], &own.order, 3, 9, false).unwrap();
    assert_eq!(order, vec![3, 9, 4, 2, 6]);
    let own = OwnList { order, ..own };
    assert_eq!(arranged(&[2, 3, 6, 9], &own), vec![vec![3, 9, 2, 6]]);
    assert_eq!(arranged(&[2, 3, 4, 6, 9], &own), vec![vec![3, 9, 4, 2, 6]]);
    // One of its two neighbours is moved while it is away: it stays by
    // the other.
    let order = own_list::moved(&[2, 3, 6, 9], &own.order, 9, 6, true).unwrap();
    assert_eq!(order, vec![3, 4, 2, 6, 9]);
    // What is moved lands RIGHT beside the token named, on the screen and
    // in what is kept, though a token that is away stood between them.
    let order = own_list::moved(&[2, 3, 6, 9], &order, 2, 3, true).unwrap();
    assert_eq!(order, vec![3, 2, 4, 6, 9]);
    // A move by a token that is not listed moves nothing.
    assert_eq!(own_list::moved(&[2, 3, 6, 9], &order, 2, 4, true), None);
    assert_eq!(own_list::moved(&[2, 3, 6, 9], &order, 4, 2, true), None);
    // Nothing listed: no group at all.
    assert!(own_list::arrange(Vec::new(), false, &own)
        .expect("a list")
        .groups
        .is_empty());
}

/// THE MOST PLACES KEPT (1000). Past it the places of what is NOT listed
/// now are given up, the last first; what is listed keeps its place. The
/// faults this catches: an order that grows with every token a person
/// ever held; a cut that takes the place of a token that is on the
/// screen (it would jump to the end at the next answer).
#[test]
fn past_a_thousand_places_those_of_tokens_that_are_away_are_given_up_last_first() {
    assert_eq!(MOST_PLACES, 1000);
    // A thousand places, all of tokens that are away; then three listed
    // tokens, none with a place yet.
    let away: Vec<u32> = (10_000..11_000).collect();
    let listed = [1, 2, 3];
    let order = own_list::moved(&listed, &away, 3, 1, false).unwrap();
    assert_eq!(order.len(), MOST_PLACES);
    // The three listed are kept, in the order the move left them in...
    let kept: Vec<u32> = order
        .iter()
        .copied()
        .filter(|x| listed.contains(x))
        .collect();
    assert_eq!(kept, vec![3, 1, 2]);
    // ...and it is the LAST three of those away that gave way.
    let left: Vec<u32> = order
        .iter()
        .copied()
        .filter(|x| !listed.contains(x))
        .collect();
    assert_eq!(left, (10_000..10_997).collect::<Vec<u32>>());
    // Under the bound nothing is given up.
    let few: Vec<u32> = (10_000..10_997).collect();
    assert_eq!(
        own_list::moved(&listed, &few, 3, 1, false).unwrap().len(),
        1000
    );
}

/// A TOKEN WHOSE ISSUER DOES NOT READ AS AN ACCOUNT IS NOT LISTED UNDER A
/// GUESS. The fault this catches: such a row falling silently into a
/// group of "no issuer" (number 0) that can be neither folded nor moved,
/// together with every other row of the kind.
#[test]
fn a_token_whose_issuer_cannot_be_read_fails_the_list_and_is_not_grouped_under_a_guess() {
    for by_issuer in [false, true] {
        let own = OwnList {
            by_issuer,
            ..OwnList::default()
        };
        for unread in ["", "Not An Account", "#"] {
            let said = own_list::arrange(
                vec![figures(1, "bob", 1, 0), figures(7, unread, 1, 0)],
                false,
                &own,
            )
            .expect_err("no list under a guess");
            assert_eq!(said, own_list::issuer_not_read(7, unread));
            assert!(said.contains("token #7"), "{said}");
        }
    }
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
    )
    .expect("a list");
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

/// A NAME HAS NO CHARACTER THAT IS NOT SHOWN, and none that turns the
/// text around it. The faults this catches: a name that looks empty (a
/// zero-width space alone) and stands in the list as a blank line; a name
/// that reads backwards (a right-to-left override before it).
#[test]
fn a_name_with_a_hidden_character_or_a_mark_of_direction_is_refused() {
    for mark in [
        '\u{200B}',
        '\u{202E}',
        '\u{2066}',
        '\u{2067}',
        '\u{2068}',
        '\u{2069}',
        '\u{200E}',
        '\u{200F}',
        '\u{202A}',
        '\u{202D}',
        '\u{2060}',
        '\u{FEFF}',
        '\u{00AD}',
        '\u{061C}',
        '\u{3164}',
        '\u{E0041}',
    ] {
        for name in [
            format!("{mark}"),
            format!("Sav{mark}ings"),
            format!("{mark}Savings"),
            format!("Savings{mark}"),
        ] {
            assert_eq!(
                own_list::checked_name(&name),
                Err(own_list::NAME_HIDDEN),
                "U+{:04X} in {name:?}",
                mark as u32
            );
        }
    }
    // A joiner or a variation selector is written WITH another character:
    // alone it is nothing shown.
    for alone in [
        "\u{200D}",
        "\u{200C}\u{200D}",
        "\u{FE0F}",
        "\u{200D}\u{FE0F}",
    ] {
        assert_eq!(
            own_list::checked_name(alone),
            Err(own_list::NAME_HIDDEN),
            "{alone:?}"
        );
    }
    // What is written passes: letters of any script, an emoji, an emoji
    // made of several, an emoji with its form chosen.
    for name in [
        "Épargne",
        "貯金",
        "חיסכון",
        "🏠 House",
        "👨\u{200D}👩\u{200D}👧 Family",
        "❤\u{FE0F} gifts",
        "می\u{200C}خواهم",
    ] {
        assert_eq!(own_list::checked_name(name), Ok(name.to_string()));
    }
}

/// THE MOST NAMES KEPT (500), and what a name past it does. Names are
/// not taken away when a token leaves the list, so at the bound the
/// OLDEST name of a token that is not listed now gives way. The faults
/// this catches: a person told to take a name away with no list to find
/// it in (the names of tokens long gone); a name of a token that is ON
/// the list given up; a name without end.
#[test]
fn past_five_hundred_names_the_oldest_name_of_a_token_not_listed_gives_way() {
    assert_eq!(MOST_NAMES, 500);
    let name = |token: u32| OwnName {
        token,
        name: format!("n{token}"),
    };
    // 500 names: tokens 1..=500, of which 1, 2 and 4 are listed now.
    let full: Vec<OwnName> = (1..=500).map(name).collect();
    let listed = [1u32, 2, 4, 900];

    let mut names = full.clone();
    own_list::named(&mut names, 900, "New", Some(&listed)).expect("named");
    assert_eq!(names.len(), 500);
    assert!(
        !names.iter().any(|own| own.token == 3),
        "the oldest name of a token that is not listed gave way"
    );
    assert!(names.iter().any(|own| own.token == 1) && names.iter().any(|own| own.token == 2));
    assert_eq!(
        names.last().unwrap(),
        &OwnName {
            token: 900,
            name: "New".into()
        }
    );

    // Renaming, and taking a name away, need no room.
    let mut names = full.clone();
    own_list::named(&mut names, 7, "Again", None).expect("renamed");
    assert_eq!(names.len(), 500);
    own_list::named(&mut names, 7, "", None).expect("taken away");
    assert_eq!(names.len(), 499);

    // Every kept name is of a listed token (or the list was not read):
    // refused, in words, and nothing changes.
    let every: Vec<u32> = (1..=500).collect();
    for listed in [Some(&every[..]), None] {
        let mut names = full.clone();
        assert_eq!(
            own_list::named(&mut names, 900, "New", listed),
            Err(own_list::TOO_MANY_NAMES)
        );
        assert_eq!(names, full);
    }
}

/// The same through the plugin, with the row the host keeps: the 501st
/// name is taken, the oldest name of a token that is not in the list is
/// gone, and the names of the listed tokens stay.
#[test]
fn the_plugin_names_a_token_past_the_bound_by_giving_up_a_name_of_a_token_long_gone() {
    let user = account("alice");
    // Names of 500 tokens: #1 and #5 (both in the list of `three`), and
    // 498 that are not.
    let mut names = vec![
        OwnName {
            token: 5,
            name: "Roof fund".into(),
        },
        OwnName {
            token: 1000,
            name: "long gone".into(),
        },
        OwnName {
            token: 1,
            name: "Everyday".into(),
        },
    ];
    names.extend((1001..1498).map(|token| OwnName {
        token,
        name: format!("n{token}"),
    }));
    assert_eq!(names.len(), MOST_NAMES);
    kept_before(
        "OwnList",
        psio::to_key(&user),
        psio::to_pssz(&OwnList {
            user,
            names,
            ..OwnList::default()
        }),
    );
    let subscription = start();
    three(subscription, "alice");
    let mut list = Open::new(7, "");
    assert_eq!(list.token(5)["ownName"], "Roof fund");

    name_token(7, "Gold").expect("named past the bound");
    assert!(list.again());
    assert_eq!(list.token(7)["ownName"], "Gold");
    assert_eq!(list.token(5)["ownName"], "Roof fund");
    assert_eq!(list.token(1)["ownName"], "Everyday");
    let row = psio::from_pssz::<OwnList>(&kept_rows("OwnList")[0].1).unwrap();
    assert_eq!(row.names.len(), MOST_NAMES);
    assert!(
        !row.names.iter().any(|own| own.token == 1000),
        "the oldest of those gone"
    );
    assert!(row.names.iter().any(|own| own.token == 1001));
}

/// A NAME IS GIVEN ONLY TO A TOKEN THERE IS, AND TAKEN AWAY FROM ANY
/// NUMBER. A token the wallet holds is named with no read; for a number
/// it does not know the node is asked for the token, once, and where
/// there is none the name is refused and nothing is kept. A name is
/// taken away with no read at all, so that the name of a token that is
/// gone can go. The faults this catches: names kept for numbers no token
/// has (each takes one of the 500); a name that cannot be taken away
/// once its token is gone; a read of the node for every name typed.
#[test]
fn a_name_is_given_only_to_a_token_there_is_and_taken_away_from_any_number() {
    let user = account("alice");
    // From an earlier day: a name for a token that is gone since.
    kept_before(
        "OwnList",
        psio::to_key(&user),
        psio::to_pssz(&OwnList {
            user,
            names: vec![OwnName {
                token: 4242,
                name: "long gone".into(),
            }],
            ..OwnList::default()
        }),
    );
    let subscription = start();
    three(subscription, "alice");
    let mut list = Open::new(7, "");
    let before = list.list().clone();

    // A token of the list: named at once (`call` takes the answer in the
    // same turn), with nothing asked of the node.
    name_token(5, "Roof fund").expect("named");
    assert!(
        queries().is_empty(),
        "no read to name a token the wallet holds"
    );
    assert!(list.again());

    // A number the wallet does not know: the node is asked for the token.
    request(
        901,
        "name_token",
        psio::to_pssz(&(424_242u32, "Ghost".to_string())),
    );
    assert!(answer_of(901).is_none(), "it waits for the node's word");
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1.contains("424242"), "{asked:?}");
    reply(asked[0].0, OK, token_answer(r#""token":null"#));
    let said = answer_of(901)
        .expect("answered")
        .expect_err("there is no such token");
    assert!(said.contains("424242"), "{said}");
    let row = || psio::from_pssz::<OwnList>(&kept_rows("OwnList")[0].1).unwrap();
    assert!(!row().names.iter().any(|own| own.token == 424_242));
    assert!(!list.again(), "and the list is not said again");

    // The name of the token that is gone is taken away: no read, and the
    // list (which never showed it) does not change.
    name_token(4242, "").expect("taken away");
    assert!(queries().is_empty());
    assert_eq!(
        row().names,
        vec![OwnName {
            token: 5,
            name: "Roof fund".into()
        }]
    );
    assert!(!list.again());
    assert!(!before.to_string().contains("long gone"));
}

/// `ownNames` IS OF AT MOST 100 TOKENS. The fault this catches: a query
/// that names a thousand tokens answered whole.
#[test]
fn own_names_answers_a_hundred_tokens_and_refuses_one_more() {
    let subscription = start();
    three(subscription, "alice");
    name_token(7, "The seventh").expect("named");
    let names = Prepared::new(NAMES);
    let hundred: Vec<u32> = (1..=100).collect();
    let asked = open(8, names.request(&json!({ "tokens": hundred }).to_string()));
    let said = names.read(&item(asked).answer);
    assert_eq!(said["errors"], Value::Null, "{said}");
    let answered = said["data"]["ownNames"].as_array().unwrap();
    assert_eq!(answered.len(), 100);
    assert_eq!(answered[6], "The seventh");
    assert_eq!(answered[99], "");

    let more: Vec<u32> = (1..=101).collect();
    let asked = open(9, names.request(&json!({ "tokens": more }).to_string()));
    let said = names.read(&item(asked).answer);
    assert_eq!(said["data"]["ownNames"], Value::Null, "{said}");
    assert!(
        said["errors"].to_string().contains("at most 100 tokens"),
        "{said}"
    );
}

/// NOBODY SIGNED IN. No intent keeps anything, and each is refused; the
/// names are not answered. The fault this catches: a list kept under the
/// number 0, which every visitor of the device would share.
#[test]
fn with_nobody_signed_in_no_intent_keeps_anything() {
    start_signed_out();
    for (method, body) in [
        ("name_token", psio::to_pssz(&(5u32, "mine".to_string()))),
        ("move_token", psio::to_pssz(&(7u32, 1u32, false))),
        ("group_by_issuer", psio::to_pssz(&(true,))),
        ("fold_issuer", psio::to_pssz(&("psi".to_string(), true))),
        ("move_issuer", psio::to_pssz(&("psi".to_string(), true))),
    ] {
        let said = call(method, body).expect_err("nobody is signed in");
        assert!(
            said.contains("not-signed-in") || said.to_lowercase().contains("sign"),
            "{method}: {said}"
        );
    }
    assert!(
        kept_rows("OwnList").is_empty(),
        "nothing is kept for nobody"
    );
    let names = Prepared::new(NAMES);
    let asked = open(8, names.request(r#"{"tokens":[5]}"#));
    let said = names.read(&item(asked).answer);
    assert_eq!(said["data"]["ownNames"], Value::Null, "{said}");
    assert!(
        said["errors"].to_string().contains("not-signed-in"),
        "{said}"
    );
}

/// TWO PAGES OF ONE WALLET CHANGE THE LIST AT THE SAME MOMENT. The row
/// is written only if it is still what was read; where another page
/// wrote first, it is read again and the change is made on top of THEIR
/// row: neither change is lost. After four such losses the person is
/// told, and nothing of theirs is kept. The faults this catches: a write
/// that overwrites the other page's change (the last one wins); a try
/// without end.
#[test]
fn a_change_made_while_another_page_wrote_first_is_made_again_on_top_of_theirs() {
    let user = account("alice");
    let key = psio::to_key(&user);
    let subscription = start();
    three(subscription, "alice");
    let mut list = Open::new(7, "");

    // The other page grouped the list by issuer, a moment before this
    // page's name reaches the host.
    let theirs = OwnList {
        user,
        by_issuer: true,
        ..OwnList::default()
    };
    written_first("OwnList", key.clone(), psio::to_pssz(&theirs));
    name_token(5, "Roof fund").expect("made again on top of theirs");
    assert_eq!(
        refused_writes(),
        1,
        "the first write was refused, the second taken"
    );
    assert_eq!(
        psio::from_pssz::<OwnList>(&kept_rows("OwnList")[0].1).unwrap(),
        OwnList {
            names: vec![OwnName {
                token: 5,
                name: "Roof fund".into()
            }],
            ..theirs.clone()
        },
        "both changes are kept"
    );
    assert!(list.again());
    assert_eq!(list.list()["byIssuer"], true);
    assert_eq!(list.token(5)["ownName"], "Roof fund");

    // Four writes in a row lost to another page: said in words, and the
    // row is the other page's last, with nothing of this change in it.
    let rows: Vec<OwnList> = (0..4)
        .map(|n| OwnList {
            user,
            order: vec![n],
            ..OwnList::default()
        })
        .collect();
    for row in &rows {
        written_first("OwnList", key.clone(), psio::to_pssz(row));
    }
    assert_eq!(
        name_token(1, "Everyday").unwrap_err(),
        own_list::CHANGED_ELSEWHERE
    );
    assert_eq!(refused_writes(), 5);
    assert_eq!(
        psio::from_pssz::<OwnList>(&kept_rows("OwnList")[0].1).unwrap(),
        rows[3]
    );
}
