//! The App Store's live queries (`live`, gofractally/psibase#2583): a
//! query the app's own view opens is answered at once and again when its
//! answer changes, with nothing asked by the view in between and nothing
//! read because time passed.
//!
//! The broker's messages are delivered by hand (`rt::testing`); the node
//! is played by the test, which therefore sees every read the plugin
//! makes; the service's UI events are the values the service emits
//! (`appstore::ui::AppStoreUi`), packed as a subscriber is sent them.

mod live_host;

use appstore::ui::AppStoreUi;
use live_host::*;
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::live::Live;
use serde_json::json;
use std::cell::Cell;

const PAGE: &str = r#"query($a: String!) { user app(account: $a) { mine card { account added reviews average } rating { reviews average bars } myReview { stars text } } }"#;
const MINE: &str = "{ user myApps { account name } }";
const LIST: &str = r#"{ apps(first: 24, category: "", search: "") { edges { node { account added reviews average } } hasNextPage } }"#;
const FEATURED: &str = "{ featured { account name } }";
const REVIEWS: &str =
    r#"{ reviews(app: "todo", first: 20) { reviews { account stars text } hasNextPage } }"#;

/// A store with `todo` (added by 2) and `chat` listed, `tokens` pre-added,
/// and alice having tokens only. `asked` counts what was asked of it.
fn node(query: &str) -> Result<String, String> {
    let todo = card("todo", "To do", 2, false);
    let chat = card("chat", "Chat", 0, false);
    let tokens = card("tokens", "Wallet", 0, true);
    Ok(if query.contains("myCards") {
        format!(r#""myCards":[{tokens}]"#)
    } else if query.contains("featured") {
        format!(r#""featured":[{todo}]"#)
    } else if query.contains("apps(") {
        format!(
            r#""apps":{{"edges":[{{"node":{chat},"cursor":"chat"}},{{"node":{todo},"cursor":"todo"}}],"hasNextPage":false,"endCursor":"todo"}}"#
        )
    } else if query.contains("myReview(") {
        format!(r#""myReview":{}"#, review("alice", 4, "Fine"))
    } else if query.contains("reviews(app") {
        format!(
            r#""reviews":{{"reviews":[{},{}],"hasNextPage":false,"endCursor":"bob"}}"#,
            review("alice", 4, "Fine"),
            review("bob", 5, "Good")
        )
    } else if query.contains(" a0: app(") {
        // (`cards`: todo and chat are listed, anything else is not.)
        let mut members = Vec::new();
        for (i, part) in query.split("app(account: \"").skip(1).enumerate() {
            let name = part.split('"').next().unwrap();
            members.push(match name {
                "todo" => format!(r#""a{i}":{{"card":{todo}}}"#),
                "chat" => format!(r#""a{i}":{{"card":{chat}}}"#),
                _ => format!(r#""a{i}":null"#),
            });
        }
        members.join(",")
    } else if query.contains(r#"app(account: "todo")"#) {
        format!(r#""app":{}"#, page(&todo, false, "null"))
    } else if query.contains(r#"app(account: "chat")"#) {
        format!(r#""app":{}"#, page(&chat, false, "null"))
    } else if query.contains("app(account") {
        r#""app":null"#.to_string()
    } else {
        return Err(format!("the test's node has no answer to {query}"));
    })
}

fn last(request: u64) -> Option<Live> {
    items(request).pop()
}

fn mine(account: &str, app: &str, on: bool, added: u64) -> Vec<u8> {
    event(AppStoreUi::Mine {
        account: account_of(account),
        app: account_of(app),
        on,
        added,
    })
}

fn account_of(name: &str) -> psibase::AccountNumber {
    account(name)
}

/// The faults this catches: the service's event not put into what is kept
/// (`took` left out of `listen`: an app added on another device, or in
/// the dock, never shows on the open page); the event answered by READING
/// the page, the list and the account's apps again (three queries for
/// every add); a block with nothing of the account's answered again;
/// another account's event taken as this one's.
#[test]
fn an_app_added_anywhere_shows_with_no_read_and_a_block_going_by_says_nothing() {
    start("alice");
    let (page, mine_q, list) = (
        Prepared::new(PAGE),
        Prepared::new(MINE),
        Prepared::new(LIST),
    );
    let (a, b, c) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, mine_q.request("{}")),
        open(9, list.request("{}")),
    );
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 3, "one read for each of the three: {asked:?}");
    assert_eq!(
        page.read(&last(a).expect("the page").answer)["data"]["app"]["mine"],
        json!(false)
    );
    assert_eq!(
        mine_q.read(&last(b).expect("my apps").answer)["data"],
        json!({ "user": "alice", "myApps": [{ "account": "tokens", "name": "Wallet" }] })
    );
    items(c);

    // The node's first word on the subscription, then a block with nothing
    // of alice's: nothing is read, and the answers are not said again.
    block(subscription, 40, vec![]);
    assert!(last(a).expect("followed now").followed);
    items(b);
    items(c);
    block(subscription, 41, vec![]);
    assert!(queries().is_empty(), "a block is no reason to read");
    assert!(
        items(a).is_empty() && items(b).is_empty() && items(c).is_empty(),
        "an answer that did not change is not sent"
    );

    // Alice adds `todo`, anywhere: the service says it to her, with the count.
    block(subscription, 42, vec![mine("alice", "todo", true, 3)]);
    assert!(queries().is_empty(), "the event is taken with no read");
    let after = last(a).expect("the page after the add");
    assert_eq!(after.block, 42);
    let said = page.read(&after.answer);
    assert_eq!(said["data"]["app"]["mine"], json!(true), "{said}");
    assert_eq!(said["data"]["app"]["card"]["added"], json!(3), "{said}");
    // (The pre-added apps first, then the ones the account added.)
    assert_eq!(
        mine_q.read(&last(b).expect("my apps after it").answer)["data"]["myApps"],
        json!([{ "account": "tokens", "name": "Wallet" }, { "account": "todo", "name": "To do" }])
    );
    let said = list.read(&last(c).expect("the list after it").answer);
    assert_eq!(
        said["data"]["apps"]["edges"][1]["node"],
        json!({ "account": "todo", "added": 3, "reviews": 0, "average": "" }),
        "{said}"
    );

    // Somebody else's add is nobody's here, whoever the node sent it to.
    block(subscription, 43, vec![mine("bob", "chat", true, 1)]);
    assert!(items(a).is_empty() && items(b).is_empty() && items(c).is_empty());

    // She removes it: gone from her apps, the count one less, nothing read.
    block(subscription, 44, vec![mine("alice", "todo", false, 2)]);
    assert!(queries().is_empty());
    assert_eq!(
        mine_q.read(&last(b).expect("my apps").answer)["data"]["myApps"],
        json!([{ "account": "tokens", "name": "Wallet" }])
    );
    assert_eq!(
        page.read(&last(a).expect("the page").answer)["data"]["app"]["mine"],
        json!(false)
    );

    // Let go: nothing more is said.
    withdraw(a);
    block(subscription, 45, vec![mine("alice", "todo", true, 3)]);
    assert!(items(a).is_empty(), "a withdrawn query is answered no more");
}

/// The fault this catches: an added app of which no card is held left out
/// of the account's apps (the dock, which shows only that list, would miss
/// an app added in the store on another device), or read more than once.
#[test]
fn the_accounts_apps_are_read_once_where_no_card_of_the_added_app_is_held() {
    start("alice");
    let mine_q = Prepared::new(MINE);
    let b = open(8, mine_q.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    items(b);
    block(subscription, 42, vec![mine("alice", "chat", true, 1)]);
    let with_chat = |query: &str| {
        if query.contains("myCards") {
            Ok(format!(
                r#""myCards":[{},{}]"#,
                card("tokens", "Wallet", 0, true),
                card("chat", "Chat", 1, false)
            ))
        } else {
            node(query)
        }
    };
    let asked = serve_with(&with_chat);
    assert_eq!(asked.len(), 1, "one read of the list: {asked:?}");
    assert!(asked[0].contains("cardsOf(account: \"alice\""));
    assert_eq!(
        mine_q.read(&last(b).expect("my apps").answer)["data"]["myApps"][1]["account"],
        json!("chat")
    );
}

/// The faults this catches: a review's event answered by reading the
/// app's page again (its description, its screenshots and all) instead of
/// putting the counters it carries into the rating; the review's words,
/// which the event does not carry, never read (the page would show the
/// old review under the new rating); a removal read at all.
#[test]
fn a_review_changes_the_rating_with_no_read_and_its_words_are_read_once() {
    start("alice");
    let (page, reviews) = (Prepared::new(PAGE), Prepared::new(REVIEWS));
    let none = |query: &str| {
        if query.contains("reviews(app") {
            Ok(r#""reviews":{"reviews":[],"hasNextPage":false,"endCursor":""}"#.to_string())
        } else {
            node(query)
        }
    };
    let (a, r) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, reviews.request("{}")),
    );
    let subscription = subscription();
    serve_with(&none);
    block(subscription, 40, vec![]);
    items(a);
    items(r);

    // Alice reviews it with 4 stars (here or on another device).
    block(
        subscription,
        42,
        vec![event(AppStoreUi::Reviewed {
            account: account("alice"),
            app: account("todo"),
            stars: 4,
            time: 1796947200,
            bars: [0, 0, 0, 1, 0],
        })],
    );
    let asked = serve_with(&node);
    assert_eq!(
        asked.len(),
        2,
        "her review's words and the newest reviews, once each: {asked:?}"
    );
    assert!(
        asked.iter().any(|q| q.contains("myReview("))
            && asked.iter().any(|q| q.contains("reviews(app"))
    );
    assert!(
        !asked.iter().any(|q| q.contains("developerName")),
        "the page is not read again"
    );
    let said = page.read(&last(a).expect("the page").answer);
    assert_eq!(
        said["data"]["app"]["rating"],
        json!({ "reviews": 1, "average": "4.0", "bars": [0, 1, 0, 0, 0] }),
        "{said}"
    );
    assert_eq!(said["data"]["app"]["card"]["reviews"], json!(1));
    assert_eq!(said["data"]["app"]["card"]["average"], json!("4.0"));
    assert_eq!(
        said["data"]["app"]["myReview"],
        json!({ "stars": 4, "text": "Fine" })
    );
    let said = reviews.read(&last(r).expect("the reviews").answer);
    assert_eq!(
        said["data"]["reviews"]["reviews"].as_array().map(Vec::len),
        Some(2),
        "{said}"
    );

    // She removes it: the event says all of it.
    block(
        subscription,
        43,
        vec![event(AppStoreUi::Reviewed {
            account: account("alice"),
            app: account("todo"),
            stars: 0,
            time: 0,
            bars: [0, 0, 0, 0, 0],
        })],
    );
    assert!(queries().is_empty(), "a removal is taken with no read");
    let said = page.read(&last(a).expect("the page").answer);
    assert_eq!(said["data"]["app"]["myReview"], json!(null), "{said}");
    assert_eq!(said["data"]["app"]["rating"]["reviews"], json!(0));
    let said = reviews.read(&last(r).expect("the reviews").answer);
    assert_eq!(
        said["data"]["reviews"]["reviews"],
        json!([{ "account": "bob", "stars": 5, "text": "Good" }]),
        "{said}"
    );
}

/// The faults this catches: a listing that changed not read again by the
/// page that shows it (a new release's words never show on an open page),
/// or read again by a page that shows another app; the featured apps not
/// read again when the store sets them.
#[test]
fn a_listing_that_changed_is_read_again_by_what_shows_it_and_by_nothing_else() {
    start("alice");
    let (page, featured) = (Prepared::new(PAGE), Prepared::new(FEATURED));
    let (a, b, f) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, page.request(r#"{"a":"chat"}"#)),
        open(9, featured.request("{}")),
    );
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    items(a);
    items(b);
    items(f);
    block(
        subscription,
        42,
        vec![event(AppStoreUi::Listing {
            app: account("chat"),
            listed: true,
        })],
    );
    let renamed = |query: &str| {
        if query.contains(r#"app(account: "chat")"#) {
            Ok(format!(r#""app":{}"#, page_json_added("chat", 9)))
        } else {
            node(query)
        }
    };
    let asked = serve_with(&renamed);
    assert_eq!(
        asked.len(),
        2,
        "chat's page and the featured cards: {asked:?}"
    );
    assert!(
        asked.iter().any(|q| q.contains(r#"app(account: "chat")"#))
            && asked.iter().any(|q| q.contains("featured"))
    );
    assert!(items(a).is_empty(), "todo's page did not change");
    assert_eq!(
        page.read(&last(b).expect("chat's page").answer)["data"]["app"]["card"]["added"],
        json!(9)
    );

    // The store's own account features another app.
    block(
        subscription,
        43,
        vec![event(AppStoreUi::FeaturedSet {
            apps: psio::pssz::BoundedList(vec![account("chat")]),
        })],
    );
    let other = |query: &str| {
        if query.contains("featured") {
            Ok(format!(
                r#""featured":[{}]"#,
                card("chat", "Chat", 0, false)
            ))
        } else {
            node(query)
        }
    };
    let asked = serve_with(&other);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        featured.read(&last(f).expect("the featured apps").answer)["data"]["featured"],
        json!([{ "account": "chat", "name": "Chat" }])
    );
}

fn page_json_added(app: &str, added: u64) -> String {
    page(&card(app, "Chat 2", added, false), false, "null")
}

/// The fault this catches: a read that failed made again by itself with
/// every change (a page hammering a node that refuses), or never (a "Try
/// again" that tries nothing).
#[test]
fn a_failure_is_kept_in_words_and_the_read_is_made_again_when_the_query_is_opened_anew() {
    start("alice");
    let featured = Prepared::new(FEATURED);
    let f = open(7, featured.request("{}"));
    let subscription = subscription();
    let refusing = |query: &str| {
        if query.contains("featured") {
            Err("the node is not answering".to_string())
        } else {
            node(query)
        }
    };
    serve_with(&refusing);
    let said = featured.read(&last(f).expect("the failure").answer);
    assert_eq!(said["data"]["featured"], json!(null), "{said}");
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap_or("")
            .contains("the node is not answering"),
        "{said}"
    );

    // Blocks, and the account's own events: the failed read is not made again.
    block(subscription, 40, vec![]);
    block(subscription, 41, vec![mine("alice", "todo", true, 3)]);
    assert!(
        serve_with(&refusing).is_empty(),
        "a failed read is not made again by itself"
    );

    // "Try again": the view opens the query anew, and the read is made.
    withdraw(f);
    let f = open(8, featured.request("{}"));
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        featured.read(&last(f).expect("the answer").answer)["data"]["featured"],
        json!([{ "account": "todo", "name": "To do" }])
    );
}

/// The faults this catch: what was read for one account kept and shown
/// once another has signed in at the same client (bob shown alice's
/// apps); an answer that was on its way for the account before taken as
/// the new account's.
#[test]
fn another_accounts_answer_is_never_shown() {
    let secret = |query: &str| {
        if query.contains("myCards") {
            Ok(format!(
                r#""myCards":[{}]"#,
                card("secret", "Alice's own", 1, false)
            ))
        } else {
            node(query)
        }
    };
    let bobs = |query: &str| {
        if query.contains("myCards") {
            Ok(format!(r#""myCards":[{}]"#, card("chat", "Chat", 1, false)))
        } else {
            node(query)
        }
    };
    let shown_to_bob = |mine_q: &Prepared, all: Vec<Live>| {
        assert!(!all.is_empty());
        for item in &all {
            let said = mine_q.read(&item.answer);
            assert!(
                said["data"]["user"] != json!("bob") || !said.to_string().contains("secret"),
                "bob is shown alice's apps: {said}"
            );
        }
        assert_eq!(
            mine_q.read(&all.last().unwrap().answer)["data"],
            json!({ "user": "bob", "myApps": [{ "account": "chat", "name": "Chat" }] })
        );
    };
    // What was read and kept for alice, when bob signs in at the same client.
    start("alice");
    let mine_q = Prepared::new(MINE);
    let b = open(8, mine_q.request("{}"));
    serve_with(&secret);
    items(b);
    login("bob");
    serve_with(&bobs);
    shown_to_bob(&mine_q, items(b));

    // Alice's read is on its way when bob signs in.
    start("alice");
    let b = open(8, mine_q.request("{}"));
    let asked = queries();
    assert_eq!(asked.len(), 1);
    login("bob");
    reply(
        asked[0].0,
        OK,
        data(&format!(
            r#""myCards":[{}]"#,
            card("secret", "Alice's own", 1, false)
        )),
    );
    serve_with(&bobs);
    shown_to_bob(&mine_q, items(b));
}

/// The fault this catches: a list by key that leaves out what is not
/// there, so that a view puts the wrong card beside a row.
#[test]
fn the_cards_of_given_accounts_come_in_the_order_asked_with_null_at_a_miss() {
    start("alice");
    let cards = Prepared::new("query($a: [String!]!) { cards(accounts: $a) { account name } }");
    let c = open(
        7,
        cards.request(r#"{"a":["chat","nosuch","Not A Name","todo"]}"#),
    );
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "one read for all of them: {asked:?}");
    assert!(
        !asked[0].contains("Not A Name"),
        "what is no account's name is not put into a query"
    );
    assert_eq!(
        cards.read(&last(c).expect("the cards").answer)["data"]["cards"],
        json!([{ "account": "chat", "name": "Chat" }, null, null, { "account": "todo", "name": "To do" }])
    );
    let many: Vec<String> = (0..201).map(|i| format!("a{i}")).collect();
    let c = open(8, cards.request(&json!({ "a": many }).to_string()));
    let said = cards.read(&last(c).expect("the refusal").answer);
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap_or("")
            .contains("at most 200"),
        "{said}"
    );
}

/// The fault this catches: another app's view, or another app's plugin,
/// reading the signed-in account's apps through the store's plugin.
#[test]
fn only_the_stores_own_view_opens_a_live_query() {
    start("alice");
    let mine_q = Prepared::new(MINE);
    for (from, origin) in [
        ("evil/view", "evil"),
        ("evil", "evil"),
        ("evil", "appstore"),
        ("appstore/view", "evil"),
    ] {
        let q = open_as(9, from, origin, mine_q.request("{}"));
        assert!(items(q).is_empty(), "{from} in {origin} was answered");
        assert!(
            ended(q).is_some_and(|why| why.contains("own view")),
            "{from} in {origin}"
        );
    }
    assert!(queries().is_empty(), "nothing was read for them");
}

/// The faults this catches: something fetched for a visitor that its view
/// did not select (the catalogue warmed for nobody); a subscription made
/// for nobody.
#[test]
fn a_visitor_follows_nothing_and_is_read_only_what_its_view_selects() {
    start("");
    let (featured, mine_q) = (Prepared::new(FEATURED), Prepared::new(MINE));
    let (f, m) = (
        open(7, featured.request("{}")),
        open(8, mine_q.request("{}")),
    );
    assert!(
        subscriptions().is_empty(),
        "nobody is signed in: nothing is followed"
    );
    let asked = serve_with(&node);
    assert_eq!(
        asked.len(),
        1,
        "the featured cards and nothing else: {asked:?}"
    );
    assert!(asked[0].contains("featured"));
    let item = last(f).expect("the featured apps");
    assert!(!item.followed);
    assert_eq!(
        featured.read(&item.answer)["data"]["featured"][0]["account"],
        json!("todo")
    );
    assert_eq!(
        mine_q.read(&last(m).expect("nobody's apps").answer)["data"],
        json!({ "user": "", "myApps": [] })
    );
}

/// The faults this catches: the plugin's own command leaving the page as
/// it was where no event will come (a client whose subscription the node
/// did not take); the command AND the event both read where the event
/// does come.
#[test]
fn the_plugins_own_command_is_read_again_only_where_the_events_are_not_followed() {
    start("alice");
    let app_page = Prepared::new(PAGE);
    let a = open(7, app_page.request(r#"{"a":"todo"}"#));
    let subscription = subscription();
    serve_with(&node);
    items(a);
    // NOT FOLLOWED (the node has said nothing on the subscription): after
    // `add` is applied, the page is read again.
    // (An app whose listing states a need: its add is a transaction. One that states none is kept on the
    // device and sends nothing: tests/add.rs.)
    let needs = |answer: String| answer.replace(r#""minQuota":0"#, r#""minQuota":3145728"#);
    let added = Cell::new(false);
    let after = |query: &str| {
        if query.contains(r#"app(account: "todo")"#) && added.get() {
            Ok(needs(format!(
                r#""app":{}"#,
                page(&card("todo", "To do", 3, false), true, "null")
            )))
        } else {
            node(query).map(needs)
        }
    };
    call(20, "add", psio::to_pssz(&("todo".to_string(),)));
    added.set(true);
    let asked = serve_with(&after);
    assert_eq!(
        answered(20),
        Some(Ok(psio::to_pssz(
            &"Added to @alice's apps. To do may keep up to 256 KB in @alice's files.".to_string()
        )))
    );
    assert_eq!(
        asked.len(),
        2,
        "what the listing states, before the add; then the page, once: {asked:?}"
    );
    assert_eq!(
        files().submitted,
        vec![vec!["add:todo".to_string(), "ipfs.grant".to_string()]]
    );
    assert_eq!(
        app_page.read(&last(a).expect("the page").answer)["data"]["app"]["mine"],
        json!(true)
    );

    // FOLLOWED: the command reads nothing; the event says it.
    block(subscription, 40, vec![]);
    items(a);
    call(21, "remove", psio::to_pssz(&("todo".to_string(),)));
    let asked = serve_with(&after);
    assert!(answered(21).is_some_and(|r| r.is_ok()));
    assert!(asked.is_empty(), "the event will say it: {asked:?}");
    block(subscription, 41, vec![mine("alice", "todo", false, 2)]);
    assert!(queries().is_empty());
    let said = app_page.read(&last(a).expect("the page").answer);
    assert_eq!(said["data"]["app"]["mine"], json!(false), "{said}");
    assert_eq!(said["data"]["app"]["card"]["added"], json!(2));
}

// ------------------------------- an account whose name does not fit its number
//
// gofractally/psibase#2718. An account is a NUMBER. A name that does not fit
// the number is hashed: the number's own text is `#` and 13 characters, and
// is never the name. The host signs the plugin in with the NAME; the
// service's events carry the NUMBER, and the store's query service writes
// an account (a card's, a review's author) as the number's text. Whose an
// event is, is therefore said by comparing numbers, never the text of an
// event's account with the name signed in with.

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

/// An account as the store's query service writes it (a review's
/// `account`): the text of its number.
fn written(name: &str) -> String {
    account(name).to_string()
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(account(HASHED), account(OTHER_HASHED));
}

fn reviewed(by: &str, app: &str, stars: u8, bars: [u32; 5]) -> Vec<u8> {
    event(AppStoreUi::Reviewed {
        account: account(by),
        app: account(app),
        stars,
        time: if stars == 0 { 0 } else { 1796947200 },
        bars,
    })
}

/// The store of `node`, for the account HASHED once it has `todo` and
/// reviewed it: its apps are tokens and todo, todo's page says it is the
/// account's and holds its review, and todo's reviews are the account's,
/// READABLE's and OTHER_HASHED's.
fn node_with_a_review(query: &str) -> Result<String, String> {
    let todo = card("todo", "To do", 3, false);
    let own = review(&written(HASHED), 4, "Fine");
    if query.contains("myCards") {
        Ok(format!(
            r#""myCards":[{},{todo}]"#,
            card("tokens", "Wallet", 0, true)
        ))
    } else if query.contains("myReview(") {
        Ok(format!(r#""myReview":{own}"#))
    } else if query.contains("reviews(app") {
        Ok(format!(
            r#""reviews":{{"reviews":[{own},{},{}],"hasNextPage":false,"endCursor":"{}"}}"#,
            review(READABLE, 5, "Good"),
            review(&written(OTHER_HASHED), 3, "Fair"),
            written(OTHER_HASHED)
        ))
    } else if query.contains(r#"app(account: "todo")"#) {
        Ok(format!(r#""app":{}"#, page(&todo, true, &own)))
    } else {
        node(query)
    }
}

/// The fault this catches (gofractally/psibase#2718, `took`'s `Mine`): whose
/// the event is decided by comparing the TEXT of the event's account with
/// the name signed in with. For an account whose name is hashed the two are
/// different texts of one account, so its own "added" was dropped: the app
/// it added in the store never showed among its apps (Home's dock) until
/// the page was loaded again. Also: the answer naming the account by the
/// text of its number, which no view holds beside its own account.
#[test]
fn an_account_whose_name_is_hashed_is_told_of_the_app_it_added_removed_and_added_again() {
    the_names_are_what_the_tests_take_them_for();
    start(HASHED);
    let (page, mine_q, list) = (
        Prepared::new(PAGE),
        Prepared::new(MINE),
        Prepared::new(LIST),
    );
    let (a, b, c) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, mine_q.request("{}")),
        open(9, list.request("{}")),
    );
    let subscription = subscription();
    serve_with(&node);
    // (Whose the answer is: the name the account signed in with, which is
    // what a view compares with its own account.)
    assert_eq!(
        mine_q.read(&last(b).expect("my apps").answer)["data"],
        json!({ "user": HASHED, "myApps": [{ "account": "tokens", "name": "Wallet" }] })
    );
    block(subscription, 40, vec![]);
    items(a);
    items(b);
    items(c);

    // It adds `todo`: the service says it to the account, by its number.
    block(subscription, 42, vec![mine(HASHED, "todo", true, 3)]);
    assert!(queries().is_empty(), "the event is taken with no read");
    let said = page.read(&last(a).expect("the page after the add").answer);
    assert_eq!(said["data"]["app"]["mine"], json!(true), "{said}");
    assert_eq!(said["data"]["app"]["card"]["added"], json!(3), "{said}");
    assert_eq!(
        mine_q.read(&last(b).expect("my apps after the add").answer)["data"]["myApps"],
        json!([{ "account": "tokens", "name": "Wallet" }, { "account": "todo", "name": "To do" }])
    );
    let said = list.read(&last(c).expect("the list after the add").answer);
    assert_eq!(
        said["data"]["apps"]["edges"][1]["node"]["added"],
        json!(3),
        "{said}"
    );

    // It removes it.
    block(subscription, 43, vec![mine(HASHED, "todo", false, 2)]);
    assert!(queries().is_empty(), "the removal is taken with no read");
    assert_eq!(
        mine_q.read(&last(b).expect("my apps after the removal").answer)["data"]["myApps"],
        json!([{ "account": "tokens", "name": "Wallet" }])
    );
    let said = page.read(&last(a).expect("the page after the removal").answer);
    assert_eq!(said["data"]["app"]["mine"], json!(false), "{said}");
    assert_eq!(said["data"]["app"]["card"]["added"], json!(2), "{said}");

    // And adds it again.
    block(subscription, 44, vec![mine(HASHED, "todo", true, 4)]);
    assert!(queries().is_empty(), "the second add is taken with no read");
    assert_eq!(
        mine_q.read(&last(b).expect("my apps after the second add").answer)["data"]["myApps"],
        json!([{ "account": "tokens", "name": "Wallet" }, { "account": "todo", "name": "To do" }])
    );
    let said = page.read(&last(a).expect("the page after the second add").answer);
    assert_eq!(said["data"]["app"]["mine"], json!(true), "{said}");
    assert_eq!(said["data"]["app"]["card"]["added"], json!(4), "{said}");
}

/// The fault this catches (the same comparison, at `took`'s `Reviewed`):
/// the review of an account whose name is hashed taken for somebody
/// else's, so that its words are never read: the page shows the new rating
/// and, under it, no review of the account's own (or the one before).
#[test]
fn the_review_of_an_account_whose_name_is_hashed_is_its_own_and_its_words_are_read_once() {
    the_names_are_what_the_tests_take_them_for();
    start(HASHED);
    let (page, reviews) = (Prepared::new(PAGE), Prepared::new(REVIEWS));
    let none = |query: &str| {
        if query.contains("reviews(app") {
            Ok(r#""reviews":{"reviews":[],"hasNextPage":false,"endCursor":""}"#.to_string())
        } else {
            node(query)
        }
    };
    let (a, r) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, reviews.request("{}")),
    );
    let subscription = subscription();
    serve_with(&none);
    block(subscription, 40, vec![]);
    items(a);
    items(r);

    // It reviews `todo` with 4 stars (here or on another device).
    block(
        subscription,
        42,
        vec![reviewed(HASHED, "todo", 4, [0, 0, 0, 1, 0])],
    );
    let asked = serve_with(&node_with_a_review);
    assert_eq!(
        asked.len(),
        2,
        "its review's words and the newest reviews, once each: {asked:?}"
    );
    assert!(
        asked.iter().any(|q| q.contains("myReview("))
            && asked.iter().any(|q| q.contains("reviews(app")),
        "{asked:?}"
    );
    let said = page.read(&last(a).expect("the page").answer);
    assert_eq!(
        said["data"]["app"]["myReview"],
        json!({ "stars": 4, "text": "Fine" }),
        "{said}"
    );
    assert_eq!(said["data"]["app"]["rating"]["reviews"], json!(1), "{said}");
}

/// The fault this catches (the same comparison, where a review is
/// REMOVED): the account's own removal taken for somebody else's, so that
/// the page goes on showing "Your review" under a rating that no longer
/// counts it; and the review left in, or the wrong one taken out of, the
/// list that is held.
#[test]
fn the_review_an_account_whose_name_is_hashed_removed_is_taken_out_with_no_read() {
    the_names_are_what_the_tests_take_them_for();
    start(HASHED);
    let (page, reviews) = (Prepared::new(PAGE), Prepared::new(REVIEWS));
    let (a, r) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, reviews.request("{}")),
    );
    let subscription = subscription();
    serve_with(&node_with_a_review);
    // (What the removal is to take out is there to begin with.)
    assert_eq!(
        page.read(&last(a).expect("the page").answer)["data"]["app"]["myReview"],
        json!({ "stars": 4, "text": "Fine" })
    );
    block(subscription, 40, vec![]);
    items(a);
    items(r);

    block(
        subscription,
        42,
        vec![reviewed(HASHED, "todo", 0, [0, 0, 1, 0, 1])],
    );
    assert!(queries().is_empty(), "a removal is taken with no read");
    let said = page.read(&last(a).expect("the page after the removal").answer);
    assert_eq!(said["data"]["app"]["myReview"], json!(null), "{said}");
    assert_eq!(said["data"]["app"]["rating"]["reviews"], json!(2), "{said}");
    let said = reviews.read(&last(r).expect("the reviews after it").answer);
    assert_eq!(
        said["data"]["reviews"]["reviews"],
        json!([
            { "account": READABLE, "stars": 5, "text": "Good" },
            { "account": written(OTHER_HASHED), "stars": 3, "text": "Fair" }
        ]),
        "{said}"
    );
}

/// The faults this catches: the account left out of the comparison (every
/// `Mine` the node sends taken as the signed-in account's); every account
/// whose name is hashed taken for the one signed in; another account's
/// review, or its removal, taken as the signed-in account's own (its words
/// read for nothing; "Your review" gone from the page though it stands);
/// a removal that takes the signed-in account's review out of the list in
/// place of the remover's.
#[test]
fn another_accounts_event_changes_nothing_of_what_is_the_signed_in_accounts_own() {
    the_names_are_what_the_tests_take_them_for();
    start(HASHED);
    let (page, mine_q, reviews) = (
        Prepared::new(PAGE),
        Prepared::new(MINE),
        Prepared::new(REVIEWS),
    );
    let (a, b, r) = (
        open(7, page.request(r#"{"a":"todo"}"#)),
        open(8, mine_q.request("{}")),
        open(9, reviews.request("{}")),
    );
    let subscription = subscription();
    serve_with(&node_with_a_review);
    block(subscription, 40, vec![]);
    let own = json!({ "stars": 4, "text": "Fine" });
    assert_eq!(
        page.read(&last(a).expect("the page").answer)["data"]["app"]["myReview"],
        own
    );
    items(b);
    items(r);

    // Another account removed `todo` from ITS apps, whoever the node sent
    // that to: one whose name reads back, then one whose name is hashed.
    for (at, other) in [(41, READABLE), (42, OTHER_HASHED)] {
        block(subscription, at, vec![mine(other, "todo", false, 1)]);
        assert!(queries().is_empty(), "{other}: nothing is read");
        assert!(
            items(a).is_empty() && items(b).is_empty(),
            "{other}'s removal changed what is the signed-in account's"
        );
    }

    // Another account removed ITS review of `todo`: the rating is the
    // app's, the review taken out of the list is the remover's, and the
    // signed-in account's own stands.
    block(
        subscription,
        43,
        vec![reviewed(READABLE, "todo", 0, [0, 0, 1, 1, 0])],
    );
    assert!(queries().is_empty());
    let said = page.read(&last(a).expect("the page").answer);
    assert_eq!(said["data"]["app"]["myReview"], own, "{said}");
    assert_eq!(said["data"]["app"]["rating"]["reviews"], json!(2), "{said}");
    assert_eq!(
        reviews.read(&last(r).expect("the reviews").answer)["data"]["reviews"]["reviews"],
        json!([
            { "account": written(HASHED), "stars": 4, "text": "Fine" },
            { "account": written(OTHER_HASHED), "stars": 3, "text": "Fair" }
        ])
    );
    block(
        subscription,
        44,
        vec![reviewed(OTHER_HASHED, "todo", 0, [0, 0, 0, 1, 0])],
    );
    assert!(queries().is_empty());
    let said = page.read(&last(a).expect("the page").answer);
    assert_eq!(said["data"]["app"]["myReview"], own, "{said}");
    assert_eq!(
        reviews.read(&last(r).expect("the reviews").answer)["data"]["reviews"]["reviews"],
        json!([{ "account": written(HASHED), "stars": 4, "text": "Fine" }])
    );

    // Another account reviewed `todo`: the newest reviews are read, and
    // the signed-in account's own review, which did not change, is not.
    for (at, other) in [(45, READABLE), (46, OTHER_HASHED)] {
        block(
            subscription,
            at,
            vec![reviewed(other, "todo", 5, [0, 0, 0, 1, 1])],
        );
        let asked = serve_with(&node_with_a_review);
        assert_eq!(asked.len(), 1, "{other}: the newest reviews: {asked:?}");
        assert!(asked[0].contains("reviews(app"), "{other}: {asked:?}");
    }
}
