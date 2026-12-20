//! The picture is kept current BY THE SERVICE'S EVENTS: each of the six,
//! folded by the plugin's own code, changes what an open query is answered
//! as the service's own fold of it does (`nft::events::View::apply`, linked
//! here for the test only), a second delivery changes nothing, and the node
//! is not asked for any of it. And what happens while the events are NOT
//! followed: nothing is read as time passes.
//!
//! No node and no broker: a host is played here, and it counts what it is
//! asked.

mod common;

use common::{mine, number, sent, sent_by, some_nfts, Host, Node, Prepared, MINE, VIEW};
use nft::events::{Event, View};
use nft_client_plugin::{events, picture};
use psibase_client_plugin::host::Update;
use psibase_client_plugin::kind;
use serde_json::{json, Value};

/// alice's page, open on all of `mine`, and beside it THE SERVICE'S OWN
/// PICTURE of alice: started from what `accountView` said and moved by the
/// service's own fold of every event the plugin is sent.
struct Walk {
    host: Host,
    query: Prepared,
    page: u64,
    view: View,
    /// What the page shows: the last answer.
    shown: Value,
}

impl Walk {
    fn start() -> Walk {
        let mut host = Host::start();
        some_nfts(&mut host);
        let view = host.node.view("alice");
        let query = Prepared::new(MINE);
        let page = host.open("nft", VIEW, query.request());
        let shown = query.read(&host.last(page).answer);
        let walk = Walk {
            host,
            query,
            page,
            view,
            shown,
        };
        assert_eq!(walk.shown, walk.said());
        walk
    }

    /// What the service's own picture says the page shows.
    fn said(&self) -> Value {
        json!({"data": {"mine": mine("alice", &self.view, &self.host.node.nfts, false)}})
    }

    fn mine(&self) -> &Value {
        &self.shown["data"]["mine"]
    }

    /// ONE BLOCK in which the service does `acts`. What the page shows
    /// after it must be the service's own fold of the block's events; and
    /// THE SAME EVENTS DELIVERED A SECOND TIME must change nothing. How
    /// many answers the block brought.
    fn block(&mut self, acts: impl FnOnce(&mut Node) -> Vec<Event>) -> usize {
        let events = self.host.chain(acts);
        for event in &events {
            self.view.apply(event);
        }
        let items = self.host.items(self.page);
        if let Some(last) = items.last() {
            assert_eq!(
                (last.block, last.pending, last.followed),
                (self.host.node.block, false, true),
                "after {events:?}"
            );
            self.shown = self.query.read(&last.answer);
        }
        assert_eq!(self.shown, self.said(), "after {events:?}");
        self.host.block(events.iter().map(sent).collect());
        let again = self.host.items(self.page);
        assert!(
            again.is_empty(),
            "a second delivery of {events:?} changed the answer: {again:?}"
        );
        items.len()
    }
}

#[test]
fn minted_by_the_account_adds_the_nft_with_its_issuer_and_nothing_is_read() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    assert_eq!(walk.block(|node| vec![node.mint(11, "alice")]), 1);
    assert_eq!(
        walk.mine()["owned"][3],
        json!({"id": 11, "issuer": "alice", "offeredTo": ""})
    );
    // Somebody else's new NFT is not the account's.
    assert_eq!(walk.block(|node| vec![node.mint(12, "bob")]), 0);
    // (Who made a new NFT is in its event: the node is not asked.)
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

#[test]
fn burned_by_the_account_removes_the_nft_and_nothing_is_read() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    assert_eq!(walk.block(|node| vec![node.burn(3)]), 1);
    assert_eq!(
        walk.mine()["owned"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [5, 8]
    );
    // Somebody else's.
    assert_eq!(walk.block(|node| vec![node.burn(2)]), 0);
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

#[test]
fn offered_shows_on_the_side_of_the_account_it_is_about() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    // By the account: its own NFT says whom it is on offer to.
    assert_eq!(walk.block(|node| vec![node.credit(3, "carol")]), 1);
    assert_eq!(
        walk.mine()["owned"][0],
        json!({"id": 3, "issuer": "alice", "offeredTo": "carol"})
    );
    assert_eq!(
        walk.mine()["outgoing"],
        json!([
            {"id": 3, "issuer": "alice", "from": "alice", "to": "carol"},
            {"id": 5, "issuer": "alice", "from": "alice", "to": "bob"},
        ])
    );
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
    // To the account, of an NFT it never saw: the offer shows, and who
    // made the NFT is asked ONCE, by its id (it is not the account's own).
    assert_eq!(walk.block(|node| vec![node.mint(12, "bob")]), 0);
    assert_eq!(walk.block(|node| vec![node.credit(12, "alice")]), 2);
    assert_eq!(
        walk.mine()["incoming"],
        json!([
            {"id": 9, "issuer": "bob", "from": "bob", "to": "alice"},
            {"id": 12, "issuer": "bob", "from": "bob", "to": "alice"},
        ])
    );
    assert_eq!(walk.host.reads.len(), reads + 1, "{:?}", walk.host.reads);
    assert!(
        walk.host.reads[reads].contains("nftDetails(nftId: 12)"),
        "{}",
        walk.host.reads[reads]
    );
    // Between two others.
    assert_eq!(walk.block(|node| vec![node.credit(2, "bob")]), 0);
    assert_eq!(walk.host.reads.len(), reads + 1);
}

#[test]
fn accepted_moves_the_nft_to_whoever_accepted_it() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    // The account accepts what was on offer to it: it owns it now. (Who
    // made it was learnt when the offer was first seen: not read again.)
    assert_eq!(walk.block(|node| vec![node.debit(9)]), 1);
    assert_eq!(
        walk.mine()["owned"][3],
        json!({"id": 9, "issuer": "bob", "offeredTo": ""})
    );
    assert_eq!(walk.mine()["incoming"], json!([]));
    // bob accepts what the account offered: it is no longer the account's.
    assert_eq!(walk.block(|node| vec![node.debit(5)]), 1);
    assert_eq!(walk.mine()["outgoing"], json!([]));
    assert!(walk.mine()["owned"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["id"] != 5));
    // Between two others.
    assert_eq!(
        walk.block(|node| vec![node.credit(2, "bob"), node.debit(2)]),
        0
    );
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

#[test]
fn taken_back_removes_the_offer_and_the_nft_stays_its_owners() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    // The account takes back what it offered.
    assert_eq!(walk.block(|node| vec![node.uncredit(5)]), 1);
    assert_eq!(walk.mine()["outgoing"], json!([]));
    assert_eq!(
        walk.mine()["owned"][1],
        json!({"id": 5, "issuer": "alice", "offeredTo": ""})
    );
    // bob takes back what he offered the account.
    assert_eq!(walk.block(|node| vec![node.uncredit(9)]), 1);
    assert_eq!(walk.mine()["incoming"], json!([]));
    assert_eq!(walk.mine()["owned"].as_array().unwrap().len(), 3);
    // Between two others.
    assert_eq!(walk.block(|node| vec![node.credit(2, "bob")]), 0);
    assert_eq!(walk.block(|node| vec![node.uncredit(2)]), 0);
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

#[test]
fn auto_accept_set_replaces_the_accounts_setting() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    assert_eq!(walk.mine()["autoAccept"], false);
    assert_eq!(
        walk.block(|node| vec![node.set_auto("alice", Some(true))]),
        1
    );
    assert_eq!(walk.mine()["autoAccept"], true);
    // (No stored choice: the service's default applies.)
    assert_eq!(walk.block(|node| vec![node.set_auto("alice", None)]), 1);
    assert_eq!(walk.mine()["autoAccept"], Value::Null);
    // Somebody else's.
    assert_eq!(walk.block(|node| vec![node.set_auto("bob", Some(true))]), 0);
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

#[test]
fn an_nft_that_arrives_whole_in_one_block_is_looked_up_in_the_accounts_own_list() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    assert_eq!(walk.block(|node| vec![node.mint(13, "carol")]), 0);
    // Offered and accepted in one block: the account owns an NFT it never
    // saw on offer. Who made it: from ONE page of the account's own list,
    // not a read of that NFT.
    assert_eq!(
        walk.block(|node| vec![node.credit(13, "alice"), node.debit(13)]),
        2
    );
    assert_eq!(
        walk.mine()["owned"][3],
        json!({"id": 13, "issuer": "carol", "offeredTo": ""})
    );
    assert_eq!(walk.host.reads.len(), reads + 1, "{:?}", walk.host.reads);
    assert!(
        walk.host.reads[reads].contains(r#"nfts(user: "alice", first: 100)"#)
            && !walk.host.reads[reads].contains("nftDetails"),
        "{}",
        walk.host.reads[reads]
    );
}

#[test]
fn an_event_about_what_is_not_held_or_of_another_service_changes_nothing() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    let (alice, bob) = (number("alice"), number("bob"));
    let moved = |nft: u32| (nft, alice, bob, String::new());
    let about_nothing_held = [
        // An NFT the account does not have, and an offer it does not have.
        Event::Burned {
            nft: 77,
            owner: alice,
        },
        {
            let (nft, creditor, debitor, memo) = moved(77);
            Event::TakenBack {
                nft,
                creditor,
                debitor,
                memo,
            }
        },
        {
            let (nft, creditor, debitor, memo) = moved(77);
            Event::Accepted {
                nft,
                creditor,
                debitor,
                memo,
            }
        },
        // What is held already, said again.
        Event::Minted {
            nft: 3,
            issuer: alice,
        },
        {
            let (nft, creditor, debitor, memo) = moved(5);
            Event::Offered {
                nft,
                creditor,
                debitor,
                memo,
            }
        },
        Event::AutoAcceptSet {
            account: alice,
            setting: Some(false),
        },
    ];
    for event in &about_nothing_held {
        walk.host.node.block += 1;
        walk.host.block(vec![sent(event)]);
        assert!(walk.host.items(walk.page).is_empty(), "{event:?}");
    }
    // An event of ANOTHER service that reads like one of this service's,
    // and bytes that are no event.
    let new = Event::Minted {
        nft: 77,
        issuer: alice,
    };
    walk.host.node.block += 1;
    walk.host
        .block(vec![sent_by("tokens", &new), vec![1, 2, 3], vec![]]);
    assert!(walk.host.items(walk.page).is_empty());
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
    // (They did reach the plugin: the same event of THIS service is taken.)
    assert_eq!(walk.block(|node| vec![node.mint(77, "alice")]), 1);
}

#[test]
fn an_event_of_a_block_the_start_already_includes_is_not_put_in_again() {
    let mut walk = Walk::start();
    let reads = walk.host.reads.len();
    let gone = Event::Burned {
        nft: 3,
        owner: number("alice"),
    };
    // The start was read at block 40 and says alice owns NFT 3. An event
    // of that block, or of one before it, is of before the start: what
    // the start says stands.
    for block in [40, 39] {
        walk.host.update(Update {
            block,
            answer: None,
            events: vec![sent(&gone)],
        });
        assert!(walk.host.items(walk.page).is_empty(), "block {block}");
    }
    // (The same event in a block after the start is taken.)
    assert_eq!(walk.block(|node| vec![node.burn(3)]), 1);
    assert_eq!(walk.host.reads.len(), reads, "{:?}", walk.host.reads);
}

/// A row of numbers that is the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }
}

#[test]
fn the_plugins_fold_is_the_services_own_fold_event_for_event() {
    let accounts = ["alice", "bob", "carol"].map(number);
    let me = accounts[0];
    let mut dice = Dice(7);
    // The service's picture of the account, and the plugin's.
    let mut said = View {
        me,
        ..View::default()
    };
    let mut held = picture::Held::default();
    let mut changes = 0;
    for step in 0..4000 {
        let nft = 1 + dice.roll(5) as u32;
        let (creditor, debitor) = (
            accounts[dice.roll(3) as usize],
            accounts[dice.roll(3) as usize],
        );
        let memo = String::new();
        let event = match dice.roll(6) {
            0 => Event::Minted {
                nft,
                issuer: creditor,
            },
            1 => Event::Burned {
                nft,
                owner: creditor,
            },
            2 => Event::Offered {
                nft,
                creditor,
                debitor,
                memo,
            },
            3 => Event::Accepted {
                nft,
                creditor,
                debitor,
                memo,
            },
            4 => Event::TakenBack {
                nft,
                creditor,
                debitor,
                memo,
            },
            _ => Event::AutoAcceptSet {
                account: creditor,
                setting: [None, Some(false), Some(true)][dice.roll(3) as usize],
            },
        };
        // (As the plugin gets it: the service's bytes, read by the plugin.)
        let read = events::decode(&sent(&event), number("nft")).expect("an event of the service");
        let before = said.clone();
        said.apply(&event);
        let changed = held.apply(me, &read);
        assert_eq!(
            (&held.owned, &held.offers, held.auto_accept),
            (&said.owned, &said.offers, said.auto_accept),
            "step {step}: {event:?}"
        );
        // It says whether it changed anything, and a second time it does not.
        assert_eq!(changed, said != before, "step {step}: {event:?}");
        let once = held.clone();
        assert!(!held.apply(me, &read), "step {step}: {event:?} twice");
        assert_eq!(held, once, "step {step}: {event:?} twice");
        changes += usize::from(changed);
    }
    // (The walk did go somewhere.)
    assert!(changes > 500, "{changes}");
}

// ------------------------------------------------------------ not followed

/// The node is full: it answers the subscription's query and ends it.
fn no_place(host: &mut Host) {
    host.answer_subscription();
    host.end_subscription(kind::NO_PLACE);
}

fn ids(mine: &Value) -> Vec<u64> {
    mine["owned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_u64().unwrap())
        .collect()
}

#[test]
fn a_node_with_no_place_is_said_so_and_nothing_is_read_as_time_passes() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    some_nfts(&mut host);
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    // (Not answered before the subscription is.)
    assert!(host.items(page).is_empty());
    no_place(&mut host);
    // The answer is what the node said, and it says of itself that it is
    // not kept current.
    let item = host.last(page);
    assert_eq!(
        (item.block, item.pending, item.followed),
        (40, false, false)
    );
    let said = host.node.view("alice");
    assert_eq!(
        query.read(&item.answer)["data"]["mine"],
        mine("alice", &said, &host.node.nfts, false)
    );
    // The next subscription was asked for AT ONCE: the host holds it until
    // the node can be asked, and the plugin asked for no pause of its own.
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    let reads = host.reads.len();

    // TIME PASSES and the chain moves on: alice has a new NFT. The full
    // node answers the subscription and ends it, three times over. Nothing
    // is read, and an answer alone changes nothing that is shown.
    host.node.block += 1;
    host.node.mint(11, "alice");
    for _ in 0..3 {
        host.node.block += 1;
        no_place(&mut host);
    }
    assert!(host.items(page).is_empty());
    assert_eq!(
        (host.reads.len(), host.subscriptions.len(), host.pauses),
        (reads, 5, 0),
        "{:?}",
        host.reads
    );

    // THE PERSON NAVIGATES (a query is opened): the account's NFTs are
    // read, once, and both queries have the new one.
    let other = host.open("nft", VIEW, query.request());
    let item = host.last(other);
    assert_eq!(
        (item.block, item.followed),
        (host.node.block, false),
        "{item:?}"
    );
    assert_eq!(
        ids(&query.read(&item.answer)["data"]["mine"]),
        [3, 5, 8, 11]
    );
    assert_eq!(
        ids(&query.read(&host.last(page).answer)["data"]["mine"]),
        [3, 5, 8, 11]
    );
    let read: Vec<&String> = host.reads[reads..]
        .iter()
        .filter(|read| read.contains("accountView("))
        .collect();
    assert_eq!(read.len(), 1, "{:?}", host.reads);
    // (And who made the new one, which was not known.)
    assert_eq!(host.reads.len(), reads + 2, "{:?}", host.reads);
    let reads = host.reads.len();

    // THE NODE HAS A PLACE: its answer, and then its blocks. The answers
    // say they are kept current again, and from here the events are folded.
    host.node.block += 1;
    host.node.burn(3);
    host.follow_begins();
    let item = host.last(page);
    assert!(item.followed);
    assert_eq!(ids(&query.read(&item.answer)["data"]["mine"]), [5, 8, 11]);
    host.chain(|node| vec![node.burn(11)]);
    let item = host.last(page);
    assert_eq!((item.block, item.followed), (host.node.block, true));
    assert_eq!(ids(&query.read(&item.answer)["data"]["mine"]), [5, 8]);
    assert_eq!(
        (host.reads.len(), host.subscriptions.len(), host.pauses),
        (reads, 5, 0),
        "{:?}",
        host.reads
    );
}

#[test]
fn a_client_that_cannot_say_the_block_of_a_read_is_asked_the_plain_query() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.no_stamps = true;
    some_nfts(&mut host);
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    no_place(&mut host);
    let first = host.last(page);
    assert_eq!((first.block, first.followed), (40, false));
    let reads = host.reads.len();
    // The chain moves on, and the person navigates: what the node says
    // now is read by the plain query and shown, though it says no block.
    host.node.block += 1;
    host.node.mint(11, "alice");
    let other = host.open("nft", VIEW, query.request());
    let item = host.last(other);
    assert_eq!(
        ids(&query.read(&item.answer)["data"]["mine"]),
        [3, 5, 8, 11]
    );
    assert!(!item.followed);
    assert_eq!(
        host.reads[reads..]
            .iter()
            .filter(|read| read.contains("accountView("))
            .count(),
        1,
        "{:?}",
        host.reads
    );
}

#[test]
fn a_subscription_that_is_lost_is_asked_for_again_at_once_and_what_is_held_stays() {
    let mut host = Host::start();
    some_nfts(&mut host);
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    let before = host.last(page);
    assert!(before.followed);
    let reads = host.reads.len();
    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    // The same answer, saying it is not kept current.
    let item = host.item(page);
    assert_eq!(item.answer, before.answer);
    assert_eq!((item.block, item.followed), (before.block, false));
    assert_eq!(
        (host.reads.len(), host.subscriptions.len(), host.pauses),
        (reads, 2, 0)
    );
    // While it was away bob accepted NFT 5. When the events come again,
    // the answer that came with them is what is held.
    host.node.block += 3;
    host.node.debit(5);
    host.follow_begins();
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(ids(&query.read(&item.answer)["data"]["mine"]), [3, 8]);
    assert_eq!(host.reads.len(), reads, "{:?}", host.reads);
}

#[test]
fn a_service_that_refuses_ends_the_query_with_its_reason_and_is_not_asked_again() {
    let mut host = Host::start();
    some_nfts(&mut host);
    host.node.refuses = true;
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    assert!(host.items(page).is_empty());
    let why = host.ended(page).expect("the query ended");
    assert!(
        why.contains("the nft service refused the query") && why.contains("permission denied"),
        "{why}"
    );
    // Asked once: no second subscription, no read, and no pause to try again.
    for _ in 0..3 {
        host.node.block += 1;
        host.serve();
    }
    assert_eq!(
        (host.subscriptions.len(), host.reads.len(), host.pauses),
        (1, 0, 0)
    );
    // A query opened anew asks again.
    host.node.refuses = false;
    let page = host.open("nft", VIEW, query.request());
    assert_eq!(
        ids(&query.read(&host.last(page).answer)["data"]["mine"]),
        [3, 5, 8]
    );
    assert_eq!(host.subscriptions.len(), 2);
}
