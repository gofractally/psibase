//! ACCOUNTS WHOSE NAMES ARE HASHED (gofractally/psibase#2608). A name that
//! does not fit an account's number is hashed: the text of the NUMBER is
//! `#...`, which does not read back, and the spelling is kept only in the
//! Accounts row. The wallet compares accounts by number and asks the host
//! for a spelling only to word something:
//!
//! - a user whose own name is hashed sees what is theirs as theirs;
//! - a keeper whose name is hashed is called by its spelling in every
//!   sentence and every list of names the wallet words;
//! - a name a person TYPES goes to the account stored under exactly that
//!   spelling, and a spelling nothing is stored under is refused;
//! - a token is CALLED by its issuer's spelling, and a label a person
//!   types (or picks from a form's list) is the token of the account
//!   stored under that spelling;
//! - a row of the device's tables is found by its accounts' NUMBERS,
//!   whichever text of an account a view hands back.
//!
//! The host is played (tests/played: the runtime's own played host, by
//! every host's rule): its node has the accounts a test registers, and the
//! plugin's `account_names` / `account_of` are answered from them.

mod played;

use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{Connection, Page};
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::api;
use tokens_core::events::{self, Audience, Event};
use tokens_core::ledger::Addr;

const VIEW: &str = "tokens/view";

/// A name the chain's coder HASHES, and one it keeps readable: both nine
/// letters. Which is which is the coder's word, checked by
/// [`the_names_are_of_the_kinds_the_tests_say`] and not assumed.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";

fn number(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// The text of an account's NUMBER, as a query of the service answers an
/// account and as the plugin's rows hold it: `#...` for a hashed one.
fn id_text(name: &str) -> String {
    number(name).to_string()
}

#[test]
fn the_names_are_of_the_kinds_the_tests_say() {
    assert!(number(HASHED).is_hashed());
    assert!(id_text(HASHED).starts_with('#'), "{}", id_text(HASHED));
    assert_ne!(id_text(HASHED), HASHED);
    assert!(!number(READABLE).is_hashed());
    assert_eq!(id_text(READABLE), READABLE);
    // The `#` text is the same number's, and no spelling.
    assert_eq!(number(&id_text(HASHED)), number(HASHED));
    // The runtime's own number is the chain's: the same text, the same bytes.
    let own = psibase_client_plugin::AccountNumber::new(number(HASHED).value);
    assert!(own.is_hashed());
    assert_eq!(own.text(), id_text(HASHED));
}

/// What the plugin sent, after the played host answered what it asked of
/// the accounts; without the runtime's own word that the state changed and
/// the liveness's wait for a silence.
fn sent() -> Vec<Envelope> {
    without_the_runtimes_own(played::sent(plugin))
}

/// The same, with nothing answered: what a test answers by hand.
fn raw_sent() -> Vec<Envelope> {
    without_the_runtimes_own(broker::sent())
}

fn without_the_runtimes_own(sent: Vec<Envelope>) -> Vec<Envelope> {
    sent.into_iter()
        .filter(|e| !(e.to == HOST && (e.method == "card_changed" || e.method == "sleep")))
        .collect()
}

fn one(mut sent: Vec<Envelope>, method: &str) -> Envelope {
    let at = sent
        .iter()
        .position(|e| e.method == method)
        .unwrap_or_else(|| panic!("no {method} in {sent:?}"));
    sent.remove(at)
}

fn query_of(envelope: &Envelope) -> String {
    String::from_utf8(
        psio::from_pssz::<args::query>(&envelope.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap()
}

/// Signs `user` in (by the spelling, as a host does) and answers the
/// plugin up to its subscription. Returns the subscription's request.
fn start_as(user: &str) -> u64 {
    broker::reset();
    played::reset();
    broker::login(plugin, user, "tokens", "c0ffee");
    let range = one(sent(), "table_range");
    broker::reply(
        plugin,
        range.request,
        OK,
        psio::to_pssz(&Connection::<Vec<u8>>::default()),
    );
    let subscribe = one(sent(), "subscribe");
    let query = String::from_utf8(
        psio::from_pssz::<args::subscribe>(&subscribe.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap();
    // (The node is asked by the user's NUMBER, as its text.)
    assert!(
        query.contains(&format!("mine(user: \"{}\", first: 100)", id_text(user))),
        "{query}"
    );
    subscribe.request
}

const PSI: &str = r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#;

/// A row as the service's query answers it: its accounts as the text of
/// their numbers.
fn row(trustee: &str, beneficiary: &str, kind: u8, amount: u64, terms: u8, token: bool) -> String {
    let token = if token {
        format!(",{PSI}")
    } else {
        String::new()
    };
    format!(
        r#"{{"node":{{"tokenId":1,"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"0","amount":"{amount}","terms":{terms},"orders":0{token}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

/// The wallet query's answer: these rows of the user's two lists.
fn answer(subscription: u64, block: u32, mine: &[String], held: &[String]) -> Vec<Envelope> {
    let snapshot = format!(
        r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
        mine.join(","),
        held.join(","),
    );
    let update = host::Update {
        block,
        answer: Some(snapshot.into_bytes()),
        events: vec![],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    let mut out = sent();
    // (What the sender of a payment that waits wrote, and the tokens the
    // user issues, are asked of the node: not to be had here, and the
    // wallet is shown without them.)
    let mut answered = 0;
    while let Some(asked) = out[answered..].iter().find(|e| e.method == "query") {
        broker::reply(
            plugin,
            asked.request,
            ERROR,
            psio::to_pssz(&"refused: not now".to_string()),
        );
        answered = out.len();
        out.extend(sent());
    }
    assert!(
        out.iter().any(|e| e.to == VIEWS && e.method == "synced"),
        "the wallet is read: {out:?} {:?}",
        broker::logged()
    );
    out
}

fn call<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    method: &str,
    args: Vec<u8>,
) -> Result<T, String> {
    broker::request(plugin, VIEW, 900, method, args);
    let reply = sent()
        .into_iter()
        .find(|e| e.in_reply_to == Some(900))
        .expect("a reply");
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<T>(&reply.body).unwrap())
}

fn figures() -> Vec<api::TokenFigures> {
    let none: Option<api::FuelSaid> = None;
    let page: Connection<api::TokenFigures> =
        call("figures", psio::to_pssz(&(none, Page::first(10)))).unwrap();
    page.edges.into_iter().map(|e| e.node).collect()
}

/// The token's balances in groups, the played node answering the two
/// lists with `mine` and `held` (and no history of what waits).
fn groups(user: &str, mine: &[String], held: &[String]) -> api::Groups {
    let none: Option<api::FuelSaid> = None;
    broker::request(
        plugin,
        VIEW,
        905,
        "groups",
        psio::to_pssz(&(1u32, none, 0u32)),
    );
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":77}}}}"#,
        mine.join(","),
        held.join(","),
    );
    let lists = format!("mine(user: \"{}\", tokenId: 1, first: 100)", id_text(user));
    // The two lists are answered whenever they are asked for (a view that
    // had a name to ask the host for is read once more). Whatever else is
    // asked of the node (the memo of what waits, whether the token is
    // accepted) is not to be had: the rows are shown anyway.
    let mut asked_lists = 0;
    let reply = loop {
        let out = sent();
        if let Some(reply) = out.iter().find(|e| e.in_reply_to == Some(905)) {
            break reply.clone();
        }
        // (What the rows' trustees call their kinds of account is asked
        // before the rows are worded: here they named none.
        // `tests/display.rs` is about the names.)
        if let Some(names) = out.iter().find(|e| e.method == "read") {
            broker::reply(
                plugin,
                names.request,
                OK,
                psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
                    body: br#"{"data":{"kindNames":[]}}"#.to_vec(),
                    block: None,
                }),
            );
            continue;
        }
        let asked = one(out, "query");
        if query_of(&asked).contains(&lists) {
            asked_lists += 1;
            broker::reply(
                plugin,
                asked.request,
                OK,
                psio::to_pssz(&rows.clone().into_bytes()),
            );
        } else {
            broker::reply(
                plugin,
                asked.request,
                ERROR,
                psio::to_pssz(&"refused: not now".to_string()),
            );
        }
    };
    assert!(asked_lists >= 1, "the token's two lists are asked for");
    assert_eq!(
        reply.method,
        OK,
        "{:?}",
        psio::from_pssz::<String>(&reply.body)
    );
    psio::from_pssz(&reply.body).unwrap()
}

// ---------------------------------------------------------------------
// (a) The user's own name is hashed

#[test]
fn a_user_whose_name_is_hashed_sees_what_is_theirs_as_yours() {
    let subscription = start_as(HASHED);
    played::register(HASHED);
    // The node answers the user's own balance with the text of the user's
    // NUMBER, which is not the spelling the host signed them in with.
    let own = row(HASHED, HASHED, 0, 1_000_000, 3, true);
    answer(subscription, 40, &[own.clone()], &[]);

    // The list of tokens: 100 of it is the user's own.
    let list = figures();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0]
            .figures
            .iter()
            .map(|f| (f.label.as_str(), f.figure.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Yours", "100.0000"),
            ("Held for you", "0.0000"),
            ("Held by you", "0.0000")
        ]
    );

    // The token's own page: the same, and the token is accepted (the
    // user's own balance has a row).
    let own = row(HASHED, HASHED, 0, 1_000_000, 3, false);
    let g = groups(HASHED, &[own], &[]);
    assert_eq!(
        (
            g.yours.total.as_str(),
            g.held_for_you.total.as_str(),
            g.held_by_you.total.as_str(),
            g.accepted
        ),
        ("100.0000", "0.0000", "0.0000", true)
    );
    assert_eq!(g.balance.amount, "100.0000");
}

// ---------------------------------------------------------------------
// (b) A keeper's name is hashed

/// Every sentence and every list of names a row carries (not its address
/// or its key, which are the accounts themselves and no words).
fn words_of_row(row: &api::GroupRow) -> Vec<String> {
    let mut words = vec![row.name.clone(), row.note.clone()];
    words.extend(row.detail.iter().cloned());
    words.extend(row.marks.iter().map(|m| m.text.clone()));
    words.extend(row.actions.iter().map(|a| a.label.clone()));
    words.extend(row.more.iter().map(|a| a.label.clone()));
    words.extend(row.names.iter().cloned());
    words
}

fn words_of_groups(g: &api::Groups) -> Vec<String> {
    let mut words = vec![g.title.clone(), g.to_claim.clone(), g.more.clone()];
    words.extend(g.notes.iter().cloned());
    words.extend(words_of_row(&g.balance));
    for group in [&g.yours, &g.held_for_you, &g.held_by_you] {
        words.push(group.heading.clone());
        words.push(group.total_note.clone());
        for row in &group.rows {
            words.extend(words_of_row(row));
        }
    }
    words
}

#[test]
fn a_keeper_whose_name_is_hashed_is_called_by_its_spelling() {
    let subscription = start_as("alice");
    played::register(HASHED);
    played::register("alice");
    let own = |token| row("alice", "alice", 0, 1_000_000, 3, token);
    // What the hashed account keeps for alice (the keeper alone moves it;
    // either may; alice alone), a payment of its that waits for her, and
    // what she keeps for it.
    let kept = |token| {
        vec![
            own(token),
            row(HASHED, "alice", 16, 125_000, 0x01, token),
            row(HASHED, "alice", 17, 5_000, 0x03, token),
            row(HASHED, "alice", 18, 5_000, 0x02, token),
            row(HASHED, "alice", 1, 50_000, 0x43, token),
        ]
    };
    let keeps = |token| vec![row("alice", HASHED, 16, 20_000, 0x01, token)];
    answer(subscription, 40, &kept(true), &keeps(true));

    let spelled = format!("@{HASHED}");
    let no_number = |what: &str, words: &[String]| {
        for said in words {
            assert!(
                !said.contains('#'),
                "{what} names an account by the text of its number: {said:?}"
            );
        }
    };

    // The token's page: every row's words.
    let g = groups("alice", &kept(false), &keeps(false));
    assert_eq!(
        (g.held_for_you.rows.len(), g.held_by_you.rows.len()),
        (4, 1)
    );
    let words = words_of_groups(&g);
    no_number("the token's page", &words);
    assert!(
        words.iter().any(|said| said.contains(&spelled)),
        "the keeper is named in the rows' words: {words:?}"
    );
    for row in g.held_for_you.rows.iter().chain(&g.held_by_you.rows) {
        assert!(
            row.names.iter().all(|name| name == HASHED),
            "a row's names are spellings: {:?}",
            row.names
        );
    }
    assert!(g
        .held_for_you
        .rows
        .iter()
        .any(|row| row.names == [HASHED.to_string()]));

    // The list of tokens: what waits is "from @<the spelling>".
    let list = figures();
    let said = vec![list[0].to_claim.clone(), list[0].status.clone()];
    no_number("the list of tokens", &said);
    no_number("the list's names", &list[0].names);

    // A payment from the hashed account, as the frame is told it.
    let (alice, keeper) = (number("alice").value, number(HASHED).value);
    let paid = Event::Transferred {
        token: 1,
        seq: (1_800_000_000 << 32) | 1,
        from: Addr::own(keeper),
        from_terms: 0,
        to: Addr::own(alice),
        amount: 25000,
        to_terms: 0,
        flags: 0,
        memo: "hi".into(),
        data: vec![],
        by: keeper,
    };
    let packed = events::pack(&Audience::Public, &paid);
    let (_, body) = events::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&number("tokens").value.to_le_bytes());
    let update = host::Update {
        block: 42,
        answer: None,
        events: vec![body],
        time: None,
    };
    broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
    let out = sent();
    let told = psio::from_pssz::<api::events::api::args::notice>(
        &out.iter()
            .find(|e| e.to == VIEWS && e.method == "notice")
            .expect("a notice of the payment")
            .body,
    )
    .unwrap()
    .text;
    assert_eq!(told, format!("You received 2.5000 psi from {HASHED}: hi"));
}

// ---------------------------------------------------------------------
// (c) A name a person types

fn transfer_to(to: AccountNumber, units: u64, memo: &str) -> Vec<u8> {
    use psibase::ServiceWrapper;
    let memo = psibase::Memo::try_from(memo.to_string()).unwrap();
    tokens::Wrapper::pack()
        .transfer(
            1,
            tokens::Address::own(number("alice")),
            tokens::Address::own(to),
            psibase::services::token_types::Quantity::new(units),
            memo,
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .rawData
        .to_vec()
}

fn send(request: u64, to: &str) {
    let send = psio::to_pssz(&(
        1u32,
        to.to_string(),
        "5".to_string(),
        "lunch".to_string(),
        false,
    ));
    broker::request(plugin, VIEW, request, "send", send);
}

#[test]
fn a_typed_name_is_sent_to_the_account_stored_under_it_and_refused_where_none_is() {
    let subscription = start_as("alice");
    played::register("alice");
    answer(
        subscription,
        40,
        &[row("alice", "alice", 0, 1_000_000, 3, true)],
        &[],
    );

    // A spelling the host has an account under, hashed and readable: the
    // host is asked for the account of exactly what was typed, and the
    // transfer is to the number it answers.
    for (request, typed) in [(11, HASHED), (12, READABLE)] {
        let stored = played::register(typed);
        send(request, typed);
        let out = raw_sent();
        let asked = one(out.clone(), "account_of");
        assert!(
            out.iter()
                .all(|e| e.method != "submit" && e.method != "query"),
            "nothing is signed, and the node is not asked, before the host says whose the name is"
        );
        assert_eq!(asked.to, HOST);
        assert_eq!(
            psio::from_pssz::<args::account_of>(&asked.body)
                .unwrap()
                .spelling,
            typed
        );
        broker::reply(
            plugin,
            asked.request,
            OK,
            psio::to_pssz(&Some(stored.value)),
        );
        let submit = one(sent(), "submit");
        let actions = psio::from_pssz::<args::submit>(&submit.body)
            .unwrap()
            .actions;
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].method, "transfer");
        assert_eq!(
            actions[0].data,
            transfer_to(AccountNumber::new(stored.value), 50_000, "lunch")
        );
        assert_eq!(stored.value, number(typed).value);
        broker::reply(
            plugin,
            submit.request,
            OK,
            psio::to_pssz(&host::Applied {
                id: "ab".repeat(32),
                block: None,
            }),
        );
        let out = sent();
        let reply = out.iter().find(|e| e.in_reply_to == Some(request)).unwrap();
        assert_eq!(reply.method, OK);
    }

    // A spelling nothing is stored under, whether its number would be a
    // hash or a readable code, and the text of a number (which is no
    // spelling): refused in the wallet's own words, and nothing is signed.
    let unstored_hash = id_text("tkbznonkuu");
    assert!(unstored_hash.starts_with('#'), "{unstored_hash}");
    for (request, typed) in [
        (21, "tkbznonkuu"),
        (22, "nobody"),
        (23, unstored_hash.as_str()),
    ] {
        send(request, typed);
        let out = sent();
        assert!(
            out.iter().all(|e| e.method != "submit"),
            "nothing is signed for a name no account is stored under: {typed}"
        );
        let reply = out
            .iter()
            .find(|e| e.in_reply_to == Some(request))
            .unwrap_or_else(|| panic!("an answer to the send to {typed}: {out:?}"));
        assert_eq!(reply.method, ERROR, "{typed}");
        assert_eq!(
            psio::from_pssz::<String>(&reply.body).unwrap(),
            format!("No account is registered as @{typed}.")
        );
    }
}

// ---------------------------------------------------------------------
// (d) A token whose issuer's name is hashed

/// A token as the node answers it: its issuer as the text of the issuer's
/// NUMBER (`#...` for a hashed one); `name` is its text in quotes, or `null`.
fn token_of(id: u32, issuer: &str, name: &str) -> String {
    format!(
        r#"{{"id":{id},"precision":2,"flags":0,"issuer":"{}","issued":"100000","retired":"0","maxIssued":"1000000","icon":null,"name":{name}}}"#,
        id_text(issuer)
    )
}

/// `owner`'s own balance of the token `token` (`token_of`), as a row of
/// the wallet query.
fn own_row(id: u32, owner: &str, amount: u64, token: &str) -> String {
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{0}","beneficiary":"{0}","kind":0,"tag":"0","amount":"{amount}","terms":3,"orders":0,"token":{token}}}}}"#,
        id_text(owner),
    )
}

/// Asks the plugin `method` and answers what it asks of the node about a
/// token with `token` (`{"data":{...}}`), every time it asks; anything
/// else asked of the node is not to be had. Returns the reply and the
/// token queries that were asked.
fn with_node<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    request: u64,
    method: &str,
    args: Vec<u8>,
    token: &str,
) -> (Result<T, String>, Vec<String>) {
    broker::request(plugin, VIEW, request, method, args);
    let mut asked_of_node = Vec::new();
    let reply = loop {
        let out = sent();
        if let Some(reply) = out.iter().find(|e| e.in_reply_to == Some(request)) {
            break reply.clone();
        }
        let asked = one(out, "query");
        let query = query_of(&asked);
        if query.contains("tokenByName(") || query.contains("token(tokenId:") {
            asked_of_node.push(query);
            broker::reply(
                plugin,
                asked.request,
                OK,
                psio::to_pssz(&token.to_string().into_bytes()),
            );
        } else {
            broker::reply(
                plugin,
                asked.request,
                ERROR,
                psio::to_pssz(&"refused: not now".to_string()),
            );
        }
    };
    let reply = if reply.method == OK {
        Ok(psio::from_pssz::<T>(&reply.body).unwrap())
    } else {
        Err(psio::from_pssz::<String>(&reply.body).unwrap())
    };
    (reply, asked_of_node)
}

fn send_form(token_text: &str) -> Vec<u8> {
    psio::to_pssz(&(api::Draft {
        account: "bob".into(),
        amount: "1".into(),
        token_text: token_text.into(),
        ..api::Draft::of(api::draft::SEND)
    },))
}

fn token_field(form: &api::Form) -> &api::Field {
    form.fields.iter().find(|f| f.name == "token").unwrap()
}

#[test]
fn a_hashed_issuers_token_is_listed_and_picked_by_its_issuers_spelling() {
    let subscription = start_as("alice");
    played::register("alice");
    played::register("bob");
    let issuer = played::register(HASHED);
    // Alice holds psi and 25.00 of token 7, which the hashed account
    // issues and calls "ta". The node answers the token's issuer as the
    // text of its NUMBER.
    let ta = token_of(7, HASHED, r#""ta""#);
    answer(
        subscription,
        40,
        &[
            row("alice", "alice", 0, 1_000_000, 3, true),
            own_row(7, "alice", 2_500, &ta),
        ],
        &[],
    );

    // LISTED: the Send form's tokens, each by what it is called. What a
    // page puts into the field when one is picked (`value`) is the same.
    let form: api::Form = call("form", send_form("")).unwrap();
    let called = format!("{HASHED}.ta");
    assert_eq!(
        token_field(&form)
            .choices
            .iter()
            .map(|c| (c.value.as_str(), c.label.as_str()))
            .collect::<Vec<_>>(),
        [
            ("psi", "psi · 100.0000"),
            (called.as_str(), format!("{called} · 25.00").as_str())
        ]
    );
    // The issuer's spelling was asked of the node once, by itself, for
    // all that was shown so far.
    assert_eq!(
        played::node_requests()
            .into_iter()
            .filter(|asked| asked.contains(&issuer.value))
            .collect::<Vec<_>>(),
        [vec![issuer.value]]
    );

    // PICKED: the label comes back as the token's text. Its issuer is the
    // account the host has stored under that spelling, and the node is
    // asked for the token of that account's NUMBER.
    let by_name = format!(r#"tokenByName(issuer: "{}", name: "ta")"#, id_text(HASHED));
    let found = format!(r#"{{"data":{{"tokenByName":{ta}}}}}"#);
    let (form, asked) = with_node::<api::Form>(910, "form", send_form(&called), &found);
    let form = form.unwrap();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains(&by_name), "{}", asked[0]);
    assert_eq!(
        (form.draft.token, token_field(&form).problem.as_str()),
        (7, "")
    );

    // The same of `find_token`, and the token it gives is called by the
    // spelling. Its issuer stays the account itself: the number's text.
    let (token, asked) = with_node::<Option<api::TokenInfo>>(
        911,
        "find_token",
        psio::to_pssz(&(called.clone(),)),
        &found,
    );
    let token = token.unwrap().expect("the token");
    assert!(asked[0].contains(&by_name), "{}", asked[0]);
    assert_eq!(
        (token.id, token.label.as_str(), token.issuer.as_str()),
        (7, called.as_str(), id_text(HASHED).as_str())
    );

    // A token its issuer named as its own account is called by that name
    // alone, and one word names it.
    let own_name = token_of(8, HASHED, &format!(r#""{HASHED}""#));
    let (token, asked) = with_node::<Option<api::TokenInfo>>(
        912,
        "find_token",
        psio::to_pssz(&(HASHED.to_string(),)),
        &format!(r#"{{"data":{{"tokenByName":{own_name}}}}}"#),
    );
    assert!(
        asked[0].contains(&format!(
            r#"tokenByName(issuer: "{}", name: "{HASHED}")"#,
            id_text(HASHED)
        )),
        "{}",
        asked[0]
    );
    assert_eq!(token.unwrap().expect("the token").label, HASHED);
}

#[test]
fn a_typed_label_whose_issuer_is_no_stored_account_is_refused() {
    let subscription = start_as("alice");
    played::register("alice");
    played::register("bob");
    answer(
        subscription,
        40,
        &[row("alice", "alice", 0, 1_000_000, 3, true)],
        &[],
    );
    // An issuer whose number would be a hash, and one whose number would
    // be readable: neither is stored. With a name and with a number.
    for (request, issuer, token) in [
        (920, "tkbznonkuu", "ta"),
        (930, "nobody", "gold"),
        (940, "tkbznonkuu", "#7"),
    ] {
        let typed = format!("{issuer}.{token}");
        let said = format!("No account is registered as @{issuer}.");
        for (request, method, args) in [
            (request, "find_token", psio::to_pssz(&(typed.clone(),))),
            (request + 1, "form", send_form(&typed)),
        ] {
            broker::request(plugin, VIEW, request, method, args);
            let out = sent();
            assert!(
                out.iter().all(|e| e.method != "query"),
                "the node is not asked for a token of an account nobody registered: {typed}: {:?}",
                out.iter()
                    .filter(|e| e.method == "query")
                    .map(query_of)
                    .collect::<Vec<_>>()
            );
            let reply = out
                .iter()
                .find(|e| e.in_reply_to == Some(request))
                .unwrap_or_else(|| panic!("an answer for {typed}"));
            if method == "find_token" {
                assert_eq!(reply.method, ERROR, "{typed}");
                assert_eq!(psio::from_pssz::<String>(&reply.body).unwrap(), said);
            } else {
                assert_eq!(reply.method, OK, "{typed}");
                let form: api::Form = psio::from_pssz(&reply.body).unwrap();
                assert_eq!(
                    (form.draft.token, token_field(&form).problem.as_str()),
                    (0, said.as_str())
                );
                assert!(!form.ready);
            }
        }
    }
}

#[test]
fn a_number_written_with_a_hashed_issuers_spelling_is_that_issuers_token() {
    let subscription = start_as("alice");
    played::register("alice");
    played::register("bob");
    played::register(HASHED);
    answer(
        subscription,
        40,
        &[row("alice", "alice", 0, 1_000_000, 3, true)],
        &[],
    );
    // Token 7 is the hashed account's, and not named.
    let unnamed = token_of(7, HASHED, "null");
    let found = format!(r#"{{"data":{{"token":{unnamed}}}}}"#);
    let called = format!("{HASHED}.#7");
    let find = |request: u64, typed: &str| {
        let (token, asked) = with_node::<Option<api::TokenInfo>>(
            request,
            "find_token",
            psio::to_pssz(&(typed.to_string(),)),
            &found,
        );
        assert!(asked[0].contains("token(tokenId: 7)"), "{}", asked[0]);
        token
    };
    // Written with its issuer's spelling: the token, called by it.
    let token = find(950, &called).unwrap().expect("token 7");
    assert_eq!((token.id, token.label.as_str()), (7, called.as_str()));
    // In a form's token field too: it is token 7, of which alice has
    // none, and the form says so by what the token is called.
    let (form, _) = with_node::<api::Form>(951, "form", send_form(&called), &found);
    let form = form.unwrap();
    assert_eq!(
        (form.draft.token, token_field(&form).problem.clone()),
        (
            7,
            format!("You have no {called} as of block 40. Choose a token you hold.")
        )
    );
    // Written with another account: refused, and the token is called by
    // its issuer's spelling in the refusal.
    assert_eq!(
        find(952, "alice.#7").unwrap_err(),
        format!("alice.#7 is not a token: token 7 is {called}.")
    );
}

// ---------------------------------------------------------------------
// (e) The device's tables: a row is found by its accounts' numbers

/// The key the tables hold a row under, as bytes.
fn key_of<R: psibase_client_plugin::Row>(row: &R) -> Vec<u8> {
    psio::to_key(&row.key())
}

/// A row of each table that holds an account is keyed by the account's
/// NUMBER: written with the spelling and with the `#` text of the number
/// it is one row, and another account's is another.
#[test]
fn a_row_is_keyed_by_its_accounts_numbers_whichever_text_holds_them() {
    use tokens_client_plugin::state::{Approved, HeldRow, Reader, Waiting};
    let texts = [HASHED.to_string(), id_text(HASHED)];
    assert_ne!(texts[0], texts[1]);
    let waiting = |creditor: &str, debitor: &str| {
        key_of(&Waiting {
            token_id: 1,
            creditor: creditor.to_string(),
            debitor: debitor.to_string(),
            tag: 0xa1,
            ..Waiting::default()
        })
    };
    let held = |custodian: &str| {
        key_of(&HeldRow {
            token_id: 1,
            custodian: custodian.to_string(),
            kind: 16,
            tag: 0,
            ..HeldRow::default()
        })
    };
    let reader = |user: &str, app: &str| {
        key_of(&Reader {
            user: user.to_string(),
            app: app.to_string(),
            allowed: true,
        })
    };
    let approved = |user: &str, asker: &str, sender: &str| {
        key_of(&Approved {
            user: user.to_string(),
            asker: asker.to_string(),
            sender: sender.to_string(),
            to: "bob.bob.0.0".to_string(),
            first: 0,
        })
    };
    let (spelled, numbered) = (texts[0].as_str(), texts[1].as_str());
    assert_eq!(waiting(spelled, "alice"), waiting(numbered, "alice"));
    assert_eq!(waiting("alice", spelled), waiting("alice", numbered));
    assert_eq!(held(spelled), held(numbered));
    assert_eq!(reader(spelled, "shop"), reader(numbered, "shop"));
    assert_eq!(reader("alice", spelled), reader("alice", numbered));
    assert_eq!(
        approved(spelled, "shop", "shop"),
        approved(numbered, "shop", "shop")
    );
    assert_eq!(
        approved("alice", spelled, "shop"),
        approved("alice", numbered, "shop")
    );
    assert_eq!(
        approved("alice", "shop", spelled),
        approved("alice", "shop", numbered)
    );
    // Another account is another row.
    assert_ne!(waiting(spelled, "alice"), waiting(READABLE, "alice"));
    assert_ne!(held(spelled), held(READABLE));
    assert_ne!(reader("alice", spelled), reader("alice", READABLE));
    assert_ne!(
        approved("alice", "shop", spelled),
        approved("alice", "shop", READABLE)
    );
}
