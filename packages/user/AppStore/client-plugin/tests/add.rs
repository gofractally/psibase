//! Adding an app gives it its place in the person's files, in the same
//! transaction, and removing it ends that (gofractally/psibase#2624),
//! with a host, a node and the Files app's plugin that are played here.
//!
//! What is held: the add is the store's `add` and the file store's
//! `grant` in ONE transaction that only this plugin submits, or nothing
//! at all; the number granted is never this plugin's (it passes on what
//! the listing states and says what Files answered); and the four ways
//! an add ends are told apart by what a caller is answered: added,
//! waiting for the person (`needs-user`), declined (`declined`), cannot
//! be added (the plugin's own sentence).

mod live_host;

use appstore_client_plugin::storage_says;
use live_host::*;
use psibase_client_plugin::{kind, Error};

fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains(r#"app(account: "chat")"#) {
        stated("Chat", 0, "")
    } else if query.contains(r#"app(account: "album")"#) {
        stated("Album", 3 << 20, "")
    } else if query.contains(r#"app(account: "hog")"#) {
        stated("Hog", 1 << 50, "")
    } else if query.contains(r#"app(account: "odd")"#) {
        stated(
            "Odd",
            0,
            "its \\\"minQuota\\\" is not a whole number of bytes",
        )
    } else if query.contains("app(account") {
        // Not in the store (a pre-added app may have no listing).
        r#""app":null"#.to_string()
    } else {
        return Err(format!("the node was asked {query}"));
    })
}

/// The person presses Add (or Remove) for `app` in the store's own view; what they are answered.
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

#[test]
fn adding_an_app_is_the_stores_add_and_the_file_stores_grant_in_one_transaction() {
    start("alice");
    assert_eq!(
        press(20, "add", "chat"),
        Ok("Added to your dock. Chat may keep up to 256 KB in your files.".to_string())
    );
    let files = files();
    // Files' plugin was handed the transaction and what the listing states: nothing, so no number at all.
    assert_eq!(files.asked.len(), 1);
    let (method, tx, app, min) = files.asked[0].clone();
    assert_eq!(
        (method.as_str(), app.as_str(), min),
        ("app_grant_into", "chat", 0)
    );
    assert!(tx != 0);
    // ONE transaction, submitted once, by this plugin: its own add, then the file store's grant.
    assert_eq!(
        files.submitted,
        vec![vec!["add".to_string(), "ipfs.grant".to_string()]]
    );
    assert!(files.open.is_empty() && files.dropped == 0);
    assert!(take("submit").is_empty(), "nothing is sent apart from it");
}

#[test]
fn what_the_listing_states_is_passed_on_and_what_files_granted_is_what_is_said() {
    start("alice");
    files_set(|f| f.grant = Ok(3 << 20));
    assert_eq!(
        press(20, "add", "album"),
        Ok("Added to your dock. Album may keep up to 3.0 MB in your files.".to_string())
    );
    assert_eq!(files().asked[0].3, 3 << 20);
    // The sentence is of what FILES answered, not of what the listing said: Files decides the number.
    start("alice");
    files_set(|f| f.grant = Ok(500_000));
    assert_eq!(
        press(21, "add", "chat"),
        Ok("Added to your dock. Chat may keep up to 488 KB in your files.".to_string())
    );
    // An app with no listing (a pre-added one taken back) states nothing.
    start("alice");
    assert!(press(22, "add", "profiles")
        .unwrap()
        .starts_with("Added to your dock. Profile may keep"));
    assert_eq!(files().asked[0].3, 0);
}

#[test]
fn while_files_question_stands_the_add_ends_needs_user_and_nothing_is_sent() {
    start("alice");
    let waits = "needs-user: ipfs add-chat: Chat would keep up to 256 KB in your files. Files asks you before it is added.";
    files_set(|f| f.grant = Err(waits.to_string()));
    let said = press(20, "add", "chat").unwrap_err();
    // Passed on AS IT IS: the kind, the app that asks and the request's id are how a host and a caller know.
    assert_eq!(said, waits);
    assert_eq!(kind_of(&said), kind::NEEDS_USER);
    assert_eq!(Error::new(said).needed(), Some(("ipfs", "add-chat")));
    let files = files();
    assert!(
        files.submitted.is_empty(),
        "nothing is sent while the person has not answered"
    );
    assert!(files.open.is_empty(), "and nothing is left open");
    assert_eq!(files.dropped, 1);
    // The person said yes; the call is delivered again (or the caller calls again): added, whole.
    files_set(|f| f.grant = Ok(262_144));
    assert!(press(21, "add", "chat").is_ok());
    assert_eq!(
        live_host::files().submitted,
        vec![vec!["add".to_string(), "ipfs.grant".to_string()]]
    );
}

#[test]
fn a_no_ends_the_add_declined_and_the_app_is_not_added() {
    start("alice");
    let no = "declined: You did not let Chat keep files for you, so it was not added.";
    files_set(|f| f.grant = Err(no.to_string()));
    let said = press(20, "add", "chat").unwrap_err();
    assert_eq!(said, no);
    assert_eq!(kind_of(&said), kind::DECLINED);
    let files = files();
    assert!(files.submitted.is_empty() && files.open.is_empty());
    assert_eq!(
        files.dropped, 1,
        "the store's own add is not sent without the grant"
    );
}

#[test]
fn an_app_that_does_not_fit_is_not_added_and_why_is_the_plugins_own_sentence() {
    start("alice");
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

    // A listing whose statement cannot be read: refused before anything is opened or asked of Files.
    start("alice");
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
}

#[test]
fn removing_an_app_is_the_stores_remove_and_the_file_stores_revoke_in_one_transaction() {
    start("alice");
    assert_eq!(
        press(20, "remove", "chat"),
        Ok(
            "Removed from your dock. Its files stay in your files until you delete them in Files."
                .to_string()
        )
    );
    let files = files();
    assert_eq!(files.asked.len(), 1);
    assert_eq!(
        (files.asked[0].0.as_str(), files.asked[0].2.as_str()),
        ("app_revoke_into", "chat")
    );
    assert_eq!(
        files.submitted,
        vec![vec!["remove".to_string(), "ipfs.revoke".to_string()]]
    );
    assert!(take("query").is_empty(), "a removal reads no listing");
    // With no grant to end, Files adds nothing and the app is removed all the same.
    start("alice");
    files_set(|f| f.revoke = Ok(false));
    assert!(press(21, "remove", "chat").is_ok());
    assert_eq!(
        live_host::files().submitted,
        vec![vec!["remove".to_string()]]
    );
    // Files' plugin fails: nothing is removed.
    start("alice");
    files_set(|f| f.revoke = Err("the file store did not say what that app may keep".to_string()));
    assert!(press(22, "remove", "chat").is_err());
    assert!(live_host::files().submitted.is_empty() && live_host::files().dropped == 1);
}

#[test]
fn the_chains_refusal_of_the_one_transaction_is_what_the_person_is_told() {
    start("alice");
    files_set(|f| f.refuses = Some("chain: you have that app already".to_string()));
    let said = press(20, "add", "chat").unwrap_err();
    assert_eq!(said, "chain: you have that app already");
    assert!(files().submitted.is_empty());
}

#[test]
fn only_the_stores_own_view_adds_or_removes_and_nobody_who_is_not_signed_in() {
    start("alice");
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
    // A visitor.
    start("");
    let said = press(51, "add", "chat").unwrap_err();
    assert_eq!(kind_of(&said), kind::NOT_SIGNED_IN);
    assert!(live_host::files().asked.is_empty());
}

#[test]
fn the_listing_page_says_what_an_app_may_keep_and_whether_it_can_be_added() {
    assert_eq!(
        storage_says("Chat", 0, ""),
        (
            "Chat may keep up to 256 KB in your files. You are asked before it is added."
                .to_string(),
            true
        )
    );
    // Stating less than every app is given changes nothing.
    assert_eq!(storage_says("Chat", 1000, ""), storage_says("Chat", 0, ""));
    assert_eq!(
        storage_says("Chat", 262_144, ""),
        storage_says("Chat", 0, "")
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
