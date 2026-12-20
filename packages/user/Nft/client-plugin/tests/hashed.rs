//! AN ACCOUNT WHOSE NAME DOES NOT FIT ITS NUMBER (gofractally/psibase#2608,
//! #2718). An account is a NUMBER. A name that does not fit the number is
//! HASHED: the number's own text is `#` and 13 characters, and is never
//! the name. The host signs the plugin in with the NAME; the nft service
//! says every account by its NUMBER (in its events) or by the text of the
//! number (in its queries). So what the plugin holds of an account is held
//! by the number, what is the user's is told by comparing numbers, a name
//! is asked of the host only to word an answer for a person, and a name a
//! person typed is the account the host has under exactly that spelling.
//!
//! Every round is played for a user whose name is hashed and for one whose
//! name reads back, and both are to say the same. No node and no broker:
//! the host of `common` is played, whose node says an account as the
//! service does and whose answers about names are every host's
//! (`psibase_client_plugin::names::testing::Played`).

mod common;

use common::{
    account, each_case, mine, number, some_nfts, the_names_are_what_the_tests_take_them_for,
    written, Host, Prepared, View, ACCOUNTS, HASHED, LONGEST, MINE, OTHER_HASHED, READABLE, VIEW,
};
use psibase::{AccountNumber, Memo, ServiceWrapper};
use serde_json::{json, Value};

type Service = nft::Wrapper;

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

/// The node has, of `user`: its own 3 and 5 (5 on offer to the other
/// hashed account), 8 that bob made and the user owns, 9 that the other
/// hashed account made and offers to the user; and the user accepts at
/// once the NFTs of bob and of the other hashed account.
fn nfts_of(host: &mut Host, user: &str) {
    let node = &mut host.node;
    node.mint(3, user);
    node.mint(5, user);
    node.credit(5, OTHER_HASHED);
    node.mint(8, "bob");
    node.credit(8, user);
    node.debit(8);
    node.mint(9, OTHER_HASHED);
    node.credit(9, user);
    node.set_auto(user, OTHER_HASHED, true);
    node.set_auto(user, "bob", true);
}

/// The page of `user`, open on all of `mine`, in front of a node that
/// follows: the host, the query, the page and its first answer.
fn open(user: &str) -> (Host, Prepared, u64, Value) {
    let mut host = Host::start_as(user);
    nfts_of(&mut host, user);
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    // (ONE answer: the names it needs are had before it is given.)
    let item = host.item(page);
    assert_eq!((item.block, item.pending, item.followed), (40, false, true));
    let first = query.read(&item.answer);
    (host, query, page, first)
}

/// What the service has of `user` now, as the page words it.
fn said(host: &Host, user: &str) -> Value {
    json!({"data": {"mine": mine(user, &host.node.view(user), false)}})
}

#[test]
fn what_is_the_users_is_told_by_number_and_every_account_is_shown_by_its_name() {
    the_names_are_what_the_tests_take_them_for();
    each_case([HASHED, READABLE], |user| {
        let (mut host, query, page, first) = open(user);
        // The start is asked for the account as the host names it.
        assert!(
            host.subscribed[0].contains(&format!(r#"accountView(user: "{user}")"#)),
            "{}",
            host.subscribed[0]
        );
        // WHAT IS THE USER'S: the NFTs it owns, the offer it made and the
        // offer to it, each on its own side, whichever text the service
        // says the user by. And EVERY ACCOUNT BY ITS NAME: the user as
        // the name it is signed in under, the others as registered.
        assert_eq!(first, said(&host, user));
        assert_eq!(
            first["data"]["mine"],
            json!({
                "account": user,
                "owned": [
                    {"id": 3, "issuer": user, "offeredTo": ""},
                    {"id": 5, "issuer": user, "offeredTo": OTHER_HASHED},
                    {"id": 8, "issuer": "bob", "offeredTo": ""},
                ],
                "incoming": [{"id": 9, "issuer": OTHER_HASHED, "from": OTHER_HASHED, "to": user}],
                "outgoing": [{"id": 5, "issuer": user, "from": user, "to": OTHER_HASHED}],
                // (In the order of the accounts' NUMBERS: a hashed
                // account's is past every one that reads back.)
                "autoAccept": ["bob", OTHER_HASHED],
                "more": false,
            }),
            "signed in as {user}"
        );
        // The text of a number is nowhere in what a person reads.
        assert!(!first.to_string().contains('#'), "{first}");
        // THE HOST WAS ASKED ONCE, for the one account whose name its
        // number does not give: the user's own name is the one it is
        // signed in under, and nobody is asked for it.
        assert_eq!(host.name_calls, [vec![number(OTHER_HASHED)]]);

        // THE SERVICE'S EVENTS name accounts by number, and land on the
        // same rows. The other account accepts NFT 5; the user's own
        // acceptance of NFT 9 comes from elsewhere.
        let mut view: View = host.node.view(user);
        for step in 0..2 {
            let events = host.chain(|node| vec![node.debit([5, 9][step])]);
            for event in &events {
                view.apply(event);
            }
            let shown = query.read(&host.item(page).answer);
            assert_eq!(
                shown,
                json!({"data": {"mine": mine(user, &view, false)}}),
                "signed in as {user}, after {events:?}"
            );
            assert_eq!(shown, said(&host, user));
        }
        // AN ACCOUNT SEEN FOR THE FIRST TIME IN AN EVENT, whose name its
        // number does not give: the host is asked for it, once, before the
        // answer is given (ONE answer, with the name).
        host.chain(|node| vec![node.mint(30, LONGEST)]);
        assert!(host.items(page).is_empty());
        host.chain(|node| vec![node.credit(30, user)]);
        let shown = query.read(&host.item(page).answer);
        assert_eq!(
            shown["data"]["mine"]["incoming"],
            json!([{"id": 30, "issuer": LONGEST, "from": LONGEST, "to": user}])
        );
        assert_eq!(
            host.name_calls,
            [vec![number(OTHER_HASHED)], vec![number(LONGEST)]]
        );
        // And again of the same account: nobody is asked.
        host.chain(|node| vec![node.uncredit(30)]);
        host.chain(|node| vec![node.credit(30, user)]);
        assert_eq!(host.items(page).len(), 2);
        assert_eq!(host.name_calls.len(), 2);
        // The node was asked for none of it.
        assert!(host.reads.is_empty(), "{:?}", host.reads);
        assert_eq!(host.subscriptions.len(), 1);
    });
}

#[test]
fn a_name_a_person_typed_is_the_account_the_host_has_under_that_spelling() {
    the_names_are_what_the_tests_take_them_for();
    each_case([HASHED, READABLE], |user| {
        let (mut host, query, page, _) = open(user);
        let names_asked = host.name_calls.len();
        host.hold_transactions = true;
        // GIVE, to an account whose name is hashed, as a person types it.
        // The host is asked for the account under that spelling, and the
        // action names its NUMBER.
        let give = |to: &str| psio::to_pssz(&(3u32, to.to_string(), "yours".to_string()));
        let request = host.view("give", give(LONGEST));
        assert_eq!(host.typed, [LONGEST]);
        assert_eq!(host.submitted.len(), 1);
        let action = &host.submitted[0][0];
        assert_eq!(action.method, "transfer");
        assert_eq!(
            action.data,
            Service::pack()
                .transfer(3, account(LONGEST), memo("yours"))
                .rawData
                .to_vec()
        );
        // AT ONCE, by the name that was typed (the host vouched for it:
        // it is not asked again to word it).
        let item = host.item(page);
        assert!(item.pending);
        let shown = query.read(&item.answer);
        assert_eq!(
            shown["data"]["mine"]["owned"][0],
            json!({"id": 3, "issuer": user, "offeredTo": LONGEST})
        );
        assert_eq!(host.name_calls.len(), names_asked);
        // The service's word of it, by number: the same row, confirmed.
        host.chain(|node| node.transfer(3, LONGEST));
        let item = host.item(page);
        assert!(!item.pending);
        assert_eq!(query.read(&item.answer), said(&host, user));
        host.applied();
        assert!(host.reply(request).is_some());

        // TO ONESELF, by the user's own name: told by the number, and said
        // by the name the user is signed in under.
        let refused = host
            .call_on("nft", VIEW, "give", give(user))
            .expect_err("refused");
        assert!(
            refused.contains(&format!("{user} is you")) && !refused.contains('#'),
            "{refused}"
        );
        assert_eq!(host.submitted.len(), 1);

        // AUTO ACCEPT, of an issuer whose name is hashed, as typed.
        let auto = |issuer: &str, on: bool| psio::to_pssz(&(issuer.to_string(), on));
        host.view("set_auto_accept", auto(LONGEST, true));
        assert_eq!(host.typed, [LONGEST, user, LONGEST]);
        let action = &host.submitted[1][0];
        assert_eq!(action.method, "setAutoDebit");
        assert_eq!(
            action.data,
            Service::pack()
                .setAutoDebit(account(LONGEST), true)
                .rawData
                .to_vec()
        );
        // (In the order of the accounts' numbers, each by its name.)
        let mut hashed = [OTHER_HASHED, LONGEST];
        hashed.sort_by_key(|name| account(name));
        let listed = json!(["bob", hashed[0], hashed[1]]);
        let item = host.item(page);
        assert!(item.pending);
        assert_eq!(
            query.read(&item.answer)["data"]["mine"]["autoAccept"],
            listed
        );
        host.chain(|node| node.set_auto(user, LONGEST, true));
        let item = host.item(page);
        assert!(!item.pending);
        assert_eq!(query.read(&item.answer), said(&host, user));
        assert_eq!(
            query.read(&item.answer)["data"]["mine"]["autoAccept"],
            listed
        );
        assert_eq!(host.name_calls.len(), names_asked);
        assert!(host.reads.is_empty(), "{:?}", host.reads);
    });
}

/// AN ISSUER NO ACCOUNT IS REGISTERED UNDER, whose number reads back as a
/// name; and one whose name is hashed and that the host has no spelling
/// for: the text of its number (`#...`) is all there is to list it by.
const NOBODYS: &str = "ghost";
const UNSPELLED: &str = "zyxwvutsrqponmlkjihgfedc";

/// THE FAULT THIS IS THERE TO CATCH: `set_auto_accept(issuer, false)` took
/// the text for a name a person typed, whatever it was: it asked the host
/// which account is registered under it, refused where none is, and
/// refused the text of a number unasked. But the service does not ask
/// whether an issuer exists (a row is set by an action sent to it
/// directly), and what a view sends to stop a row is the text THE PLUGIN
/// LISTED the row as. So a row of an issuer nobody registered, and a row
/// of an issuer the host has no spelling for, showed with a control to
/// stop them that could never work.
#[test]
fn an_issuer_that_is_listed_is_stopped_by_the_text_it_is_listed_as_and_nobody_is_asked() {
    the_names_are_what_the_tests_take_them_for();
    // (What this test takes of its own two names.)
    assert!(!ACCOUNTS.contains(&NOBODYS) && !ACCOUNTS.contains(&UNSPELLED));
    assert!(!account(NOBODYS).is_hashed());
    assert_eq!(written(account(NOBODYS)), NOBODYS);
    assert!(account(UNSPELLED).is_hashed());
    each_case([HASHED, READABLE], |user| {
        let unspelled = written(account(UNSPELLED));
        assert!(unspelled.starts_with('#'), "{unspelled}");
        let mut host = Host::start_as(user);
        // THE ROWS THE ACCOUNT HAS, each with the text it is listed as: of
        // an issuer nobody registered, of one the host has no spelling
        // for, of a hashed account there is, and of the account itself.
        let rows: [(&str, &str); 4] = [
            (NOBODYS, NOBODYS),
            (UNSPELLED, &unspelled),
            (OTHER_HASHED, OTHER_HASHED),
            (user, user),
        ];
        for (issuer, _) in rows {
            host.node.set_auto(user, issuer, true);
        }
        // (In the order of the accounts' numbers.)
        let mut left: Vec<(AccountNumber, &str)> = rows
            .iter()
            .map(|(issuer, text)| (account(issuer), *text))
            .collect();
        left.sort();
        let texts = |left: &[(AccountNumber, &str)]| -> Value {
            json!(left.iter().map(|(_, text)| *text).collect::<Vec<_>>())
        };
        let query = Prepared::new(MINE);
        let page = host.open("nft", VIEW, query.request());
        let listed = |host: &mut Host| -> (Value, bool) {
            let item = host.item(page);
            (
                query.read(&item.answer)["data"]["mine"]["autoAccept"].clone(),
                item.pending,
            )
        };
        assert_eq!(listed(&mut host), (texts(&left), false));
        // (The host was asked for the names no number gives, together.
        // For one of them it has none: that one is not kept, and is
        // asked for again when an answer is made again.)
        let mut hashed = vec![number(UNSPELLED), number(OTHER_HASHED)];
        hashed.sort();
        assert_eq!(host.name_calls[0], hashed);
        assert!(
            host.name_calls[1..]
                .iter()
                .all(|call| call == &[number(UNSPELLED)]),
            "{:?}",
            host.name_calls
        );
        host.hold_transactions = true;
        let auto = |issuer: &str, on: bool| psio::to_pssz(&(issuer.to_string(), on));

        // TURNING ON is of a name a person typed, listed or not: the
        // account the host has under it, or refused. (The text of a number
        // is no name: nobody is asked about it.)
        for text in [NOBODYS, unspelled.as_str()] {
            let refused = host
                .call_on("nft", VIEW, "set_auto_accept", auto(text, true))
                .expect_err("refused");
            assert!(
                refused.contains(&format!("{text} is not an account")),
                "{refused}"
            );
        }
        assert_eq!(host.typed, [NOBODYS]);
        assert!(host.submitted.is_empty(), "{:?}", host.submitted);
        assert!(host.items(page).is_empty());

        // STOPPING A ROW THAT IS LISTED, by the text it is listed as: ONE
        // `setAutoDebit(<the row's issuer>, false)`, as the service packs
        // it. Off the list at once, and the service's event confirms it.
        for (n, (issuer, text)) in rows.into_iter().enumerate() {
            let request = host.view("set_auto_accept", auto(text, false));
            let answered = host
                .reply(request)
                .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default());
            assert_eq!(
                host.submitted.len(),
                n + 1,
                "signed in as {user}: to stop {text}, as listed, was answered {answered:?}"
            );
            assert_eq!(host.submitted[n].len(), 1);
            let action = &host.submitted[n][0];
            assert_eq!(action.method, "setAutoDebit");
            assert_eq!(
                action.data,
                Service::pack()
                    .setAutoDebit(account(issuer), false)
                    .rawData
                    .to_vec(),
                "signed in as {user}: {text}"
            );
            left.retain(|(row, _)| *row != account(issuer));
            assert_eq!(listed(&mut host), (texts(&left), true), "{text}");
            host.chain(|node| node.set_auto(user, issuer, false));
            let item = host.item(page);
            assert!(!item.pending);
            assert_eq!(query.read(&item.answer), said(&host, user));
            host.applied();
            assert!(host.reply(request).is_some());
        }
        assert_eq!(listed_now(&host, user), json!([]));
        // FOR NONE OF THEM WAS THE HOST ASKED which account a text is
        // (what it was asked is of the name that was to be turned on).
        assert_eq!(host.typed, [NOBODYS]);

        // WHAT IS NOT LISTED (any more) is a name a person typed, as it
        // was: refused in the same words where it is no account...
        for text in [NOBODYS, unspelled.as_str()] {
            let refused = host
                .call_on("nft", VIEW, "set_auto_accept", auto(text, false))
                .expect_err("refused");
            assert!(
                refused.contains(&format!("{text} is not an account")),
                "{refused}"
            );
        }
        assert_eq!(host.typed, [NOBODYS, NOBODYS]);
        assert_eq!(host.submitted.len(), rows.len());
        // ...and sent where it is one (the service is the judge of it).
        host.view("set_auto_accept", auto("carol", false));
        assert_eq!(host.typed, [NOBODYS, NOBODYS, "carol"]);
        assert_eq!(host.submitted.len(), rows.len() + 1);
        assert_eq!(
            host.submitted[rows.len()][0].data,
            Service::pack()
                .setAutoDebit(account("carol"), false)
                .rawData
                .to_vec()
        );
        // The node was asked for none of it.
        assert!(host.reads.is_empty(), "{:?}", host.reads);
    });
}

/// The issuers the service has `user` accept at once now, as the page
/// words them.
fn listed_now(host: &Host, user: &str) -> Value {
    said(host, user)["data"]["mine"]["autoAccept"].clone()
}

#[test]
fn a_host_that_cannot_say_names_fails_what_needs_one_and_nothing_else() {
    // A picture whose accounts all read back from their numbers needs no
    // name: it is answered, and the host is not asked.
    let mut host = Host::start();
    host.names_fail = Some("no such method: account_names".to_string());
    some_nfts(&mut host);
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    assert_eq!(host.items(page).len(), 1);
    assert!(host.name_calls.is_empty());
    // A name a person typed cannot be held to an account: the intent
    // fails with the host's words, and nothing is sent.
    let give = psio::to_pssz(&(3u32, "carol".to_string(), String::new()));
    let refused = host
        .call_on("nft", VIEW, "give", give)
        .expect_err("refused");
    assert!(refused.contains("no such method"), "{refused}");
    assert!(host.submitted.is_empty());
    assert!(host.items(page).is_empty());
    // An account whose name its number does not give comes into the
    // picture: the open query ends with the host's words. There is no
    // other way to a name, and the text of a number is not shown for one.
    host.chain(|node| vec![node.mint(30, OTHER_HASHED)]);
    host.chain(|node| vec![node.credit(30, "alice")]);
    assert!(host.items(page).is_empty());
    let why = host.ended(page).expect("the query ended");
    assert!(why.contains("no such method"), "{why}");
}
