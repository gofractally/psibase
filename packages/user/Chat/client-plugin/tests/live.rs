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
use common::{account, name, Peer, Prepared, World, VIEW};
use psibase_client_plugin::host::Action;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};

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
    fn item(&self, peer: &Peer) -> Live {
        let mut items = self.items(peer);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }
    /// What that one item says.
    fn said(&self, peer: &Peer) -> Value {
        self.query.read(&self.item(peer).answer)
    }
    /// The last of the items that came since this was last asked (a call that does several things
    /// may be answered at each), and that no two of them in a row say the same.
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
