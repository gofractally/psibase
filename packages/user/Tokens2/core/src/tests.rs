//! The view's invariant, and what of the service is not the transfer
//! rule (the rule's own tests are in `rules`).
//!
//! `query(n+1) == apply(query(n), events(n+1))`, for every account and
//! for a reader who is not signed in, over long random sequences of
//! actions, with the events taken through their bytes and through the
//! same audience check a node makes. And at every block the token's
//! invariants (`MemLedger::check`): nothing is made or lost by moving it.

use crate::actions::Action;
use crate::events::{self, Audience, Event, Kind};
use crate::ledger::{mine_key, Addr, IconType, Ledger, LedgerRead, Slice};
use crate::model::fuzz::{likely_action, random_action, Cast, Rng, EXCHANGE_TERMS, FUEL, FUEL_TERMS, SAVINGS, TRADING};
use crate::model::{MemLedger, NFT_SERVICE, SERVICE, SYMBOLS};
use crate::owned::{self, held, moved, token_of, Entry};
use crate::view::{read_token, snapshot, snapshot_first, snapshot_within, Reach, View};
use crate::{flag, kind, orders, terms, Account, Amount, Error, State, Tid};
use core::ops::Bound;
use std::collections::BTreeSet;

const ALICE: Account = 10;
const BOB: Account = 11;
const CAROL: Account = 12;
const DAVE: Account = 13;
const USERS: [Account; 4] = [ALICE, BOB, CAROL, DAVE];
const EXCHANGE: Account = 20;
const VSERVER: Account = 21;
const NOBODY: Account = 99; // does not exist

const CAST: Cast = Cast {
    users: USERS,
    service: SERVICE,
    symbols: SYMBOLS,
    exchange: EXCHANGE,
    vserver: VSERVER,
    nobody: NOBODY,
    data: &[1, 2, 3],
};

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend(USERS);
    l.accounts.extend([SERVICE, SYMBOLS, EXCHANGE, VSERVER]);
    l.files.insert([1; 32], 1000);
    l.files.insert([2; 32], 32 * 1024);
    l.files.insert([3; 32], 32 * 1024 + 1);
    l
}

/// A token of `owner`'s with `amount` minted to the owner.
fn token(l: &mut MemLedger, owner: Account, amount: Amount) -> Tid {
    let id = l.push(owner, &Action::Create { precision: 4, max_issued: 1_000_000 }).unwrap().unwrap();
    if amount > 0 {
        l.push(owner, &Action::Mint { token: id, amount, memo: "m".into() }).unwrap();
    }
    id
}

/// A ledger with one token of alice's, 1000 minted, and the offers of an
/// exchange and of the resource service.
fn world() -> (MemLedger, Tid) {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 1000);
    for account in [BOB, CAROL, DAVE, EXCHANGE, VSERVER] {
        l.push(account, &Action::Accept { token: t }).unwrap();
    }
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: TRADING, terms: Some(EXCHANGE_TERMS) }).unwrap();
    l.push(VSERVER, &Action::SetOffer { token: t, kind: FUEL, terms: Some(FUEL_TERMS) }).unwrap();
    (l, t)
}

fn send(l: &mut MemLedger, sender: Account, token: Tid, from: Addr, to: Addr, amount: Amount) -> crate::Result<Option<Tid>> {
    l.push(sender, &Action::Transfer { token, from, to, amount, memo: "memo".into(), data: vec![1, 2], flags: 0 })
}

fn own(account: Account) -> Addr {
    Addr::own(account)
}

fn mine_of(emitted: &[(Audience, Event)], reader: Account) -> Vec<Event> {
    emitted.iter().filter(|(audience, _)| audience.includes(Some(reader))).map(|(_, e)| e.clone()).collect()
}

#[test]
fn a_memo_is_at_most_80_bytes_and_data_at_most_256_of_pjson() {
    let (mut l, t) = world();
    let with = |memo: &str, data: Vec<u8>| Action::Transfer {
        token: t,
        from: own(ALICE),
        to: own(BOB),
        amount: 1,
        memo: memo.into(),
        data,
        flags: 0,
    };
    // 80 bytes, which is fewer than 80 characters of this text.
    let text = "é".repeat(40);
    assert_eq!(text.len(), 80);
    l.push(ALICE, &with(&text, Vec::new())).unwrap();
    assert_eq!(l.push(ALICE, &with(&"é".repeat(41), Vec::new())), Err(Error::MemoTooLong));
    l.push(ALICE, &with("", vec![5; 256])).unwrap();
    assert_eq!(l.push(ALICE, &with("", vec![5; 257])), Err(Error::DataTooLong));
    // The model's "not pjson" starts with 0xff.
    assert_eq!(l.push(ALICE, &with("", vec![0xff, 1])), Err(Error::BadData));
    l.check(t);
}

#[test]
fn icons_and_the_system_token() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let icon = |hash: u8| Action::SetIcon { token: t, hash: [hash; 32], kind: IconType::Png };
    assert_eq!(l.push(BOB, &icon(1)), Err(Error::NotOwner));
    assert_eq!(l.push(ALICE, &icon(9)), Err(Error::IconMissing));
    assert_eq!(l.push(ALICE, &icon(3)), Err(Error::IconTooLarge));
    l.push(ALICE, &icon(2)).unwrap();
    assert_eq!(l.icon(t), Some([2; 32]));
    l.push(ALICE, &Action::RemoveIcon { token: t }).unwrap();
    assert_eq!(l.push(ALICE, &Action::RemoveIcon { token: t }), Err(Error::NoIcon));
}

#[test]
fn packed_events_carry_their_readers_and_read_back() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    send(&mut l, ALICE, t, own(ALICE), Addr::escrow(VSERVER, CAROL, FUEL), 3).unwrap();
    let emitted = l.take_events();
    assert!(emitted.len() >= 6);
    for (audience, event) in &emitted {
        let packed = events::pack(audience, event);
        let (read_audience, body) = events::unpack(&packed).expect("it unpacks");
        assert_eq!(&read_audience, audience);
        let (service, read) = events::unpack_body(body).expect("the body reads");
        assert_eq!((service, &read), (0, event));
        assert_eq!(Event::from_data(event.index(), &event.data()).as_ref(), Some(event));
        // One byte more or less is not that event.
        let data = event.data();
        assert_eq!(Event::from_data(event.index(), &data[..data.len() - 1]), None);
        let mut longer = data.clone();
        longer.push(0);
        assert_eq!(Event::from_data(event.index(), &longer), None);
    }
    // A movement is for the accounts of both addresses, and nobody else.
    let fuel = emitted.iter().rev().find(|(_, e)| matches!(e, Event::Transferred { .. })).unwrap();
    assert_eq!(fuel.0, Audience::of(&[ALICE, CAROL, VSERVER]));
    // The largest event fits what a node carries.
    let largest = Event::Transferred {
        token: t,
        from: Addr::tagged(1, 2, 3, u128::MAX),
        from_terms: u8::MAX,
        to: Addr::tagged(4, 5, 6, u128::MAX),
        to_terms: u8::MAX,
        amount: u64::MAX,
        flags: flag::ALL,
        memo: "é".repeat(40),
        data: vec![7; 256],
        by: u64::MAX,
    };
    assert!(largest.data().len() <= events::MAX_EVENT_DATA, "{} bytes", largest.data().len());
}

#[test]
fn a_tokens_symbol_is_what_the_symbol_service_says_and_everybody_is_told() {
    let (mut l, t) = world();
    let cfe = 0xCFE;
    // Nobody else names a token: not its owner, not this service.
    for sender in [ALICE, BOB, SERVICE] {
        assert_eq!(l.push(sender, &Action::SetSymbol { token: t, symbol: cfe }), Err(Error::Unauthorized));
    }
    assert_eq!(l.push(SYMBOLS, &Action::SetSymbol { token: 99, symbol: cfe }), Err(Error::TokenNotFound));
    l.take_events();

    // A reader who holds the token, and one who is not signed in and
    // watches it, both follow.
    let mut holder = snapshot(&l, ALICE, 0, &BTreeSet::new());
    let mut public = snapshot(&l, 0, 0, &BTreeSet::from([t]));
    assert_eq!(holder.tokens[&t].symbol, 0);

    l.push(SYMBOLS, &Action::SetSymbol { token: t, symbol: cfe }).unwrap();
    assert_eq!(l.token(t).unwrap().symbol, cfe);
    let emitted = l.take_events();
    assert_eq!(emitted, vec![(Audience::Public, Event::SymbolSet { token: t, symbol: cfe })]);
    for view in [&mut holder, &mut public] {
        deliver(view, 1, &emitted, &l);
        assert_eq!(view.tokens[&t].symbol, cfe);
        assert_eq!(*view, View { since: view.since, moves: view.moves, ..snapshot(&l, view.me, 1, &view.watched) });
    }

    // Saying the same again changes nothing and tells nobody.
    l.push(SYMBOLS, &Action::SetSymbol { token: t, symbol: cfe }).unwrap();
    assert!(l.take_events().is_empty());

    // Taken off: the token is known by its number again.
    l.push(SYMBOLS, &Action::SetSymbol { token: t, symbol: 0 }).unwrap();
    let emitted = l.take_events();
    assert_eq!(emitted, vec![(Audience::Public, Event::SymbolSet { token: t, symbol: 0 })]);
    deliver(&mut holder, 2, &emitted, &l);
    assert_eq!(holder.tokens[&t].symbol, 0);
    l.check(t);
}

#[test]
fn a_view_takes_the_blocks_after_the_one_it_was_read_at_each_in_as_many_parts_as_it_comes() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    l.take_events();
    // Read at block 5: that block is in it whole.
    let mut bob = snapshot(&l, BOB, 5, &BTreeSet::new());
    assert!(!bob.takes(4) && !bob.takes(5), "a view takes events of the block it was read at");
    assert!(bob.takes(6));
    // Two transfers to bob in block 6, sent as two parts.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 3).unwrap();
    let first = l.take_events();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 4).unwrap();
    let second = l.take_events();
    let mine = |emitted: &[(Audience, Event)]| -> Vec<Event> {
        emitted.iter().filter(|(audience, _)| audience.includes(Some(BOB))).map(|(_, e)| e.clone()).collect()
    };
    assert!(bob.apply_block(6, &mine(&first)));
    // The view has come to block 6, and the block's next part is still taken.
    assert_eq!(bob.block, 6);
    assert!(bob.takes(6), "the second part of a block is refused");
    assert!(bob.apply_block(6, &mine(&second)));
    for id in bob.missing_tokens() {
        bob.supply_token(id, read_token(&l, id).unwrap());
    }
    // Two movements named bob; a view read afresh has taken none.
    assert_eq!(bob.moves, 2);
    assert_eq!(bob, View { since: 5, moves: 2, ..snapshot(&l, BOB, 6, &BTreeSet::new()) });
    // Held as bytes between parts, it still knows where it was read.
    let held = View::from_bytes(&bob.to_bytes()).unwrap();
    assert_eq!(held, bob);
    assert!(!held.takes(5) && held.takes(6) && held.takes(7));
    // On to block 7: nothing more of block 6 is taken.
    assert!(bob.apply_block(7, &[]));
    assert!(!bob.takes(6) && bob.takes(7) && bob.takes(8));
}

#[test]
fn a_view_counts_every_movement_that_names_its_reader_whatever_it_changes() {
    let (mut l, t) = world();
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: SAVINGS, terms: Some(EXCHANGE_TERMS) }).unwrap();
    // Bob accepts the token and deposits 20 with the exchange.
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();
    send(&mut l, BOB, t, own(BOB), Addr::escrow(EXCHANGE, BOB, TRADING), 20).unwrap();
    l.take_events();

    let mine = |who: Account, emitted: &[(Audience, Event)]| -> Vec<Event> {
        emitted.iter().filter(|(audience, _)| audience.includes(Some(who))).map(|(_, e)| e.clone()).collect()
    };
    let mut exchange = snapshot(&l, EXCHANGE, 5, &BTreeSet::new());
    let mut bob = snapshot(&l, BOB, 5, &BTreeSet::new());
    let mut carol = snapshot(&l, CAROL, 5, &BTreeSet::new());
    assert_eq!((exchange.moves, bob.moves), (0, 0));

    // The exchange moves 5 of what it holds for bob from one of its
    // holdings to another. For the exchange no figure changes: it holds
    // 20 for others before and after. It is a movement all the same, and
    // an entry in the history of both.
    let shown = |view: &View| {
        let h = view.holding(t);
        (h.own, h.held_for_others, h.held_for_me)
    };
    let before = shown(&exchange);
    send(&mut l, EXCHANGE, t, Addr::escrow(EXCHANGE, BOB, TRADING), Addr::escrow(EXCHANGE, BOB, SAVINGS), 5).unwrap();
    let moved = l.take_events();
    assert!(exchange.apply_block(6, &mine(EXCHANGE, &moved)));
    assert!(bob.apply_block(6, &mine(BOB, &moved)));
    assert!(carol.apply_block(6, &mine(CAROL, &moved)));
    assert_eq!(shown(&exchange), before, "the exchange's figures moved");
    assert_eq!((exchange.moves, bob.moves, carol.moves), (1, 1, 0));

    // A setting is not a movement.
    l.push(BOB, &Action::SetState { token: t, state: State::Ask }).unwrap();
    let set = l.take_events();
    assert!(bob.apply_block(7, &mine(BOB, &set)));
    assert_eq!(bob.moves, 1);

    // The count is kept with the view between calls, and starts again
    // with a view read anew.
    assert_eq!(View::from_bytes(&bob.to_bytes()).unwrap().moves, 1);
    assert_eq!(snapshot(&l, BOB, 7, &BTreeSet::new()).moves, 0);
    l.check(t);
}

#[test]
fn a_state_is_the_accounts_own_and_is_told_to_it_alone() {
    let (mut l, t) = world();
    l.take_events();
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    assert_eq!(
        l.take_events(),
        vec![(Audience::of(&[BOB]), Event::StateSet { account: BOB, token: t, state: State::Reject })]
    );
    // It is the arrival bits of the account's own address, and a row
    // with nothing but a state in it is kept.
    assert_eq!(l.row(t, &own(BOB)).unwrap(), crate::ledger::Row { amount: 0, terms: terms::OWN | terms::REFUSES, orders: 0 });
    // The same again: nothing changes, nobody is told.
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    assert!(l.take_events().is_empty());
    // Back to ask: the row has nothing in it and stays, as the record
    // that bob accepted the token.
    l.push(BOB, &Action::SetState { token: t, state: State::Ask }).unwrap();
    assert_eq!(l.row(t, &own(BOB)), Some(crate::ledger::Row::own()));
    // A state is set on a balance, which an account that has not accepted
    // the token has not.
    assert_eq!(l.push(BOB, &Action::SetState { token: 99, state: State::Accept }), Err(Error::NotAccepted));
    let other = token(&mut l, ALICE, 0);
    assert_eq!(l.push(BOB, &Action::SetState { token: other, state: State::Accept }), Err(Error::NotAccepted));
    l.check(t);
}

#[test]
fn a_view_sums_what_its_reader_holds_and_what_is_held_for_it_from_the_rows() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();
    send(&mut l, BOB, t, own(BOB), Addr::escrow(EXCHANGE, BOB, TRADING), 20).unwrap();
    send(&mut l, BOB, t, own(BOB), Addr::escrow(VSERVER, BOB, FUEL), 5).unwrap();
    send(&mut l, BOB, t, own(BOB), own(CAROL), 4).unwrap(); // waits: bob holds it for carol
    let bob = snapshot(&l, BOB, 1, &BTreeSet::new()).holding(t);
    // Fuel is held for bob and he cannot withdraw it: not in "for me".
    assert_eq!((bob.own, bob.held_for_others, bob.held_for_me, bob.state), (21, 4, 20, State::Accept));
    let exchange = snapshot(&l, EXCHANGE, 1, &BTreeSet::new()).holding(t);
    assert_eq!((exchange.own, exchange.held_for_others, exchange.held_for_me), (0, 20, 0));
    let carol = snapshot(&l, CAROL, 1, &BTreeSet::new()).holding(t);
    assert_eq!((carol.own, carol.held_for_others, carol.held_for_me), (0, 0, 4));
}

#[test]
fn a_view_that_holds_part_of_a_list_takes_the_events_inside_it_and_leaves_the_rest() {
    let mut l = ledger();
    // Four tokens of alice's. Bob accepts the first, the third and the
    // fourth and has some of each; of the second he has nothing and has
    // said nothing. (Alice accepts the fourth, to be paid back in it.)
    let tokens: Vec<Tid> = (0..4).map(|_| token(&mut l, ALICE, 1000)).collect();
    for t in [tokens[0], tokens[2], tokens[3]] {
        l.push(BOB, &Action::Accept { token: t }).unwrap();
        l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
        send(&mut l, ALICE, t, own(ALICE), own(BOB), 10).unwrap();
    }
    l.push(ALICE, &Action::SetState { token: tokens[3], state: State::Accept }).unwrap();
    l.take_events();
    let settle = |view: &mut View, l: &MemLedger| {
        for id in view.missing_tokens() {
            view.supply_token(id, read_token(l, id).unwrap());
        }
    };

    // Pages of two: bob's balances in the first and the third token, and
    // the view knows it holds his rows through the third.
    let mut bob = snapshot_first(&l, BOB, 1, &BTreeSet::new(), 2);
    assert_eq!(bob.holdings().keys().copied().collect::<Vec<_>>(), vec![tokens[0], tokens[2]]);
    assert_eq!(bob.reach.mine, Some(mine_key(tokens[2], &own(BOB))));
    // One that reads a hundred rows holds all three and says so.
    let whole = snapshot(&l, BOB, 1, &BTreeSet::new());
    assert_eq!((whole.holdings().len(), whole.reach), (3, Reach::default()));

    // A payment in a token the view holds: applied.
    send(&mut l, ALICE, tokens[0], own(ALICE), own(BOB), 5).unwrap();
    // One in a token inside what it holds, of which bob had nothing: it
    // had nothing, so this is all of it. (It waits: bob asks for this
    // token.)
    send(&mut l, ALICE, tokens[1], own(ALICE), own(BOB), 7).unwrap();
    // One in the fourth token, past what it holds: nothing here changes,
    // though it is a movement of bob's all the same.
    send(&mut l, ALICE, tokens[3], own(ALICE), own(BOB), 9).unwrap();
    assert!(bob.apply_block(2, &mine_of(&l.take_events(), BOB)));
    settle(&mut bob, &l);
    assert_eq!(bob.holding(tokens[0]).own, 15);
    assert_eq!(bob.holding(tokens[1]).held_for_me, 7);
    assert!(!bob.holdings().contains_key(&tokens[3]));
    assert_eq!(bob.moves, 3);
    assert_eq!(bob, View { since: 1, moves: 3, ..snapshot_within(&l, BOB, 2, &BTreeSet::new(), &bob.reach) });

    // Out of the fourth token and gone: the view never held it and is
    // not told it missed anything.
    send(&mut l, BOB, tokens[3], own(BOB), own(ALICE), 19).unwrap();
    assert!(bob.apply_block(3, &mine_of(&l.take_events(), BOB)));
    assert_eq!(bob, View { since: 1, moves: 4, ..snapshot_within(&l, BOB, 3, &BTreeSet::new(), &bob.reach) });

    // The list of what an account holds for others has its own reach.
    // Alice sent carol three transfers that wait; a view of alice's with
    // pages of two holds the first two of them.
    for t in &tokens[..3] {
        send(&mut l, ALICE, *t, own(ALICE), own(CAROL), 1).unwrap();
        // (Carol accepts each token, to take what waits for her.)
        l.push(CAROL, &Action::Accept { token: *t }).unwrap();
    }
    l.take_events();
    let mut alice = snapshot_first(&l, ALICE, 3, &BTreeSet::new(), 2);
    let held: Vec<_> = alice.escrows().map(|(key, _)| *key).collect();
    assert_eq!(held.len(), 2);
    assert_eq!(alice.reach.held, Some(crate::ledger::held_key(held[1].0, &held[1].1)));
    // Carol takes the third, which that view does not hold, then the
    // first, which it does: that one goes.
    let waiting = |l: &MemLedger, t: Tid| {
        l.state.rows.keys().find(|key| key.0 == t && key.1.is_pending() && key.1.beneficiary == CAROL).unwrap().1
    };
    let third = waiting(&l, tokens[2]);
    send(&mut l, CAROL, tokens[2], third, own(CAROL), 1).unwrap();
    let first = waiting(&l, tokens[0]);
    send(&mut l, CAROL, tokens[0], first, own(CAROL), 1).unwrap();
    assert!(alice.apply_block(4, &mine_of(&l.take_events(), ALICE)), "an event past the view's reach was taken for a gap");
    assert_eq!(alice.escrows().count(), 1);
    assert_eq!(alice, View { since: 3, moves: 2, ..snapshot_within(&l, ALICE, 4, &BTreeSet::new(), &alice.reach) });
    // Held as bytes, it still knows how far it reaches.
    assert_eq!(View::from_bytes(&alice.to_bytes()).unwrap(), alice);
}

fn listed(l: &MemLedger, account: Account) -> Vec<(Tid, bool)> {
    l.owned_of(account, &Slice::first(usize::MAX)).rows
}

#[test]
fn a_tokens_creator_is_in_its_list_and_only_the_nft_service_moves_an_entry() {
    let mut l = ledger();
    // In the model an account takes an NFT as it comes: the creator
    // controls the token at once, and this service recorded it itself.
    let t = token(&mut l, ALICE, 0);
    assert_eq!(listed(&l, ALICE), [(t, false)]);
    // Each change of a list is said to the account whose list it is, and
    // to nobody else: which account, and what the token is in its list now.
    let said = |l: &mut MemLedger| -> Vec<(Account, u8)> {
        l.take_events()
            .into_iter()
            .filter_map(|(audience, event)| match event {
                Event::OwnedSet { account, token, held } => {
                    assert_eq!((audience, token), (Audience::of(&[account]), t));
                    Some((account, held))
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(said(&mut l), [(ALICE, held::CONTROLLED)]);
    let nft = l.token(t).unwrap().nft;
    let told = |what: u8, from: Account, to: Account| Action::NftMoved { nft, what, from, to };
    // Nobody but the nft service says an NFT moved.
    assert_eq!(l.push(ALICE, &told(moved::TAKEN, ALICE, BOB)), Err(Error::Unauthorized));
    assert_eq!(listed(&l, ALICE), [(t, false)]);
    assert!(said(&mut l).is_empty());

    // Alice offers it to bob: in his list as offered, and still hers.
    l.push(NFT_SERVICE, &told(moved::OFFERED, ALICE, BOB)).unwrap();
    assert_eq!((listed(&l, ALICE), listed(&l, BOB)), (vec![(t, false)], vec![(t, true)]));
    assert_eq!(said(&mut l), [(BOB, held::OFFERED)]);
    // She takes the offer back.
    l.push(NFT_SERVICE, &told(moved::TAKEN_BACK, ALICE, BOB)).unwrap();
    assert!(listed(&l, BOB).is_empty());
    assert_eq!(said(&mut l), [(BOB, held::NOT)]);
    // Taking back an offer does not take away what an account controls,
    // and what changes no list is said to nobody.
    l.push(NFT_SERVICE, &told(moved::TAKEN_BACK, BOB, ALICE)).unwrap();
    assert_eq!(listed(&l, ALICE), [(t, false)]);
    assert!(said(&mut l).is_empty());
    // Offered again, and bob takes it: his, no longer hers.
    l.push(NFT_SERVICE, &told(moved::OFFERED, ALICE, BOB)).unwrap();
    l.push(NFT_SERVICE, &told(moved::TAKEN, ALICE, BOB)).unwrap();
    assert_eq!((listed(&l, ALICE), listed(&l, BOB)), (vec![], vec![(t, false)]));
    assert_eq!(said(&mut l), [(BOB, held::OFFERED), (ALICE, held::NOT), (BOB, held::CONTROLLED)]);
    // An NFT that is no token's, and a kind of movement this service does
    // not know, change nothing and are not refused.
    l.push(NFT_SERVICE, &Action::NftMoved { nft: 9_999, what: moved::TAKEN, from: BOB, to: CAROL }).unwrap();
    l.push(NFT_SERVICE, &told(64, BOB, CAROL)).unwrap();
    assert_eq!((listed(&l, BOB), listed(&l, CAROL)), (vec![(t, false)], vec![]));
    assert!(said(&mut l).is_empty());
    // Bob destroys it: nobody's.
    l.push(NFT_SERVICE, &told(moved::BURNED, BOB, 0)).unwrap();
    assert!(listed(&l, BOB).is_empty());
    assert_eq!(said(&mut l), [(BOB, held::NOT)]);
    assert!(l.state.owned.is_empty(), "an account with no tokens has no record");
}

#[test]
fn a_long_list_is_cut_into_records_and_stays_in_order() {
    let mut l = ledger();
    // Twelve entries put in no order, with records of at most four.
    let tokens: Vec<Tid> = vec![50, 10, 30, 70, 20, 60, 40, 90, 80, 100, 5, 55];
    for (i, t) in tokens.iter().enumerate() {
        owned::put_within(&mut l, ALICE, *t, i % 3 == 0, 4);
    }
    let numbers = |l: &MemLedger| listed(l, ALICE).iter().map(|(t, _)| *t).collect::<Vec<_>>();
    let mut sorted = tokens.clone();
    sorted.sort_unstable();
    assert_eq!(numbers(&l), sorted);
    assert_eq!(listed(&l, ALICE).iter().filter(|(_, offered)| *offered).map(|(t, _)| *t).collect::<Vec<_>>(), [40, 50, 70, 100]);
    // No record holds more than four or is empty; the first is from 0;
    // each holds only numbers from its own lowest up to below the next's.
    let check = |l: &MemLedger| {
        let records: Vec<(Tid, &Vec<Entry>)> =
            l.state.owned.range((ALICE, 0)..=(ALICE, Tid::MAX)).map(|(key, entries)| (key.1, entries)).collect();
        for (i, (start, entries)) in records.iter().enumerate() {
            assert!(!entries.is_empty() && entries.len() <= 4, "{records:?}");
            assert!(*start <= token_of(entries[0]), "{records:?}");
            assert!(entries.windows(2).all(|pair| token_of(pair[0]) < token_of(pair[1])), "{records:?}");
            if let Some((next, _)) = records.get(i + 1) {
                assert!(token_of(*entries.last().unwrap()) < *next, "{records:?}");
            }
        }
        records.len()
    };
    assert!(check(&l) >= 3);
    assert!(l.state.owned.contains_key(&(ALICE, 0)));

    // A page is a slice of the one list, whichever records its rows are in.
    let page = l.owned_of(ALICE, &Slice::after(30, 3));
    assert_eq!((page.rows.iter().map(|row| row.0).collect::<Vec<_>>(), page.more), (vec![40, 50, 55], true));
    let back = l.owned_of(ALICE, &Slice { from: Bound::Unbounded, to: Bound::Excluded(20), limit: 5, from_end: true });
    assert_eq!((back.rows.iter().map(|row| row.0).collect::<Vec<_>>(), back.more), (vec![5, 10], false));
    let last = l.owned_of(ALICE, &Slice { from: Bound::Unbounded, to: Bound::Unbounded, limit: 2, from_end: true });
    assert_eq!((last.rows.iter().map(|row| row.0).collect::<Vec<_>>(), last.more), (vec![90, 100], true));

    // Entries taken out leave the rest in order; one put back goes where
    // it belongs; taking out "if only offered" leaves one that is controlled.
    for t in [50, 55, 60, 70, 5, 12345] {
        owned::remove(&mut l, ALICE, t, false);
    }
    assert_eq!(numbers(&l), [10, 20, 30, 40, 80, 90, 100]);
    check(&l);
    owned::put_within(&mut l, ALICE, 5, false, 4);
    owned::put_within(&mut l, ALICE, 65, true, 4);
    owned::remove(&mut l, ALICE, 10, true);
    owned::remove(&mut l, ALICE, 40, true);
    assert_eq!(numbers(&l), [5, 10, 20, 30, 65, 80, 90, 100]);
    check(&l);
    // A token an account controls is not made an offer by a later offer.
    owned::put_within(&mut l, ALICE, 10, true, 4);
    assert_eq!(listed(&l, ALICE)[1], (10, false));
    // Another account's list is its own.
    assert!(listed(&l, BOB).is_empty());
    // And with the real limit: 300 tokens that came in rising order are
    // four records (a record cut in two leaves both half full).
    for t in 1..=300 {
        owned::put(&mut l, BOB, t, false);
    }
    assert_eq!(listed(&l, BOB).len(), 300);
    assert_eq!(l.state.owned.range((BOB, 0)..=(BOB, Tid::MAX)).count(), 4);
    assert!(l.state.owned.range((BOB, 0)..=(BOB, Tid::MAX)).all(|(_, entries)| entries.len() <= owned::MAX_OWNED));
}

// ---- the invariant ----

/// Gives a view the events of one block that its reader may read, through
/// their bytes, as a node would.
fn deliver(view: &mut View, block: u32, emitted: &[(Audience, Event)], l: &MemLedger) {
    let reader = (view.me != 0).then_some(view.me);
    let received: Vec<Event> = emitted
        .iter()
        .filter(|(audience, _)| audience.includes(reader))
        .map(|(audience, event)| {
            let packed = events::pack(audience, event);
            let (_, body) = events::unpack(&packed).unwrap();
            events::unpack_body(body).unwrap().1
        })
        .collect();
    // As a node sends them: in parts, a transaction at a time, while the
    // block is being built. Where the cut falls differs from block to
    // block and from reader to reader; a part may be empty.
    let cut = (block as usize * 7 + view.me as usize) % (received.len() + 1);
    for part in [&received[..cut], &received[cut..]] {
        assert!(view.takes(block), "{} does not take a part of block {block}", view.me);
        assert!(view.apply_block(block, part), "{} was sent an event it could not apply", view.me);
    }
    assert!(!view.takes(block - 1), "{} takes a block it has gone past", view.me);
    for id in view.missing_tokens() {
        view.supply_token(id, read_token(l, id).expect("a mentioned token exists"));
    }
}

fn run(seed: u64, blocks: u32, counts: &mut std::collections::BTreeMap<String, usize>) -> usize {
    let mut r = Rng(seed);
    let mut l = ledger();
    let mut tokens = vec![token(&mut l, ALICE, 500), token(&mut l, BOB, 500), token(&mut l, ALICE, 500)];
    for t in tokens.clone() {
        for trustee in [EXCHANGE, VSERVER] {
            l.push(trustee, &Action::Accept { token: t }).unwrap();
        }
        // The users accept it, and two of them let payments land.
        for user in USERS {
            l.push(user, &Action::Accept { token: t }).unwrap();
        }
        for user in [BOB, CAROL] {
            l.push(user, &Action::SetState { token: t, state: State::Accept }).unwrap();
        }
        l.push(EXCHANGE, &Action::SetOffer { token: t, kind: TRADING, terms: Some(EXCHANGE_TERMS) }).unwrap();
        l.push(VSERVER, &Action::SetOffer { token: t, kind: FUEL, terms: Some(FUEL_TERMS) }).unwrap();
    }
    l.take_events();

    // Each account, twice (one also watching a token it may not hold),
    // the two services, and a reader who is not signed in.
    let mut views: Vec<View> = Vec::new();
    for user in USERS {
        views.push(snapshot(&l, user, 0, &BTreeSet::new()));
        views.push(snapshot(&l, user, 0, &BTreeSet::from([tokens[1]])));
    }
    views.push(snapshot(&l, EXCHANGE, 0, &BTreeSet::new()));
    views.push(snapshot(&l, VSERVER, 0, &BTreeSet::new()));
    views.push(snapshot(&l, 0, 0, &tokens.iter().copied().collect()));
    views.push(snapshot(&l, 0, 0, &BTreeSet::new()));

    let mut accepted = 0;
    for block in 1..=blocks {
        for _ in 0..=r.below(4) {
            let (sender, action) = match (r.below(3) != 0).then(|| likely_action(&mut r, &CAST, &l)).flatten() {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &tokens),
            };
            if let Ok(done) = l.push(sender, &action) {
                accepted += 1;
                let name = format!("{action:?}");
                *counts.entry(name.split([' ', '{']).next().unwrap().to_string()).or_default() += 1;
                if let Some(id) = done {
                    if tokens.len() < 6 {
                        tokens.push(id);
                    }
                }
            }
        }
        let emitted = l.take_events();

        for (audience, event) in &emitted {
            match audience {
                Audience::Public => assert!(event.parties().is_empty(), "{event:?} is public"),
                Audience::Accounts(readers) => {
                    assert!(!readers.is_empty(), "{event:?} is to nobody");
                    assert!(readers.len() <= 64);
                    // The readers of an event are exactly the accounts
                    // it is about.
                    let parties = event.parties();
                    for reader in readers {
                        assert!(parties.contains(reader), "{event:?} to {reader}");
                    }
                    for party in parties {
                        assert!(readers.contains(&party), "{event:?} not to {party}");
                    }
                }
            }
            assert!(event.data().len() <= events::MAX_EVENT_DATA);
            assert_eq!(event.kind() == Kind::History, events::HISTORY.contains(&event.index()));
            if let Event::Transferred { from, to, .. } = event {
                let label = match (from.is_own(), to.is_own(), to.is_pending(), from.is_pending()) {
                    _ if from.kind == kind::UNISSUED => "minted",
                    _ if to.kind == kind::RETIRED => "retired",
                    (true, true, _, _) => "landed",
                    (true, false, true, _) => "waits",
                    (_, true, _, true) => "left-waiting",
                    (false, true, _, _) => "withdrawn",
                    (true, false, false, _) => "deposited",
                    _ => "between-escrows",
                };
                *counts.entry(format!("moved:{label}")).or_default() += 1;
            }
            if let Event::OrdersSet { orders, .. } = event {
                if *orders & orders::FROZEN != 0 {
                    *counts.entry("frozen".to_string()).or_default() += 1;
                }
                if *orders & orders::PROVES != 0 {
                    *counts.entry("ordered".to_string()).or_default() += 1;
                }
            }
        }
        // Every merkle event is of a transfer that happened in this block.
        for proof in std::mem::take(&mut l.proofs) {
            assert!(emitted.iter().any(|(_, e)| matches!(e, Event::Transferred { token, from, to, amount, .. }
                if (*token, *from, *to, *amount) == (proof.0, proof.1, proof.2, proof.3))));
            *counts.entry("proven".to_string()).or_default() += 1;
        }

        for view in &mut views {
            deliver(view, block, &emitted, &l);
            // The same but for the block it was read at: what the view
            // holds, read afresh as far as the view reaches.
            let fresh = View {
                since: view.since,
                moves: view.moves,
                ..snapshot_within(&l, view.me, block, &view.watched, &view.reach)
            };
            assert_eq!(*view, fresh, "seed {seed} block {block} reader {}", view.me);
            // Held as bytes between blocks, as a page holds it.
            *view = View::from_bytes(&view.to_bytes()).expect("a view reads its own bytes");
            assert_eq!(*view, fresh);
        }
        for id in &tokens {
            l.check(*id);
        }
        // Readers who start now with pages of one row and of two: by now
        // most accounts have more than that, so these views hold part of
        // their lists and must leave the rest alone.
        if [20, 60, 120].contains(&block) {
            for user in USERS.into_iter().chain([EXCHANGE, VSERVER]) {
                for limit in [1, 2] {
                    let view = snapshot_first(&l, user, block, &BTreeSet::new(), limit);
                    if view.reach != Reach::default() {
                        *counts.entry("partial-views".to_string()).or_default() += 1;
                    }
                    views.push(view);
                }
            }
        }
    }
    accepted
}

#[test]
fn query_plus_events_is_the_next_query() {
    let mut counts = std::collections::BTreeMap::new();
    let mut accepted = 0;
    for seed in 1..=400 {
        accepted += run(seed * 0x9E37_79B9_7F4A_7C15, 200, &mut counts);
    }
    // The sequences must actually do things, not only be refused: every
    // kind of action has to have succeeded many times, and funds have to
    // have moved in every way they can.
    assert!(accepted > 20_000, "only {accepted} actions were accepted");
    for kind in [
        "Create", "Mint", "Burn", "Transfer", "SetState", "SetOffer", "SetTokenConf", "SetIcon", "RemoveIcon",
        "SetSymbol", "Freeze", "SetOrder", "Accept",
    ] {
        let n = counts.get(kind).copied().unwrap_or(0);
        assert!(n >= 20, "{kind} succeeded only {n} times: {counts:?}");
    }
    // And many of the views held only part of what their reader had.
    let partial = counts.get("partial-views").copied().unwrap_or(0);
    assert!(partial >= 2_000, "only {partial} views held part of a list: {counts:?}");
    for what in ["frozen", "ordered", "proven"] {
        let n = counts.get(what).copied().unwrap_or(0);
        assert!(n >= 100, "{what} only {n} times: {counts:?}");
    }
    for way in ["minted", "retired", "landed", "waits", "left-waiting", "withdrawn", "deposited", "between-escrows"] {
        let n = counts.get(&format!("moved:{way}")).copied().unwrap_or(0);
        assert!(n >= 300, "funds {way} only {n} times: {counts:?}");
    }
}