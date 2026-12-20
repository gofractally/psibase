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
use common::{account, name, OutAttachment, Peer, Person, Prepared, Status, World, VIEW};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const STANDING: &str = include_str!("../../ui/src/queries/standing.graphql");
const CONVERSATIONS: &str = include_str!("../../ui/src/queries/conversations.graphql");
const REQUESTS: &str = include_str!("../../ui/src/queries/requests.graphql");
const CONVERSATION: &str = include_str!("../../ui/src/queries/conversation.graphql");
const MESSAGES: &str = include_str!("../../ui/src/queries/messages.graphql");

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

/// What an answer says, each id the plugin makes at random (a message's, a group's) told by where it
/// first stands in the answer: the same id is the same place, whatever it is.
fn placed(mut says: Value) -> Value {
    fn walk(value: &mut Value, seen: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map.iter_mut() {
                    match inner {
                        Value::String(id) if matches!(key.as_str(), "id" | "replyTo" | "conv") => {
                            let at = seen.iter().position(|had| had == id).unwrap_or_else(|| {
                                seen.push(id.clone());
                                seen.len() - 1
                            });
                            *inner = json!(format!("id {at}"));
                        }
                        _ => walk(inner, seen),
                    }
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|inner| walk(inner, seen)),
            _ => {}
        }
    }
    let mut seen = Vec::new();
    walk(&mut says, &mut seen);
    says
}

/// As [`kept`], of an answer that holds ids the plugin makes at random: the file holds the bytes of
/// the run that wrote it, and what it SAYS is compared with what the plugin says now, but for which
/// ids they are ([`placed`]).
fn kept_but_ids(name: &str, query: &Prepared, bytes: &[u8]) {
    let file = file(name);
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    let was =
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)"));
    assert_eq!(
        placed(query.read(&was)),
        placed(query.read(bytes)),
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

/// What Profiles says of Bobby, on this device's host.
fn profiles_know_bobby(peer: &Peer) {
    peer.on(|host| {
        host.profiles = Some(BTreeMap::from([(
            BOBBY.to_string(),
            "Bobby Stone".to_string(),
        )]))
    });
}

#[test]
fn the_pages_conversation_query_and_its_answers() {
    both(|kind, user| {
        let world = World::new();
        let me = world.member(user);
        let bobby = world.member(BOBBY);
        let _carol = world.member(CAROL);
        let dana = world.member(DANA);
        profiles_know_bobby(&me);
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "one");
        world.settle(&[&me, &bobby]);

        // A CONVERSATION OF TWO, AS THE PAGE OPENS IT: its one member is the other account, of whom
        // nothing is known yet (a query asks nobody).
        let (open_one, request) = open(&me, CONVERSATION, &json!({"conv": with_bobby}));
        kept(&format!("conversation.{kind}.request"), &request);
        let (item, says) = open_one.last(&me);
        let bare =
            json!({"account": BOBBY, "name": "", "nickname": "", "avatar": "", "online": false});
        assert_eq!(
            says,
            json!({"data": {"conversation": {"conv": with_bobby, "group": false, "title": BOBBY,
                "admin": null, "members": [bare], "request": false, "safetyChanged": false,
                "draft": "", "left": false, "picture": null, "direct": false}}})
        );
        kept(&format!("conversation.{kind}.answer"), &item.answer);

        // PROFILES ANSWERED CHAT (the list of people is read once, which is Chat's first question to
        // Profiles): the same open query says the name and the picture. (What `opened` brings later is
        // the plugin's own test: tests/live.rs.)
        let _: Vec<Person> = me.call("people", (String::new(),));
        let (item, says) = open_one.last(&me);
        assert_eq!(
            says["data"]["conversation"]["members"],
            json!([{"account": BOBBY, "name": "Bobby Stone", "nickname": "",
                "avatar": format!("/avatar/{BOBBY}"), "online": false}])
        );
        kept(&format!("conversation.{kind}.named.answer"), &item.answer);

        // A DRAFT, as another device of the account (or this page) gave it.
        me.done("set_draft", (with_bobby.clone(), "see you at".to_string()));
        let (item, says) = open_one.last(&me);
        assert_eq!(says["data"]["conversation"]["draft"], json!("see you at"));
        kept(&format!("conversation.{kind}.draft.answer"), &item.answer);

        // THE OTHER ACCOUNT'S KEYS CHANGED (another seed's were published for it): said until the
        // person acknowledges it.
        let bobby_anew = Peer::start(&world.chain, BOBBY, Store::default());
        let _: Status = bobby_anew.call("unlock", (vec![4u8; 32],));
        let _: Status = bobby_anew.call("publish_keys", ());
        world.settle(&[&me, &bobby, &bobby_anew]);
        let (item, says) = open_one.last(&me);
        assert_eq!(says["data"]["conversation"]["safetyChanged"], json!(true));
        kept(&format!("conversation.{kind}.safety.answer"), &item.answer);

        // SOMEBODY THE PERSON HAS NOT ACCEPTED WROTE: a request.
        dana.level_with(&me);
        let from_dana = dana.open_dm(user);
        dana.send(&from_dana, "Hello, it is Dana");
        world.settle(&[&me, &dana]);
        let (open_asked, _) = open(&me, CONVERSATION, &json!({"conv": from_dana}));
        let (item, says) = open_asked.last(&me);
        let info = &says["data"]["conversation"];
        assert_eq!(info["request"], json!(true));
        assert_eq!(info["members"][0]["account"], json!(DANA));
        kept(&format!("conversation.{kind}.asked.answer"), &item.answer);

        // THE CONVERSATION WITH ONESELF: its one member is the account itself, as the plugin words it.
        let notes = me.open_dm(user);
        let (open_notes, request) = open(&me, CONVERSATION, &json!({"conv": notes}));
        kept(&format!("conversation.{kind}.self.request"), &request);
        let (item, says) = open_notes.last(&me);
        let info = &says["data"]["conversation"];
        assert_eq!(info["members"][0]["account"], json!(worded(user)));
        assert_eq!(info["members"].as_array().unwrap().len(), 1);
        assert_eq!(info["title"], json!("Notes to self"));
        kept(&format!("conversation.{kind}.self.answer"), &item.answer);

        // A GROUP: the person is among its members and its admin, by the same word. (Its id is made
        // at random: the page's tests read the answer, and do not make its request.)
        let garden: String = me.call(
            "create_group",
            (
                "Garden".to_string(),
                vec![BOBBY.to_string(), CAROL.to_string()],
                None::<chat_client_plugin::api::OutPicture>,
            ),
        );
        let query = Prepared::new(CONVERSATION);
        let (open_group, _) = open(&me, CONVERSATION, &json!({"conv": garden}));
        let (item, says) = open_group.last(&me);
        let info = &says["data"]["conversation"];
        assert_eq!(info["group"], json!(true));
        assert_eq!(info["admin"], json!(worded(user)));
        let members: Vec<&str> = info["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| member["account"].as_str().unwrap())
            .collect();
        // (In the order of the accounts' numbers, which is not the alphabet's: compared as a set.)
        let mut sorted = members.clone();
        sorted.sort_unstable();
        let mut expected = vec![worded(user), BOBBY.to_string(), CAROL.to_string()];
        expected.sort_unstable();
        assert_eq!(sorted, expected);
        kept_but_ids(
            &format!("conversation.{kind}.group.answer"),
            &query,
            &item.answer,
        );

        // The group gets a picture (said by its hash), and then the person leaves it.
        me.done(
            "set_group_picture",
            (garden.clone(), vec![7u8; 64], "image/webp".to_string()),
        );
        let (item, says) = open_group.last(&me);
        let picture = says["data"]["conversation"]["picture"]
            .as_str()
            .expect("a picture");
        assert_eq!(picture.len(), 64);
        kept_but_ids(
            &format!("conversation.{kind}.pictured.answer"),
            &query,
            &item.answer,
        );
        me.done("leave_group", (garden.clone(),));
        let (item, says) = open_group.last(&me);
        assert_eq!(says["data"]["conversation"]["left"], json!(true));
        kept_but_ids(
            &format!("conversation.{kind}.left.answer"),
            &query,
            &item.answer,
        );

        // NO SUCH CONVERSATION: none, and no failure.
        let (open_none, request) = open(&me, CONVERSATION, &json!({"conv": "ab".repeat(16)}));
        kept("conversation.none.request", &request);
        let (item, says) = open_none.last(&me);
        assert_eq!(says, json!({"data": {"conversation": null}}));
        kept("conversation.none.answer", &item.answer);
    });
}

#[test]
fn the_pages_thread_query_by_pages_and_its_answers() {
    both(|kind, user| {
        let world = World::new();
        let me = world.member(user);
        let bobby = world.member(BOBBY);
        let dana = world.member(DANA);
        let conv = me.open_dm(BOBBY);
        // Five lines, numbered 0 to 4: bobby answers the first and attaches a file to his next, the
        // person reacts to his answer, and deletes their own fourth line on this device.
        let one = me.send(&conv, "one");
        world.settle(&[&me, &bobby]);
        bobby.done("accept_request", (conv.clone(),));
        let two = bobby.send_with(&conv, "two", Some(one.clone()), Vec::new());
        let note = OutAttachment {
            name: "note.txt".to_string(),
            mime: "text/plain".to_string(),
            bytes: b"the note".to_vec(),
        };
        bobby.send_with(&conv, "three", None, vec![note.clone()]);
        world.settle(&[&me, &bobby]);
        let four = me.send(&conv, "four");
        me.send(&conv, "five");
        me.react(&conv, &two, "+1", true);
        world.settle(&[&me, &bobby]);
        me.done("delete_for_me", (conv.clone(), four));

        // THE THREAD AS THE PAGE OPENS IT: a page's worth from its end, the oldest first. A line's
        // cursor is its number; the deleted one keeps its number and is not a line.
        let query = Prepared::new(MESSAGES);
        let (thread, request) = open(
            &me,
            MESSAGES,
            &json!({"conv": conv, "last": 40, "before": null}),
        );
        kept(&format!("messages.{kind}.request"), &request);
        let (item, says) = thread.last(&me);
        let page = &says["data"]["messages"];
        let edges = page["edges"].as_array().unwrap();
        let of = |field: &str| -> Vec<Value> {
            edges
                .iter()
                .map(|edge| edge["node"][field].clone())
                .collect()
        };
        assert_eq!(
            edges
                .iter()
                .map(|edge| edge["cursor"].clone())
                .collect::<Vec<_>>(),
            vec![json!(0), json!(1), json!(2), json!(4)]
        );
        assert_eq!(
            of("text"),
            vec![json!("one"), json!("two"), json!("three"), json!("five")]
        );
        assert_eq!(
            of("mine"),
            vec![json!(true), json!(false), json!(false), json!(true)]
        );
        assert_eq!(
            of("from"),
            vec![
                json!(worded(user)),
                json!(BOBBY),
                json!(BOBBY),
                json!(worded(user))
            ]
        );
        assert_eq!(edges[1]["node"]["replyTo"], edges[0]["node"]["id"]);
        assert_eq!(edges[1]["node"]["replyPreview"], json!("one"));
        assert_eq!(
            edges[1]["node"]["reactions"],
            json!([{"emoji": "+1", "by": [worded(user)]}])
        );
        assert_eq!(
            edges[2]["node"]["attachments"],
            json!([{"index": 0, "name": "note.txt", "mime": "text/plain", "size": 8}])
        );
        assert_eq!(
            page["pageInfo"],
            json!({"hasPreviousPage": false, "startCursor": 0})
        );
        kept_but_ids(&format!("messages.{kind}.answer"), &query, &item.answer);

        // BY PAGES, backwards: the two numbers at the end hold one line, and the thread goes on
        // before them; then the two numbers below where that page begins.
        let (end, _) = open(
            &me,
            MESSAGES,
            &json!({"conv": conv, "last": 2, "before": null}),
        );
        let (item, says) = end.last(&me);
        let page = &says["data"]["messages"];
        assert_eq!(page["edges"].as_array().unwrap().len(), 1);
        assert_eq!(page["edges"][0]["cursor"], json!(4));
        assert_eq!(
            page["pageInfo"],
            json!({"hasPreviousPage": true, "startCursor": 3})
        );
        kept_but_ids(&format!("messages.{kind}.end.answer"), &query, &item.answer);
        let (before, request) = open(
            &me,
            MESSAGES,
            &json!({"conv": conv, "last": 2, "before": 3}),
        );
        kept(&format!("messages.{kind}.before.request"), &request);
        let (item, says) = before.last(&me);
        let page = &says["data"]["messages"];
        assert_eq!(page["edges"][0]["cursor"], json!(1));
        assert_eq!(page["edges"][1]["cursor"], json!(2));
        assert_eq!(
            page["pageInfo"],
            json!({"hasPreviousPage": true, "startCursor": 1})
        );
        kept_but_ids(
            &format!("messages.{kind}.before.answer"),
            &query,
            &item.answer,
        );

        // A REQUEST: what somebody the person has not accepted attached is not told of.
        dana.level_with(&me);
        let from_dana = dana.open_dm(user);
        dana.send_with(&from_dana, "Hello, it is Dana", None, vec![note]);
        world.settle(&[&me, &dana]);
        let (asked, _) = open(
            &me,
            MESSAGES,
            &json!({"conv": from_dana, "last": 40, "before": null}),
        );
        let (item, says) = asked.last(&me);
        let line = &says["data"]["messages"]["edges"][0]["node"];
        assert_eq!(line["text"], json!("Hello, it is Dana"));
        assert_eq!(line["attachments"], json!([]));
        kept_but_ids(
            &format!("messages.{kind}.asked.answer"),
            &query,
            &item.answer,
        );

        // A GROUP'S OWN LINES: what was done, by whom, to what.
        let garden: String = me.call(
            "create_group",
            (
                "Garden".to_string(),
                vec![BOBBY.to_string()],
                None::<chat_client_plugin::api::OutPicture>,
            ),
        );
        let (group, _) = open(
            &me,
            MESSAGES,
            &json!({"conv": garden, "last": 40, "before": null}),
        );
        let (item, says) = group.last(&me);
        let line = &says["data"]["messages"]["edges"][0]["node"];
        assert_eq!(line["kind"], json!("group"));
        assert_eq!(line["note"], json!("created"));
        assert_eq!(line["text"], json!("Garden"));
        assert_eq!(line["from"], json!(worded(user)));
        kept_but_ids(
            &format!("messages.{kind}.group.answer"),
            &query,
            &item.answer,
        );

        // NO SUCH CONVERSATION: none, and no failure.
        let (none, _) = open(
            &me,
            MESSAGES,
            &json!({"conv": "ab".repeat(16), "last": 40, "before": null}),
        );
        let (item, says) = none.last(&me);
        assert_eq!(says, json!({"data": {"messages": null}}));
        kept("messages.none.answer", &item.answer);
    });
}

#[test]
fn a_conversation_and_its_thread_fail_in_one_word_while_the_seed_is_not_open() {
    both(|_, user| {
        let world = World::new();
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        let conv = "ab".repeat(16);
        let (one, _) = open(&me, CONVERSATION, &json!({"conv": conv}));
        let (item, says) = one.last(&me);
        assert_eq!(says["data"]["conversation"], Value::Null);
        assert_eq!(says["errors"][0]["message"], json!("locked"));
        kept("conversation.locked.answer", &item.answer);
        let (lines, _) = open(
            &me,
            MESSAGES,
            &json!({"conv": conv, "last": 40, "before": null}),
        );
        let (item, says) = lines.last(&me);
        assert_eq!(says["data"]["messages"], Value::Null);
        assert_eq!(says["errors"][0]["message"], json!("locked"));
        kept("messages.locked.answer", &item.answer);
    });
}
