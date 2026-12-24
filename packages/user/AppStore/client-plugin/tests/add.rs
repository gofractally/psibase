//! Adding and removing an app (gofractally/psibase#2624, as refined),
//! with a host, a node and the Files app's plugin that are played here.
//!
//! What is held:
//! - AN APP WHOSE LISTING STATES NO NEED is added with no transaction and
//!   no question: the add is kept on the device for the account, listed at
//!   once, and reaches the chain in the next transaction of THAT account
//!   that the store's plugin builds or is asked into; removed before
//!   that, nothing is ever sent;
//! - a kept add is the account's it was made as, and never rides another
//!   account's transaction (a person and an account they act as are two
//!   accounts to this plugin);
//! - AN APP WHOSE LISTING STATES A NEED is the store's `add` and the file
//!   store's `grant` in one transaction that only this plugin submits, or
//!   nothing at all; the number granted is never this plugin's; and the
//!   ends of such an add are told apart by what a caller is answered:
//!   added, waiting for the person (`needs-user`), declined (`declined`),
//!   cannot be added (the plugin's own sentence).

mod live_host;

use appstore_client_plugin::api::{AppPage, Card};
use appstore_client_plugin::storage_says;
use live_host::*;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{kind, Error};
use std::cell::RefCell;

thread_local! {
    /// The adds the chain has: (account, app).
    static CHAIN: RefCell<Vec<(String, String)>> = RefCell::default();
}

/// The chain has `account`'s add of `app` from now on.
fn on_chain(account: &str, app: &str) {
    CHAIN.with(|c| c.borrow_mut().push((account.to_string(), app.to_string())));
}

fn begin(user: &str) {
    CHAIN.with(|c| c.borrow_mut().clear());
    start(user);
}

fn listing(account: &str) -> Option<String> {
    Some(match account {
        "chat" => stated("Chat", 0, ""),
        "notes" => stated("Notes", 0, ""),
        "album" => stated("Album", 3 << 20, ""),
        "hog" => stated("Hog", 1 << 50, ""),
        "odd" => stated(
            "Odd",
            0,
            "its \\\"minQuota\\\" is not a whole number of bytes",
        ),
        // One everybody has, which the account took out and takes back.
        "tokens" => stated("Wallet", 0, "").replace(r#""preAdded":false"#, r#""preAdded":true"#),
        name if name.starts_with("app") => stated(name, 0, ""),
        _ => return None,
    })
}

fn node(query: &str) -> Result<String, String> {
    let there: Vec<(String, String)> = CHAIN.with(|c| c.borrow().clone());
    let there: Vec<(&str, &str)> = there
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    if let Some(answer) = added_answer(query, &there) {
        return Ok(answer);
    }
    // THE APPS OF AN ACCOUNT, BY ACCOUNT: the chain's rows of exactly the account asked about.
    if let Some(rest) = query.split("cardsOf(account: \"").nth(1) {
        let account = rest.split('"').next().unwrap();
        let edges: Vec<String> = there
            .iter()
            .filter(|(of, _)| *of == account)
            .map(|(_, app)| format!(r#"{{"node":{}}}"#, card(app, app, 1, false)))
            .collect();
        return Ok(format!(
            r#""cardsOf":{{"edges":[{}],"hasNextPage":false,"endCursor":""}}"#,
            edges.join(",")
        ));
    }
    assert!(
        !query.contains("myCards"),
        "the session's own list is not what is asked: {query}"
    );
    // The cards of given apps, in the order asked (`a0: app(account: "…") { card …`).
    if query.contains(" a0: app(account: ") {
        let answers: Vec<String> = query
            .split(": app(account: \"")
            .skip(1)
            .enumerate()
            .map(|(i, rest)| {
                let app = rest.split('"').next().unwrap();
                format!(r#""a{i}":{{"card":{}}}"#, card(app, app, 0, false))
            })
            .collect();
        return Ok(answers.join(","));
    }
    if let Some(rest) = query.split("app(account: \"").nth(1) {
        let app = rest.split('"').next().unwrap();
        // The app's page (it selects `developerName`), or what an add reads of its listing.
        // (`mine` is of the SESSION, which is always alice's here: also while she acts as llc. It is true for
        // every app, so that a plugin that showed it as the told account's would be caught.)
        if query.contains("developerName") {
            let told = query
                .split(" added(account: \"")
                .nth(1)
                .map(|rest| rest.split('"').next().unwrap());
            let added = told.map_or(String::new(), |told| {
                format!(r#","added":{}"#, there.contains(&(told, app)))
            });
            return Ok(format!(
                r#""app":{}{added}"#,
                page(&card(app, app, 0, false), true, "null")
            ));
        }
        return Ok(listing(app).unwrap_or_else(|| r#""app":null"#.to_string()));
    }
    Err(format!("the node was asked {query}"))
}

/// The account presses Add (or Remove) for `app` in the store's own view; what it is answered.
fn press(request: u64, method: &str, app: &str) -> Result<String, String> {
    call(request, method, psio::to_pssz(&(app.to_string(),)));
    serve_with(&node);
    said(request)
}

/// What the call `request` was answered: the sentence, or the failure as it travels (its kind first).
fn said(request: u64) -> Result<String, String> {
    match answered(request) {
        Some(answer) => answer.map(|body| psio::from_pssz::<String>(&body).unwrap()),
        None => Err(ended(request).expect("an answer")),
    }
}

fn kind_of(failure: &str) -> String {
    Error::new(failure).kind().to_string()
}

/// The signed-in account's own apps, as the store's view (and the dock) is answered them.
fn my_apps(request: u64) -> Vec<String> {
    call(request, "my_apps", psio::to_pssz(&()));
    serve_with(&node);
    let cards: Vec<Card> =
        psio::from_pssz(&answered(request).expect("an answer").expect("the apps")).unwrap();
    let mut apps: Vec<String> = cards.into_iter().map(|card| card.account).collect();
    // (Compared as a set: the order of a dock is the store's list's, which live.rs holds.)
    apps.sort();
    apps
}

/// These apps, as `my_apps` answers them here (sorted).
fn apps(names: &[&str]) -> Vec<String> {
    let mut apps = strings(names);
    apps.sort();
    apps
}

/// Whether the app's page says the signed-in account has it.
fn mine(request: u64, app: &str) -> bool {
    call(request, "app", psio::to_pssz(&(app.to_string(),)));
    serve_with(&node);
    let page: Option<AppPage> =
        psio::from_pssz(&answered(request).expect("an answer").expect("the page")).unwrap();
    page.expect("listed").mine
}

/// The Files app's plugin asks the store's plugin, on a chain `origin`'s page started.
fn files_asks(request: u64, origin: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    call_from(request, "ipfs", origin, method, body);
    serve_with(&node);
    match answered(request) {
        Some(answer) => answer,
        None => Err(ended(request).expect("an answer")),
    }
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// The fault this is for: an add of an app that needs nothing of the
/// account's files sending a transaction or asking anybody, or not being
/// in the account's apps until something lands.
#[test]
fn an_add_with_no_stated_need_sends_nothing_asks_nobody_and_is_listed_at_once() {
    begin("alice");
    assert_eq!(
        press(20, "add", "chat"),
        Ok("Added to @alice's apps.".to_string())
    );
    let files = files();
    assert!(
        files.submitted.is_empty(),
        "no transaction: {:?}",
        files.submitted
    );
    assert!(
        files.open.is_empty() && files.dropped == 0,
        "none was even opened"
    );
    assert!(
        files.asked.is_empty(),
        "Files' plugin is asked for nothing: no grant at Add"
    );
    assert!(take("submit").is_empty());
    // Listed at once: the account's own apps, and the app's page.
    assert_eq!(my_apps(21), apps(&["chat"]));
    assert!(mine(22, "chat"));
    assert!(!mine(23, "notes"));
    // Pressed again, it is said as the chain says it; nothing is kept twice.
    assert_eq!(
        press(24, "add", "chat"),
        Err("you have that app already".to_string())
    );
    assert_eq!(my_apps(25), apps(&["chat"]));
    // An app the chain has for the account already is not kept either.
    on_chain("alice", "notes");
    assert_eq!(
        press(26, "add", "notes"),
        Err("you have that app already".to_string())
    );
    assert!(live_host::files().submitted.is_empty());
}

/// The fault: the dock's OPEN list (a live query, which is how Home
/// reads the account's apps) not being told of a kept add until
/// something is read again or lands: its row would not read "Open".
#[test]
fn an_open_list_of_the_accounts_apps_and_an_open_page_are_told_of_a_kept_add_at_once() {
    begin("alice");
    let list = Prepared::new("{ user myApps { account } }");
    let page = Prepared::new(r#"query($a: String!) { user app(account: $a) { mine } }"#);
    let (l, p) = (
        open(7, list.request("{}")),
        open(8, page.request(r#"{"a":"chat"}"#)),
    );
    serve_with(&node);
    assert_eq!(
        list.read(&items(l).pop().expect("the apps").answer)["data"]["myApps"],
        serde_json::json!([])
    );
    assert_eq!(
        page.read(&items(p).pop().expect("the page").answer)["data"]["app"]["mine"],
        serde_json::json!(false)
    );
    press(20, "add", "chat").unwrap();
    assert!(files().submitted.is_empty());
    assert_eq!(
        list.read(&items(l).pop().expect("told at once").answer)["data"]["myApps"],
        serde_json::json!([{ "account": "chat" }])
    );
    assert_eq!(
        page.read(&items(p).pop().expect("told at once").answer)["data"]["app"]["mine"],
        serde_json::json!(true)
    );
    // Taken back before it rode: both are told again, and still nothing was sent.
    press(21, "remove", "chat").unwrap();
    assert_eq!(
        list.read(&items(l).pop().expect("told at once").answer)["data"]["myApps"],
        serde_json::json!([])
    );
    assert_eq!(
        page.read(&items(p).pop().expect("told at once").answer)["data"]["app"]["mine"],
        serde_json::json!(false)
    );
    assert!(live_host::files().submitted.is_empty());
}

/// The fault: a kept add that never reaches the chain, or reaches it
/// twice (the chain refuses the second, and with it the transaction that
/// carried it).
#[test]
fn a_kept_add_rides_the_accounts_next_transaction_of_the_stores_own_once() {
    begin("alice");
    press(20, "add", "chat").unwrap();
    press(21, "add", "notes").unwrap();
    // The next transaction the account makes in the store: an add with a need. The kept adds go first.
    assert!(press(22, "add", "album").is_ok());
    assert_eq!(
        files().submitted,
        vec![strings(&[
            "add:chat",
            "add:notes",
            "add:album",
            "ipfs.grant"
        ])]
    );
    // They rode and landed: nothing is kept, and the next transaction carries none.
    on_chain("alice", "chat");
    on_chain("alice", "notes");
    assert!(press(23, "remove", "album").is_ok());
    assert_eq!(
        files().submitted[1],
        strings(&["remove:album", "ipfs.revoke"])
    );
    // Removing one of them now is a transaction like any removal: its add is on the chain.
    assert!(press(24, "remove", "chat").is_ok());
    assert_eq!(
        files().submitted[2],
        strings(&["remove:chat", "ipfs.revoke"])
    );

    // A REVIEW is a transaction of the store's own too (and is taken only from an account that has the app).
    begin("alice");
    press(30, "add", "chat").unwrap();
    call(
        31,
        "review",
        psio::to_pssz(&("chat".to_string(), 5u8, "Good".to_string())),
    );
    serve_with(&node);
    assert_eq!(said(31), Ok("Your review is posted".to_string()));
    assert_eq!(files().submitted, vec![strings(&["add:chat", "review"])]);

    // A transaction that FAILED carried nothing: the add is still kept, and rides the next.
    begin("alice");
    press(40, "add", "chat").unwrap();
    files_set(|f| f.refuses = Some("chain: out of fuel".to_string()));
    assert!(press(41, "add", "album").is_err());
    assert_eq!(my_apps(42), apps(&["chat"]));
    assert!(press(43, "add", "album").is_ok());
    assert_eq!(
        files().submitted,
        vec![strings(&["add:chat", "add:album", "ipfs.grant"])]
    );

    // An add that landed some other way (another device) is not carried: the chain is asked first, by key.
    begin("alice");
    press(50, "add", "chat").unwrap();
    on_chain("alice", "chat");
    assert!(press(51, "add", "album").is_ok());
    assert_eq!(
        files().submitted,
        vec![strings(&["add:album", "ipfs.grant"])]
    );
}

/// The fault: taking back an add that never reached the chain sending a
/// transaction (a `remove` the chain refuses, or an add and a remove).
#[test]
fn removing_an_app_whose_add_never_rode_sends_nothing() {
    begin("alice");
    press(20, "add", "chat").unwrap();
    assert_eq!(
        press(21, "remove", "chat"),
        Ok("Removed from @alice's apps.".to_string())
    );
    let files = files();
    assert!(files.submitted.is_empty() && files.open.is_empty() && files.asked.is_empty());
    assert!(my_apps(22).is_empty());
    assert!(!mine(23, "chat"));
    // And it is gone for good: the next transaction carries no add of it.
    assert!(press(24, "add", "album").is_ok());
    assert_eq!(
        live_host::files().submitted,
        vec![strings(&["add:album", "ipfs.grant"])]
    );
}

/// The fault: one account's kept add shown as another's, or sent in
/// another account's transaction. A person and an account the person
/// acts as are two accounts here: the plugin is told the account in use.
#[test]
fn a_kept_add_is_the_accounts_it_was_made_as_and_rides_only_that_accounts_transactions() {
    begin("alice");
    press(20, "add", "notes").unwrap();
    // alice acts as llc: this client's plugin is told llc.
    login("llc");
    assert_eq!(
        press(21, "add", "chat"),
        Ok("Added to @llc's apps.".to_string())
    );
    assert_eq!(
        my_apps(22),
        apps(&["chat"]),
        "llc's apps: not alice's notes"
    );
    assert!(mine(23, "chat") && !mine(24, "notes"));
    // A transaction made as llc carries llc's kept add, and not alice's.
    assert!(press(25, "add", "album").is_ok());
    assert_eq!(
        files().submitted,
        vec![strings(&["add:chat", "add:album", "ipfs.grant"])]
    );
    on_chain("llc", "chat");
    // llc adds another, which stays kept while alice is herself again.
    press(26, "add", "app1").unwrap();
    login("alice");
    assert_eq!(my_apps(27), apps(&["notes"]), "alice's apps: not llc's");
    assert!(!mine(28, "chat") && !mine(29, "app1"));
    // alice's own next transaction carries her own kept add, and not llc's.
    assert!(press(30, "add", "album").is_ok());
    assert_eq!(
        files().submitted[1],
        strings(&["add:notes", "add:album", "ipfs.grant"])
    );
    // Files' plugin asking as alice is told of alice's adds only.
    let told = |body: Vec<u8>| psio::from_pssz::<bool>(&body).unwrap();
    assert!(!told(
        files_asks(31, "app1", "added", psio::to_pssz(&("app1".to_string(),))).unwrap()
    ));
    login("llc");
    assert!(told(
        files_asks(32, "app1", "added", psio::to_pssz(&("app1".to_string(),))).unwrap()
    ));
    // BOTH HALVES OF THE LIST ARE THE ACCOUNT'S: its adds on the chain (chat landed above; album lands now)
    // and its kept add, and NONE of alice's (zed, and notes, which rode her own transaction above).
    on_chain("llc", "album");
    on_chain("alice", "zed");
    on_chain("alice", "album");
    on_chain("alice", "notes");
    assert_eq!(my_apps(33), apps(&["chat", "album", "app1"]));
    assert!(mine(34, "chat") && mine(35, "album") && mine(36, "app1"));
    assert!(!mine(37, "zed") && !mine(38, "notes"));
    // And alice, herself again, is answered hers.
    login("alice");
    assert_eq!(my_apps(39), apps(&["zed", "album", "notes"]));
    assert!(mine(40, "zed") && mine(43, "notes") && !mine(41, "chat") && !mine(42, "app1"));
}

/// The fault: Files giving an app its place on an app's own word, or a
/// kept add riding twice, or riding a transaction of nobody's asking.
#[test]
fn the_files_plugin_is_told_whether_an_app_is_added_and_asks_the_kept_adds_into_a_transaction() {
    begin("alice");
    let told = |body: Vec<u8>| psio::from_pssz::<bool>(&body).unwrap();
    let count = |body: Vec<u8>| psio::from_pssz::<u32>(&body).unwrap();
    let app = |name: &str| psio::to_pssz(&(name.to_string(),));
    assert!(!told(files_asks(20, "chat", "added", app("chat")).unwrap()));
    press(21, "add", "chat").unwrap();
    // Kept on the device: added, with no read of the chain.
    assert!(told(files_asks(22, "chat", "added", app("chat")).unwrap()));
    assert!(take("query").is_empty());
    // On the chain and not kept here (added on another device): added, by one keyed read.
    on_chain("alice", "notes");
    assert!(told(
        files_asks(23, "notes", "added", app("notes")).unwrap()
    ));
    assert!(!told(
        files_asks(24, "album", "added", app("album")).unwrap()
    ));

    // ONLY THE FILES PLUGIN IS TOLD, AND ONLY IT ASKS A KEPT ADD INTO A TRANSACTION: not the app itself, not a
    // page, not the store's own view.
    let mut request = 30;
    for (from, origin) in [
        ("chat", "chat"),
        ("chat/view", "chat"),
        ("appstore/view", "appstore"),
        ("evil", "evil"),
    ] {
        for (method, body) in [
            ("added", app("chat")),
            ("pending_into", psio::to_pssz(&(77u64,))),
        ] {
            request += 1;
            call_from(request, from, origin, method, body);
            serve_with(&node);
            assert_eq!(
                said(request),
                Err(
                    "whether an account added an app is told to the Files app's own plugin"
                        .to_string()
                ),
                "{from} {method}"
            );
        }
    }
    assert!(files().joined.is_empty());

    // The app's first write into its own transaction 77: Files asks the store in, and the kept add is added
    // to it with the store's word (`once`).
    assert_eq!(
        count(files_asks(50, "chat", "pending_into", psio::to_pssz(&(77u64,))).unwrap()),
        1
    );
    assert_eq!(files().joined, vec![(77, 1, "add:chat".to_string())]);
    assert!(
        files().submitted.is_empty(),
        "the store submits nothing: the transaction is the app's"
    );
    // Asked again at once (another write): it does not ride twice.
    assert_eq!(
        count(files_asks(51, "chat", "pending_into", psio::to_pssz(&(78u64,))).unwrap()),
        0
    );
    assert_eq!(files().joined.len(), 1);
    // It is still the account's app until the chain says it landed.
    assert_eq!(my_apps(52), apps(&["chat", "notes"]));
    // More than a minute later and the chain does not have it (that transaction failed): it rides again.
    let then = psibase_client_plugin::now_ms();
    broker::set_now(then + 61_000);
    assert_eq!(
        count(files_asks(53, "chat", "pending_into", psio::to_pssz(&(79u64,))).unwrap()),
        1
    );
    assert_eq!(files().joined[1], (79, 1, "add:chat".to_string()));
    // It landed: asked again later, nothing rides and nothing is kept; the chain is what says it is added.
    on_chain("alice", "chat");
    broker::set_now(then + 200_000);
    assert_eq!(
        count(files_asks(54, "chat", "pending_into", psio::to_pssz(&(80u64,))).unwrap()),
        0
    );
    assert_eq!(files().joined.len(), 2);
    assert!(told(files_asks(55, "chat", "added", app("chat")).unwrap()));
}

/// The fault: an app everybody has, which an account took out, being
/// "kept" (its add un-hides it on the chain and nothing else says so), or
/// more adds kept than the row may hold.
#[test]
fn what_is_never_kept_a_pre_added_app_an_app_with_no_listing_and_the_seventeenth() {
    begin("alice");
    assert_eq!(
        press(20, "add", "tokens"),
        Ok("Added to @alice's apps.".to_string())
    );
    assert_eq!(files().submitted, vec![strings(&["add:tokens"])]);
    assert!(files().asked.is_empty(), "no stated need: no grant");
    // No listing: the chain decides (it is a pre-added app with none, or not in the store).
    assert!(press(21, "add", "profiles").is_ok());
    assert_eq!(files().submitted[1], strings(&["add:profiles"]));
    assert!(my_apps(22).is_empty(), "neither is kept");

    begin("alice");
    for i in 1..=16 {
        press(30 + i, "add", &format!("app{i}")).unwrap();
    }
    assert!(files().submitted.is_empty());
    // The seventeenth is sent now, with the sixteen.
    assert!(press(60, "add", "app17").is_ok());
    let sent = files().submitted;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].len(), 17);
    assert_eq!(sent[0].last(), Some(&"add:app17".to_string()));
    assert!(
        sent[0].contains(&"add:app1".to_string()) && sent[0].contains(&"add:app16".to_string())
    );
}

#[test]
fn adding_an_app_with_a_stated_need_is_the_stores_add_and_the_file_stores_grant_in_one_transaction()
{
    begin("alice");
    files_set(|f| f.grant = Ok(3 << 20));
    assert_eq!(
        press(20, "add", "album"),
        Ok("Added to @alice's apps. Album may keep up to 3.0 MB in @alice's files.".to_string())
    );
    let files = files();
    // Files' plugin was handed the transaction and what the listing states.
    assert_eq!(files.asked.len(), 1);
    let (method, tx, app, min) = files.asked[0].clone();
    assert_eq!(
        (method.as_str(), app.as_str(), min),
        ("app_grant_into", "album", 3 << 20)
    );
    assert!(tx != 0);
    // ONE transaction, submitted once, by this plugin: its own add, then the file store's grant.
    assert_eq!(files.submitted, vec![strings(&["add:album", "ipfs.grant"])]);
    assert!(files.open.is_empty() && files.dropped == 0);
    assert!(take("submit").is_empty(), "nothing is sent apart from it");
    // The sentence is of what FILES answered, not of what the listing said: Files decides the number.
    begin("alice");
    files_set(|f| f.grant = Ok(5 << 20));
    assert_eq!(
        press(21, "add", "album"),
        Ok("Added to @alice's apps. Album may keep up to 5.0 MB in @alice's files.".to_string())
    );
}

#[test]
fn while_files_question_stands_the_add_ends_needs_user_and_nothing_is_sent() {
    begin("alice");
    press(19, "add", "chat").unwrap();
    let waits = "needs-user: ipfs add-album: Album would keep up to 3.0 MB in your files. Files asks you before it is added.";
    files_set(|f| f.grant = Err(waits.to_string()));
    let said = press(20, "add", "album").unwrap_err();
    // Passed on AS IT IS: the kind, the app that asks and the request's id are how a host and a caller know.
    assert_eq!(said, waits);
    assert_eq!(kind_of(&said), kind::NEEDS_USER);
    assert_eq!(Error::new(said).needed(), Some(("ipfs", "add-album")));
    let files = files();
    assert!(
        files.submitted.is_empty(),
        "nothing is sent while the person has not answered"
    );
    assert!(files.open.is_empty(), "and nothing is left open");
    assert_eq!(files.dropped, 1);
    // The kept add that would have ridden is still kept.
    assert_eq!(my_apps(21), apps(&["chat"]));
    // The person said yes; the call is delivered again (or the caller calls again): added, whole.
    files_set(|f| f.grant = Ok(3 << 20));
    assert!(press(22, "add", "album").is_ok());
    assert_eq!(
        live_host::files().submitted,
        vec![strings(&["add:chat", "add:album", "ipfs.grant"])]
    );
}

#[test]
fn a_no_ends_the_add_declined_and_the_app_is_not_added() {
    begin("alice");
    let no = "declined: You did not let Album keep files for you, so it was not added.";
    files_set(|f| f.grant = Err(no.to_string()));
    let said = press(20, "add", "album").unwrap_err();
    assert_eq!(said, no);
    assert_eq!(kind_of(&said), kind::DECLINED);
    let files = files();
    assert!(files.submitted.is_empty() && files.open.is_empty());
    assert_eq!(
        files.dropped, 1,
        "the store's own add is not sent without the grant"
    );
    assert!(my_apps(21).is_empty(), "and it is not kept instead");
}

#[test]
fn an_app_that_does_not_fit_is_not_added_and_why_is_the_plugins_own_sentence() {
    begin("alice");
    // Files refuses a listing that states more than any app may be given: its words, passed on.
    let too_much = "Hog asks for 1024 TB of your files. That is more than any app may be given (1.0 TB), so it was not added.";
    files_set(|f| f.grant = Err(too_much.to_string()));
    let said = press(20, "add", "hog").unwrap_err();
    assert_eq!(said, too_much);
    assert_eq!(
        kind_of(&said),
        kind::PLUGIN,
        "none of the kinds: the sentence is all there is"
    );
    assert_eq!(
        files().asked[0].3,
        1 << 50,
        "the number is passed on as stated, never cut to fit"
    );
    assert!(files().submitted.is_empty() && files().open.is_empty());

    // A listing whose statement cannot be read: refused before anything is kept, opened or asked of Files.
    begin("alice");
    let said = press(21, "add", "odd").unwrap_err();
    assert_eq!(
        said,
        "Odd cannot be added: its listing does not say how much of your files it needs in a way the store can read (its \"minQuota\" is not a whole number of bytes)."
    );
    assert_eq!(kind_of(&said), kind::PLUGIN);
    let files = files();
    assert!(
        files.asked.is_empty()
            && files.submitted.is_empty()
            && files.open.is_empty()
            && files.dropped == 0
    );
    assert!(my_apps(22).is_empty());
}

#[test]
fn removing_an_app_that_is_on_the_chain_is_the_stores_remove_and_the_file_stores_revoke() {
    begin("alice");
    assert_eq!(
        press(20, "remove", "chat"),
        Ok("Removed from @alice's apps. Its files stay in @alice's files until they are deleted in Files.".to_string())
    );
    let files = files();
    assert_eq!(files.asked.len(), 1);
    assert_eq!(
        (files.asked[0].0.as_str(), files.asked[0].2.as_str()),
        ("app_revoke_into", "chat")
    );
    assert_eq!(
        files.submitted,
        vec![strings(&["remove:chat", "ipfs.revoke"])]
    );
    assert!(take("query").is_empty(), "a removal reads no listing");
    // With no grant to end, Files adds nothing and the app is removed all the same.
    begin("alice");
    files_set(|f| f.revoke = Ok(false));
    assert!(press(21, "remove", "chat").is_ok());
    assert_eq!(
        live_host::files().submitted,
        vec![strings(&["remove:chat"])]
    );
    // Files' plugin fails: nothing is removed.
    begin("alice");
    files_set(|f| f.revoke = Err("the file store did not say what that app may keep".to_string()));
    assert!(press(22, "remove", "chat").is_err());
    assert!(live_host::files().submitted.is_empty() && live_host::files().dropped == 1);
}

#[test]
fn the_chains_refusal_of_the_one_transaction_is_what_the_person_is_told() {
    begin("alice");
    files_set(|f| f.refuses = Some("chain: you have that app already".to_string()));
    let said = press(20, "add", "album").unwrap_err();
    assert_eq!(said, "chain: you have that app already");
    assert!(files().submitted.is_empty());
}

/// The fault: a page that is not the store's own making a kept add (or a
/// transaction) for the account, or anything kept for nobody.
#[test]
fn only_the_stores_own_view_adds_or_removes_and_nobody_who_is_not_signed_in() {
    begin("alice");
    // A page of another app, another app's plugin, the Files plugin itself.
    let mut request = 30;
    for (from, origin) in [
        ("evil/view", "evil"),
        ("evil", "evil"),
        ("ipfs", "appstore"),
        ("appstore/view", "evil"),
    ] {
        for method in ["add", "remove"] {
            request += 1;
            call_from(
                request,
                from,
                origin,
                method,
                psio::to_pssz(&("chat".to_string(),)),
            );
            serve_with(&node);
            assert_eq!(
                said(request),
                Err("this is for the app store's own view".to_string()),
                "{from} {origin} {method}"
            );
        }
    }
    let files = files();
    assert!(files.asked.is_empty() && files.submitted.is_empty() && files.open.is_empty());
    assert!(take("query").is_empty());
    assert!(my_apps(50).is_empty(), "nothing was kept by any of them");
    // A visitor.
    begin("");
    let said = press(51, "add", "chat").unwrap_err();
    assert_eq!(kind_of(&said), kind::NOT_SIGNED_IN);
    assert!(live_host::files().asked.is_empty());
}

#[test]
fn the_listing_page_says_what_an_app_may_keep_and_whether_it_can_be_added() {
    // No stated need: nothing is asked at Add, so nothing is said of a question.
    assert_eq!(
        storage_says("Chat", 0, ""),
        (
            "Chat may keep up to 256 KB in your files once you use it.".to_string(),
            true
        )
    );
    // A stated need, of any size: a grant at Add, and the question.
    assert_eq!(
        storage_says("Small", 1000, ""),
        (
            "Small needs up to 256 KB of your files to work. You are asked before it is added."
                .to_string(),
            true
        )
    );
    assert_eq!(
        storage_says("Album", 3 << 20, ""),
        (
            "Album needs up to 3.0 MB of your files to work. You are asked before it is added."
                .to_string(),
            true
        )
    );
    // The most any app may be given is still a grant; one byte more is not.
    assert!(storage_says("Hog", 1 << 40, "").1);
    assert_eq!(
        storage_says("Hog", (1 << 40) + (1 << 39), ""),
        ("Hog asks for 1.5 TB of your files. That is more than any app may be given (1.0 TB), so it cannot be added.".to_string(), false)
    );
    assert!(!storage_says("Hog", (1 << 40) + 1, "").1);
    let (says, fits) = storage_says("Odd", 0, "its profile.json cannot be read");
    assert!(
        !fits
            && says.starts_with("Odd cannot be added: ")
            && says.contains("its profile.json cannot be read"),
        "{says}"
    );
}

#[test]
fn what_a_listing_states_is_a_whole_number_of_bytes_or_a_fault_never_nothing() {
    use appstore::min_quota_of;
    // Absent: nothing stated.
    assert_eq!(min_quota_of(r#"{"name":"A","category":"tools"}"#), Ok(0));
    assert_eq!(min_quota_of(r#"{"minQuota":null}"#), Ok(0));
    assert_eq!(min_quota_of(r#"{"minQuota":0}"#), Ok(0));
    assert_eq!(min_quota_of(r#"{"minQuota":3145728}"#), Ok(3_145_728));
    // Any number comes through: whether it can be granted is the file store's to say.
    assert_eq!(
        min_quota_of(r#"{"minQuota":18446744073709551615}"#),
        Ok(u64::MAX)
    );
    // Not a whole number of bytes: a fault, in words, never read as "nothing stated".
    for bad in [
        r#"{"minQuota":-1}"#,
        r#"{"minQuota":1.5}"#,
        r#"{"minQuota":"3 MB"}"#,
        r#"{"minQuota":"262144"}"#,
        r#"{"minQuota":true}"#,
        r#"{"minQuota":[262144]}"#,
        r#"{"minQuota":18446744073709551616}"#,
    ] {
        assert_eq!(
            min_quota_of(bad),
            Err("its \"minQuota\" is not a whole number of bytes"),
            "{bad}"
        );
    }
    assert_eq!(
        min_quota_of("not json"),
        Err("its profile.json cannot be read")
    );
}
