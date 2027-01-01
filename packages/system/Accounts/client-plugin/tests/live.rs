//! What accounts' own view watches (`live`): the requests of other apps
//! that wait for the person's decision, and the apps that are always
//! trusted. A prepared query is answered from what the plugin HOLDS of its
//! rows, and answered again when a row is written: by the plugin, as the
//! host confirms the write, with nothing read again and no event sent for a
//! view to read by. Against a played host that counts what it is asked
//! (tests/common).
//!
//! The requests' bytes and two answers are kept beside the page's tests
//! (`ui/src/fixtures/`, written again with `PSIO_WRITE_FIXTURES=1`), which
//! make the same requests and read these very answers.

mod common;

use common::*;
use psibase_client_plugin::rt::testing as broker;
use serde_json::json;

const PAGE_REQUESTS: &str = include_str!("../../ui/src/queries/requests.graphql");
const PAGE_TRUSTED: &str = include_str!("../../ui/src/queries/trusted.graphql");
const PAGE_PAGE_REQUESTS: &str = include_str!("../../ui/src/queries/page-requests.graphql");
const PAGE_TRUSTED_PAGES: &str = include_str!("../../ui/src/queries/trusted-pages.graphql");
const ONE: &str = "query($id: String!) { request(id: $id) { id app account } }";

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// What the plugin told its app's views (an event of the plugin's).
fn told_views(host: &Host) -> Vec<String> {
    host.notified
        .iter()
        .filter(|(to, _)| to == psibase_client_plugin::envelope::VIEWS)
        .map(|(_, method)| method.clone())
        .collect()
}

/// The whole-table reads the plugin made for what it holds (the reads of
/// `set_code`'s own decision are its own and not counted here: none is made
/// in these steps unless a test says so).
fn ranges(host: &mut Host) -> usize {
    std::mem::take(&mut host.ranges).len()
}

#[test]
fn a_request_of_another_app_reaches_the_open_query_by_itself_and_nothing_is_read_again() {
    let mut host = Host::start();
    let requests = Prepared::new(PAGE_REQUESTS);
    let trusted = Prepared::new(PAGE_TRUSTED);
    kept("requests.request", &requests.request("{}"));
    kept("trusted.request", &trusted.request("{}"));
    let page = host.open(requests.request("{}"));
    let other = host.open(trusted.request("{}"));
    let item = host.item(page);
    // The person's decisions are this device's rows: of no block, nothing waits for the chain, and every change comes by itself.
    assert_eq!((item.block, item.pending, item.followed), (0, false, true));
    assert_eq!(
        requests.read(&item.answer),
        json!({"data": {"requests": []}})
    );
    kept("requests.none.answer", &item.answer);
    assert_eq!(
        trusted.read(&host.item(other).answer),
        json!({"data": {"trusted": []}})
    );
    // Read once for both queries: each of the plugin's four tables, whole.
    assert_eq!(ranges(&mut host), 4);

    // Another app's plugin asks. The view asked nothing more.
    broker::advance(5000);
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    let item = host.item(page);
    assert_eq!((item.block, item.pending, item.followed), (0, false, true));
    let rows = requests.read(&item.answer)["data"]["requests"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(
        (
            &rows[0]["id"],
            &rows[0]["app"],
            &rows[0]["account"],
            &rows[0]["size"]
        ),
        (
            &json!(id),
            &json!("appstore"),
            &json!("alice"),
            &json!(MODULE.len())
        )
    );
    assert_eq!(
        rows[0]["question"],
        "Allow appstore to replace the program of alice?"
    );
    assert_eq!(rows[0]["always"], "Always trust appstore for this");
    // What it does not select did not change: nothing is said to the other query.
    assert!(host.items(other).is_empty());
    // `set_code` read the rows for its own decision, once; what is held was not read again.
    assert_eq!(ranges(&mut host), 1);
    // And no view was sent an event to read by.
    assert_eq!(told_views(&host), Vec::<String>::new());

    // The same app asks again for the same program: the same request, and nothing is said.
    host.app_sets("appstore", "alice", MODULE).unwrap_err();
    assert!(host.items(page).is_empty());
    // A second app: the list has both, the older first.
    broker::advance(5000);
    let second = needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    let rows = requests.read(&host.item(page).answer)["data"]["requests"].clone();
    assert_eq!(
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].clone())
            .collect::<Vec<_>>(),
        vec![json!(id), json!(second)]
    );
}

#[test]
fn a_decision_changes_what_is_answered_only_when_the_host_has_written_it() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    let requests = Prepared::new(REQUESTS);
    let trusted = Prepared::new(TRUSTED);
    let asked = host.open(requests.request("{}"));
    let trusts = host.open(trusted.request("{}"));
    assert_eq!(
        requests.read(&host.item(asked).answer)["data"]["requests"][0]["id"],
        id.as_str()
    );
    assert_eq!(
        trusted.read(&host.item(trusts).answer),
        json!({"data": {"trusted": []}})
    );
    host.ranges.clear();

    // The person allows it, always. The host has not written the rows yet: nothing is said.
    host.hold_writes = true;
    let deciding = host.send(
        "accounts",
        VIEW,
        "answer_request",
        psio::to_pssz(&(id.clone(), true, true)),
    );
    assert!(host.reply(deciding).is_none(), "the decision is still out");
    assert_eq!(host.held_writes.len(), 1);
    assert!(host.items(asked).is_empty() && host.items(trusts).is_empty());
    // Written: both queries say so, by themselves.
    host.release_writes();
    assert_eq!(host.reply(deciding), Some(Ok(Vec::new())));
    assert_eq!(
        requests.read(&host.items(asked).pop().unwrap().answer),
        json!({"data": {"requests": []}})
    );
    let item = host.item(trusts);
    assert!(item.followed && !item.pending);
    let rows = trusted.read(&item.answer)["data"]["trusted"].clone();
    assert_eq!(
        (
            rows.as_array().unwrap().len(),
            &rows[0]["account"],
            &rows[0]["app"]
        ),
        (1, &json!("alice"), &json!("appstore"))
    );
    assert_eq!(host.dismissed, vec![id]);
    // Nothing of what is held was read again, and no view was sent an event.
    assert_eq!(ranges(&mut host), 0);
    assert_eq!(told_views(&host), Vec::<String>::new());

    // The trust is taken back: the same, written first.
    host.hold_writes = true;
    let taking = host.send(
        "accounts",
        VIEW,
        "distrust",
        psio::to_pssz(&("alice".to_string(), "appstore".to_string())),
    );
    assert!(host.reply(taking).is_none());
    assert!(host.items(trusts).is_empty());
    host.release_writes();
    assert_eq!(
        trusted.read(&host.item(trusts).answer),
        json!({"data": {"trusted": []}})
    );
    assert_eq!(ranges(&mut host), 0);
}

/// Decisions written here, for the answers the page's tests read (a
/// request's id is random, so an answer of the played host is not the same
/// twice): two requests about a program and one trust with it; two requests
/// about alice's pages (the second takes them down) and one trust to
/// publish them.
fn known() -> accounts_client_plugin::query::Root {
    use accounts_client_plugin::api::live::{Asking, AskingPages, TrustedApp, TrustedPages};
    use accounts_client_plugin::query::{Chain, Decisions, Root};
    let asking = |id: &str, app: &str, asked_at: u64| Asking {
        id: id.to_string(),
        app: app.to_string(),
        account: "alice".to_string(),
        code_hash: "ab12".repeat(16),
        size: 48_231,
        question: accounts_client_plugin::api::question(app, "alice"),
        always: accounts_client_plugin::api::always(app),
        asked_at,
    };
    Root::new(
        "alice".to_string(),
        Decisions {
            asked: vec![
                asking("r1", "appstore", 1_750_000_000),
                asking("r2", "shop", 1_750_000_060),
            ],
            trusted: vec![TrustedApp {
                account: "alice".to_string(),
                app: "workshop".to_string(),
                since: 1_740_000_000,
            }],
            asked_pages: vec![
                AskingPages {
                    id: "p1".to_string(),
                    app: "workshop".to_string(),
                    account: "alice".to_string(),
                    question: accounts_client_plugin::api::pages_question("workshop", "alice"),
                    note: accounts_client_plugin::api::pages_note("alice"),
                    always: accounts_client_plugin::api::pages_always("workshop", "alice"),
                    folder_id: accounts_client_plugin::folder_id(&FOLDER),
                    asked_at: 1_750_000_030,
                },
                AskingPages {
                    id: "p2".to_string(),
                    app: "shop".to_string(),
                    account: "alice".to_string(),
                    question: accounts_client_plugin::api::no_pages_question("shop", "alice"),
                    note: accounts_client_plugin::api::no_pages_note("alice"),
                    always: String::new(),
                    folder_id: String::new(),
                    asked_at: 1_750_000_090,
                },
            ],
            trusted_pages: vec![TrustedPages {
                account: "alice".to_string(),
                app: "workshop".to_string(),
                kind: accounts_client_plugin::SITE_KIND,
                since: 1_740_000_500,
            }],
        },
        Chain::default(),
    )
}

/// THE ANSWERS THE PAGE'S TESTS READ, with rows in them: the page's own
/// queries run over decisions written here.
#[test]
fn the_pages_queries_over_known_decisions_are_the_answers_its_tests_read() {
    use accounts_client_plugin::query::{Chain, Decisions, Root};
    let root = known();
    let limits = psio::graphql::Limits::default();
    let requests = Prepared::new(PAGE_REQUESTS);
    let answer = psio::graphql::service::answer(&root, &requests.request("{}"), &limits);
    assert_eq!(
        requests.read(&answer)["data"]["requests"][1]["askedAt"],
        1_750_000_060u64
    );
    kept("requests.two.answer", &answer);
    let trusted = Prepared::new(PAGE_TRUSTED);
    let answer = psio::graphql::service::answer(&root, &trusted.request("{}"), &limits);
    assert_eq!(
        trusted.read(&answer)["data"]["trusted"],
        json!([{"account": "alice", "app": "workshop", "since": 1_740_000_000u64}])
    );
    kept("trusted.one.answer", &answer);
    // Nobody signed in: the field fails, in the schema's word.
    let nobody = Root::new(String::new(), Decisions::default(), Chain::default());
    let answer = psio::graphql::service::answer(&nobody, &requests.request("{}"), &limits);
    assert_eq!(
        requests.read(&answer)["errors"][0]["message"],
        "not-signed-in"
    );
    kept("requests.nobody.answer", &answer);
}

/// The same for the requests about an account's pages: the page's query, its
/// bytes and the answer its tests read.
#[test]
fn the_pages_query_of_the_requests_about_pages_is_the_answer_its_tests_read() {
    let pages = Prepared::new(PAGE_PAGE_REQUESTS);
    kept("page-requests.request", &pages.request("{}"));
    let answer = psio::graphql::service::answer(
        &known(),
        &pages.request("{}"),
        &psio::graphql::Limits::default(),
    );
    // (In the order they were asked. The second one takes pages down: it names no folder.)
    assert_eq!(
        pages.read(&answer)["data"]["pageRequests"][1]["folderId"],
        ""
    );
    kept("page-requests.two.answer", &answer);
}

/// And for the apps trusted to publish: each row carries its kind, which a
/// view hands back to take the trust away.
#[test]
fn the_pages_query_of_the_apps_trusted_to_publish_is_the_answer_its_tests_read() {
    let trusted_pages = Prepared::new(PAGE_TRUSTED_PAGES);
    kept("trusted-pages.request", &trusted_pages.request("{}"));
    let answer = psio::graphql::service::answer(
        &known(),
        &trusted_pages.request("{}"),
        &psio::graphql::Limits::default(),
    );
    assert_eq!(
        trusted_pages.read(&answer)["data"]["trustedPages"][0]["kind"],
        1
    );
    kept("trusted-pages.one.answer", &answer);
}

/// THE APPROVAL PAGE'S ONE QUERY (`ui/src/queries/request.graphql`): one
/// request by its id, whichever of the two tables it is a row of. Its bytes
/// for one id, and the answers that page's tests read: a request to publish
/// pages, one to take them down, one about a program, an id nothing waits
/// under, and nobody signed in.
#[test]
fn the_approval_pages_query_of_one_request_by_its_id_is_the_answers_its_tests_read() {
    use accounts_client_plugin::query::{Chain, Decisions, Root};
    let one = Prepared::new(include_str!("../../ui/src/queries/request.graphql"));
    let limits = psio::graphql::Limits::default();
    let asked = |id: &str| one.request(&json!({ "id": id }).to_string());
    let root = known();
    kept("request.request", &asked("p1"));
    // An id is of one table: the field of the other table is null.
    let answer = psio::graphql::service::answer(&root, &asked("p1"), &limits);
    let said = one.read(&answer);
    assert_eq!(said["data"]["request"], json!(null));
    assert_eq!(
        said["data"]["pageRequest"]["question"],
        "Allow workshop to publish the pages of alice?"
    );
    kept("request.pages.answer", &answer);
    // (Taking pages down: no words for a choice that is remembered, and no folder.)
    let answer = psio::graphql::service::answer(&root, &asked("p2"), &limits);
    let said = one.read(&answer);
    assert_eq!(
        (
            &said["data"]["pageRequest"]["always"],
            &said["data"]["pageRequest"]["folderId"]
        ),
        (&json!(""), &json!(""))
    );
    kept("request.take-down.answer", &answer);
    let answer = psio::graphql::service::answer(&root, &asked("r2"), &limits);
    let said = one.read(&answer);
    assert_eq!(said["data"]["pageRequest"], json!(null));
    assert_eq!(
        said["data"]["request"]["question"],
        "Allow shop to replace the program of alice?"
    );
    kept("request.program.answer", &answer);
    // An id nothing waits under: neither field has a row, and nothing failed.
    let answer = psio::graphql::service::answer(&root, &asked("gone"), &limits);
    assert_eq!(
        one.read(&answer),
        json!({"data": {"request": null, "pageRequest": null}})
    );
    kept("request.none.answer", &answer);
    // Nobody signed in: the fields fail, in the schema's word.
    let nobody = Root::new(String::new(), Decisions::default(), Chain::default());
    let answer = psio::graphql::service::answer(&nobody, &asked("p1"), &limits);
    assert_eq!(one.read(&answer)["errors"][0]["message"], "not-signed-in");
    kept("request.nobody.answer", &answer);
}

#[test]
fn an_approval_for_one_use_and_a_refusal_leave_the_list_and_trust_nobody() {
    let mut host = Host::start();
    let first = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    let second = needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert_eq!(
        requests.read(&host.item(page).answer)["data"]["requests"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let ids = |host: &mut Host| {
        requests.read(&host.item(page).answer)["data"]["requests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    host.answer(&first, true, false).unwrap();
    assert_eq!(ids(&mut host), vec![second.clone()]);
    host.answer(&second, false, false).unwrap();
    assert_eq!(ids(&mut host), Vec::<String>::new());
    assert_eq!(host.trusted(), vec![]);
}

#[test]
fn one_request_by_its_id_is_answered_none_once_it_is_decided() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    let one = Prepared::new(ONE);
    let page = host.open(one.request(&json!({ "id": id }).to_string()));
    assert_eq!(
        one.read(&host.item(page).answer),
        json!({"data": {"request": {"id": id, "app": "appstore", "account": "alice"}}})
    );
    let unknown = host.open(one.request(&json!({ "id": "feed" }).to_string()));
    assert_eq!(
        one.read(&host.item(unknown).answer),
        json!({"data": {"request": null}})
    );
    host.answer(&id, false, false).unwrap();
    assert_eq!(
        one.read(&host.item(page).answer),
        json!({"data": {"request": null}})
    );
    assert!(host.items(unknown).is_empty());
}

#[test]
fn a_request_that_ran_out_leaves_the_answer_when_a_decision_about_it_is_refused() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    assert_eq!(
        requests.read(&host.item(page).answer)["data"]["requests"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Time passes. No clock runs in the plugin: nothing is said.
    broker::advance(accounts_client_plugin::api::REQUEST_KEPT_S * 1000 + 1000);
    assert!(host.items(page).is_empty());
    // The person decides about it: refused, and the open query is answered again without it.
    let refused = host.answer(&id, true, false).unwrap_err();
    assert!(refused.contains("not waiting any more"), "{refused}");
    assert_eq!(
        requests.read(&host.item(page).answer),
        json!({"data": {"requests": []}})
    );
    // A query opened now says the same.
    assert!(host.requests().is_empty());
}

#[test]
fn a_query_let_go_of_is_answered_no_more_and_another_person_has_other_rows() {
    let mut host = Host::start();
    let requests = Prepared::new(REQUESTS);
    let page = host.open(requests.request("{}"));
    host.item(page);
    host.withdraw(page);
    host.app_sets("appstore", "alice", MODULE).unwrap_err();
    assert!(host.items(page).is_empty());
    assert_eq!(host.requests().len(), 1);

    // Nobody signed in: each field fails, in the schema's word.
    host.sign_in("");
    let nobody = host.now(REQUESTS);
    assert_eq!(nobody["data"]["requests"], json!(null));
    assert_eq!(nobody["errors"][0]["message"], "not-signed-in");
}

#[test]
fn a_live_query_is_for_accounts_own_view() {
    let mut host = Host::start();
    host.app_sets("appstore", "alice", MODULE).unwrap_err();
    host.ranges.clear();
    // (Whatever the query selects: the person's decisions, the chain, or
    // what the host says an account is called.)
    let decisions = Prepared::new(REQUESTS).request("{}");
    let of_chain = Prepared::new(AUTH_SERVICES).request(r#"{"accounts": ["alice"]}"#);
    let long = host.names.register("abcdefghijklmnopqrstuvwx");
    let names =
        Prepared::new(ACCOUNT_NAMES).request(&json!({ "accounts": [long.text()] }).to_string());
    for (origin, from) in [
        ("appstore", "appstore"),
        ("appstore", "appstore/view"),
        ("appstore", VIEW),
        ("accounts", "appstore"),
        ("accounts", "accounts"),
    ] {
        for (selects, query) in [
            ("decisions", &decisions),
            ("the chain", &of_chain),
            ("names", &names),
        ] {
            let request = host.send(origin, from, "live", psio::to_pssz(&(query.clone(),)));
            let refusal = host
                .reply(request)
                .unwrap_or_else(|| panic!("{origin} {from}, {selects}: it was not refused"))
                .unwrap_err();
            assert!(
                refusal.contains("own view"),
                "{origin} {from}, {selects}: {refusal}"
            );
            assert!(host.items(request).is_empty());
        }
    }
    assert_eq!(ranges(&mut host), 0, "nothing was read for them");
    assert_eq!(
        (host.node_reads.len(), host.name_calls.len()),
        (0, 0),
        "nor of the node, nor was the host asked for a name"
    );
}
