//! THE ACCOUNTS OF A LIVE ANSWER ARE NAMED BY THE PLUGIN
//! (gofractally/psibase#2608). A live query's answer goes to its view as
//! bytes, so nobody after the plugin can put a spelling where a record
//! holds a hashed account as the `#` text of its number. Each test here is
//! of one KIND of live read: an account the host has a spelling for is
//! answered by that spelling, and one the host has none for stays its `#`
//! text (there is no other word for it).
//!
//! NOT HERE: `permissions`, `readers` and `request`. Their accounts are
//! apps as the broker stamped them or as a person typed them (`allow`
//! refuses the text of a number), which are spellings as they come: they
//! are named by the same function (`named::TABLE`, held to the schema by
//! `tests/named.rs`), and no test of them could be seen to fail.
//!
//! The queries are the wallet page's own (`ui/src/queries`), prepared
//! against the schema the plugin publishes.

mod live_host;

use live_host::*;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{ERROR, OK};
use serde_json::{json, Value};

/// A name the chain's coder HASHES and one it keeps readable
/// (`long_names.rs` holds both to the coder's word).
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another hashed name, which no test registers: the host has no
/// spelling for its number.
const UNKNOWN: &str = "tkbznonkuu";

const WALLET: &str = include_str!("../../ui/src/queries/wallet.graphql");
const FIGURES: &str = include_str!("../../ui/src/queries/figures.graphql");
const GROUPS: &str = include_str!("../../ui/src/queries/groups.graphql");
const HISTORY: &str = include_str!("../../ui/src/queries/history.graphql");
const TOKENS: &str = include_str!("../../ui/src/queries/tokens.graphql");

/// The text of an account's NUMBER, as the service answers an account and
/// the plugin's rows hold it: `#...` for a hashed one.
fn id_text(name: &str) -> String {
    AccountNumber::from_exact(name).unwrap().to_string()
}

#[test]
fn the_names_are_of_the_kinds_the_tests_say() {
    for hashed in [HASHED, UNKNOWN] {
        assert!(id_text(hashed).starts_with('#'), "{hashed}");
    }
    assert_eq!(id_text(READABLE), READABLE);
    assert_ne!(id_text(HASHED), id_text(UNKNOWN));
}

const PSI: &str = r#"{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;

/// A row as the service's query answers it: its accounts as the text of
/// their numbers. `token`: the token's details, where the list gives them.
fn row(
    trustee: &str,
    beneficiary: &str,
    kind: u8,
    tag: u64,
    terms: u8,
    token: Option<&str>,
) -> String {
    let token = token.map_or(String::new(), |t| format!(r#","token":{t}"#));
    let id = token
        .split(r#""id":"#)
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .map_or(1, |id| id.parse::<u32>().unwrap());
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"{tag}","amount":"50000","terms":{terms},"orders":0{token}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

/// The members of the two lists of rows, as the node answers them.
fn lists(mine: &[String], held: &[String]) -> String {
    format!(
        r#""mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}}"#,
        mine.join(","),
        held.join(","),
    )
}

/// The node answers the wallet's subscription with these rows; whatever
/// else the wallet then asks of the node (what the sender of a waiting
/// payment wrote) is not to be had. How many such reads were refused.
fn wallet_answered(subscription: u64, mine: &[String], held: &[String]) -> usize {
    answer_with(
        subscription,
        40,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(mine, held)),
    );
    refuse_the_rest()
}

/// Refuses every read of the node that is outstanding, and what follows.
fn refuse_the_rest() -> usize {
    let mut refused = 0;
    loop {
        let asked = queries();
        if asked.is_empty() {
            return refused;
        }
        for (request, _) in asked {
            refused += 1;
            reply(
                request,
                ERROR,
                psio::to_pssz(&"refused: not now".to_string()),
            );
        }
    }
}

/// The rows of a list of the answer, each row's `member`.
fn each(list: &Value, member: &str) -> Vec<Value> {
    list["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("a list: {list}"))
        .iter()
        .map(|edge| edge["node"][member].clone())
        .collect()
}

/// THE WALLET'S OWN LISTS (`waiting`, `heldForMe`, `balances`,
/// `mentioned`: of the plugin's tables). The fault this catches: a row of
/// them answered with the `#` text of a hashed sender, receiver, keeper
/// or issuer, which the page then shows a person (and cannot name: the
/// answer is bytes).
#[test]
fn the_wallets_lists_name_a_hashed_account_by_its_spelling_and_an_unknown_one_by_its_number() {
    let subscription = start_as("alice");
    register(HASHED);
    let gold = format!(
        r#"{{"id":7,"precision":2,"flags":0,"issuer":"{}","issued":"0","retired":"0","maxIssued":"100000","icon":null,"name":"gold"}}"#,
        id_text(HASHED)
    );
    wallet_answered(
        subscription,
        &[
            row("alice", "alice", 0, 0, 3, Some(PSI)),
            row("alice", "alice", 0, 0, 3, Some(&gold)),
            // Kept for alice by the hashed account, and by one the host
            // has no spelling for.
            row(HASHED, "alice", 16, 0, 0x03, Some(PSI)),
            row(UNKNOWN, "alice", 16, 0, 0x03, Some(PSI)),
            // A payment of the hashed account's that waits for alice.
            row(HASHED, "alice", 1, 5, 0x43, Some(PSI)),
        ],
        // And one of alice's that waits for it.
        &[row("alice", HASHED, 1, 6, 0x43, Some(PSI))],
    );
    let wallet = Prepared::new(WALLET);
    let page = open(7, wallet.request("{}"));
    let said = wallet.read(&last(page).answer);
    let data = &said["data"];
    assert_eq!(said["errors"], Value::Null, "{said}");

    let waiting = &data["waiting"];
    let mut parties: Vec<(Value, Value)> = each(waiting, "creditor")
        .into_iter()
        .zip(each(waiting, "debitor"))
        .collect();
    parties.sort_by_key(|(creditor, _)| creditor != "alice");
    assert_eq!(
        parties,
        vec![
            (json!("alice"), json!(HASHED)),
            (json!(HASHED), json!("alice"))
        ],
        "who sent and who is to accept, by their spellings: {waiting}"
    );

    // The keepers: the one the host has a spelling for by it; THE ONE IT
    // HAS NONE FOR STAYS THE `#` TEXT OF ITS NUMBER, which is correct:
    // there is no spelling to write.
    let mut keepers = each(&data["heldForMe"], "custodian");
    keepers.sort_by_key(|keeper| keeper.as_str().unwrap().starts_with('#'));
    assert_eq!(
        keepers,
        vec![json!(HASHED), json!(id_text(UNKNOWN))],
        "the keepers: {}",
        data["heldForMe"]
    );

    // A token of a hashed issuer: its issuer by the spelling, as its label.
    let issuers = |tokens: Vec<Value>| -> Vec<(Value, Value)> {
        tokens
            .into_iter()
            .filter(|token| token["id"] == 7)
            .map(|token| (token["issuer"].clone(), token["label"].clone()))
            .collect()
    };
    assert_eq!(
        issuers(each(&data["balances"], "token")),
        vec![(json!(HASHED), json!(format!("{HASHED}.gold")))],
        "{}",
        data["balances"]
    );
}

/// A TOKEN'S PAGE (`groups`: the plugin's own words, read of the node).
/// The fault this catches: a row's other account, its address and what a
/// row's action hands a form answered with the `#` text of a hashed
/// keeper, while the row's sentences (which the plugin words) say its
/// spelling.
#[test]
fn a_tokens_rows_name_a_hashed_keeper_by_its_spelling_and_an_unknown_one_by_its_number() {
    let subscription = start_as("alice");
    register(HASHED);
    let mine = |token: Option<&str>| {
        vec![
            row("alice", "alice", 0, 0, 3, token),
            row(HASHED, "alice", 16, 0, 0x03, token),
            row(UNKNOWN, "alice", 17, 0, 0x03, token),
        ]
    };
    wallet_answered(subscription, &mine(Some(PSI)), &[]);
    let groups = Prepared::new(GROUPS);
    let page = open(7, groups.request(r#"{"token":1,"rows":0}"#));
    let said = groups_answered(page, &groups, &lists(&mine(None), &[])).0;
    assert_eq!(said["errors"], Value::Null, "{said}");
    let rows = said["data"]["groups"]["heldForYou"]["rows"]
        .as_array()
        .unwrap();
    let of = |party: &str| {
        rows.iter()
            .find(|row| row["party"] == party)
            .unwrap_or_else(|| panic!("a row whose other account is {party}: {rows:?}"))
    };
    let kept = of(HASHED);
    assert_eq!(kept["address"]["trustee"], HASHED, "{kept}");
    assert_eq!(kept["address"]["beneficiary"], "alice", "{kept}");
    // What the row's first action hands its form: the keeper, as a person
    // reads it in the form's field.
    let draft = &kept["actions"][0]["draft"];
    assert_eq!(draft["account"], HASHED, "{kept}");
    // The one the host has no spelling for stays the `#` text of its
    // number, everywhere: correct, there is nothing else to write.
    let unknown = of(&id_text(UNKNOWN));
    assert_eq!(unknown["address"]["trustee"], id_text(UNKNOWN), "{unknown}");
}

/// The node answers a token's two lists whenever the open `groups` asks
/// for them, and refuses whatever else it asks; what the page is then
/// answered, and how many times the lists were read of the node.
fn groups_answered(page: u64, groups: &Prepared, lists: &str) -> (Value, usize) {
    let (said, read, _) = groups_read(page, groups, lists);
    (said, read)
}

/// The same, with how many OTHER reads of the node were made (what the
/// sender of a payment that waits wrote) and refused.
fn groups_read(page: u64, groups: &Prepared, lists: &str) -> (Value, usize, usize) {
    let (mut read, mut other) = (0, 0);
    loop {
        let asked = queries();
        if asked.is_empty() {
            return (groups.read(&last(page).answer), read, other);
        }
        for (request, text) in asked {
            if text.contains("mine(user:") {
                read += 1;
                reply(
                    request,
                    OK,
                    token_answer(&format!(r#"{lists},"headBlock":40"#)),
                );
            } else if text.contains("kindNames(") {
                // (What the rows' trustees call their kinds of account:
                // here they named none. `tests/display.rs` counts it.)
                reply(request, OK, token_answer(r#""kindNames":[]"#));
            } else {
                other += 1;
                reply(
                    request,
                    ERROR,
                    psio::to_pssz(&"refused: not now".to_string()),
                );
            }
        }
    }
}

/// A TOKEN'S PAGE OPENED FIRST: nothing before it had the host asked for
/// the hashed keeper's spelling. The fault this catches: the token's
/// rows read of the node TWICE to be worded once (the read made again
/// after the host answered, where what was read is to be worded again):
/// two requests of the node for each list, and for what the sender of a
/// waiting payment wrote, on every first sight of an account.
#[test]
fn a_tokens_rows_are_read_of_the_node_once_where_they_are_the_first_to_name_a_hashed_account() {
    let subscription = start_as("alice");
    register(HASHED);
    // (The wallet's own tables know alice's balance only: the keeper and
    // the sender are first met in the token's rows.)
    wallet_answered(
        subscription,
        &[row("alice", "alice", 0, 0, 3, Some(PSI))],
        &[],
    );
    assert_eq!(names_asked(), 0);
    let rows = lists(
        &[
            row("alice", "alice", 0, 0, 3, None),
            row(HASHED, "alice", 16, 0, 0x03, None),
            row(HASHED, "alice", 1, 5, 0x43, None),
        ],
        &[],
    );
    let groups = Prepared::new(GROUPS);
    let page = open(7, groups.request(r#"{"token":1,"rows":0}"#));
    let (said, read, other) = groups_read(page, &groups, &rows);
    assert_eq!(said["errors"], Value::Null, "{said}");
    let parties: Vec<&Value> = said["data"]["groups"]["heldForYou"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["party"])
        .collect();
    assert_eq!(parties, vec![HASHED, HASHED], "{said}");
    assert_eq!(
        (read, other),
        (1, 1),
        "the token's lists, and what the sender of the waiting payment wrote, are each read of the node once"
    );
    assert_eq!(names_asked(), 1, "the host is asked for the names once");
}

/// THE HOST FAILS `account_names` while a live read is being named. WHAT
/// THE CODE DOES: the reads of that round are their fields' FAILURE, in
/// the host's words (the field is null and the reason is among the
/// answer's errors), and the watcher is told that answer. They are not
/// answered with `#` texts in place of the spellings: an account the
/// host HAS a spelling for would then be shown by its number with
/// nothing to say that it is a fault and not the account's name, and a
/// view could not tell that answer from a good one. A failed read is not
/// held: it is made again with the next update (as every read that
/// fails: `live::evaluate`), and its answer is told once the host
/// answers again.
///
/// The faults this catches: the failure swallowed (nothing told the
/// watcher, or the `#` text told as if it were the name); the query
/// ended for good by it; the failure held, so that the names are never
/// asked for again.
#[test]
fn a_host_that_fails_the_names_is_the_fields_failure_in_its_words_and_is_asked_again() {
    let subscription = start_as("alice");
    register(HASHED);
    wallet_answered(
        subscription,
        &[row("alice", "alice", 0, 0, 3, Some(PSI))],
        &[],
    );
    let history = Prepared::new(HISTORY);
    let entries = history_members(&[(9_000_000_000_000_000_002, HASHED, "alice", HASHED)]);

    names_fail(Some("the directory of accounts is away"));
    let page = open(7, history.request(NEWEST));
    assert_eq!(history_answered(&entries), 1);
    let told = items(page);
    let said = history.read(&told.last().expect("the watcher is told").answer);
    assert_eq!(said["data"]["history"], Value::Null, "{said}");
    assert_eq!(said["data"]["user"], "alice", "{said}");
    assert_eq!(
        said["errors"][0]["message"], "the directory of accounts is away",
        "{said}"
    );
    assert_eq!(ended(page), None, "the query stays open");
    assert_eq!(names_asked(), 1);

    // The host answers again. With the next update (a block with nothing
    // of the user's) the read is made again, and named.
    names_fail(None);
    block(subscription, 41, vec![]);
    assert_eq!(history_answered(&entries), 1);
    let said = history.read(&last(page).answer);
    assert_eq!(said["errors"], Value::Null, "{said}");
    assert_eq!(
        each(&said["data"]["history"], "fromHolder"),
        vec![json!(HASHED)],
        "{said}"
    );
    assert_eq!(names_asked(), 2);
}

/// A page of history as the node answers it: each entry's number and its
/// three accounts (who held what left, who holds what came, who did it),
/// as the texts of their numbers.
fn history_members(entries: &[(u64, &str, &str, &str)]) -> String {
    let edges: Vec<String> = entries
        .iter()
        .map(|(seq, from, to, by)| {
            let (from, to, by) = (id_text(from), id_text(to), id_text(by));
            format!(
                r#"{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-18T00:00:00Z","tokenId":1,"from":{{"trustee":"{from}","beneficiary":"{from}","kind":0,"tag":"0"}},"to":{{"trustee":"{to}","beneficiary":"{to}","kind":0,"tag":"0"}},"amount":"25000","flags":0,"memo":"hi","by":"{by}","waited":null}}}}}}"#
            )
        })
        .collect();
    let end = entries.last().map_or(0, |entry| entry.0);
    format!(
        r#""history":{{"edges":[{}],"pageInfo":{{"hasPreviousPage":false,"endCursor":"{end}"}}}},"headBlock":40"#,
        edges.join(",")
    )
}

/// The open history's reads of the node are answered `members`; how many
/// there were.
fn history_answered(members: &str) -> usize {
    let mut read = 0;
    loop {
        let asked = queries();
        if asked.is_empty() {
            return read;
        }
        for (request, text) in asked {
            if text.contains("history(") {
                read += 1;
                reply(request, OK, token_answer(members));
            } else {
                reply(
                    request,
                    ERROR,
                    psio::to_pssz(&"refused: not now".to_string()),
                );
            }
        }
    }
}

const NEWEST: &str = r#"{"token":0,"first":25,"after":null}"#;

/// THE HISTORY (`history`: a read of the node for a block). The fault
/// this catches: an entry's accounts answered with the `#` text of a
/// hashed account's number: the page words "Received from #..." (it words
/// its sentences from these members). And the node read twice to name
/// them: what was read is named again, not read again.
#[test]
fn a_history_names_a_hashed_account_by_its_spelling_with_one_read_of_the_node() {
    let subscription = start_as("alice");
    register(HASHED);
    wallet_answered(
        subscription,
        &[row("alice", "alice", 0, 0, 3, Some(PSI))],
        &[],
    );
    let history = Prepared::new(HISTORY);
    let page = open(7, history.request(NEWEST));
    let read = history_answered(&history_members(&[
        (9_000_000_000_000_000_002, HASHED, "alice", HASHED),
        (9_000_000_000_000_000_001, "alice", UNKNOWN, "alice"),
    ]));
    let said = history.read(&last(page).answer);
    assert_eq!(said["errors"], Value::Null, "{said}");
    let entries = &said["data"]["history"];
    assert_eq!(
        (
            each(entries, "fromHolder"),
            each(entries, "fromOwner"),
            each(entries, "by")
        ),
        (
            vec![json!(HASHED), json!("alice")],
            vec![json!(HASHED), json!("alice")],
            vec![json!(HASHED), json!("alice")]
        ),
        "who it came from and who did it, by their spellings: {entries}"
    );
    // The receiver the host has no spelling for stays the `#` text of its
    // number: correct, there is nothing else to write.
    assert_eq!(
        each(entries, "toHolder"),
        vec![json!("alice"), json!(id_text(UNKNOWN))],
        "{entries}"
    );
    assert_eq!(read, 1, "the page of history is read of the node once");
    assert_eq!(names_asked(), 1, "the host is asked for the names once");
}

/// A HASHED USER'S OWN ACCOUNT IS WRITTEN AS THE ANSWER'S `user`, by its
/// number, whatever the host knows of names (here: nothing; no account is
/// registered). The fault this catches: the user's own number answered as
/// its `#` text beside a `user` that is the spelling: the page holds each
/// account to `user` to say "You sent", "waits for you", and a hashed
/// user would be nobody in their own wallet.
#[test]
fn a_hashed_users_own_account_is_written_as_the_user_the_answer_names() {
    let subscription = start_as(HASHED);
    wallet_answered(
        subscription,
        &[
            row(HASHED, HASHED, 0, 0, 3, Some(PSI)),
            row(READABLE, HASHED, 1, 5, 0x43, Some(PSI)),
        ],
        &[],
    );
    let wallet = Prepared::new(WALLET);
    let page = open(7, wallet.request("{}"));
    let said = wallet.read(&last(page).answer);
    assert_eq!(said["data"]["user"], HASHED, "{said}");
    assert_eq!(
        each(&said["data"]["waiting"], "debitor"),
        vec![json!(HASHED)],
        "who is to accept is the user: {said}"
    );

    let history = Prepared::new(HISTORY);
    let page = open(8, history.request(NEWEST));
    history_answered(&history_members(&[(
        9_000_000_000_000_000_001,
        HASHED,
        READABLE,
        HASHED,
    )]));
    let said = history.read(&last(page).answer);
    let entries = &said["data"]["history"];
    assert_eq!(
        (
            &said["data"]["user"],
            each(entries, "fromHolder"),
            each(entries, "by")
        ),
        (&json!(HASHED), vec![json!(HASHED)], vec![json!(HASHED)]),
        "the sender is the user the answer names: {said}"
    );
    assert_eq!(each(entries, "toHolder"), vec![json!(READABLE)]);
    // (Nobody was asked for it: the user's own spelling is the one it is
    // signed in under.)
    assert_eq!(names_asked(), 0);
}

/// A TOKEN READ OF THE NODE (`tokens`, `token`, `findToken`: details the
/// wallet's tables do not hold). The fault this catches: its issuer
/// answered as the `#` text beside a label that says the spelling.
#[test]
fn a_token_read_of_the_node_names_its_hashed_issuer_by_its_spelling() {
    let subscription = start_as("alice");
    register(HASHED);
    wallet_answered(
        subscription,
        &[row("alice", "alice", 0, 0, 3, Some(PSI))],
        &[],
    );
    let tokens = Prepared::new(TOKENS);
    let page = open(7, tokens.request(r#"{"ids":[9,8]}"#));
    for (id, issuer) in [(9, HASHED), (8, UNKNOWN)] {
        let asked = queries();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].1.contains(&format!("token(tokenId: {id})")));
        reply(
            asked[0].0,
            OK,
            token_answer(&format!(
                r#""token":{}"#,
                token_json(id, &id_text(issuer), "gold", 2)
            )),
        );
    }
    let said = tokens.read(&last(page).answer);
    let told: Vec<(Value, Value)> = said["data"]["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|token| (token["issuer"].clone(), token["label"].clone()))
        .collect();
    assert_eq!(
        told,
        vec![
            (json!(HASHED), json!(format!("{HASHED}.gold"))),
            // (No spelling is to be had: the `#` text stays, in both.)
            (
                json!(id_text(UNKNOWN)),
                json!(format!("{}.gold", id_text(UNKNOWN)))
            ),
        ],
        "{said}"
    );
    assert!(queries().is_empty(), "each token is read of the node once");
}

/// THE COST OF A FIRST OPEN, for a user with 20 rows that name 20 hashed
/// accounts, and a history that names those and 5 more: the wallet's page
/// opens its lists, the list of tokens, the first token's rows and the
/// newest history. The fault this catches: the host asked for a name at a
/// time, or once for each row (a loop of host calls); or the node read
/// again only to name what was read.
///
/// The host is asked three times: twice by the wallet's lists (what waits
/// and what is held are each put in the order of their accounts'
/// spellings when they are read: `plugin::waiting_in_order`,
/// `held_in_order`), which was so before the answers' accounts were
/// named, and once for the 5 accounts only the history names.
#[test]
fn a_first_open_asks_the_host_for_the_names_of_a_view_together() {
    let subscription = start_as("alice");
    // Twenty hashed accounts: ten keep something for alice, five sent her
    // a payment that waits, five are sent one by her.
    let others: Vec<String> = (0..25)
        .map(|n| format!("a-long-account-name-{n:02}"))
        .collect();
    for other in &others {
        assert!(id_text(other).starts_with('#'), "{other}");
        register(other);
    }
    let mine = |token: Option<&str>| {
        let mut rows = vec![row("alice", "alice", 0, 0, 3, token)];
        rows.extend(
            others[..10]
                .iter()
                .map(|o| row(o, "alice", 16, 0, 0x03, token)),
        );
        rows.extend(
            others[10..15]
                .iter()
                .map(|o| row(o, "alice", 1, 5, 0x43, token)),
        );
        rows
    };
    let held = |token: Option<&str>| -> Vec<String> {
        others[15..20]
            .iter()
            .map(|o| row("alice", o, 1, 6, 0x43, token))
            .collect()
    };
    let memo_reads = wallet_answered(subscription, &mine(Some(PSI)), &held(Some(PSI)));
    let at_sign_in = (names_asked(), names_node_requests().len());

    let wallet = Prepared::new(WALLET);
    let lists_page = open(7, wallet.request("{}"));
    let said = wallet.read(&last(lists_page).answer);
    let after_lists = names_asked();
    let figures = Prepared::new(FIGURES);
    let figures_page = open(8, figures.request("{}"));
    let _ = figures.read(&last(figures_page).answer);
    let after_figures = names_asked();
    let groups = Prepared::new(GROUPS);
    let groups_page = open(9, groups.request(r#"{"token":1,"rows":0}"#));
    let (rows, list_reads) =
        groups_answered(groups_page, &groups, &lists(&mine(None), &held(None)));
    let after_groups = names_asked();
    let history = Prepared::new(HISTORY);
    let history_page = open(10, history.request(NEWEST));
    let entries: Vec<(u64, &str, &str, &str)> = others
        .iter()
        .enumerate()
        .map(|(n, other)| {
            (
                9_000_000_000_000_000_100 - n as u64,
                other.as_str(),
                "alice",
                other.as_str(),
            )
        })
        .collect();
    let history_reads = history_answered(&history_members(&entries));
    let told = history.read(&last(history_page).answer);

    println!(
        "FIRST OPEN, 20 hashed accounts: account_names calls {} (at sign-in {}, lists +{}, figures +{}, groups +{}, history +{}); \
         the host's requests of its node for names {} (at sign-in {}); reads of the node: memo reads at sign-in {memo_reads}, \
         the token's lists {list_reads}, history {history_reads}",
        names_asked(),
        at_sign_in.0,
        after_lists - at_sign_in.0,
        after_figures - after_lists,
        after_groups - after_figures,
        names_asked() - after_groups,
        names_node_requests().len(),
        at_sign_in.1,
    );

    // Every account of every list is named by its spelling.
    let spelled = |what: &str, names: Vec<Value>| {
        assert!(!names.is_empty(), "{what}");
        for name in names {
            assert!(
                !name.as_str().unwrap().starts_with('#'),
                "{what} names an account by the text of its number: {name}"
            );
        }
    };
    spelled("heldForMe", each(&said["data"]["heldForMe"], "custodian"));
    spelled("waiting", each(&said["data"]["waiting"], "creditor"));
    spelled("waiting", each(&said["data"]["waiting"], "debitor"));
    spelled(
        "groups",
        rows["data"]["groups"]["heldForYou"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["party"].clone())
            .collect(),
    );
    spelled("history", each(&told["data"]["history"], "fromHolder"));

    // The wallet's two lists ask for their accounts' names, each
    // together; the token's rows name the same accounts and ask for none
    // (a spelling the host gave is kept); the history asks once, for the
    // five it alone names.
    assert_eq!(
        (
            after_lists - at_sign_in.0,
            after_groups - after_lists,
            names_asked() - after_groups
        ),
        (2, 0, 1),
        "how many times the host was asked for names"
    );
    assert_eq!(
        names_node_requests().last().map(Vec::len),
        Some(5),
        "the history's names are asked together: {:?}",
        names_node_requests()
    );
    assert_eq!(list_reads, 1, "the token's lists are read of the node once");
    assert_eq!(history_reads, 1, "the history is read of the node once");
}
