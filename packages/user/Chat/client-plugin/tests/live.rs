//! The plugin's live queries (`live(query)`), the part that is answered from memory alone: `status`,
//! the two lists (`conversations`, `requests`) by pages of their order, and `knocks`. A prepared query
//! is answered from what the plugin holds and answered again when what it selects is another, and
//! never otherwise. No node and no broker: a host is played here (`common`).
//!
//! EVERY TEST IS PLAYED TWICE ([`both`]): signed in with a name whose number gives the name back, and
//! with one that is hashed (its number's own text is `#` and 13 characters, not what was typed). A
//! plugin that compared an account's text with the user's name would not know its own user in the
//! second.

mod common;

use chat_client_api::live::TOO_MUCH;
use chat_client_api::{ConvInfo, ConvLine, MessageLine, PeerOut, Status};
use common::{account, name, seed, Peer, Prepared, World, NO_ANSWER, VIEW};
use psibase_client_plugin::host::Action;
use psibase_client_plugin::live::{Live, MAX_ITEM_BYTES};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const READABLE: &str = "alice-4821";
const HASHED: &str = "alexandra-longname-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";
const DANA: &str = "dana-6614";
const ERIN: &str = "erin-2290";

/// Two accounts more whose numbers do not read back: the text of each number is `#...`, which is no name.
const LONG: &str = "barnaby-longname-7302";
const LONGER: &str = "clement-longname-5503";

/// How the plugin words an account in the answer of a CALL: its number's own text (the host spells a
/// call's answer).
fn worded(user: &str) -> String {
    name(account(user))
}

/// How a LIVE answer says the account that a call's answer words as `text`: by its NAME, which the host
/// gives for its number. (The people of this file are the chain's accounts; any other text stands.)
fn named(text: &str) -> String {
    [READABLE, HASHED, BOBBY, CAROL, DANA, ERIN, LONG, LONGER]
        .into_iter()
        .find(|known| worded(known) == text)
        .unwrap_or(text)
        .to_string()
}

fn both(test: fn(&str)) {
    assert_eq!(worded(READABLE), READABLE);
    assert!(worded(HASHED).starts_with('#') && worded(HASHED) != HASHED);
    test(READABLE);
    test(HASHED);
}

const STATUS: &str =
    "{ status { user unlocked published mismatch keyVersion device introducer pending } }";
const LINE: &str = "conv group peer title lastText lastAtMs lastFrom unread request safetyChanged online waiting picture";

/// A live query that a view has open.
struct Open {
    request: u64,
    query: Prepared,
}

fn open_from(peer: &Peer, origin: &'static str, from: &'static str, text: &str) -> Open {
    open_with(peer, origin, from, text, "{}")
}

/// The same, of a query with parameters: `values` are theirs (JSON).
fn open_with(
    peer: &Peer,
    origin: &'static str,
    from: &'static str,
    text: &str,
    values: &str,
) -> Open {
    let query = Prepared::new(text);
    let bytes = query.request(values);
    let request = peer.on(move |host| host.open(origin, from, bytes));
    Open { request, query }
}

/// Chat's own view opens a query.
fn open(peer: &Peer, text: &str) -> Open {
    open_from(peer, "chat", VIEW, text)
}

impl Open {
    /// The items that came since this was last asked.
    fn items(&self, peer: &Peer) -> Vec<Live> {
        let request = self.request;
        peer.on(move |host| host.items(request))
    }
    /// THE ONE item that came since this was last asked.
    #[track_caller]
    fn item(&self, peer: &Peer) -> Live {
        let mut items = self.items(peer);
        assert_eq!(
            items.len(),
            1,
            "one answer: {items:?}; the query ended: {:?}",
            self.ended(peer)
        );
        items.remove(0)
    }
    /// What that one item says.
    #[track_caller]
    fn said(&self, peer: &Peer) -> Value {
        self.query.read(&self.item(peer).answer)
    }
    /// The last of the items that came since this was last asked (a call that does several things
    /// may be answered at each), and that no two of them in a row say the same.
    #[track_caller]
    fn last(&self, peer: &Peer) -> (Live, Value) {
        let items = self.items(peer);
        assert!(
            items.windows(2).all(|pair| pair[0] != pair[1]),
            "the same item twice: {items:?}"
        );
        let last = items.last().expect("an answer").clone();
        let says = self.query.read(&last.answer);
        (last, says)
    }
    #[track_caller]
    fn nothing(&self, peer: &Peer) {
        let items = self.items(peer);
        assert!(
            items.is_empty(),
            "nothing changed, and this came: {items:?}"
        );
    }
    /// Why the query ended, if it has.
    fn ended(&self, peer: &Peer) -> Option<String> {
        let request = self.request;
        peer.on(move |host| host.ended.get(&request).cloned())
    }
}

fn status_json(status: &Status) -> Value {
    json!({
        "user": status.user,
        "unlocked": status.unlocked,
        "published": status.published,
        "mismatch": status.mismatch,
        "keyVersion": status.key_version,
        "device": status.device,
        "introducer": status.introducer,
        "pending": status.pending,
    })
}

/// A row of a list as a LIVE answer says it, from what the call says: each account by its name. (A
/// group's title is what somebody gave it, and no account.)
fn line_json(line: &ConvLine) -> Value {
    json!({
        "conv": line.conv,
        "group": line.group,
        "peer": line.peer.as_deref().map(named),
        "title": if line.group { line.title.clone() } else { named(&line.title) },
        "lastText": line.last_text,
        "lastAtMs": line.last_at_ms,
        "lastFrom": line.last_from.as_deref().map(named),
        "unread": line.unread,
        "request": line.request,
        "safetyChanged": line.safety_changed,
        "online": line.online,
        "waiting": line.waiting,
        "picture": line.picture,
    })
}

/// The conversations of a list's answer, by their ids.
fn convs_of(list: &Value) -> Vec<String> {
    list["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|node| node["conv"].as_str().unwrap().to_string())
        .collect()
}

/// A device of `user` whose keys are on the chain, with `people` on the chain too.
fn me_and(world: &World, user: &str, people: &[&str]) -> (Peer, Vec<Peer>) {
    let me = world.member(user);
    let others = people.iter().map(|who| world.member(who)).collect();
    (me, others)
}

// ------------------------------------------------------------------ status

#[test]
fn the_status_is_answered_before_the_seed_is_open_and_again_at_each_thing_that_changes_it() {
    both(|user| {
        let world = World::new();
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        let status = open(&me, STATUS);
        // BEFORE THE SEED IS OPEN: who is signed in, and nothing else is known.
        let first = status.item(&me);
        assert_eq!(
            (first.block, first.pending, first.followed),
            (0, false, true)
        );
        assert_eq!(
            status.query.read(&first.answer),
            json!({"data": {"status": {"user": user, "unlocked": false, "published": false, "mismatch": false,
                "keyVersion": 0, "device": "", "introducer": "none", "pending": 0}}})
        );
        status.nothing(&me);

        // THE SEED IS OPENED: said, with the device's id.
        let unlocked = me.unlock();
        assert!(unlocked.unlocked && unlocked.device.len() == 32 && !unlocked.published);
        assert_eq!(
            status.last(&me).1,
            json!({"data": {"status": status_json(&unlocked)}})
        );

        // THE KEYS ARE PUBLISHED: said, with the version of the chain's row.
        let published = me.publish();
        assert!(published.published && published.key_version == 1);
        assert_eq!(
            status.last(&me).1,
            json!({"data": {"status": status_json(&published)}})
        );

        // THE PAGE SAYS HOW INTRODUCTIONS TRAVEL: said.
        me.done("intro_state", (true,));
        let travels = me.status();
        assert_ne!(travels.introducer, "none");
        assert_eq!(
            status.said(&me),
            json!({"data": {"status": status_json(&travels)}})
        );
        // A call that changes nothing of it: nothing is said.
        me.done("intro_state", (true,));
        let _: Status = me.call("status", ());
        status.nothing(&me);

        // THE DEVICE IS SWITCHED ON AGAIN and its seed is not open yet: the device's id is the one it
        // kept, read from this device's own table.
        let device = travels.device.clone();
        let me = Peer::start(&world.chain, user, me.stop());
        let status = open(&me, STATUS);
        let kept = status.said(&me);
        assert_eq!(kept["data"]["status"]["device"], json!(device));
        assert_eq!(kept["data"]["status"]["unlocked"], json!(false));
    });
}

/// What a query of the count of waiting work says where it is `count`.
fn waiting(count: u32) -> Value {
    json!({"data": {"status": {"pending": count}}})
}

/// A first mail from `from` comes to `me`: its acknowledgement is owed the chain, and the open query
/// `waits` says the count, which is returned. (Nothing else is owed: the transaction that acknowledges
/// it is that acknowledgement alone.)
fn a_mail_comes(me: &Peer, from: &Peer, waits: &Open) -> u32 {
    assert_eq!(waits.said(me), waiting(0));
    let conv = from.open_dm(&me.user);
    from.send(&conv, "Are you there?");
    assert!(me.on(|host| host.pump()));
    let owed = me.status().pending;
    assert!(owed > 0);
    assert_eq!(waits.last(me).1, waiting(owed));
    owed
}

/// Another device of the account acknowledges every mail of its inbox: its transaction, as the chain
/// applies it. The device `me` hears of it by the chain's event.
fn another_device_acknowledges(world: &World, me: &Peer) {
    let applied = world.chain(|chain| {
        let ack = Action {
            method: "ack".to_string(),
            data: psio::to_pssz(&(chain.inbox(&me.user),)),
        };
        chain.apply(&me.user, &[ack])
    });
    assert_eq!(applied, Ok(()));
    assert!(me.on(|host| host.pump()));
    assert_eq!(me.status().pending, 0);
}

#[test]
fn work_that_waits_for_a_transaction_is_said_when_it_comes_and_when_it_is_done() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY]);
        let waits = open(&me, "{ status { pending } }");
        // A mail comes: its acknowledgement is owed the chain, and no page has called `sync` yet.
        a_mail_comes(&me, &others[0], &waits);

        // The page calls `sync`: the work is done, and that is said though no conversation changed.
        assert!(me.on(|host| host.page()));
        assert_eq!(me.status().pending, 0);
        assert_eq!(waits.last(&me).1, waiting(0));
        waits.nothing(&me);
    });
}

#[test]
fn an_acknowledgement_the_chain_refused_is_said_as_owed_again() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY]);
        let waits = open(&me, "{ status { pending } }");
        let owed = a_mail_comes(&me, &others[0], &waits);

        // The chain refuses the acknowledgement and the mail is still in the inbox: while the
        // transaction was on its way nothing waited, and now the same work waits again.
        world.chain(|chain| chain.refuse_next = Some("no such mail".to_string()));
        assert!(me.on(|host| host.page()));
        assert_eq!(me.status().pending, owed);
        assert_eq!(waits.last(&me).1, waiting(owed));

        // The view is asked to `sync` again, and that one is applied.
        world.settle(&[&me, &others[0]]);
        assert_eq!(me.status().pending, 0);
        assert_eq!(waits.last(&me).1, waiting(0));
        waits.nothing(&me);
    });
}

#[test]
fn work_that_another_device_of_the_account_did_is_said_as_done() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY]);
        let waits = open(&me, "{ status { pending } }");
        a_mail_comes(&me, &others[0], &waits);

        // No page of this device called `sync`, and no conversation changed.
        another_device_acknowledges(&world, &me);
        assert_eq!(waits.last(&me).1, waiting(0));
        waits.nothing(&me);
    });
}

#[test]
fn work_put_back_because_the_node_did_not_answer_is_said_and_so_is_its_end() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY]);
        let waits = open(&me, "{ status { pending } }");
        let owed = a_mail_comes(&me, &others[0], &waits);

        // The page's `sync` gets no answer from the node (not the chain's no): the work stays owed.
        let synced = me.on(|host| {
            host.no_reply_next = true;
            host.raw("sync", psio::to_pssz(&()))
        });
        assert!(synced.is_err(), "{synced:?}");
        assert_eq!(me.status().pending, owed);
        assert_eq!(waits.last(&me).1, waiting(owed));

        // Then another device of the account acknowledges the mail: nothing waits here any more.
        another_device_acknowledges(&world, &me);
        assert_eq!(waits.last(&me).1, waiting(0));
        waits.nothing(&me);
    });
}

// ------------------------------------------------------------------- lists

fn list(field: &str, arguments: &str) -> String {
    format!(
        "{{ {field}{arguments} {{ nodes {{ {LINE} }} edges {{ cursor node {{ conv }} }} \
         pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }} }} }}"
    )
}

/// What the call `conversations` says of the lines `convs`, in that order, as a list's nodes.
fn lines_json(peer: &Peer, convs: &[&String]) -> Value {
    let all = peer.convs();
    Value::Array(
        convs
            .iter()
            .map(|conv| {
                line_json(
                    all.iter()
                        .find(|line| &&line.conv == conv)
                        .expect("the conversation"),
                )
            })
            .collect(),
    )
}

#[test]
fn the_lists_are_pages_of_an_order_that_follows_each_conversation() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY, CAROL, DANA, ERIN]);
        let (bobby, carol, dana, erin) = (&others[0], &others[1], &others[2], &others[3]);
        let _ = (bobby, carol);
        // Two conversations the person began: the one written in last stands first.
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "one");
        let with_carol = me.open_dm(CAROL);
        me.send(&with_carol, "two");
        world.settle(&[&me]);

        let all = open(&me, &list("conversations", "(first: 10)"));
        let said = all.said(&me);
        let page = &said["data"]["conversations"];
        assert_eq!(page["nodes"], lines_json(&me, &[&with_carol, &with_bobby]));
        assert_eq!(page["nodes"][0]["peer"], json!(CAROL));
        assert_eq!(page["nodes"][0]["lastFrom"], json!(user));
        assert_eq!(
            page["pageInfo"],
            json!({"hasPreviousPage": false, "hasNextPage": false,
                "startCursor": page["edges"][0]["cursor"], "endCursor": page["edges"][1]["cursor"]})
        );
        // A CURSOR IS THE PLACE: the time the last line says and the conversation, 24 bytes (as JSON
        // shows bytes: 48 hex digits, the letters capital).
        let carols = page["edges"][0]["cursor"].as_str().unwrap().to_string();
        let time = page["nodes"][0]["lastAtMs"].as_u64().unwrap();
        assert_eq!(carols, format!("{time:016X}{}", with_carol.to_uppercase()));

        // BY PAGES: the first row, and what stands after its place.
        let top = open(&me, &list("conversations", "(first: 1)"));
        let page = top.said(&me)["data"]["conversations"].clone();
        assert_eq!(convs_of(&page), [with_carol.clone()]);
        assert_eq!(
            page["pageInfo"],
            json!({"hasPreviousPage": false, "hasNextPage": true, "startCursor": carols, "endCursor": carols})
        );
        let rest = open(
            &me,
            &list("conversations", &format!("(first: 1, after: \"{carols}\")")),
        );
        let page = rest.said(&me)["data"]["conversations"].clone();
        assert_eq!(convs_of(&page), [with_bobby.clone()]);
        assert_eq!(
            (
                &page["pageInfo"]["hasPreviousPage"],
                &page["pageInfo"]["hasNextPage"]
            ),
            (&json!(true), &json!(false))
        );
        // Nobody is a request, and that list says so.
        let asked = open(&me, &list("requests", "(first: 10)"));
        assert_eq!(
            convs_of(&asked.said(&me)["data"]["requests"]),
            Vec::<String>::new()
        );

        // A LINE MORE in the older one: it stands first now, in every open query that shows it.
        me.send(&with_bobby, "three");
        world.settle(&[&me]);
        let page = all.last(&me).1["data"]["conversations"].clone();
        assert_eq!(page["nodes"], lines_json(&me, &[&with_bobby, &with_carol]));
        assert_eq!(
            convs_of(&top.last(&me).1["data"]["conversations"]),
            [with_bobby.clone()]
        );
        // After the place Carol's conversation stood at stands nothing now: the other went before it.
        assert_eq!(
            convs_of(&rest.last(&me).1["data"]["conversations"]),
            Vec::<String>::new()
        );
        asked.nothing(&me);

        // SOMEBODY THE PERSON HAS NOT ACCEPTED writes: a request, in its own list and not in the other.
        // (Her clock is a second past the person's: what she writes says the latest time.)
        dana.level_with(&me);
        dana.wait(1_000);
        let from_dana = dana.open_dm(user);
        dana.send(&from_dana, "Hello, it is Dana");
        world.settle(&[&me, dana]);
        let page = asked.last(&me).1["data"]["requests"].clone();
        assert_eq!(page["nodes"], lines_json(&me, &[&from_dana]));
        assert_eq!(page["nodes"][0]["request"], json!(true));
        assert_eq!(page["nodes"][0]["lastFrom"], json!(DANA));
        all.nothing(&me);
        top.nothing(&me);

        // ACCEPTED: it is a conversation from then on, where its time puts it (the latest: first).
        me.done("accept_request", (from_dana.clone(),));
        world.settle(&[&me, dana]);
        assert_eq!(
            convs_of(&asked.last(&me).1["data"]["requests"]),
            Vec::<String>::new()
        );
        let page = all.last(&me).1["data"]["conversations"].clone();
        assert_eq!(
            page["nodes"],
            lines_json(&me, &[&from_dana, &with_bobby, &with_carol])
        );
        assert_eq!(
            convs_of(&top.last(&me).1["data"]["conversations"]),
            [from_dana.clone()]
        );

        // DECLINED: it is in neither.
        erin.level_with(dana);
        erin.wait(1_000);
        let from_erin = erin.open_dm(user);
        erin.send(&from_erin, "Hello, it is Erin");
        world.settle(&[&me, erin]);
        assert_eq!(
            convs_of(&asked.last(&me).1["data"]["requests"]),
            [from_erin.clone()]
        );
        me.done("decline_request", (from_erin.clone(),));
        world.settle(&[&me, erin]);
        assert_eq!(
            convs_of(&asked.last(&me).1["data"]["requests"]),
            Vec::<String>::new()
        );
        all.nothing(&me);

        // A place of one list is a place of the other too: the requests after where Carol's
        // conversation stood are those that say an earlier time (none).
        let after = open(&me, &list("requests", &format!("(after: \"{carols}\")")));
        assert_eq!(
            convs_of(&after.said(&me)["data"]["requests"]),
            Vec::<String>::new()
        );

        // AS A VIEW PAGES: one query with a parameter, of the cursor's type; each page is asked with
        // the place the page before it ended at, handed back as it came.
        let paged = format!(
            "query($after: Place) {}",
            list("conversations", "(first: 2, after: $after)")
        );
        let (mut seen, mut after, mut pages) = (Vec::new(), Value::Null, 0);
        loop {
            let values = json!({ "after": after }).to_string();
            let page = open_with(&me, "chat", VIEW, &paged, &values).said(&me)["data"]
                ["conversations"]
                .clone();
            seen.extend(convs_of(&page));
            pages += 1;
            if page["pageInfo"]["hasNextPage"] != json!(true) {
                break;
            }
            after = page["pageInfo"]["endCursor"].clone();
            assert!(pages < 5, "{seen:?}");
        }
        assert_eq!(
            (seen, pages),
            (
                vec![from_dana.clone(), with_bobby.clone(), with_carol.clone()],
                2
            )
        );

        // WHAT IS NOT 24 BYTES IS NO PLACE: such a query is refused where it is prepared, written
        // in its text or given as the parameter's value, and the plugin is not asked.
        let paged = Prepared::new(&paged);
        for wrong in ["zz", &carols[2..], &format!("{carols}00")] {
            let text = list("conversations", &format!("(after: \"{wrong}\")"));
            let values = json!({ "after": wrong }).to_string();
            assert!(
                Prepared::fitting(&text).is_err() && paged.request_of(&values).is_err(),
                "{wrong}: in the text {:?}, as a value {:?}",
                Prepared::fitting(&text).err(),
                paged.request_of(&values).err()
            );
        }
    });
}

#[test]
fn a_page_is_thirty_rows_where_no_number_is_given_and_never_more_than_a_hundred() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let mut began = Vec::new();
        for n in 0..101 {
            let who = format!("writer-{}", 1000 + n);
            world.account(&who);
            began.push(me.open_dm(&who));
        }
        // (None of them says a time: they stand by their ids, as the call lists its first hundred.)
        let mut order = began;
        order.sort();
        let listed: Vec<String> = me.convs().into_iter().map(|line| line.conv).collect();
        assert_eq!(listed, order[..100]);
        let rows = |arguments: &str| {
            let query = open(&me, &format!("{{ conversations{arguments} {{ nodes {{ conv }} pageInfo {{ hasNextPage }} }} }}"));
            let page = query.said(&me)["data"]["conversations"].clone();
            (
                convs_of(&page),
                page["pageInfo"]["hasNextPage"] == json!(true),
            )
        };
        assert_eq!(rows(""), (order[..30].to_vec(), true));
        assert_eq!(rows("(first: 100)"), (order[..100].to_vec(), true));
        assert_eq!(rows("(first: 1000)"), (order[..100].to_vec(), true));
        assert_eq!(rows("(first: 0)"), (Vec::new(), true));
        assert_eq!(rows("(first: -3)"), (Vec::new(), true));
    });
}

#[test]
fn a_message_on_its_way_to_the_chain_marks_the_answers_that_show_its_conversation() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY, CAROL]);
        let with_carol = me.open_dm(CAROL);
        me.send(&with_carol, "Earlier");
        world.settle(&[&me]);
        let with_bobby = me.open_dm(BOBBY);
        let shown = open(
            &me,
            "{ conversations(first: 5) { nodes { conv lastText } } }",
        );
        let other = open(&me, "{ requests(first: 5) { nodes { conv } } }");
        let who = open(&me, "{ status { user } }");
        // (A page of one row that begins a millisecond after the time of Carol's conversation: hers, and
        // none that says a later time.)
        let place = format!(
            "{:016x}{}",
            me.conv(&with_carol).unwrap().last_at_ms + 1,
            "0".repeat(32)
        );
        let older = open(
            &me,
            &format!("{{ conversations(first: 1, after: \"{place}\") {{ nodes {{ conv }} }} }}"),
        );
        assert_eq!(
            older.query.read(&older.item(&me).answer)["data"]["conversations"]["nodes"],
            json!([{"conv": with_carol}])
        );
        assert!(!shown.item(&me).pending && !other.item(&me).pending && !who.item(&me).pending);

        // Written, and its transaction is not signed yet: the list says the line, marked.
        let held = me.send_held(&with_bobby, "On my way");
        let (item, says) = shown.last(&me);
        assert_eq!(
            says["data"]["conversations"]["nodes"][0]["lastText"],
            json!("On my way")
        );
        assert!(item.pending, "on its way");
        // (An answer that does not show the conversation is not marked, and is not said again.)
        other.nothing(&me);
        who.nothing(&me);
        older.nothing(&me);

        // The chain has it: the same line, no longer marked.
        me.release(held).unwrap();
        let (item, says) = shown.last(&me);
        assert_eq!(
            says["data"]["conversations"]["nodes"][0]["lastText"],
            json!("On my way")
        );
        assert!(!item.pending);
        other.nothing(&me);
    });
}

// ------------------------------------------------------------------ knocks

#[test]
fn somebody_who_knocks_is_said_once_also_while_the_seed_is_not_open() {
    both(|user| {
        let world = World::new();
        let writer = world.member(BOBBY);
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        let knocks = open(&me, "{ knocks }");
        assert_eq!(knocks.said(&me), json!({"data": {"knocks": []}}));

        // Bobby writes to the account, which has no chat key: one knock leaves, and the page hands it in.
        let conv = writer.open_dm(user);
        writer.send(&conv, "Do you have Chat?");
        let out: Vec<PeerOut> = writer.call("knocks_out", ());
        assert_eq!(out.len(), 1);
        let knock = (
            BOBBY.to_string(),
            "00000000000000a1".to_string(),
            out[0].bytes.clone(),
        );
        me.done("peer_in", knock.clone());
        assert_eq!(knocks.said(&me), json!({"data": {"knocks": [BOBBY]}}));
        // The same knock again is nothing new.
        me.done("peer_in", knock);
        knocks.nothing(&me);
    });
}

// ----------------------------------------------------- whose, and for whom

#[test]
fn while_the_seed_is_not_open_the_lists_fail_as_locked_and_are_answered_when_it_is_opened() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "Kept on this device");
        world.settle(&[&me]);
        // Switched on again: the store is there, the seed is not open.
        let me = Peer::start(&world.chain, user, me.stop());
        let both_lists = open(
            &me,
            "{ conversations { nodes { conv } } requests { nodes { conv } } knocks }",
        );
        let said = both_lists.said(&me);
        assert_eq!(
            said["data"],
            json!({"conversations": null, "requests": null, "knocks": []})
        );
        let reasons: Vec<&str> = said["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|error| error["message"].as_str().unwrap())
            .collect();
        assert_eq!(reasons, ["locked", "locked"]);

        me.unlock();
        let (_, said) = both_lists.last(&me);
        assert_eq!(
            said,
            json!({"data": {"conversations": {"nodes": [{"conv": with_bobby}]}, "requests": {"nodes": []}, "knocks": []}})
        );
    });
}

#[test]
fn another_account_signed_in_is_answered_nothing_of_the_account_whose_seed_is_open() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        world.account(CAROL);
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "For my eyes");
        world.settle(&[&me]);
        let mine = me.status();
        let query = open(
            &me,
            &format!(
                "{{ conversations {{ nodes {{ conv }} }} {} }}",
                &STATUS[1..STATUS.len() - 1]
            ),
        );
        let said = query.said(&me);
        assert_eq!(
            said["data"]["conversations"]["nodes"],
            json!([{"conv": with_bobby}])
        );
        assert_eq!(said["data"]["status"], status_json(&mine));

        // Carol signs in to the same instance: the open query is answered again, and says nothing the
        // plugin holds of the first account: who is signed in, how introductions travel, and no more.
        me.on(|host| host.sign_in(CAROL));
        let (_, said) = query.last(&me);
        assert_eq!(said["data"]["conversations"], Value::Null);
        assert_eq!(said["errors"][0]["message"], json!("locked"));
        assert_eq!(
            said["data"]["status"],
            json!({"user": CAROL, "unlocked": false, "published": false, "mismatch": false, "keyVersion": 0,
                "device": "", "introducer": mine.introducer, "pending": 0})
        );

        // The first account again. ITS SEED IS NOT OPEN ANY MORE: it was dropped when Carol signed in.
        // The open query says so, and nothing of what was held.
        let owner = user.to_string();
        me.on(move |host| host.sign_in(&owner));
        let (_, said) = query.last(&me);
        assert_eq!(said["data"]["conversations"], Value::Null);
        assert_eq!(said["errors"][0]["message"], json!("locked"));
        assert_eq!(said["data"]["status"]["unlocked"], json!(false));

        // It opens its seed as at a first use: what it has is said again.
        let _: Status = me.call("unlock", (seed(user),));
        let (_, said) = query.last(&me);
        assert_eq!(
            said["data"]["conversations"]["nodes"],
            json!([{"conv": with_bobby}])
        );
        assert_eq!(said["data"]["status"]["unlocked"], json!(true));
    });
}

#[test]
fn only_chats_own_view_opens_a_live_query() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        for (origin, from) in [
            ("www", "www/view"),
            ("shop", "shop"),
            ("shop", "shop/view"),
            ("chat", "shop"),
        ] {
            let refused = open_from(&me, origin, from, "{ knocks }");
            assert!(refused.items(&me).is_empty(), "{origin} {from}");
            assert_eq!(
                refused.ended(&me).as_deref(),
                Some("this is for the Chat app's own view"),
                "{origin} {from}"
            );
        }
        let own = open(&me, "{ knocks }");
        assert_eq!(own.said(&me), json!({"data": {"knocks": []}}));
        assert_eq!(own.ended(&me), None);
    });
}

#[test]
fn a_query_that_was_let_go_of_is_answered_no_more() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let kept = open(&me, "{ conversations { nodes { conv } } }");
        let gone = open(&me, "{ conversations { nodes { conv } } }");
        assert_eq!(kept.item(&me), gone.item(&me));
        let request = gone.request;
        me.on(move |host| host.withdraw(request));
        let with_bobby = me.open_dm(BOBBY);
        assert_eq!(
            kept.last(&me).1["data"]["conversations"]["nodes"],
            json!([{"conv": with_bobby}])
        );
        gone.nothing(&me);
        assert_eq!(gone.ended(&me), None);
    });
}

// ---------------------------------------------------------------- followed

#[test]
fn an_item_says_whether_the_node_sends_the_services_events_now() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let query = open(&me, "{ knocks }");
        assert!(query.item(&me).followed);
        // The node ends the subscription and has no room for the next: said, though the answer is the same.
        me.on(|host| host.drop_subscription());
        let item = query.item(&me);
        assert!(!item.followed);
        assert_eq!(
            query.query.read(&item.answer),
            json!({"data": {"knocks": []}})
        );
        // It answers the subscription that waited: said.
        me.on(|host| host.resume_subscription());
        assert!(query.item(&me).followed);
        query.nothing(&me);
    });
}

// ------------------------------------------------------- one conversation

const INFO: &str = "conv group title admin members { account name nickname avatar online } request safetyChanged draft left picture direct";
const MESSAGE: &str = "id from mine sentMs kind text replyTo replyPreview reactions { emoji by } attachments { index name mime size } state note";

/// A conversation as a LIVE answer says it, from what the call says: each account by its name.
fn info_json(info: &ConvInfo) -> Value {
    json!({
        "conv": info.conv,
        "group": info.group,
        "title": if info.group { info.title.clone() } else { named(&info.title) },
        "admin": info.admin.as_deref().map(named),
        "members": info.members.iter().map(|member| json!({
            "account": named(&member.account),
            "name": member.name,
            "nickname": member.nickname,
            "avatar": member.avatar,
            "online": member.online,
        })).collect::<Vec<_>>(),
        "request": info.request,
        "safetyChanged": info.safety_changed,
        "draft": info.draft,
        "left": info.left,
        "picture": info.picture,
        "direct": info.direct,
    })
}

/// A line as a LIVE answer says it, from what the call says: each account by its name.
fn message_json(line: &MessageLine) -> Value {
    json!({
        "id": line.id,
        "from": named(&line.from),
        "mine": line.mine,
        "sentMs": line.sent_ms,
        "kind": line.kind,
        "text": line.text,
        "replyTo": line.reply_to,
        "replyPreview": line.reply_preview,
        "reactions": line.reactions.iter().map(|reaction| json!({
            "emoji": reaction.emoji,
            "by": reaction.by.iter().map(|by| named(by)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "attachments": line.attachments.iter().map(|file| json!({
            "index": file.index,
            "name": file.name,
            "mime": file.mime,
            "size": file.size,
        })).collect::<Vec<_>>(),
        "state": line.state,
        "note": line.note,
    })
}

fn messages_json(lines: &[MessageLine]) -> Value {
    Value::Array(lines.iter().map(message_json).collect())
}

/// A query of one conversation.
fn info_of(conv: &str) -> String {
    format!("{{ conversation(conv: \"{conv}\") {{ {INFO} }} }}")
}

/// A query of a conversation's lines.
fn thread(conv: &str, arguments: &str) -> String {
    format!(
        "{{ messages(conv: \"{conv}\"{arguments}) {{ nodes {{ {MESSAGE} }} edges {{ cursor node {{ id }} }} \
         pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }} }} }}"
    )
}

/// What a query of a conversation's lines says where they are `lines`, numbered from `first`.
fn thread_json(lines: &[MessageLine], first: u32, above: bool, below: bool) -> Value {
    let edges: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(at, line)| json!({"cursor": first + at as u32, "node": {"id": line.id}}))
        .collect();
    let (start, end) = if lines.is_empty() {
        (Value::Null, Value::Null)
    } else {
        (json!(first), json!(first + lines.len() as u32 - 1))
    };
    json!({"data": {"messages": {
        "nodes": messages_json(lines),
        "edges": edges,
        "pageInfo": {"hasPreviousPage": above, "hasNextPage": below, "startCursor": start, "endCursor": end},
    }}})
}

#[test]
fn a_conversation_is_answered_from_what_is_held_and_again_when_it_is_another() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY, CAROL]);
        let with_bobby = me.open_dm(BOBBY);
        let club: String = me.call(
            "create_group",
            (
                "Club".to_string(),
                vec![BOBBY.to_string(), CAROL.to_string()],
                None::<chat_client_plugin::api::OutPicture>,
            ),
        );
        let (info, group) = (open(&me, &info_of(&with_bobby)), open(&me, &info_of(&club)));
        let (of_two, of_group) = (info.said(&me), group.said(&me));
        // Each as the call says it.
        assert_eq!(
            (
                &of_two["data"]["conversation"],
                &of_group["data"]["conversation"]
            ),
            (
                &info_json(&me.info(&with_bobby)),
                &info_json(&me.info(&club))
            )
        );
        // Of two: the other account. A group: its members, the user among them, and its admin.
        assert_eq!(
            of_two["data"]["conversation"]["members"][0]["account"],
            json!(BOBBY)
        );
        let members = of_group["data"]["conversation"]["members"]
            .as_array()
            .unwrap();
        assert_eq!(members.len(), 3);
        assert_eq!(of_group["data"]["conversation"]["admin"], json!(user));

        // What the person writes and has not sent is said.
        me.done("set_draft", (with_bobby.clone(), "Half a li".to_string()));
        assert_eq!(
            info.last(&me).1["data"]["conversation"]["draft"],
            json!("Half a li")
        );
        // The group renamed: said again.
        me.done("rename_group", (club.clone(), "Hiking club".to_string()));
        assert_eq!(
            group.last(&me).1["data"]["conversation"]["title"],
            json!("Hiking club")
        );

        // No such conversation, and a text that is no id: null, and no failure.
        for conv in ["0".repeat(32), "the one with bobby".to_string()] {
            let none = open(&me, &info_of(&conv));
            assert_eq!(
                none.said(&me),
                json!({"data": {"conversation": null}}),
                "{conv}"
            );
        }
    });
}

#[test]
fn opening_a_conversation_is_the_views_word_and_what_it_brings_is_said() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "Hello");
        // Profiles answers Chat (the list of people the account talks to is the first read).
        me.on(|host| host.profiles = Some([(BOBBY.to_string(), "Bobby".to_string())].into()));
        let _: Vec<chat_client_plugin::api::Person> = me.call("people", (String::new(),));
        let asked = me.on(|host| host.profiles_asked);

        let info = open(&me, &info_of(&with_bobby));
        assert_eq!(
            info.said(&me)["data"]["conversation"]["members"],
            json!([{"account": BOBBY, "name": "Bobby", "nickname": "", "avatar": format!("/avatar/{BOBBY}"), "online": false}])
        );

        // Profiles says another name later, and what is held is no longer fresh. The view says
        // that it opened the conversation: Profiles is asked, and the open query says the name.
        me.on(|host| host.profiles = Some([(BOBBY.to_string(), "Robert".to_string())].into()));
        me.wait(120_000);
        me.done("opened", (with_bobby.clone(),));
        assert_eq!(me.on(|host| host.profiles_asked), asked + 1);
        assert_eq!(
            info.last(&me).1["data"]["conversation"]["members"][0]["name"],
            json!("Robert")
        );

        // Only for a conversation there is.
        assert!(me.try_done("opened", ("0".repeat(32),)).is_err());
        // And only by Chat's own view.
        let conv = with_bobby.clone();
        let refused = me
            .on(move |host| host.raw_from("shop", "shop/view", "opened", psio::to_pssz(&(conv,))));
        assert_eq!(
            refused.err().as_deref(),
            Some("this is for the Chat app's own view")
        );
    });
}

#[test]
fn profiles_is_asked_about_an_account_by_the_text_of_its_number_whatever_its_name_is() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[LONG]);
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "Hello");
        // The other account's number does not read back as its name: its text is `#...`. That text
        // is what Profiles is asked by, and what it says is held under it.
        let number = worded(LONG);
        assert!(number.starts_with('#'));
        let says = |name: &str| Some([(number.clone(), name.to_string())].into());
        let first = says("Barnaby");
        me.on(move |host| host.profiles = first);
        let _: Vec<chat_client_plugin::api::Person> = me.call("people", (String::new(),));

        // The live answer says the account by its NAME, and of it what Profiles said.
        let info = open(&me, &info_of(&with_long));
        assert_eq!(
            info.said(&me)["data"]["conversation"]["members"],
            json!([{"account": LONG, "name": "Barnaby", "nickname": "", "avatar": format!("/avatar/{number}"), "online": false}])
        );

        // Profiles says another name later, and the view says that it opened the conversation: now
        // that the plugin has the account's name, Profiles is still asked by the number's text.
        let later = says("Barney");
        me.on(move |host| host.profiles = later);
        me.wait(120_000);
        me.done("opened", (with_long.clone(),));
        assert_eq!(
            info.last(&me).1["data"]["conversation"]["members"][0]["name"],
            json!("Barney")
        );
    });
}

// ------------------------------------------------------------------ lines

#[test]
fn the_lines_are_pages_by_their_numbers() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let conv = me.open_dm(BOBBY);
        // (105 lines: four chunks, and more than a page holds.)
        for n in 0..105 {
            me.send(&conv, &format!("Line {n}"));
        }
        let all: Vec<MessageLine> = me
            .call::<_, Connection<MessageLine>>("messages", (conv.clone(), Page::first(100)))
            .edges
            .into_iter()
            .map(|edge| edge.node)
            .chain(me.lines(&conv).into_iter().skip(95))
            .collect();

        // No number: the thirty newest, the oldest of them first.
        let newest = open(&me, &thread(&conv, ""));
        assert_eq!(newest.said(&me), thread_json(&all[75..], 75, true, false));
        // The page above it: before its first line.
        let above = open(&me, &thread(&conv, ", last: 40, before: 75"));
        assert_eq!(above.said(&me), thread_json(&all[35..75], 35, true, true));
        // Never more than a hundred.
        let most = open(&me, &thread(&conv, ", last: 1000"));
        assert_eq!(most.said(&me), thread_json(&all[5..], 5, true, false));
        // The first lines: nothing above them.
        let oldest = open(&me, &thread(&conv, ", last: 100, before: 3"));
        assert_eq!(oldest.said(&me), thread_json(&all[..3], 0, false, true));
        // None, and a negative number is none.
        for arguments in [", last: 0", ", last: -3"] {
            let none = open(&me, &thread(&conv, arguments));
            assert_eq!(none.said(&me), thread_json(&[], 0, true, false));
        }

        // A number past the newest line is the end: the newest lines.
        let past = open(&me, &thread(&conv, ", before: 4000000000"));
        assert_eq!(past.said(&me), thread_json(&all[75..], 75, true, false));
        // No such conversation: null, and no failure.
        let nowhere = open(&me, &thread(&"0".repeat(32), ""));
        assert_eq!(nowhere.said(&me), json!({"data": {"messages": null}}));

        // A line deleted for the person keeps its number and is not among the lines.
        me.done("delete_for_me", (conv.clone(), all[1].id.clone()));
        let mut left = all[..3].to_vec();
        left.remove(1);
        let (_, said) = oldest.last(&me);
        assert_eq!(
            said["data"]["messages"],
            json!({
                "nodes": messages_json(&left),
                "edges": [{"cursor": 0, "node": {"id": all[0].id}}, {"cursor": 2, "node": {"id": all[2].id}}],
                "pageInfo": {"hasPreviousPage": false, "hasNextPage": true, "startCursor": 0, "endCursor": 2},
            })
        );
    });
}

#[test]
fn a_thread_says_a_line_on_its_way_and_then_that_the_chain_has_it() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let conv = me.open_dm(BOBBY);
        let lines = open(&me, &thread(&conv, ""));
        assert_eq!(lines.said(&me), thread_json(&[], 0, false, false));

        // A line on its way to the chain: said, and the item is marked.
        let held = me.send_held(&conv, "Are you there?");
        let (item, says) = lines.last(&me);
        assert_eq!(
            (&says["data"]["messages"]["nodes"][0]["state"], item.pending),
            (&json!("sending"), true)
        );
        // The chain has it: the line as the call says it now, and the item is not marked.
        me.release(held).unwrap();
        let (item, says) = lines.last(&me);
        assert_eq!(
            (
                says == thread_json(&me.lines(&conv), 0, false, false),
                &says["data"]["messages"]["nodes"][0]["state"],
                item.pending
            ),
            (true, &json!("sent"), false),
            "{says}"
        );
    });
}

#[test]
fn what_changes_in_another_conversation_reads_nothing_of_this_one() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY, CAROL]);
        let carol = &others[1];
        let (with_bobby, with_carol) = (me.open_dm(BOBBY), me.open_dm(CAROL));
        // (Carol has opened hers too: she is no stranger and may write.)
        carol.open_dm(user);
        // (Seventy lines: three chunks.)
        for n in 0..70 {
            me.send(&with_bobby, &format!("Line {n}"));
        }
        me.send(&with_carol, "And you?");

        // The thread with Bobby is opened, its thirty newest lines: the rows the plugin reads for
        // it are the two chunks those lines are in, and not the conversation's first.
        let before = me.on(|host| host.reads.len());
        let lines = open(&me, &thread(&with_bobby, ""));
        lines.said(&me);
        let chunks: BTreeSet<(String, Vec<u8>)> =
            me.on(move |host| host.reads[before..].iter().cloned().collect());
        assert_eq!(chunks.len(), 2, "{chunks:?}");

        // THE CONVERSATION WITH CAROL CHANGES (a line is written there, one comes, it is read): the
        // open thread is evaluated again and reads none of its rows again.
        let before = me.on(|host| host.reads.len());
        me.send(&with_carol, "Still there?");
        carol.level_with(&me);
        world.settle(&[carol, &me]);
        carol.send(&with_carol, "Yes.");
        world.settle(&[carol, &me]);
        me.mark_read(&with_carol);
        let again: Vec<(String, Vec<u8>)> = {
            let chunks = chunks.clone();
            me.on(move |host| {
                host.reads[before..]
                    .iter()
                    .filter(|read| chunks.contains(read))
                    .cloned()
                    .collect()
            })
        };
        assert!(
            again.is_empty(),
            "a change in another conversation read this one's rows again: {again:?}"
        );

        // ITS OWN CONVERSATION CHANGES: its lines are read again and said.
        me.send(&with_bobby, "Line 70");
        let (_, says) = lines.last(&me);
        let nodes = says["data"]["messages"]["nodes"].as_array().unwrap();
        assert_eq!((nodes.len(), &nodes[29]["text"]), (30, &json!("Line 70")));
    });
}

#[test]
fn the_lines_fail_as_locked_and_another_account_that_opens_its_seed_reads_its_own() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let conv = me.open_dm(BOBBY);
        let id = me.send(&conv, "For Bobby");
        // BOBBY ON THIS DEVICE: he signs in to the same instance and opens his seed. The mail is in his
        // inbox: this device of his has the conversation now, with the line.
        me.on(|host| host.sign_in(BOBBY));
        let _: Status = me.call("unlock", (seed(BOBBY),));
        world.settle(&[&me]);
        let his: Vec<MessageLine> = me.lines(&conv);

        // The first account again. It deletes the line for itself: its thread has no line.
        let owner = user.to_string();
        me.on(move |host| host.sign_in(&owner));
        let _: Status = me.call("unlock", (seed(user),));
        me.done("delete_for_me", (conv.clone(), id.clone()));
        let lines = open(&me, &thread(&conv, ""));
        let info = open(&me, &info_of(&conv));
        assert_eq!(
            (
                &lines.said(&me)["data"]["messages"]["nodes"],
                &info.said(&me)["data"]["conversation"]["conv"]
            ),
            (&json!([]), &json!(conv))
        );

        // Bobby signs in: the seed that was open is not his (it is dropped), and nothing is said of the
        // conversation.
        me.on(|host| host.sign_in(BOBBY));
        for open in [&lines, &info] {
            let (_, says) = open.last(&me);
            assert_eq!(says["errors"][0]["message"], json!("locked"));
        }
        // And no work is started in it for him.
        assert_eq!(
            me.try_done("opened", (conv.clone(),)).err().as_deref(),
            Some("locked")
        );
        // He opens his seed: the open thread says HIS lines, read from his rows (the first account's
        // chunk, which this query read, has no line).
        let _: Status = me.call("unlock", (seed(BOBBY),));
        let (_, says) = lines.last(&me);
        assert_eq!(
            (&says["data"]["messages"]["nodes"], his.len()),
            (&messages_json(&his), 1)
        );
    });
}

// ------------------------------- not followed: read on the person's action

/// What the plugin asked the node, in order: each query by the field it asks for.
fn asked_the_node(peer: &Peer) -> Vec<&'static str> {
    peer.on(|host| {
        host.node_queries
            .iter()
            .map(|query| {
                ["keysOf", "accountsOf", "inbox", "mail"]
                    .into_iter()
                    .find(|field| query.contains(&format!("{field}(")))
                    .unwrap_or("another")
            })
            .collect()
    })
}

/// The texts of the lines a thread's answer says, the oldest first.
fn texts_of(says: &Value) -> Vec<String> {
    says["data"]["messages"]["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|line| line["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// `user` and Bobby have written to each other. THEN THE NODE ENDS THE SUBSCRIPTION of `user`'s
/// device and has no room for the next (nothing of others comes to it by itself), and Bobby writes
/// `meanwhile`. The device, Bobby's, the conversation, and the open query of its lines.
fn not_followed(world: &World, user: &str, meanwhile: &str) -> (Peer, Peer, String, Open) {
    let (me, mut others) = me_and(world, user, &[BOBBY]);
    let bobby = others.remove(0);
    let conv = me.open_dm(BOBBY);
    bobby.open_dm(user);
    me.send(&conv, "Hello");
    world.settle(&[&bobby, &me]);
    let lines = open(
        &me,
        &format!("{{ messages(conv: \"{conv}\") {{ nodes {{ text }} }} }}"),
    );
    me.on(|host| host.drop_subscription());
    bobby.send(&conv, meanwhile);
    world.settle(&[&bobby]);
    lines.items(&me);
    (me, bobby, conv, lines)
}

/// The node is slow from here on. The person comes back to the list (`refresh`) and opens the
/// conversation (`opened`) before it has answered: the two calls.
fn two_calls(me: &Peer, conv: &str) -> (u64, u64) {
    let conv = conv.to_string();
    me.on(move |host| {
        host.hold_queries = true;
        let list = host.ask("refresh", psio::to_pssz(&()));
        (list, host.ask("opened", psio::to_pssz(&(conv,))))
    })
}

/// How a call stands: ended well, ended with a failure's words, or not answered yet.
type Stands = Option<Result<(), String>>;

/// How the two calls stand.
fn stand(me: &Peer, calls: (u64, u64)) -> (Stands, Stands) {
    me.on(move |host| {
        let list = host.answer_of(calls.0).map(|answer| answer.map(|_| ()));
        let conversation = host.answer_of(calls.1).map(|answer| answer.map(|_| ()));
        (list, conversation)
    })
}

#[test]
fn while_the_node_sends_no_events_opening_a_conversation_reads_what_came_meanwhile() {
    both(|user| {
        let world = World::new();
        let (me, bobby, conv, lines) = not_followed(&world, user, "Are you there?");
        // THE PERSON OPENS THE CONVERSATION: what came meanwhile is read, and the open query says it.
        let before = asked_the_node(&me).len();
        me.done("opened", (conv.clone(),));
        assert_eq!(texts_of(&lines.last(&me).1), ["Hello", "Are you there?"]);
        // Once: the read that is made when the events come back (the keys of the accounts that are
        // known, and the inbox).
        assert_eq!(asked_the_node(&me)[before..], ["keysOf", "inbox"]);

        // THE NODE SENDS ITS EVENTS AGAIN (the plugin reads by itself what it may have missed).
        // Opening a conversation is what it always was: the node is asked nothing for it.
        me.on(|host| host.resume_subscription());
        world.settle(&[&bobby, &me]);
        let before = asked_the_node(&me).len();
        me.done("opened", (conv.clone(),));
        assert_eq!(asked_the_node(&me)[before..], [] as [&str; 0]);
    });
}

#[test]
fn while_the_node_sends_no_events_coming_back_to_the_list_reads_what_came_meanwhile() {
    both(|user| {
        let world = World::new();
        let (me, bobby, conv, _lines) = not_followed(&world, user, "Are you there?");
        // (And somebody the person has not accepted writes for the first time.)
        let carol = world.member(CAROL);
        let with_carol = carol.open_dm(user);
        carol.send(&with_carol, "It is Carol");
        world.settle(&[&carol]);
        let lists = open(
            &me,
            "{ conversations(first: 5) { nodes { conv lastText } } requests(first: 5) { nodes { conv lastText } } }",
        );
        lists.items(&me);

        // THE PERSON COMES BACK TO THE LIST: what came meanwhile is read, and the open query says it.
        let before = asked_the_node(&me).len();
        me.done("refresh", ());
        assert_eq!(
            lists.last(&me).1,
            json!({"data": {
                "conversations": {"nodes": [{"conv": conv, "lastText": "Are you there?"}]},
                "requests": {"nodes": [{"conv": with_carol, "lastText": "It is Carol"}]},
            }})
        );
        // Once; and then the key of Carol, whom the plugin did not know.
        assert_eq!(asked_the_node(&me)[before..], ["keysOf", "inbox", "keysOf"]);

        // THE NODE SENDS ITS EVENTS AGAIN: the intent does nothing, and the node is asked nothing.
        me.on(|host| host.resume_subscription());
        world.settle(&[&bobby, &carol, &me]);
        let before = asked_the_node(&me).len();
        me.done("refresh", ());
        assert_eq!(asked_the_node(&me)[before..], [] as [&str; 0]);
    });
}

#[test]
fn with_no_seed_open_coming_back_to_the_list_fails_as_locked() {
    both(|user| {
        let world = World::new();
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        assert_eq!(
            me.try_done("refresh", ()).err().as_deref(),
            Some("locked: the chat seed has not been opened on this device yet")
        );
    });
}

#[test]
fn at_most_one_such_read_is_on_its_way_and_a_call_that_comes_meanwhile_waits_for_it() {
    both(|user| {
        let world = World::new();
        let (me, _bobby, conv, _lines) = not_followed(&world, user, "Are you there?");
        let before = asked_the_node(&me).len();
        let calls = two_calls(&me, &conv);
        // ONE read is on its way (its first query), and neither call is answered before it ends.
        assert_eq!(
            (asked_the_node(&me)[before..].to_vec(), stand(&me, calls)),
            (vec!["keysOf"], (None, None))
        );
        // The node answers: both calls end well.
        me.on(|host| host.answer_queries());
        assert_eq!(stand(&me, calls), (Some(Ok(())), Some(Ok(()))));
        // Of the one read: nothing was read for the call that waited.
        assert_eq!(asked_the_node(&me)[before..], ["keysOf", "inbox"]);
    });
}

#[test]
fn a_read_the_node_did_not_answer_fails_whoever_asked_and_nothing_tries_again_by_itself() {
    both(|user| {
        let world = World::new();
        let (me, _bobby, conv, _lines) = not_followed(&world, user, "Are you there?");
        let before = asked_the_node(&me).len();
        let calls = two_calls(&me, &conv);
        // The node does not answer the read's first query: both calls fail, with the reason.
        me.on(|host| host.fail_queries());
        let failed = Some(Err(NO_ANSWER.to_string()));
        assert_eq!(stand(&me, calls), (failed.clone(), failed));
        // Nothing tries again, however long: that one query is all the node was asked.
        me.wait(3_600_000);
        assert_eq!(asked_the_node(&me)[before..], ["keysOf"]);
        // THE PERSON ACTS AGAIN: it is read, from the start, and the call ends well.
        assert_eq!(
            (
                me.try_done("refresh", ()),
                asked_the_node(&me)[before..].to_vec()
            ),
            (Ok(()), vec!["keysOf", "keysOf", "inbox"])
        );
    });
}

#[test]
fn a_read_whose_call_was_withdrawn_leaves_the_call_that_waited_to_read() {
    both(|user| {
        let world = World::new();
        let (me, _bobby, conv, _lines) = not_followed(&world, user, "Are you there?");
        // (A read that ended well came before: how that one ended is not how the next ends.)
        me.done("refresh", ());
        let before = asked_the_node(&me).len();
        let calls = two_calls(&me, &conv);
        // The view lets go of the list's call while its read is on its way: the read goes with it.
        me.on(move |host| host.withdraw(calls.0));
        // THE CALL THAT WAITED READS, from the start, and ends well once the node answers.
        me.on(|host| host.answer_queries());
        assert_eq!(
            (asked_the_node(&me)[before..].to_vec(), stand(&me, calls)),
            (vec!["keysOf", "keysOf", "inbox"], (None, Some(Ok(()))))
        );
    });
}

// ------------------------------------------------ accounts, by their names

/// Every `account_names` this device's plugin asked its host: the numbers of each.
fn names_asked(peer: &Peer) -> Vec<Vec<u64>> {
    peer.on(|host| host.name_calls.clone())
}

/// These accounts' numbers, in the order of the numbers.
fn numbers(names: &[&str]) -> Vec<u64> {
    let mut numbers: Vec<u64> = names.iter().map(|name| account(name)).collect();
    numbers.sort();
    numbers
}

/// What a list's rows say of their accounts: (peer, title, lastFrom) of each.
fn accounts_of(page: &Value) -> Vec<(Value, Value, Value)> {
    page["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|node| {
            (
                node["peer"].clone(),
                node["title"].clone(),
                node["lastFrom"].clone(),
            )
        })
        .collect()
}

/// The accounts a list's rows say they are with.
fn peers_of(page: &Value) -> Vec<Value> {
    accounts_of(page).into_iter().map(|row| row.0).collect()
}

#[test]
fn a_list_says_each_account_by_the_name_the_host_gives_for_its_number() {
    both(|user| {
        assert!(worded(LONG).starts_with('#') && worded(LONGER).starts_with('#'));
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY, LONG, LONGER]);
        let long = &others[1];
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "one");
        let with_long = me.open_dm(LONG);
        // (The other account began it too: what the person writes there is no request of its.)
        assert_eq!(long.open_dm(user), with_long);
        me.send(&with_long, "two");
        let with_longer = me.open_dm(LONGER);
        me.send(&with_longer, "three");
        world.settle(&[&me, long]);
        // (What a call answers asks the host for no name.)
        let called = me.conv(&with_long).expect("the conversation");
        assert_eq!(names_asked(&me), Vec::<Vec<u64>>::new());

        // THE LIVE ANSWER is one item, and it says the names: nothing was said before the host had answered.
        let all = open(&me, &list("conversations", "(first: 10)"));
        let page = all.said(&me)["data"]["conversations"].clone();
        assert_eq!(
            accounts_of(&page),
            [
                (json!(LONGER), json!(LONGER), json!(user)),
                (json!(LONG), json!(LONG), json!(user)),
                (json!(BOBBY), json!(BOBBY), json!(user)),
            ]
        );
        // THE HOST WAS ASKED ONCE, for the two whose numbers do not read back, together: not for the account
        // whose number is its name, and not for the user's own.
        assert_eq!(names_asked(&me), [numbers(&[LONG, LONGER])]);
        // THE CALL says each account by the text of its number, as it did before any name was had and as it
        // does now: a call's answer is the host's to spell.
        let line = me.conv(&with_long).expect("the conversation");
        assert_eq!(
            (line.clone(), line.peer, line.title, line.last_from),
            (called, Some(worded(LONG)), worded(LONG), Some(worded(user)))
        );

        // THE OTHER WRITES: the last line is said to be that account's, by its name. The host is not asked
        // again: a name it gave is kept.
        long.level_with(&me);
        long.wait(1_000);
        long.send(&with_long, "four");
        world.settle(&[&me, long]);
        let page = all.last(&me).1["data"]["conversations"].clone();
        assert_eq!(
            (accounts_of(&page)[0].clone(), names_asked(&me).len()),
            ((json!(LONG), json!(LONG), json!(LONG)), 1)
        );
    });
}

#[test]
fn a_conversation_says_its_title_its_admin_and_its_members_by_name() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[BOBBY, LONG]);
        let long = &others[1];
        // (The person knows the account: what it begins is no request.)
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "Hello");
        world.settle(&[&me, long]);
        // That account makes a group of the three, and GIVES it a name that is the text of a number.
        let club: String = long.call(
            "create_group",
            (
                worded(LONG),
                vec![user.to_string(), BOBBY.to_string()],
                None::<chat_client_plugin::api::OutPicture>,
            ),
        );
        world.settle(&[&me, long]);

        let (two, group) = (open(&me, &info_of(&with_long)), open(&me, &info_of(&club)));
        let of_two = two.said(&me)["data"]["conversation"].clone();
        let of_group = group.said(&me)["data"]["conversation"].clone();
        // OF TWO: called by the other account, which is its one member.
        assert_eq!(
            (&of_two["title"], &of_two["members"]),
            (
                &json!(LONG),
                &json!([{"account": LONG, "name": "", "nickname": "", "avatar": "", "online": false}])
            )
        );
        // A GROUP: its admin and each member by name (they stand in the order they joined: the one who made
        // it, and the two as they were given). THE TITLE SOMEBODY GAVE stays what it is, also where it is
        // the text of an account's number.
        let members = [LONG, user, BOBBY];
        let said: Vec<Value> = of_group["members"]
            .as_array()
            .expect("members")
            .iter()
            .map(|member| member["account"].clone())
            .collect();
        assert_eq!(
            (&of_group["title"], &of_group["admin"], said),
            (
                &json!(worded(LONG)),
                &json!(LONG),
                members.iter().map(|name| json!(name)).collect::<Vec<_>>()
            )
        );
        // One account of the two answers had a name to ask for, once.
        assert_eq!(names_asked(&me), [[account(LONG)]]);

        // THE CALL says the accounts by the texts of their numbers, as it did.
        let called = me.info(&club);
        assert_eq!(
            (
                called.title,
                called.admin,
                called
                    .members
                    .into_iter()
                    .map(|member| member.account)
                    .collect::<Vec<_>>()
            ),
            (
                worded(LONG),
                Some(worded(LONG)),
                members.iter().map(|name| worded(name)).collect::<Vec<_>>()
            )
        );
    });
}

/// The device is switched off, and its row of the conversation `conv` is opened under `user`'s key: the
/// title it holds. With `write`, the row is sealed again with that title, as a plugin that stored one wrote
/// it. Then the device is switched on over what it keeps.
fn row_title(
    world: &World,
    peer: Peer,
    user: &str,
    conv: &str,
    write: Option<String>,
) -> (Peer, String) {
    use chat_client_plugin::store::{self, Conv, ConvRow};
    use psibase_client_plugin::Row;
    let identity = chat_core::Identity::from_seed(
        &<[u8; 32]>::try_from(seed(user)).unwrap(),
        &[0xc0, 0xff, 0xee],
    );
    let key = identity.store_key();
    let mut kept = peer.stop();
    let table = kept
        .tables
        .get_mut(Conv::NAME)
        .expect("the table of conversations");
    let mut found = Vec::new();
    for packed in table.values_mut() {
        let sealed: Conv = psio::from_pssz(packed).unwrap();
        let Ok(plain) = chat_core::store::open_row(key, Conv::NAME, &sealed.key, &sealed.value)
        else {
            continue;
        };
        let mut row: ConvRow = store::unpack(&plain).unwrap();
        if psio::hex::to_hex_lower(&row.id) != conv {
            continue;
        }
        found.push(row.title.clone());
        if let Some(title) = &write {
            row.title = title.clone();
            let value = chat_core::store::seal_row(
                key,
                Conv::NAME,
                &sealed.key,
                &store::pack(&row),
                &[9; 12],
            )
            .unwrap();
            *packed = psio::to_pssz(&Conv {
                key: sealed.key,
                value,
            });
        }
    }
    assert_eq!(found.len(), 1, "the conversation's one row");
    let peer = Peer::start(&world.chain, user, kept);
    peer.unlock();
    (peer, found.remove(0))
}

#[test]
fn a_conversation_of_two_is_called_by_the_other_account_whatever_its_row_holds() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[LONG]);
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "Hello");
        world.settle(&[&me]);
        // NOTHING IS STORED AS ITS TITLE: the row on the device holds none.
        let (me, stored) = row_title(&world, me, user, &with_long, None);
        assert_eq!(stored, "");

        // A ROW AN EARLIER PLUGIN WROTE holds the text of the other account's number there. The device is
        // switched on over such a row: the conversation is called by the account's name all the same, in
        // the list and by itself, and the call says the text of the number as it did.
        let (me, _) = row_title(&world, me, user, &with_long, Some(worded(LONG)));
        let rows = open(&me, &list("conversations", "(first: 10)"));
        let info = open(&me, &info_of(&with_long));
        assert_eq!(
            (
                &rows.said(&me)["data"]["conversations"]["nodes"][0]["title"],
                &info.said(&me)["data"]["conversation"]["title"],
                me.info(&with_long).title
            ),
            (&json!(LONG), &json!(LONG), worded(LONG))
        );
    });
}

#[test]
fn a_line_says_who_wrote_it_and_who_reacted_by_name() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[LONG]);
        let long = &others[0];
        let conv = me.open_dm(LONG);
        // (The other account began it too: what the person writes there is no request of its.)
        assert_eq!(long.open_dm(user), conv);
        let mine = me.send(&conv, "Shall we?");
        world.settle(&[&me, long]);
        long.level_with(&me);
        long.wait(1_000);
        long.send(&conv, "Yes");
        long.react(&conv, &mine, "+1", true);
        world.settle(&[&me, long]);
        me.react(&conv, &mine, "+1", true);
        world.settle(&[&me, long]);

        let lines = open(&me, &thread(&conv, ""));
        let said = lines.said(&me);
        let nodes = &said["data"]["messages"]["nodes"];
        // (Who reacted, as the call says them: by the texts of the numbers.)
        let called = me.line(&conv, &mine);
        let by = called.reactions[0].by.clone();
        assert_eq!(
            by.iter().cloned().collect::<BTreeSet<String>>(),
            BTreeSet::from([worded(LONG), worded(user)])
        );
        // THE LIVE ANSWER: each line's writer and each reaction's accounts by name, in the call's order.
        assert_eq!(
            (&nodes[0]["from"], &nodes[1]["from"], &nodes[0]["reactions"]),
            (
                &json!(user),
                &json!(LONG),
                &json!([{"emoji": "+1", "by": by.iter().map(|text| named(text)).collect::<Vec<_>>()}])
            )
        );
        assert_eq!(
            (called.from, names_asked(&me)),
            (worded(user), vec![vec![account(LONG)]])
        );
    });
}

#[test]
fn somebody_who_knocks_is_said_by_name() {
    both(|user| {
        let world = World::new();
        let writer = world.member(LONG);
        world.account(user);
        let me = Peer::start(&world.chain, user, Store::default());
        let knocks = open(&me, "{ knocks }");
        // (Nobody has knocked: the first answer.)
        knocks.said(&me);

        let conv = writer.open_dm(user);
        writer.send(&conv, "Do you have Chat?");
        let out: Vec<PeerOut> = writer.call("knocks_out", ());
        me.done(
            "peer_in",
            (
                LONG.to_string(),
                "00000000000000a1".to_string(),
                out[0].bytes.clone(),
            ),
        );
        assert_eq!(
            (knocks.said(&me), names_asked(&me)),
            (
                json!({"data": {"knocks": [LONG]}}),
                vec![vec![account(LONG)]]
            )
        );
        // The call says the text of the number, as it did.
        let called: Vec<String> = me.call("knocks", ());
        assert_eq!(called, [worded(LONG)]);
    });
}

/// THE FAULT (gofractally/psibase#2880, 2): what the host says for a number believed whatever it is, so
/// that an account is said by ANOTHER account's name.
#[test]
fn a_name_is_taken_only_if_it_gives_back_the_number_it_was_asked_for() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[LONG, LONGER]);
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "one");
        let with_longer = me.open_dm(LONGER);
        me.send(&with_longer, "two");
        world.settle(&[&me]);
        // THIS HOST DOES NOT KEEP THE RULE: for the first account it answers the name of ANOTHER account,
        // one that is registered and whose number does not read back either; for the second, text that
        // is no name.
        let (long, longer) = (account(LONG), account(LONGER));
        me.on(move |host| {
            host.names.host_says(long, Some(LONGER));
            host.names.host_says(longer, Some("Not A Name"));
        });
        let all = open(&me, &list("conversations", "(first: 10)"));
        let page = all.said(&me)["data"]["conversations"].clone();
        // Neither is taken: each account is said by the text of its number, and was asked for once.
        assert_eq!(
            (peers_of(&page), names_asked(&me)),
            (
                vec![json!(worded(LONGER)), json!(worded(LONG))],
                vec![numbers(&[LONG, LONGER])]
            )
        );

        // NOTHING OF IT WAS KEPT, whatever stood in the name's place: the name of an account whose number
        // is its name, the account's own name as one of its sub-accounts has it, no text at all. Each
        // answer asks for both again, and says each by the text of its number.
        for lie in [BOBBY.to_string(), format!("{LONG}+3"), String::new()] {
            let asked = names_asked(&me).len();
            let said = lie.clone();
            me.on(move |host| host.names.host_says(long, Some(&said)));
            me.send(&with_long, "more");
            world.settle(&[&me]);
            let page = all.last(&me).1["data"]["conversations"].clone();
            let calls = names_asked(&me);
            assert_eq!(
                (
                    peers_of(&page),
                    calls.len() > asked,
                    calls.iter().all(|call| call == &numbers(&[LONG, LONGER]))
                ),
                (vec![json!(worded(LONG)), json!(worded(LONGER))], true, true),
                "the host said {lie:?} for the account"
            );
        }

        // A host that gives each account's own name is taken at its word, and that name is kept: the
        // answer after it asks nothing.
        me.on(move |host| {
            host.names.host_says(long, None);
            host.names.host_says(longer, None);
        });
        me.send(&with_long, "three");
        world.settle(&[&me]);
        all.last(&me);
        let asked = names_asked(&me).len();
        me.send(&with_long, "four");
        world.settle(&[&me]);
        let page = all.last(&me).1["data"]["conversations"].clone();
        assert_eq!(
            (peers_of(&page), names_asked(&me).len()),
            (vec![json!(LONG), json!(LONGER)], asked)
        );
    });
}

#[test]
fn an_account_the_host_has_no_name_for_is_said_by_its_numbers_text_and_asked_for_again() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[LONG]);
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "one");
        world.settle(&[&me]);
        // The host has no name for the number: it answers the text of the number.
        world.chain(|chain| chain.spellings.remove(&account(LONG)));
        let all = open(&me, &list("conversations", "(first: 10)"));
        let page = all.said(&me)["data"]["conversations"].clone();
        assert_eq!(
            (peers_of(&page), names_asked(&me)),
            (vec![json!(worded(LONG))], vec![vec![account(LONG)]])
        );
        // It has one later. What changes the answer asks again, and the name is said.
        world.chain(|chain| chain.spellings.insert(account(LONG), LONG.to_string()));
        me.send(&with_long, "two");
        world.settle(&[&me]);
        let page = all.last(&me).1["data"]["conversations"].clone();
        assert_eq!(
            (peers_of(&page), names_asked(&me).len()),
            (vec![json!(LONG)], 2)
        );
    });
}

#[test]
fn a_host_that_names_no_account_fails_the_answer_that_had_one_to_name_and_no_other() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY, LONG]);
        let with_bobby = me.open_dm(BOBBY);
        me.send(&with_bobby, "one");
        let with_long = me.open_dm(LONG);
        me.send(&with_long, "two");
        world.settle(&[&me]);
        me.on(|host| host.names_fail = Some("this host names no account".to_string()));

        // What says only accounts whose numbers are their names, and the user's own, is answered: the host
        // is not asked.
        let of_bobby = open(&me, &info_of(&with_bobby));
        let lines = open(&me, &thread(&with_long, ""));
        assert_eq!(
            (
                &of_bobby.said(&me)["data"]["conversation"]["title"],
                &lines.said(&me)["data"]["messages"]["nodes"][0]["from"],
                names_asked(&me)
            ),
            (&json!(BOBBY), &json!(user), Vec::new())
        );
        // What has such an account to name fails, with the host's words: no item says the text of a number
        // in a name's place.
        let of_long = open(&me, &info_of(&with_long));
        let ended = of_long.ended(&me).unwrap_or_default();
        assert_eq!(
            (
                of_long.items(&me),
                ended.contains("this host names no account")
            ),
            (Vec::new(), true),
            "{ended}"
        );
    });
}

#[test]
fn a_host_that_answers_fewer_names_than_it_was_asked_fails_the_answer() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[LONG, LONGER]);
        me.open_dm(LONG);
        me.open_dm(LONGER);
        me.on(|host| host.names_short = true);
        let all = open(&me, &list("conversations", "(first: 10)"));
        let ended = all.ended(&me).unwrap_or_default();
        assert_eq!(
            (
                all.items(&me),
                ended.contains("another number of account names than were asked")
            ),
            (Vec::new(), true),
            "{ended}"
        );
    });
}

#[test]
fn the_accounts_of_one_answer_are_asked_for_together_sixty_four_to_a_call() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        let mut people = Vec::new();
        for n in 0..70 {
            let who = format!("writer-longname-{}", 1000 + n);
            assert!(worded(&who).starts_with('#'), "{who}");
            world.account(&who);
            me.open_dm(&who);
            people.push(who);
        }
        let all = open(&me, "{ conversations(first: 100) { nodes { peer } } }");
        let said = all.said(&me);
        let peers: BTreeSet<String> = said["data"]["conversations"]["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .map(|node| node["peer"].as_str().expect("an account").to_string())
            .collect();
        let asked: Vec<u64> = numbers(&people.iter().map(String::as_str).collect::<Vec<_>>());
        // Every one by its name, from two calls: the first sixty-four by their numbers, and the rest.
        assert_eq!(
            (peers, names_asked(&me)),
            (
                people.iter().cloned().collect::<BTreeSet<String>>(),
                vec![asked[..64].to_vec(), asked[64..].to_vec()]
            )
        );
    });
}

#[test]
fn an_answer_asks_only_for_the_accounts_it_says() {
    both(|user| {
        let world = World::new();
        let (me, others) = me_and(&world, user, &[LONG]);
        let long = &others[0];
        let with_long = me.open_dm(LONG);
        // (The other account began it too: what the person writes there is no request of its.)
        assert_eq!(long.open_dm(user), with_long);
        me.send(&with_long, "one");
        world.settle(&[&me, long]);
        // The host has no name for the account that writes now: the badge asks for it, and words the
        // conversation by the text of the number.
        world.chain(|chain| chain.spellings.remove(&account(LONG)));
        long.level_with(&me);
        long.wait(1_000);
        long.send(&with_long, "two");
        world.settle(&[&me, long]);
        let badge: psibase_client_plugin::badge::Badge = me.call("badge", ());
        let asked = names_asked(&me);
        assert_eq!(
            (
                badge.notices[0].title.clone(),
                asked.iter().all(|call| call == &[account(LONG)]),
                asked.is_empty()
            ),
            (worded(LONG), true, false)
        );
        // A query that says no account asks the host nothing: what the badge had no name for is not this
        // answer's to ask for.
        let status = open(&me, STATUS);
        assert_eq!(
            (
                &status.said(&me)["data"]["status"]["unlocked"],
                names_asked(&me).len()
            ),
            (&json!(true), asked.len())
        );
    });
}

/// What the rows of a page say: (the conversation, the account it is with, its title) of each.
fn rows_of(page: &Value) -> Vec<(String, String, String)> {
    let text = |value: &Value| value.as_str().expect("a text").to_string();
    page["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|node| {
            (
                text(&node["conv"]),
                text(&node["peer"]),
                text(&node["title"]),
            )
        })
        .collect()
}

/// A hundred rows of the list after the place `after` (none: from the beginning).
fn hundred(after: Option<&str>) -> String {
    let place = after.map_or(String::new(), |cursor| format!(", after: \"{cursor}\""));
    format!(
        "{{ conversations(first: 100{place}) {{ nodes {{ conv peer title }} \
         pageInfo {{ hasNextPage endCursor }} }} }}"
    )
}

/// How many names this device's plugin keeps.
fn names_kept(peer: &Peer) -> usize {
    peer.on(|_| psibase_client_plugin::names::kept::kept())
}

/// THE FAULT (gofractally/psibase#2880, 1): the bound on the names kept held inside the loop that asks
/// 64 at a time, so that a page whose asking crosses the bound lets go of the names its own first call
/// had just learned, and says `#...` for accounts the host had named. And its two neighbours: no bound
/// at all (what is kept grows with every account ever said), and a bound that lets go of everything.
#[test]
fn a_list_of_more_accounts_than_are_kept_says_every_one_by_name_page_after_page() {
    use psibase_client_plugin::names::kept::MOST_KEPT;
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        // FOUR THOUSAND ONE HUNDRED ACCOUNTS whose numbers do not read back, and a conversation with
        // each. An account is its NUMBER here: the name the chain has for the number, and the number of
        // the account each conversation is with.
        let mut names: BTreeMap<u64, String> = BTreeMap::new();
        let mut with: BTreeMap<String, u64> = BTreeMap::new();
        for n in 0..MOST_KEPT + 4 {
            let who = format!("reader-longname-{}", 10_000 + n);
            assert!(worded(&who).starts_with('#'), "{who}");
            world.account(&who);
            with.insert(me.open_dm(&who), account(&who));
            names.insert(account(&who), who);
        }
        // What a page's rows must say: each account by the name the chain has for its number, as the
        // account and as the title.
        let said_by_name = |rows: &[(String, String, String)]| {
            rows.iter()
                .map(|(conv, _, _)| {
                    let name = names[&with[conv]].clone();
                    (conv.clone(), name.clone(), name)
                })
                .collect::<Vec<_>>()
        };
        let accounts = |rows: &[(String, String, String)]| {
            let mut numbers: Vec<u64> = rows.iter().map(|(conv, _, _)| with[conv]).collect();
            numbers.sort();
            numbers
        };

        // READ BY PAGES OF A HUNDRED, each a query of its own that stays open, as a view that scrolls
        // has them.
        let mut pages = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut after: Option<String> = None;
        loop {
            let asked = names_asked(&me).len();
            let query = open(&me, &hundred(after.as_deref()));
            // ONE ITEM, and every row in it says its account by NAME: also the rows of the page whose
            // asking crosses the bound in its second call.
            let page = query.said(&me)["data"]["conversations"].clone();
            let rows = rows_of(&page);
            assert_eq!(rows, said_by_name(&rows), "page {}", pages.len() + 1);
            // The host was asked for this page's accounts and no other, once each: the first sixty-four
            // by their numbers, and the rest.
            let numbers = accounts(&rows);
            let calls: Vec<Vec<u64>> = numbers.chunks(64).map(<[u64]>::to_vec).collect();
            assert_eq!(names_asked(&me)[asked..], calls, "page {}", pages.len() + 1);
            // NO MORE NAMES ARE KEPT THAN THE BOUND, after any page.
            let kept = names_kept(&me);
            assert!(
                kept <= MOST_KEPT,
                "{kept} names are kept after page {}",
                pages.len() + 1
            );
            seen.extend(rows.iter().map(|row| row.0.clone()));
            pages.push((query, after.clone(), rows));
            if page["pageInfo"]["hasNextPage"] != json!(true) {
                break;
            }
            after = Some(
                page["pageInfo"]["endCursor"]
                    .as_str()
                    .expect("a cursor")
                    .to_string(),
            );
        }
        // Every conversation was a row of one page, a hundred to a page, and what is kept now is the
        // bound: the names of the accounts said last.
        assert_eq!(
            (
                seen.len(),
                pages.iter().map(|page| page.2.len()).collect::<Vec<_>>(),
                names_kept(&me)
            ),
            (MOST_KEPT + 4, vec![100; 41], MOST_KEPT)
        );

        // THE LAST PAGE READ AGAIN asks the host nothing: what was let go of to make room was not
        // everything, and not what was learned last.
        let asked = names_asked(&me).len();
        let (_, place, last) = &pages[40];
        let again = open(&me, &hundred(place.as_deref()));
        assert_eq!(
            (
                rows_of(&again.said(&me)["data"]["conversations"]),
                names_asked(&me).len()
            ),
            (said_by_name(last), asked)
        );

        // THE FIRST PAGE READ AGAIN: names that were learned longest ago were let go of, and are asked
        // for again. The one item says every row by name: also the rows whose names were let go of to
        // make room for the first of them.
        let first = &pages[0].2;
        let again = open(&me, &hundred(None));
        assert_eq!(
            rows_of(&again.said(&me)["data"]["conversations"]),
            said_by_name(first)
        );
        assert!(
            names_asked(&me).len() > asked,
            "the host was asked nothing: no name was let go of"
        );
    });
}

// ------------------------------------------------- what one item carries

/// A conversation with `with` in which the person wrote a hundred lines: the oldest of `oldest` bytes,
/// each of the others of `other` (a text is at most 8000).
fn a_hundred_lines(me: &Peer, with: &str, oldest: usize, other: usize) -> String {
    let conv = me.open_dm(with);
    me.send(&conv, &"o".repeat(oldest));
    for _ in 1..100 {
        me.send(&conv, &"x".repeat(other));
    }
    conv
}

/// The fields `m<n>` of a query: the newest `n` lines of `conv`, for each `n` of `lasts`.
fn newest_of(conv: &str, lasts: std::ops::RangeInclusive<usize>) -> String {
    lasts
        .map(|n| format!("m{n}: messages(conv: \"{conv}\", last: {n}) {{ nodes {{ text }} }} "))
        .collect()
}

/// The fields of an answer that failed, and why, in the answer's order.
fn failures(said: &Value) -> Vec<(String, String)> {
    said["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .map(|error| {
                    (
                        error["path"][0].as_str().expect("a field").to_string(),
                        error["message"].as_str().expect("a reason").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// These fields, each failed as too much.
fn too_much(fields: &[&str]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|field| (field.to_string(), TOO_MUCH.to_string()))
        .collect()
}

/// How long the text of each line of the field `name` is. None: the field is null.
fn lengths(said: &Value, name: &str) -> Option<Vec<usize>> {
    said["data"][name]["nodes"].as_array().map(|nodes| {
        nodes
            .iter()
            .map(|node| node["text"].as_str().expect("a text").len())
            .collect()
    })
}

#[test]
fn an_answer_that_is_more_than_one_item_carries_fails_its_largest_fields_and_the_rest_is_whole() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY, CAROL]);
        // TWO CONVERSATIONS OF A HUNDRED LINES OF 8000 BYTES, the most a text is. Of the one with bobby:
        // its newest 87 lines, its newest 88, and so on to 99, each a field (1209 lines), and its fifty
        // OLDEST lines (`half`: the 99 before the fiftieth, which are fifty). Of the one with carol: all
        // hundred (`big`), which is THE LARGEST FIELD and stands after the place where the answer is
        // already more than an item carries; and her fifty oldest and her newest (`hers`, `latest`),
        // which differ from bobby's `half` and `newest` in the conversation and in nothing else. 1410
        // lines, 11.3 MB, where an item carries 8 MiB. And five fields that are small.
        let with_bobby = a_hundred_lines(&me, BOBBY, 8000, 8000);
        let with_carol = a_hundred_lines(&me, CAROL, 8000, 8000);
        let query = open(
            &me,
            &format!(
                "{{ status {{ unlocked }} {} big: messages(conv: \"{with_carol}\", last: 100) {{ nodes {{ text }} }} \
                 half: messages(conv: \"{with_bobby}\", last: 99, before: 50) {{ nodes {{ text }} }} \
                 hers: messages(conv: \"{with_carol}\", last: 99, before: 50) {{ nodes {{ text }} }} \
                 latest: messages(conv: \"{with_carol}\", last: 1) {{ nodes {{ text }} }} \
                 conversations {{ nodes {{ conv }} }} about: conversation(conv: \"{with_bobby}\") {{ conv }} \
                 newest: messages(conv: \"{with_bobby}\", last: 1) {{ edges {{ cursor }} }} knocks }}",
                newest_of(&with_bobby, 87..=99)
            ),
        );
        let said = query.said(&me);
        // THE LARGEST FIELD FAILS, in words a view can show, THEN THE NEXT LARGEST, UNTIL WHAT IS LEFT
        // FITS, and no field more than that: `big` (100 lines), then the newest 99, 98 and 97. With the
        // newest 97 still in it the answer would be 8.9 MB; without, 8.1 MB.
        assert_eq!(failures(&said), too_much(&["m97", "m98", "m99", "big"]));
        // THE OTHERS ARE ANSWERED, AND WHOLE: no line is left out of them and none is cut.
        let fields: Vec<Option<Vec<usize>>> = (87..=99)
            .map(|n| lengths(&said, &format!("m{n}")))
            .collect();
        let whole: Vec<Option<Vec<usize>>> =
            (87..=99).map(|n| (n < 97).then(|| vec![8000; n])).collect();
        assert_eq!(fields, whole);
        assert_eq!(
            (
                lengths(&said, "big"),
                lengths(&said, "half"),
                lengths(&said, "hers"),
                lengths(&said, "latest"),
                &said["data"]["status"]["unlocked"],
                convs_of(&said["data"]["conversations"]).len(),
                &said["data"]["about"]["conv"],
                &said["data"]["newest"]["edges"],
                &said["data"]["knocks"],
            ),
            (
                None,
                Some(vec![8000; 50]),
                Some(vec![8000; 50]),
                Some(vec![8000]),
                &json!(true),
                2,
                &json!(with_bobby),
                &json!([{"cursor": 99}]),
                &json!([]),
            )
        );
        // THE QUERY STAYS OPEN, and is answered again when one of its conversations changes: the same
        // fields are too much, and the others say the new line.
        assert_eq!(query.ended(&me), None);
        me.send(&with_bobby, "One more");
        let (_, said) = query.last(&me);
        assert_eq!(
            (
                failures(&said),
                lengths(&said, "m96"),
                &said["data"]["newest"]["edges"],
                query.ended(&me)
            ),
            (
                too_much(&["m97", "m98", "m99", "big"]),
                Some([vec![8000; 95], vec![8]].concat()),
                &json!([{"cursor": 100}]),
                None
            )
        );
        // AND WHEN THE CHANGE IS IN THE CONVERSATION WHOSE FIELDS STAND AFTER THAT PLACE (carol's: what
        // was read of it is let go of, and the answer is more than an item carries before any field of
        // hers is come to): her lines are read again BEFORE the fields are measured, so `big` is still
        // the largest and still the first to fail, and no line of bobby's fails in its place.
        me.send(&with_carol, "And one");
        let (_, said) = query.last(&me);
        assert_eq!(
            (
                failures(&said),
                lengths(&said, "latest"),
                lengths(&said, "hers"),
                lengths(&said, "m96"),
                query.ended(&me)
            ),
            (
                too_much(&["m97", "m98", "m99", "big"]),
                Some(vec![7]),
                Some(vec![8000; 50]),
                Some([vec![8000; 95], vec![8]].concat()),
                None
            )
        );
    });
}

#[test]
fn an_answer_that_fills_an_item_to_its_last_byte_is_sent_whole_and_one_byte_more_fails_the_field() {
    both(|user| {
        // The newest 89 lines of a conversation of a hundred, its newest 90, and so on to all hundred,
        // each a field, and a field that is small. THE OLDEST LINE IS IN THE LARGEST FIELD ALONE. What
        // comes back: how many bytes the one item is that a query opened then is answered with, what it
        // says, and how the query ended, if it did. (Each size is a scene of its own.)
        let item_of = |oldest: usize, other: usize| {
            let world = World::new();
            let (me, _others) = me_and(&world, user, &[BOBBY]);
            let conv = a_hundred_lines(&me, BOBBY, oldest, other);
            let query = open(
                &me,
                &format!("{{ status {{ unlocked }} {} }}", newest_of(&conv, 89..=100)),
            );
            let item = query.item(&me);
            let said = query.query.read(&item.answer);
            (psio::to_pssz(&item).len(), said, query.ended(&me))
        };
        // How often the lines that are not the oldest are in the answer, all of them together once.
        let times: usize = (89..=100).sum::<usize>() - 1;
        // WELL UNDER what an item carries. What is left of the item, the other lines take in equal
        // shares and the oldest line the rest (an answer is a byte longer for each byte of a text).
        let (size, _, _) = item_of(4000, 7000);
        let left = MAX_ITEM_BYTES - size;
        let (oldest, other) = (4000 + left % times, 7000 + left / times);
        // FILLED TO ITS LAST BYTE, THE ITEM IS SENT, and every line in it is whole.
        let (size, said, ended) = item_of(oldest, other);
        assert_eq!(
            (
                size,
                failures(&said),
                lengths(&said, "m100"),
                lengths(&said, "m89"),
                ended
            ),
            (
                MAX_ITEM_BYTES,
                too_much(&[]),
                Some([vec![oldest], vec![other; 99]].concat()),
                Some(vec![other; 89]),
                None
            )
        );
        // ONE BYTE MORE, AND THE LARGEST FIELD FAILS: no item is sent cut, the query does not end, and
        // the fields beside it are answered whole.
        let (_, said, ended) = item_of(oldest + 1, other);
        assert_eq!(
            (
                failures(&said),
                lengths(&said, "m100"),
                lengths(&said, "m99"),
                &said["data"]["status"]["unlocked"],
                ended
            ),
            (
                too_much(&["m100"]),
                None,
                Some(vec![other; 99]),
                &json!(true),
                None
            )
        );
    });
}

#[test]
fn a_list_and_a_conversations_card_that_are_too_much_fail_as_lines_do() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        // A HUNDRED CONVERSATIONS. A query may select a field many times over under other names (255 of
        // them is the most a reader takes in one record): a page of all hundred with each row's id 255
        // times is 816,000 bytes and more, and a conversation with its draft 255 times is 255 drafts.
        let mut convs = Vec::new();
        for n in 0..100 {
            let who = format!("writer-{}", 1000 + n);
            world.account(&who);
            convs.push(me.open_dm(&who));
        }
        let ids: String = (0..255).map(|n| format!("c{n}: conv ")).collect();
        let drafts: String = (0..255).map(|n| format!("d{n}: draft ")).collect();
        let cards = |of: &[String]| -> String {
            of.iter()
                .enumerate()
                .map(|(n, conv)| format!("a{n}: conversation(conv: \"{conv}\") {{ {drafts} }} "))
                .collect()
        };
        // How long each of a card's 255 drafts is. None: the card is null.
        let card = |said: &Value, name: &str| -> Option<Vec<usize>> {
            said["data"][name].as_object().map(|drafts| {
                drafts
                    .values()
                    .map(|draft| draft.as_str().expect("a draft").len())
                    .collect()
            })
        };

        // THE LIST IS THE LARGEST FIELD. Eleven conversations have a draft of 2900 bytes: each one's card
        // is 750,000 bytes at most, all eleven 8.1 MB, and with the list the answer is 8.9 MB and more.
        // The list fails, and every card beside it is whole.
        // Beside it: the same list by one row (`few`) and from the second row on (`next`), and the
        // other list by a hundred rows too: each is a field of its own, and none of them fails with it.
        for conv in &convs[10..21] {
            me.done("set_draft", (conv.clone(), "d".repeat(2900)));
        }
        let first = open(
            &me,
            "{ conversations(first: 1) { pageInfo { endCursor } } }",
        )
        .said(&me)["data"]["conversations"]["pageInfo"]["endCursor"]
            .as_str()
            .expect("the first row's place")
            .to_string();
        let query = open(
            &me,
            &format!(
                "{{ conversations(first: 100) {{ nodes {{ {ids} }} }} {} \
                 few: conversations(first: 1) {{ nodes {{ conv }} }} \
                 next: conversations(first: 100, after: \"{first}\") {{ nodes {{ conv }} }} \
                 requests(first: 100) {{ nodes {{ conv }} }} status {{ unlocked }} }}",
                cards(&convs[10..21])
            ),
        );
        let said = query.said(&me);
        assert_eq!(
            (
                convs_of(&said["data"]["few"]).len(),
                convs_of(&said["data"]["next"]).len()
            ),
            (1, 99)
        );
        assert_eq!(
            (
                failures(&said),
                &said["data"]["conversations"],
                (0..11)
                    .map(|n| card(&said, &format!("a{n}")))
                    .collect::<Vec<_>>(),
                &said["data"]["requests"]["nodes"],
                &said["data"]["status"]["unlocked"],
                query.ended(&me)
            ),
            (
                too_much(&["conversations"]),
                &Value::Null,
                vec![Some(vec![2900; 255]); 11],
                &json!([]),
                &json!(true),
                None
            )
        );

        // THE CARDS ARE THE LARGEST FIELDS. Six conversations have drafts of 8000, 7600, 7200, 6800,
        // 6400 and 6000 bytes: their cards are 10.7 MB together. The largest fails, then the next (with it
        // the answer would still be 8.6 MB and more), and the four others and the list, every row of it,
        // are answered.
        let sizes = [8000, 7600, 7200, 6800, 6400, 6000];
        for (conv, size) in convs.iter().zip(sizes) {
            me.done("set_draft", (conv.clone(), "d".repeat(size)));
        }
        let query = open(
            &me,
            &format!(
                "{{ {} conversations(first: 100) {{ nodes {{ conv }} }} }}",
                cards(&convs[..6])
            ),
        );
        let said = query.said(&me);
        let mut listed = convs_of(&said["data"]["conversations"]);
        listed.sort();
        let mut all = convs.clone();
        all.sort();
        assert_eq!(
            (
                failures(&said),
                (0..6)
                    .map(|n| card(&said, &format!("a{n}")))
                    .collect::<Vec<_>>(),
                listed,
                query.ended(&me)
            ),
            (
                too_much(&["a0", "a1"]),
                sizes
                    .iter()
                    .enumerate()
                    .map(|(n, size)| (n >= 2).then(|| vec![*size; 255]))
                    .collect::<Vec<_>>(),
                all,
                None
            )
        );
    });
}
