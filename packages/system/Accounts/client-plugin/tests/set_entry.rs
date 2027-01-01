//! `set_entry` of accounts' client plugin, the front of setcode: an
//! account's pages (the chain's `setcode::setEntry`, the pages' kind) are
//! published by another app's own plugin, on the person's word, asked in
//! accounts' own view. The request is of that app, that account and that
//! folder; taking pages down is asked every time; and the trust to publish
//! is no trust to replace the program, nor the other way round. No node and
//! no broker: a host is played here (tests/common).
//!
//! One thing is held by each test, so that a fault shows at its own line.

mod common;

use accounts_client_plugin::{api, SITE_KIND};
use common::*;
use psibase::services::setcode::action_structs::setEntry;
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{account, method};
use serde_json::json;

/// An account whose name does not fit its number (gofractally/psibase#2718):
/// the text of its number is `#` and 13 characters, never the name.
const HASHED: &str = "tkbznonku";

/// The text of an account's number.
fn written(name: &str) -> String {
    psibase::AccountNumber::from_exact(name)
        .unwrap()
        .to_string()
}

/// The plugin of `app` asks to publish `account`'s pages from the folder of
/// `hash`, and the person is asked: the request's id.
fn asked(host: &mut Host, app: &str, account: &str, hash: &[u8]) -> String {
    needed(&host.app_publishes(app, account, hash).unwrap_err())
}

/// The person always trusts `app` to publish the pages of `account`.
fn trust_pages(host: &mut Host, app: &str, account: &str) {
    let id = asked(host, app, account, &FOLDER);
    host.answer(&id, true, true).unwrap();
    host.presented.clear();
    host.dismissed.clear();
}

/// The person always trusts `app` to replace the program of `account`.
fn trust_program(host: &mut Host, app: &str, account: &str) {
    let id = needed(&host.app_sets(app, account, MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    host.presented.clear();
    host.dismissed.clear();
}

fn distrust_entry(host: &mut Host, account: &str, app: &str) -> Result<Vec<u8>, String> {
    host.view(
        "distrust_entry",
        psio::to_pssz(&(account.to_string(), app.to_string(), SITE_KIND)),
    )
}

/// A request about pages as the view is shown it, without its time.
const SHOWN: &str = "{ pageRequests { id app account question note always folderId } }";

// ------------------------------------------------------------------ who

#[test]
fn only_the_signed_in_account_has_its_own_pages_published() {
    let mut host = Host::start();
    // Not even where the app is always trusted for alice.
    trust_pages(&mut host, "files", "alice");
    assert_eq!(
        host.app_publishes("files", "bob", &FOLDER),
        Err("refused: You are signed in as alice. Only bob can publish its own pages: sign in as bob first.".to_string())
    );
}

#[test]
fn an_account_whose_name_is_hashed_is_the_signed_in_account_by_the_text_of_its_number_too() {
    let mut host = Host::default();
    host.sign_in(HASHED);
    let failure = host
        .app_publishes("files", &written(HASHED), &FOLDER)
        .unwrap_err();
    // Asked about, by the name signed in with.
    assert!(
        failure
            .ends_with(": Accounts needs your OK: Allow files to publish the pages of tkbznonku?"),
        "{failure}"
    );
}

#[test]
fn a_request_is_of_the_account_whichever_text_names_it() {
    let mut host = Host::default();
    host.sign_in(HASHED);
    let id = asked(&mut host, "files", &written(HASHED), &FOLDER);
    assert_eq!(asked(&mut host, "files", HASHED, &FOLDER), id);
}

#[test]
fn accounts_own_view_publishes_no_pages() {
    let mut host = Host::start();
    for tx in [None, Some(7)] {
        host.asker_opened = tx;
        assert_eq!(
            host.view("set_entry", set_entry("alice", SITE_KIND, &FOLDER)),
            Err("refused: Pages are published from the app that holds them.".to_string()),
            "{tx:?}"
        );
    }
}

#[test]
fn nobody_but_an_apps_own_plugin_on_its_own_page_has_pages_published() {
    let mut host = Host::start();
    // Trusted first, so that only WHO ASKS stands between a call and the action.
    trust_pages(&mut host, "files", "alice");
    for (origin, from, tx) in [
        // another app's view, with or without a transaction open above it
        ("files", "files/view", Some(7)),
        ("files", "files/view", None),
        // the trusted app's plugin on a page of another app; on accounts' own page
        ("shop", "files", Some(7)),
        ("accounts", "files", Some(7)),
        // accounts' own plugin, on another app's page and on its own
        ("files", "accounts", Some(7)),
        ("accounts", "accounts", Some(7)),
        // accounts' own view on a request another app's view started
        ("files", VIEW, None),
        // the host
        ("files", HOST, Some(7)),
    ] {
        host.asker_opened = tx;
        assert_eq!(
            host.call_on(
                origin,
                from,
                "set_entry",
                set_entry("alice", SITE_KIND, &FOLDER)
            ),
            Err("refused: An account's pages are published by an app's own plugin while you are on that app's page.".to_string()),
            "{origin} {from}"
        );
    }
}

#[test]
fn another_apps_plugin_has_pages_published_only_in_a_transaction_it_opened() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    host.asker_opened = None;
    assert_eq!(
        host.call_on(
            "files",
            "files",
            "set_entry",
            set_entry("alice", SITE_KIND, &FOLDER)
        ),
        Err("refused: Another app has an account's pages published in a transaction its own plugin opened.".to_string())
    );
}

// ----------------------------------------------------------------- what

#[test]
fn an_entry_of_another_kind_than_the_pages_is_refused_in_words() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    for kind in [0u8, 2, 255] {
        assert_eq!(
            host.call_on(
                "files",
                "files",
                "set_entry",
                set_entry("alice", kind, &FOLDER)
            ),
            Err(format!(
                "refused: Only an account's pages are published this way: an entry of kind {kind} is not."
            ))
        );
    }
}

#[test]
fn a_hash_that_is_not_32_bytes_is_refused_and_none_is_cut_or_filled_up() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    // (36 bytes: a folder's id in its binary form is not its hash.)
    for length in [0usize, 31, 33, 36] {
        assert_eq!(
            host.app_publishes("files", "alice", &vec![0x11; length]),
            Err(format!(
                "refused: A folder's hash is 32 bytes: {length} were given."
            ))
        );
    }
}

#[test]
fn the_action_is_setcodes_set_entry_of_the_account_the_pages_kind_and_the_hash() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    host.app_publishes("files", "alice", &OTHER_FOLDER).unwrap();
    let (_, actions, _) = &host.allowed[0];
    // The bytes read back as the chain's own struct.
    let read: setEntry = psio::from_pssz(&actions[0].data).unwrap();
    assert_eq!(
        (
            actions.len(),
            actions[0].service,
            actions[0].method,
            read.account.to_string(),
            read.kind,
            read.hash
        ),
        (
            1,
            Some(account!("setcode")),
            method!("setEntry"),
            "alice".to_string(),
            psibase::SITE_KIND,
            OTHER_FOLDER.into()
        )
    );
}

// ------------------------------------------------------- the person is asked

#[test]
fn an_app_that_is_not_trusted_is_asked_about_in_accounts_own_words() {
    let mut host = Host::start();
    let failure = host.app_publishes("files", "alice", &FOLDER).unwrap_err();
    let id = needed(&failure);
    assert_eq!(
        failure,
        format!("needs-user: accounts {id}: Accounts needs your OK: Allow files to publish the pages of alice?")
    );
}

#[test]
fn a_request_is_presented_and_nothing_is_added_before_the_person_decides() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    assert_eq!(
        (
            host.presented.clone(),
            host.allowed.len(),
            host.submitted.len()
        ),
        (vec![("request".to_string(), id)], 0, 0)
    );
}

#[test]
fn the_request_shows_the_app_the_account_the_question_and_the_folder() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    assert_eq!(
        host.now(SHOWN),
        json!({"data": {"pageRequests": [{
            "id": id,
            "app": "files",
            "account": "alice",
            "question": "Allow files to publish the pages of alice?",
            "note": "Everyone who opens alice gets these pages.",
            "always": "Always trust files to publish the pages of alice",
            "folderId": psibase::files_format::Cid::node(FOLDER).to_string(),
        }]}})
    );
}

/// THE FAULT THIS HOLDS OFF: a "Folder id" that is not the id the Files
/// app shows for the folder (another codec, another form of the hash): the
/// person would compare the request with a folder and find no such folder.
#[test]
fn the_folder_id_shown_is_the_id_the_file_store_gives_that_folder() {
    use psibase::files_format::{folder_id, Cid, Entry, FILE};
    // A folder of one page, by the Files app's own rule.
    let page = b"<!doctype html><title>alice</title>";
    let entries = [Entry::of_link(
        "index.html",
        Cid::of_chunk(page),
        page.len() as u64,
        FILE,
    )];
    let (id, _) = folder_id(&entries);
    let mut host = Host::start();
    asked(&mut host, "files", "alice", &id.digest);
    assert_eq!(host.page_requests()[0]["folderId"], id.to_string().as_str());
}

#[test]
fn asking_again_for_the_same_folder_is_the_same_request() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    assert_eq!(
        (
            asked(&mut host, "files", "alice", &FOLDER),
            host.page_requests().len()
        ),
        (id, 1)
    );
}

#[test]
fn the_persons_answer_adds_nothing_by_itself_and_the_request_no_longer_waits() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    assert_eq!(
        (
            host.allowed.len(),
            host.page_requests().len(),
            host.dismissed.clone()
        ),
        (0, 0, vec![id])
    );
}

// ------------------------------------------- an approval: of one folder, once

#[test]
fn an_approval_adds_the_action_with_the_word_once() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    host.app_publishes("files", "alice", &FOLDER).unwrap();
    assert_eq!(host.allowed, vec![(7, the_entry("alice", FOLDER), 1)]);
}

#[test]
fn an_approval_that_was_used_is_gone() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    host.app_publishes("files", "alice", &FOLDER).unwrap();
    assert_eq!(
        outcome(&host.app_publishes("files", "alice", &FOLDER)),
        "asked"
    );
}

#[test]
fn an_approval_is_of_the_folder_that_was_asked_about_and_of_no_other() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    assert_eq!(
        (
            outcome(&host.app_publishes("files", "alice", &OTHER_FOLDER)),
            host.allowed.len()
        ),
        ("asked".to_string(), 0)
    );
}

#[test]
fn a_newer_request_of_another_folder_takes_the_older_ones_place() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    asked(&mut host, "files", "alice", &OTHER_FOLDER);
    // The approval of the first folder went with its request.
    assert_eq!(
        outcome(&host.app_publishes("files", "alice", &FOLDER)),
        "asked"
    );
}

#[test]
fn an_approval_nobody_used_within_the_time_is_not_used_after_it() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, true, false).unwrap();
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    assert_eq!(
        (
            outcome(&host.app_publishes("files", "alice", &FOLDER)),
            host.allowed.len()
        ),
        ("asked".to_string(), 0)
    );
}

#[test]
fn a_request_nobody_decided_within_the_time_cannot_be_decided_after_it() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    assert_eq!(
        (
            host.page_requests().len(),
            host.answer(&id, true, true).is_err(),
            host.trusted_pages()
        ),
        (0, true, vec![])
    );
}

// -------------------------------------------------------------- a refusal

#[test]
fn a_refusal_is_heard_in_words_and_a_ticked_box_with_it_trusts_nobody() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, false, true).unwrap();
    assert_eq!(
        host.app_publishes("files", "alice", &FOLDER),
        Err("declined: You did not allow files to publish the pages of alice.".to_string())
    );
}

#[test]
fn a_refusal_is_heard_once_and_the_next_call_asks_again() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    host.answer(&id, false, false).unwrap();
    host.app_publishes("files", "alice", &FOLDER).unwrap_err();
    assert_eq!(
        (
            outcome(&host.app_publishes("files", "alice", &FOLDER)),
            host.allowed.len()
        ),
        ("asked".to_string(), 0)
    );
}

// ------------------------------------------------------ taking pages down

#[test]
fn taking_pages_down_is_a_question_of_its_own() {
    let mut host = Host::start();
    let failure = host.app_publishes("files", "alice", &NO_PAGES).unwrap_err();
    let id = needed(&failure);
    assert_eq!(
        failure,
        format!("needs-user: accounts {id}: Accounts needs your OK: Allow files to take down the pages of alice?")
    );
}

#[test]
fn the_request_to_take_pages_down_offers_no_choice_to_remember_and_names_no_folder() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &NO_PAGES);
    assert_eq!(
        host.now(SHOWN),
        json!({"data": {"pageRequests": [{
            "id": id,
            "app": "files",
            "account": "alice",
            "question": "Allow files to take down the pages of alice?",
            "note": "alice will have no pages.",
            "always": "",
            "folderId": "",
        }]}})
    );
}

#[test]
fn a_standing_trust_to_publish_never_takes_pages_down() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    assert_eq!(
        (
            outcome(&host.app_publishes("files", "alice", &NO_PAGES)),
            host.allowed.len()
        ),
        ("asked".to_string(), 0)
    );
}

#[test]
fn always_is_refused_for_taking_pages_down() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &NO_PAGES);
    assert_eq!(
        host.answer(&id, true, true),
        Err("refused: Taking an account's pages down is asked every time: no app is always trusted with it.".to_string())
    );
}

#[test]
fn a_refused_always_leaves_the_request_waiting_and_trusts_nobody() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &NO_PAGES);
    let _ = host.answer(&id, true, true);
    let waiting: Vec<_> = host
        .page_requests()
        .iter()
        .map(|row| row["id"].clone())
        .collect();
    assert_eq!((waiting, host.trusted_pages()), (vec![json!(id)], vec![]));
}

#[test]
fn taking_pages_down_allowed_once_adds_the_removal_once() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &NO_PAGES);
    host.answer(&id, true, false).unwrap();
    host.app_publishes("files", "alice", &NO_PAGES).unwrap();
    assert_eq!(
        (
            host.allowed.clone(),
            outcome(&host.app_publishes("files", "alice", &NO_PAGES))
        ),
        (
            vec![(7, the_entry("alice", NO_PAGES), 1)],
            "asked".to_string()
        )
    );
}

#[test]
fn a_refusal_to_take_pages_down_is_heard_in_its_own_words() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &NO_PAGES);
    host.answer(&id, false, false).unwrap();
    assert_eq!(
        host.app_publishes("files", "alice", &NO_PAGES),
        Err("declined: You did not allow files to take down the pages of alice.".to_string())
    );
}

// ------------------------------------------------------------- the trusts

#[test]
fn an_app_always_trusted_to_publish_is_not_asked_about_and_adds_with_the_word_standing() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    host.app_publishes("files", "alice", &FOLDER).unwrap();
    host.app_publishes("files", "alice", &OTHER_FOLDER).unwrap();
    assert_eq!(
        (
            host.allowed.clone(),
            host.presented.len(),
            host.store.len("AskedEntry")
        ),
        (
            vec![
                (7, the_entry("alice", FOLDER), 2),
                (7, the_entry("alice", OTHER_FOLDER), 2)
            ],
            0,
            0
        )
    );
}

#[test]
fn the_trust_to_publish_is_listed_with_its_account_and_app_and_no_host_is_told() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    assert_eq!(
        (host.trusted_pages(), host.other.clone()),
        (
            vec![("alice".to_string(), "files".to_string())],
            Vec::<String>::new()
        )
    );
}

#[test]
fn trusting_an_app_to_publish_pages_is_not_trusting_it_to_replace_the_program() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    assert_eq!(
        (
            outcome(&host.app_sets("files", "alice", MODULE)),
            host.trusted()
        ),
        ("asked".to_string(), vec![])
    );
}

#[test]
fn trusting_an_app_to_replace_the_program_is_not_trusting_it_to_publish_pages() {
    let mut host = Host::start();
    trust_program(&mut host, "files", "alice");
    assert_eq!(
        (
            outcome(&host.app_publishes("files", "alice", &FOLDER)),
            host.trusted_pages()
        ),
        ("asked".to_string(), vec![])
    );
}

#[test]
fn the_trust_to_publish_is_of_that_app_and_of_no_other() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    assert_eq!(
        outcome(&host.app_publishes("shop", "alice", &FOLDER)),
        "asked"
    );
}

#[test]
fn the_trust_to_publish_is_for_that_account_and_for_no_other() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    // The same device's tables, another account signed in.
    host.sign_in("bob");
    assert_eq!(
        outcome(&host.app_publishes("files", "bob", &FOLDER)),
        "asked"
    );
}

#[test]
fn a_trust_to_publish_taken_back_is_gone_and_the_app_is_asked_about_again() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    distrust_entry(&mut host, "alice", "files").unwrap();
    assert_eq!(
        (
            host.trusted_pages(),
            outcome(&host.app_publishes("files", "alice", &FOLDER))
        ),
        (vec![], "asked".to_string())
    );
}

#[test]
fn taking_the_trust_to_replace_the_program_back_leaves_the_trust_to_publish() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    trust_program(&mut host, "files", "alice");
    host.view(
        "distrust",
        psio::to_pssz(&("alice".to_string(), "files".to_string())),
    )
    .unwrap();
    assert_eq!(
        (host.trusted(), host.trusted_pages()),
        (vec![], vec![("alice".to_string(), "files".to_string())])
    );
}

#[test]
fn taking_the_trust_to_publish_back_leaves_the_trust_to_replace_the_program() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    trust_program(&mut host, "files", "alice");
    distrust_entry(&mut host, "alice", "files").unwrap();
    assert_eq!(
        (host.trusted(), host.trusted_pages()),
        (vec![("alice".to_string(), "files".to_string())], vec![])
    );
}

#[test]
fn nobody_but_accounts_own_view_takes_a_trust_to_publish_back() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    for (origin, from) in [
        ("files", "files"),
        ("files", "files/view"),
        ("files", VIEW),
        ("accounts", "files"),
    ] {
        let taken = host.call_on(
            origin,
            from,
            "distrust_entry",
            psio::to_pssz(&("alice".to_string(), "files".to_string(), SITE_KIND)),
        );
        assert!(
            matches!(&taken, Err(refusal) if refusal.contains("own view")),
            "{origin} {from}: {taken:?}"
        );
    }
}

// ------------------------------------------------- what the view is shown

#[test]
fn a_request_about_pages_reaches_the_open_query_by_itself() {
    let mut host = Host::start();
    let rows = Prepared::new(PAGE_ROWS);
    let page = host.open(rows.request("{}"));
    host.items(page);
    let id = asked(&mut host, "files", "alice", &FOLDER);
    let said: Vec<_> = host
        .items(page)
        .iter()
        .map(|item| rows.read(&item.answer)["data"]["pageRequests"][0]["id"].clone())
        .collect();
    assert_eq!(said, vec![json!(id)]);
}

#[test]
fn a_decision_about_pages_leaves_the_open_query_by_itself() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    let rows = Prepared::new(PAGE_ROWS);
    let page = host.open(rows.request("{}"));
    host.items(page);
    host.answer(&id, true, false).unwrap();
    let said: Vec<_> = host
        .items(page)
        .iter()
        .map(|item| rows.read(&item.answer))
        .collect();
    assert_eq!(said, vec![json!({"data": {"pageRequests": []}})]);
}

#[test]
fn a_request_about_pages_allowed_for_always_leaves_the_open_query_by_itself() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    let rows = Prepared::new(PAGE_ROWS);
    let page = host.open(rows.request("{}"));
    host.items(page);
    host.answer(&id, true, true).unwrap();
    let said: Vec<_> = host
        .items(page)
        .iter()
        .map(|item| rows.read(&item.answer))
        .collect();
    assert_eq!(said, vec![json!({"data": {"pageRequests": []}})]);
}

#[test]
fn a_trust_to_publish_reaches_the_open_query_by_itself() {
    let mut host = Host::start();
    let trusts = Prepared::new(PAGE_TRUSTS);
    let page = host.open(trusts.request("{}"));
    host.items(page);
    trust_pages(&mut host, "files", "alice");
    let said: Vec<_> = host
        .items(page)
        .iter()
        .map(|item| trusts.read(&item.answer)["data"]["trustedPages"][0]["app"].clone())
        .collect();
    assert_eq!(said, vec![json!("files")]);
}

#[test]
fn a_trust_to_publish_taken_back_leaves_the_open_query_by_itself() {
    let mut host = Host::start();
    trust_pages(&mut host, "files", "alice");
    let trusts = Prepared::new(PAGE_TRUSTS);
    let page = host.open(trusts.request("{}"));
    host.items(page);
    distrust_entry(&mut host, "alice", "files").unwrap();
    let said: Vec<_> = host
        .items(page)
        .iter()
        .map(|item| trusts.read(&item.answer))
        .collect();
    assert_eq!(said, vec![json!({"data": {"trustedPages": []}})]);
}

#[test]
fn one_request_about_pages_is_found_by_its_id_and_no_other_is() {
    let mut host = Host::start();
    let id = asked(&mut host, "files", "alice", &FOLDER);
    let one = Prepared::new("query($id: String!) { pageRequest(id: $id) { id app } }");
    let known = host.open(one.request(&json!({ "id": id }).to_string()));
    let unknown = host.open(one.request(&json!({ "id": "feed" }).to_string()));
    assert_eq!(
        (
            one.read(&host.item(known).answer),
            one.read(&host.item(unknown).answer)
        ),
        (
            json!({"data": {"pageRequest": {"id": id, "app": "files"}}}),
            json!({"data": {"pageRequest": null}})
        )
    );
}

/// What a query that the view opens now fails with, in the schema's word.
fn fails_with(host: &mut Host, text: &str) -> serde_json::Value {
    host.now(text)["errors"][0]["message"].clone()
}

#[test]
fn nobody_signed_in_is_shown_no_requests_about_pages() {
    let mut host = Host::start();
    host.sign_in("");
    assert_eq!(fails_with(&mut host, PAGE_ROWS), "not-signed-in");
}

#[test]
fn nobody_signed_in_is_shown_no_request_about_pages_by_its_id() {
    let mut host = Host::start();
    host.sign_in("");
    assert_eq!(
        fails_with(&mut host, "{ pageRequest(id: \"feed\") { id } }"),
        "not-signed-in"
    );
}

#[test]
fn nobody_signed_in_is_shown_no_trusts_to_publish() {
    let mut host = Host::start();
    host.sign_in("");
    assert_eq!(fails_with(&mut host, PAGE_TRUSTS), "not-signed-in");
}
