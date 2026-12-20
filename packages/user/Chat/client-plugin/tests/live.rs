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

use chat_client_api::{ConvLine, PeerOut, Status};
use common::{account, name, seed, Peer, Prepared, World, NO_ANSWER, VIEW};
use psibase_client_plugin::host::Action;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const READABLE: &str = "alice-4821";
const HASHED: &str = "alexandra-longname-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";
const DANA: &str = "dana-6614";
const ERIN: &str = "erin-2290";

/// How the plugin words an account: its number's own text.
fn worded(user: &str) -> String {
    name(account(user))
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

fn line_json(line: &ConvLine) -> Value {
    json!({
        "conv": line.conv,
        "group": line.group,
        "peer": line.peer,
        "title": line.title,
        "lastText": line.last_text,
        "lastAtMs": line.last_at_ms,
        "lastFrom": line.last_from,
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
        assert_eq!(page["nodes"][0]["peer"], json!(worded(CAROL)));
        assert_eq!(page["nodes"][0]["lastFrom"], json!(worded(user)));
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
        assert_eq!(page["nodes"][0]["lastFrom"], json!(worded(DANA)));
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
        assert_eq!(
            knocks.said(&me),
            json!({"data": {"knocks": [worded(BOBBY)]}})
        );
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

        // The first account again: what is held is its own.
        let user = user.to_string();
        me.on(move |host| host.sign_in(&user));
        let (_, said) = query.last(&me);
        assert_eq!(
            said["data"]["conversations"]["nodes"],
            json!([{"conv": with_bobby}])
        );
        assert_eq!(said["data"]["status"], status_json(&mine));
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

/// What a query of a conversation's lines says where they are `lines` (each as the query says a
/// line), numbered from `first`.
fn thread_json(lines: &[Value], first: u32, above: bool, below: bool) -> Value {
    let edges: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(at, line)| json!({"cursor": first + at as u32, "node": {"id": line["id"]}}))
        .collect();
    let (start, end) = if lines.is_empty() {
        (Value::Null, Value::Null)
    } else {
        (json!(first), json!(first + lines.len() as u32 - 1))
    };
    json!({"data": {"messages": {
        "nodes": lines,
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
        let (of_two, mut of_group) = (info.said(&me), group.said(&me));
        // Of two: the other account, by whose name it is called (Profiles has said nothing of it).
        let nobody_yet = |account: &str| json!({"account": account, "name": "", "nickname": "", "avatar": "", "online": false});
        assert_eq!(
            of_two,
            json!({"data": {"conversation": {
                "conv": with_bobby, "group": false, "title": BOBBY, "admin": null,
                "members": [nobody_yet(BOBBY)],
                "request": false, "safetyChanged": false, "draft": "", "left": false, "picture": null, "direct": false,
            }}})
        );
        // A group: its name, its admin, and its members, the user among them (in whatever order).
        let members: BTreeSet<String> = of_group["data"]["conversation"]["members"]
            .as_array_mut()
            .map(std::mem::take)
            .expect("the members")
            .iter()
            .map(Value::to_string)
            .collect();
        assert_eq!(
            (members, of_group),
            (
                [worded(user), BOBBY.to_string(), CAROL.to_string()]
                    .iter()
                    .map(|account| nobody_yet(account).to_string())
                    .collect(),
                json!({"data": {"conversation": {
                    "conv": club, "group": true, "title": "Club", "admin": worded(user),
                    "members": [],
                    "request": false, "safetyChanged": false, "draft": "", "left": false, "picture": null, "direct": false,
                }}})
            )
        );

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

// ------------------------------------------------------------------ lines

#[test]
fn the_lines_are_pages_by_their_numbers() {
    both(|user| {
        let world = World::new();
        let (me, _others) = me_and(&world, user, &[BOBBY]);
        let conv = me.open_dm(BOBBY);
        // (105 lines: four chunks, and more than a page holds.)
        let began = me.clock();
        let ids: Vec<String> = (0..105)
            .map(|n| me.send(&conv, &format!("Line {n}")))
            .collect();
        // ALL OF THEM, by the two pages that hold them: each is the line that was sent, in the order
        // they were sent in, at a time of this device's clock that never goes back.
        let page = |arguments: &str| {
            open(&me, &thread(&conv, arguments)).said(&me)["data"]["messages"]["nodes"]
                .as_array()
                .expect("nodes")
                .clone()
        };
        let all: Vec<Value> = [page(", last: 5, before: 5"), page(", last: 100")].concat();
        let mut times = vec![began];
        for (n, line) in all.iter().enumerate() {
            times.push(line["sentMs"].as_u64().expect("a time"));
            assert_eq!(
                line,
                &json!({
                    "id": ids[n], "from": worded(user), "mine": true, "sentMs": times[n + 1],
                    "kind": "text", "text": format!("Line {n}"), "replyTo": null, "replyPreview": null,
                    "reactions": [], "attachments": [], "state": "sent", "note": "",
                })
            );
        }
        times.push(me.clock());
        assert!(
            all.len() == 105 && times.windows(2).all(|pair| pair[0] <= pair[1]),
            "{} lines at {times:?}",
            all.len()
        );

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
        me.done("delete_for_me", (conv.clone(), ids[1].clone()));
        let (_, said) = oldest.last(&me);
        assert_eq!(
            said["data"]["messages"],
            json!({
                "nodes": [all[0], all[2]],
                "edges": [{"cursor": 0, "node": {"id": ids[0]}}, {"cursor": 2, "node": {"id": ids[2]}}],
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
        // The chain has it: the same line, sent, and the item is not marked.
        let on_its_way = says["data"]["messages"]["nodes"][0].clone();
        let id = me.release(held).unwrap();
        let (item, says) = lines.last(&me);
        let mut sent = on_its_way.clone();
        sent["state"] = json!("sent");
        assert_eq!(
            (&says, &on_its_way["id"], &on_its_way["text"], item.pending),
            (
                &thread_json(&[sent], 0, false, false),
                &json!(id),
                &json!("Are you there?"),
                false
            )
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
        // (His line of it: what the first account wrote, and not his own.)
        let his = open(&me, &thread(&conv, "")).said(&me)["data"]["messages"]["nodes"].clone();
        assert_eq!(
            (
                &his[0]["id"],
                &his[0]["text"],
                &his[0]["from"],
                &his[0]["mine"],
                his.as_array().map(Vec::len)
            ),
            (
                &json!(id),
                &json!("For Bobby"),
                &json!(worded(user)),
                &json!(false),
                Some(1)
            )
        );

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

        // Bobby signs in: the seed that is open is not his, and nothing is said of the conversation.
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
        assert_eq!(says["data"]["messages"]["nodes"], his);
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
