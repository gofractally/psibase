//! The queries Profiles' own page ships (`ui/src/queries/*.graphql`, prepared when the page is built) and what
//! the plugin answers them: the request's bytes and answers of a played session are kept as files beside the
//! page's tests (`ui/src/fixtures/`), which make the same request bytes with the page's own tools and read these
//! very answers. A change of the plugin's answers fails here until the files are written again
//! (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against what the plugin now says.

mod common;

use common::{Host, Prepared, VIEW};
use profiles_client_plugin::api::Words;
use psibase_client_plugin::rt::testing as broker;

const ME: &str = include_str!("../../ui/src/queries/me.graphql");
const DECISIONS: &str = include_str!("../../ui/src/queries/decisions.graphql");
const REQUEST: &str = include_str!("../../ui/src/queries/request.graphql");

/// A picture the page hands over: a PNG's first bytes, then bytes that are no text.
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff\x80\x07";

fn kept(name: &str, bytes: &[u8]) {
    let file = file(name);
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

fn file(name: &str) -> String {
    format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// A request's id is random, so an answer that has one is not the same bytes twice: the file kept is of one
/// session, and what is held is that it reads, with this query, as today's answer does but for the id (which the
/// file names beside it, `request.id`).
fn kept_but_for_the_id(name: &str, query: &Prepared, bytes: &[u8], id: &str) {
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(file(name), bytes).unwrap();
        std::fs::write(file("request.id"), id).unwrap();
    }
    let was = std::fs::read(file(name)).expect("PSIO_WRITE_FIXTURES=1 writes it");
    let its_id = String::from_utf8(std::fs::read(file("request.id")).unwrap()).unwrap();
    assert_eq!(its_id.len(), id.len());
    assert_eq!(
        query.read(&was).to_string().replace(&its_id, id),
        query.read(bytes).to_string(),
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
    assert_eq!(was.len(), bytes.len(), "{name}");
}

fn id_of(refusal: &str) -> String {
    refusal
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

#[test]
fn the_pages_own_profile_query_and_its_answers() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "of the host");
    host.node
        .providers
        .insert("alice".into(), "https://node.example".into());
    let me = Prepared::new(ME);
    kept("me.request", &me.request("{}"));
    let page = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(page);
    assert!(!item.pending);
    kept("me.answer", &item.answer);

    // Words saved and a picture chosen, neither confirmed yet: the answer has both, the picture as its bytes.
    host.hold_transactions = true;
    host.send(
        "profiles",
        VIEW,
        "save",
        psio::to_pssz(&(
            Some(Words {
                display_name: "Alice L.".to_string(),
                bio: "of the page".to_string(),
            }),
            None::<String>,
        )),
    );
    assert!(host.item(page).pending);
    host.send(
        "profiles",
        VIEW,
        "set_picture",
        psio::to_pssz(&(PICTURE.to_vec(), "image/png".to_string())),
    );
    let item = host.item(page);
    assert!(item.pending);
    let read = me.read(&item.answer);
    assert_eq!(read["data"]["me"]["displayName"], "Alice L.");
    assert_eq!(
        read["data"]["me"]["unsavedPicture"]["image"],
        serde_json::json!(PICTURE)
    );
    kept("me.unconfirmed.answer", &item.answer);
}

#[test]
fn the_pages_decisions_query_and_its_answer() {
    let mut host = Host::start();
    let decisions = Prepared::new(DECISIONS);
    kept("decisions.request", &decisions.request("{}"));
    broker::set_now(1_700_000_000_000);
    host.view("grant", psio::to_pssz(&("chat".to_string(),)))
        .unwrap();
    let reason = psio::to_pssz(&(
        "profiles".to_string(),
        "to show who you trade with".to_string(),
    ));
    let refused = host
        .call_on("forum", "forum", "request_permission", reason.clone())
        .unwrap_err();
    host.view("answer_request", psio::to_pssz(&(id_of(&refused), false)))
        .unwrap();
    // (No request waits: these bytes are the same every time.)
    let page = host.open("profiles", VIEW, decisions.request("{}"));
    let item = host.item(page);
    let read = decisions.read(&item.answer);
    assert_eq!(read["data"]["permissions"][0]["app"], "chat");
    assert_eq!(read["data"]["declined"][0]["app"], "forum");
    assert_eq!(read["data"]["requests"], serde_json::json!([]));
    kept("decisions.answer", &item.answer);

    // An app asks, with its reason: the request is listed, and is what the approval page watches by its id.
    let asked = host
        .call_on("shop", "shop", "request_permission", reason)
        .unwrap_err();
    let id = id_of(&asked);
    let item = host.item(page);
    assert_eq!(
        decisions.read(&item.answer)["data"]["requests"][0]["id"],
        id
    );
    kept_but_for_the_id("decisions.asking.answer", &decisions, &item.answer, &id);

    let request = Prepared::new(REQUEST);
    let values = serde_json::json!({ "id": id }).to_string();
    let one = host.open("profiles", VIEW, request.request(&values));
    let item = host.item(one);
    assert_eq!(request.read(&item.answer)["data"]["request"]["app"], "shop");
    kept_but_for_the_id("request.answer", &request, &item.answer, &id);
    // (The request's own bytes, for the id the files have.)
    let its_id = String::from_utf8(std::fs::read(file("request.id")).unwrap()).unwrap();
    kept(
        "request.request",
        &request.request(&serde_json::json!({ "id": its_id }).to_string()),
    );

    // Decided (here, by the user's own view): the watch of that one request says there is none.
    host.view("answer_request", psio::to_pssz(&(id, true)))
        .unwrap();
    let item = host.item(one);
    assert_eq!(
        request.read(&item.answer),
        serde_json::json!({"data": {"request": null}})
    );
    kept("request.decided.answer", &item.answer);
}

#[test]
fn what_is_only_for_somebody_signed_in_fails_in_words_for_nobody() {
    let mut host = Host::start_as("");
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(page);
    let read = me.read(&item.answer);
    assert_eq!(read["data"]["me"], serde_json::Value::Null);
    assert_eq!(read["errors"][0]["message"], "not-signed-in");
    kept("me.nobody.answer", &item.answer);
}
