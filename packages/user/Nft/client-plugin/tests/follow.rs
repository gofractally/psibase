//! The picture is kept current BY THE SERVICE'S EVENTS: each of the six
//! the service declares (`nft_core::ui::NftUi`), folded by the plugin's own
//! code, changes what an open query is answered as the reference fold of
//! it does (`common::View`: the fold the service's own test holds the
//! service to, written apart from the plugin's), a second delivery changes
//! nothing, and THE NODE IS NOT ASKED FOR ANY OF IT: every event names its
//! NFT's issuer. And what happens while the events are NOT followed:
//! nothing is read as time passes.
//!
//! No node and no broker: a host is played here, and it counts what it is
//! asked.

mod common;

use common::{account, mine, sent, sent_by, some_nfts, Host, Node, Prepared, View, MINE, VIEW};
use nft_client_plugin::{events, picture};
use nft_core::ui::NftUi;
use psibase_client_plugin::host::Update;
use psibase_client_plugin::kind;
use psio::pssz::BoundedString;
use serde_json::{json, Value};

/// alice's page, open on all of `mine`, and beside it THE SERVICE'S
/// PICTURE of alice: started from what `accountView` said and moved by the
/// reference fold of every event the plugin is sent.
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
        // (ONE answer: the start says who made each NFT.)
        let shown = query.read(&host.item(page).answer);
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

    /// What the service's picture says the page shows.
    fn said(&self) -> Value {
        json!({"data": {"mine": mine("alice", &self.view, false)}})
    }

    fn mine(&self) -> &Value {
        &self.shown["data"]["mine"]
    }

    /// ONE BLOCK in which the service does `acts`. What the page shows
    /// after it must be the reference fold of the block's events; and THE
    /// SAME EVENTS DELIVERED A SECOND TIME must change nothing. How many
    /// answers the block brought.
    ///
    /// (The plugin is sent EVERY event of the block, also those the node
    /// would send somebody else: what is not the account's is the fold's
    /// to leave alone.)
    fn block(&mut self, acts: impl FnOnce(&mut Node) -> Vec<NftUi>) -> usize {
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

    /// NOTHING WAS ASKED OF THE NODE since the page was opened: no query
    /// of the service (the subscription's own is not a read), and no
    /// second subscription. (Nor of the host about names: every account
    /// here reads back from its number.)
    fn nothing_was_read(&self) {
        assert!(self.host.reads.is_empty(), "{:?}", self.host.reads);
        assert_eq!(self.host.subscriptions.len(), 1);
        assert!(self.host.name_calls.is_empty());
    }
}

#[test]
fn minted_by_the_account_adds_the_nft_with_its_issuer_and_nothing_is_read() {
    let mut walk = Walk::start();
    assert_eq!(walk.block(|node| vec![node.mint(11, "alice")]), 1);
    assert_eq!(
        walk.mine()["owned"][3],
        json!({"id": 11, "issuer": "alice", "offeredTo": ""})
    );
    // Somebody else's new NFT is not the account's.
    assert_eq!(walk.block(|node| vec![node.mint(12, "bob")]), 0);
    walk.nothing_was_read();
}

#[test]
fn burned_by_the_account_removes_the_nft_and_nothing_is_read() {
    let mut walk = Walk::start();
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
    walk.nothing_was_read();
}

#[test]
fn offered_shows_on_the_side_of_the_account_it_is_about_with_who_made_the_nft() {
    let mut walk = Walk::start();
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
    // To the account, of an NFT IT NEVER SAW, which a third account made:
    // the offer shows whole in ONE answer, with who made the NFT. The
    // event says it, and the node is not asked.
    assert_eq!(walk.block(|node| vec![node.mint(12, "carol")]), 0);
    assert_eq!(
        walk.block(|node| vec![node.credit(12, "bob"), node.debit(12)]),
        0
    );
    assert_eq!(walk.block(|node| vec![node.credit(12, "alice")]), 1);
    assert_eq!(
        walk.mine()["incoming"],
        json!([
            {"id": 9, "issuer": "bob", "from": "bob", "to": "alice"},
            {"id": 12, "issuer": "carol", "from": "bob", "to": "alice"},
        ])
    );
    // Between two others.
    assert_eq!(walk.block(|node| vec![node.credit(2, "bob")]), 0);
    walk.nothing_was_read();
}

#[test]
fn accepted_moves_the_nft_to_whoever_accepted_it() {
    let mut walk = Walk::start();
    // The account accepts what was on offer to it: it owns it now, and
    // who made it is what the offer said.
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
    walk.nothing_was_read();
}

#[test]
fn taken_back_removes_the_offer_and_the_nft_stays_its_owners() {
    let mut walk = Walk::start();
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
    walk.nothing_was_read();
}

#[test]
fn auto_debit_set_adds_and_takes_off_one_issuer_of_those_accepted_at_once() {
    let mut walk = Walk::start();
    assert_eq!(walk.mine()["autoAccept"], json!(["carol"]));
    // Another issuer, on: the list has both, in the order of their numbers.
    assert_eq!(walk.block(|node| node.set_auto("alice", "bob", true)), 1);
    let mut both = ["bob", "carol"];
    both.sort_by_key(|name| account(name));
    assert_eq!(walk.mine()["autoAccept"], json!(both));
    // The first, off: that issuer alone is taken off.
    assert_eq!(walk.block(|node| node.set_auto("alice", "carol", false)), 1);
    assert_eq!(walk.mine()["autoAccept"], json!(["bob"]));
    assert_eq!(walk.block(|node| node.set_auto("alice", "bob", false)), 1);
    assert_eq!(walk.mine()["autoAccept"], json!([]));
    // Somebody else's choice, and somebody's choice ABOUT the account as
    // an issuer: neither is the account's.
    assert_eq!(walk.block(|node| node.set_auto("bob", "carol", true)), 0);
    assert_eq!(walk.block(|node| node.set_auto("bob", "alice", true)), 0);
    walk.nothing_was_read();
}

#[test]
fn an_nft_that_arrives_whole_in_one_block_is_held_with_who_made_it_and_nothing_is_read() {
    let mut walk = Walk::start();
    assert_eq!(walk.block(|node| vec![node.mint(13, "carol")]), 0);
    // carol SENDS it to the account, which accepts carol's NFTs at once:
    // offered and accepted in one block. The account owns an NFT it never
    // saw on offer, and who made it is in the events.
    let told = walk.host.node.clone().transfer(13, "alice");
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(walk.block(|node| node.transfer(13, "alice")), 1);
    assert_eq!(
        walk.mine()["owned"][3],
        json!({"id": 13, "issuer": "carol", "offeredTo": ""})
    );
    assert_eq!(walk.mine()["incoming"].as_array().unwrap().len(), 1);
    // bob's are not accepted at once: one he sends waits.
    assert_eq!(walk.block(|node| vec![node.mint(14, "bob")]), 0);
    assert_eq!(walk.block(|node| node.transfer(14, "alice")), 1);
    assert_eq!(
        walk.mine()["incoming"][1],
        json!({"id": 14, "issuer": "bob", "from": "bob", "to": "alice"})
    );
    walk.nothing_was_read();
}

#[test]
fn an_event_that_reaches_the_account_only_as_the_issuer_changes_nothing_of_its_own() {
    let mut walk = Walk::start();
    // The account makes NFT 20 and gives it away: bob has it.
    assert_eq!(walk.block(|node| vec![node.mint(20, "alice")]), 1);
    assert_eq!(walk.block(|node| vec![node.credit(20, "bob")]), 1);
    assert_eq!(walk.block(|node| vec![node.debit(20)]), 1);
    let before = walk.shown.clone();
    // bob offers it to carol, carol accepts it, carol burns it. The
    // account is told of the last two AS THE ISSUER (who holds what it
    // made changed): nothing of its own did.
    let alice = account("alice");
    let mut then = walk.host.node.clone();
    then.credit(20, "carol");
    assert!(matches!(
        then.debit(20),
        NftUi::Accepted { issuer, creditor, debitor, .. }
            if issuer == alice && creditor != alice && debitor != alice
    ));
    assert!(matches!(
        then.burn(20),
        NftUi::Burned { issuer, owner, .. } if issuer == alice && owner != alice
    ));
    assert_eq!(walk.block(|node| vec![node.credit(20, "carol")]), 0);
    assert_eq!(walk.block(|node| vec![node.debit(20)]), 0);
    assert_eq!(walk.block(|node| vec![node.burn(20)]), 0);
    assert_eq!(walk.shown, before);
    walk.nothing_was_read();
}

#[test]
fn an_event_about_what_is_not_held_or_of_another_service_changes_nothing() {
    let mut walk = Walk::start();
    let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
    let memo = || BoundedString(String::new());
    let about_nothing_held = [
        // An NFT the account does not have, and an offer it does not have.
        NftUi::Burned {
            nft: 77,
            issuer: alice,
            owner: alice,
        },
        NftUi::TakenBack {
            nft: 77,
            issuer: alice,
            creditor: alice,
            debitor: bob,
            memo: memo(),
        },
        NftUi::Accepted {
            nft: 77,
            issuer: alice,
            creditor: alice,
            debitor: bob,
            memo: memo(),
        },
        // What is held already, said again.
        NftUi::Minted {
            nft: 3,
            issuer: alice,
        },
        NftUi::Offered {
            nft: 5,
            issuer: alice,
            creditor: alice,
            debitor: bob,
            memo: memo(),
        },
        NftUi::AutoDebitSet {
            account: alice,
            issuer: carol,
            autodebit: true,
        },
        NftUi::AutoDebitSet {
            account: alice,
            issuer: bob,
            autodebit: false,
        },
        // THE ACCOUNT IS ONLY THE ISSUER IN IT, of an NFT (3) and an offer
        // (5, to bob) that it does hold: what it holds is not what the
        // event is about, and stays.
        NftUi::Burned {
            nft: 3,
            issuer: alice,
            owner: carol,
        },
        NftUi::Accepted {
            nft: 5,
            issuer: alice,
            creditor: carol,
            debitor: bob,
            memo: memo(),
        },
        NftUi::TakenBack {
            nft: 5,
            issuer: alice,
            creditor: carol,
            debitor: bob,
            memo: memo(),
        },
        NftUi::Offered {
            nft: 3,
            issuer: alice,
            creditor: carol,
            debitor: bob,
            memo: memo(),
        },
    ];
    for event in &about_nothing_held {
        walk.host.node.block += 1;
        walk.host.block(vec![sent(event)]);
        assert!(walk.host.items(walk.page).is_empty(), "{event:?}");
    }
    // An event of ANOTHER service that reads like one of this service's,
    // and bytes that are no event.
    let new = NftUi::Minted {
        nft: 77,
        issuer: alice,
    };
    walk.host.node.block += 1;
    walk.host
        .block(vec![sent_by("tokens", &new), vec![1, 2, 3], vec![]]);
    assert!(walk.host.items(walk.page).is_empty());
    walk.nothing_was_read();
    // (They did reach the plugin: the same event of THIS service is taken.)
    assert_eq!(walk.block(|node| vec![node.mint(77, "alice")]), 1);
}

#[test]
fn an_event_of_a_block_the_start_already_includes_is_not_put_in_again() {
    let mut walk = Walk::start();
    let gone = NftUi::Burned {
        nft: 3,
        issuer: account("alice"),
        owner: account("alice"),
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
    walk.nothing_was_read();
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

/// EVERY EVENT THERE CAN BE, in any order, whether or not the service
/// could say it of what is held: the account as the issuer, the owner, the
/// creditor, the debitor, any of them or none, of five NFTs and three
/// accounts. After each, what the plugin holds is what the reference fold
/// holds; the plugin says whether it changed anything; and the same event
/// a second time changes nothing.
#[test]
fn the_plugins_fold_is_the_reference_fold_event_for_event() {
    let accounts = ["alice", "bob", "carol"].map(account);
    let me = accounts[0];
    let mut dice = Dice(7);
    // The service's picture of the account, and the plugin's.
    let mut said = View {
        me,
        ..View::default()
    };
    let mut held = picture::Held::default();
    let (mut changes, mut as_issuer_only) = (0, 0);
    for step in 0..8000 {
        let nft = 1 + dice.roll(5) as u32;
        let mut any = || accounts[dice.roll(3) as usize];
        let (issuer, creditor, debitor) = (any(), any(), any());
        let memo = BoundedString(String::new());
        let event = match dice.roll(6) {
            0 => NftUi::Minted { nft, issuer },
            1 => NftUi::Burned {
                nft,
                issuer,
                owner: creditor,
            },
            2 => NftUi::Offered {
                nft,
                issuer,
                creditor,
                debitor,
                memo,
            },
            3 => NftUi::Accepted {
                nft,
                issuer,
                creditor,
                debitor,
                memo,
            },
            4 => NftUi::TakenBack {
                nft,
                issuer,
                creditor,
                debitor,
                memo,
            },
            _ => NftUi::AutoDebitSet {
                account: creditor,
                issuer,
                autodebit: dice.roll(2) == 1,
            },
        };
        // (As the plugin gets it: the declared bytes, read by the plugin.)
        let read = events::decode(&sent(&event), account("nft")).expect("an event of the service");
        let before = said.clone();
        said.apply(&event);
        let changed = held.apply(me, &read);
        let offers: std::collections::BTreeMap<u32, _> = held
            .offers
            .iter()
            .map(|(nft, offer)| (*nft, (offer.issuer, offer.creditor, offer.debitor)))
            .collect();
        assert_eq!(
            (&held.owned, &offers, &held.auto_accept),
            (&said.owned, &said.offers, &said.auto),
            "step {step}: {event:?}"
        );
        // It says whether it changed anything, and a second time it does not.
        assert_eq!(changed, said != before, "step {step}: {event:?}");
        let once = held.clone();
        assert!(!held.apply(me, &read), "step {step}: {event:?} twice");
        assert_eq!(held, once, "step {step}: {event:?} twice");
        changes += usize::from(changed);
        // An event the account is in ONLY as the issuer never changes
        // what it holds.
        let only_the_issuer = match &event {
            NftUi::Burned { issuer, owner, .. } => *issuer == me && *owner != me,
            NftUi::Accepted {
                issuer,
                creditor,
                debitor,
                ..
            } => *issuer == me && *creditor != me && *debitor != me,
            _ => false,
        };
        if only_the_issuer {
            assert!(!changed, "step {step}: {event:?}");
            as_issuer_only += 1;
        }
    }
    // (The walk did go somewhere, and did come by the issuer's events.)
    assert!(changes > 1000, "{changes}");
    assert!(as_issuer_only > 100, "{as_issuer_only}");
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
        mine("alice", &said, false)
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
    // (And nothing else: what was read says who made the new one.)
    assert_eq!(host.reads.len(), reads + 1, "{:?}", host.reads);
    assert_eq!(
        query.read(&item.answer)["data"]["mine"]["owned"][3],
        json!({"id": 11, "issuer": "alice", "offeredTo": ""})
    );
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
