//! The queries Chat's own page ships (`ui/src/queries/*.graphql`, prepared when the page is built) and
//! what the plugin answers them: the request's bytes and answers of a played session are kept as files
//! beside the page's tests (`ui/src/fixtures/`), which make the same request bytes with the page's own
//! tools and read these very answers. A change of the plugin's answers fails here until the files are
//! written again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against what the plugin now
//! says.
//!
//! EVERY SESSION IS PLAYED TWICE ([`both`]): signed in with a name whose number gives the name back
//! (`readable`), and with one that is hashed (`hashed`: the plugin words that account as `#` and 13
//! characters, not as it was typed). The page's tests read both, and must know the person in each.

mod common;

use chat_client_api::PeerOut;
use common::{account, name, Peer, Prepared, World, VIEW};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};

const STANDING: &str = include_str!("../../ui/src/queries/standing.graphql");
const CONVERSATIONS: &str = include_str!("../../ui/src/queries/conversations.graphql");
const REQUESTS: &str = include_str!("../../ui/src/queries/requests.graphql");

/// (The page's tests name these two as they are typed here.)
const READABLE: &str = "alice-4821";
const HASHED: &str = "alexandra-longname-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";
const DANA: &str = "dana-6614";

/// How the plugin words an account: its number's own text.
fn worded(user: &str) -> String {
    name(account(user))
}

fn both(session: fn(&str, &str)) {
    assert_eq!(worded(READABLE), READABLE);
    assert!(worded(HASHED).starts_with('#') && worded(HASHED) != HASHED);
    session("readable", READABLE);
    session("hashed", HASHED);
}

fn file(name: &str) -> String {
    format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    )
}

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

/// One of the page's queries, open on a device as Chat's own view opens it.
struct Open {
    request: u64,
    query: Prepared,
}

fn open(peer: &Peer, text: &str, values: &Value) -> (Open, Vec<u8>) {
    let query = Prepared::new(text);
    let bytes = query.request(&values.to_string());
    let asked = bytes.clone();
    let request = peer.on(move |host| host.open("chat", VIEW, asked));
    (Open { request, query }, bytes)
}

impl Open {
    /// The last of the answers that came since this was last asked, and what it says.
    #[track_caller]
    fn last(&self, peer: &Peer) -> (Live, Value) {
        let request = self.request;
        let items = peer.on(move |host| host.items(request));
        let last = items.last().expect("an answer").clone();
        let says = self.query.read(&last.answer);
        (last, says)
    }
}

#[test]
fn the_pages_standing_query_and_its_answers() {
    both(|kind, user| {
        let world = World::new();
        let bobby = world.member(BOBBY);
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());

        // BEFORE THE SEED IS OPEN: who is signed in (the name as the host has it: as it was typed, also
        // where the account's number is a hash of it), and nobody knocked.
        let (standing, request) = open(&me, STANDING, &json!({}));
        kept("standing.request", &request);
        let (item, says) = standing.last(&me);
        assert_eq!(
            says,
            json!({"data": {"status": {"user": user, "unlocked": false, "published": false,
                "mismatch": false, "keyVersion": 0, "pending": 0}, "knocks": []}})
        );
        assert!(!item.pending);
        kept(&format!("standing.{kind}.unopened.answer"), &item.answer);

        // Bobby writes to the account, which has no chat key: his knock, as the page hands it in.
        let conv = bobby.open_dm(user);
        bobby.send(&conv, "Do you have Chat?");
        let out: Vec<PeerOut> = bobby.call("knocks_out", ());
        assert_eq!(out.len(), 1);
        me.done(
            "peer_in",
            (
                BOBBY.to_string(),
                "00000000000000a1".to_string(),
                out[0].bytes.clone(),
            ),
        );
        let (item, says) = standing.last(&me);
        assert_eq!(says["data"]["knocks"], json!([worded(BOBBY)]));
        assert_eq!(says["data"]["status"]["unlocked"], json!(false));
        kept(&format!("standing.{kind}.knocked.answer"), &item.answer);
    });
}

#[test]
fn the_standing_of_an_account_whose_keys_are_published_and_the_work_that_waits() {
    both(|kind, user| {
        let world = World::new();
        let me = world.member(user);
        let bobby = world.member(BOBBY);
        let (standing, _) = open(&me, STANDING, &json!({}));
        let (item, says) = standing.last(&me);
        assert_eq!(
            says,
            json!({"data": {"status": {"user": user, "unlocked": true, "published": true,
                "mismatch": false, "keyVersion": 1, "pending": 0}, "knocks": []}})
        );
        kept(&format!("standing.{kind}.ready.answer"), &item.answer);

        // A mail comes: its acknowledgement is owed the chain, and no page has called `sync` yet.
        let conv = bobby.open_dm(user);
        bobby.send(&conv, "Are you there?");
        assert!(me.on(|host| host.pump()));
        let (item, says) = standing.last(&me);
        let owed = says["data"]["status"]["pending"].as_u64().unwrap();
        assert!(owed > 0);
        kept(&format!("standing.{kind}.owing.answer"), &item.answer);
    });
}

#[test]
fn the_pages_two_lists_by_pages_and_their_answers() {
    both(|kind, user| {
        let world = World::new();
        let me = world.member(user);
        let _bobby = world.member(BOBBY);
        let _carol = world.member(CAROL);
        let dana = world.member(DANA);
        // Two conversations the person began (the one written in last stands first), and somebody
        // they have not accepted, who writes a second later.
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "one");
        let with_carol = me.open_dm(CAROL);
        me.send(&with_carol, "two");
        world.settle(&[&me]);
        dana.level_with(&me);
        dana.wait(1_000);
        let from_dana = dana.open_dm(user);
        dana.send(&from_dana, "Hello, it is Dana");
        world.settle(&[&me, &dana]);

        // THE LIST AS THE PAGE OPENS IT: a page's worth from the beginning.
        let whole = json!({"first": 50, "after": null});
        let (list, request) = open(&me, CONVERSATIONS, &whole);
        kept("conversations.request", &request);
        let (item, says) = list.last(&me);
        let page = &says["data"]["conversations"];
        assert_eq!(page["edges"][0]["node"]["conv"], json!(with_carol));
        assert_eq!(page["edges"][0]["node"]["peer"], json!(worded(CAROL)));
        assert_eq!(page["edges"][0]["node"]["lastFrom"], json!(worded(user)));
        assert_eq!(page["edges"][1]["node"]["conv"], json!(with_bobby));
        assert_eq!(page["edges"].as_array().unwrap().len(), 2);
        assert_eq!(page["pageInfo"]["hasNextPage"], json!(false));
        kept(&format!("conversations.{kind}.answer"), &item.answer);

        // THE REQUESTS, the same way.
        let (asked, request) = open(&me, REQUESTS, &whole);
        kept("requests.request", &request);
        let (item, says) = asked.last(&me);
        let page = &says["data"]["requests"];
        assert_eq!(page["edges"][0]["node"]["conv"], json!(from_dana));
        assert_eq!(page["edges"][0]["node"]["request"], json!(true));
        assert_eq!(page["edges"][0]["node"]["lastFrom"], json!(worded(DANA)));
        assert_eq!(page["edges"][0]["node"]["unread"], json!(1));
        assert_eq!(page["edges"].as_array().unwrap().len(), 1);
        kept(&format!("requests.{kind}.answer"), &item.answer);

        // BY PAGES: the first line, and then what stands after the place that page ends at. (The
        // page's tests make the second request from the cursor they read in the first answer.)
        let (top, _) = open(&me, CONVERSATIONS, &json!({"first": 1, "after": null}));
        let (item, says) = top.last(&me);
        let info = &says["data"]["conversations"]["pageInfo"];
        assert_eq!(info["hasNextPage"], json!(true));
        let end = info["endCursor"].clone();
        assert_eq!(end, says["data"]["conversations"]["edges"][0]["cursor"]);
        kept(&format!("conversations.{kind}.top.answer"), &item.answer);
        let (rest, request) = open(&me, CONVERSATIONS, &json!({"first": 1, "after": end}));
        kept(&format!("conversations.{kind}.after.request"), &request);
        let (item, says) = rest.last(&me);
        let page = &says["data"]["conversations"];
        assert_eq!(page["edges"][0]["node"]["conv"], json!(with_bobby));
        assert_eq!(page["edges"].as_array().unwrap().len(), 1);
        assert_eq!(page["pageInfo"]["hasNextPage"], json!(false));
        kept(&format!("conversations.{kind}.after.answer"), &item.answer);
    });
}

#[test]
fn the_lists_fail_in_one_word_while_the_seed_is_not_open() {
    both(|_, user| {
        let world = World::new();
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        let (list, _) = open(&me, CONVERSATIONS, &json!({"first": 50, "after": null}));
        let (item, says) = list.last(&me);
        assert_eq!(says["data"]["conversations"], Value::Null);
        assert_eq!(says["errors"][0]["message"], json!("locked"));
        // (Whoever is signed in: the answer names nobody.)
        kept("conversations.locked.answer", &item.answer);
    });
}
