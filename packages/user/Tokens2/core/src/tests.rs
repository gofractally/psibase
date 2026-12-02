//! The invariant, and the rules (gofractally/psibase#2325).
//!
//! `query(n+1) == apply(query(n), events(n+1))`, for every account and
//! for a reader who is not signed in, over long random sequences of
//! actions, with the events taken through their bytes and through the
//! same audience check a node makes. And at every block: the escrows of
//! a trustee add up to what its record says it holds for others, the
//! ones a beneficiary may withdraw from add up to what its record says
//! is held for it, and nothing is made or lost by moving it.

use crate::actions::Action;
use crate::events::{self, Audience, Event, Kind};
use crate::ledger::{Addr, IconType, Ledger, LedgerRead, Slice};
use core::ops::Bound;
use crate::model::fuzz::{likely_action, random_action, Cast, Rng, SAVINGS, TRADING};
use crate::model::{MemLedger, NFT_SERVICE, SERVICE, SYMBOLS};
use crate::owned::{self, held, moved, token_of, Entry};
use crate::view::{read_token, snapshot, snapshot_first, snapshot_within, Reach, View};
use crate::{kind, setting, token_flag, Account, Amount, Error, State, Tid};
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
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: TRADING, settings: Some(setting::EXCHANGE) }).unwrap();
    l.push(VSERVER, &Action::SetOffer { token: t, kind: kind::FUEL, settings: Some(setting::FUEL) }).unwrap();
    (l, t)
}

fn send(l: &mut MemLedger, sender: Account, token: Tid, from: Addr, to: Addr, amount: Amount) -> crate::Result<Option<Tid>> {
    l.push(
        sender,
        &Action::Transfer { token, from, to, amount, memo: "memo".into(), data: vec![1, 2], require_ack: false },
    )
}

fn send_ack(l: &mut MemLedger, sender: Account, token: Tid, to: Account, amount: Amount) -> crate::Result<Option<Tid>> {
    l.push(
        sender,
        &Action::Transfer {
            token,
            from: Addr::own(sender),
            to: Addr::own(to),
            amount,
            memo: "ack".into(),
            data: Vec::new(),
            require_ack: true,
        },
    )
}

fn own(account: Account) -> Addr {
    Addr::own(account)
}

/// Where the last transfer came to rest.
fn rested(l: &MemLedger) -> Addr {
    match &l.events.last().unwrap().1 {
        Event::Transferred { to, .. } => *to,
        other => panic!("{other:?}"),
    }
}

fn totals(l: &MemLedger, account: Account, t: Tid) -> (Amount, Amount, Amount) {
    let r = l.record(account, t).unwrap_or_default();
    (r.own, r.held_for_others, r.held_for_me)
}

// ---- arriving: the table of section 4, cell by cell ----

#[test]
fn to_a_balance_that_accepts_it_lands_at_once() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    assert_eq!(rested(&l), own(BOB));
    assert_eq!((l.own(ALICE, t), l.own(BOB, t)), (970, 30));
    assert_eq!(totals(&l, BOB, t), (30, 0, 0));
    l.check(t);
}

#[test]
fn to_a_balance_that_asks_it_waits_and_the_default_is_to_ask() {
    let (mut l, t) = world();
    // Bob has never seen the token: he is asked.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let waiting = rested(&l);
    assert!(waiting.is_pending() && waiting.trustee == ALICE && waiting.beneficiary == BOB && waiting.tag != 0);
    assert_eq!((l.own(ALICE, t), l.own(BOB, t), l.at(t, &waiting)), (970, 0, 30));
    // The sender holds it for the receiver, who could take it.
    assert_eq!(totals(&l, ALICE, t), (970, 30, 0));
    assert_eq!(totals(&l, BOB, t), (0, 0, 30));
    // It carries what it is for.
    let row = l.row(t, &waiting).unwrap();
    assert_eq!((row.memo.as_str(), row.data.as_slice(), row.settings), ("memo", &[1u8, 2][..], 0));
    // Saying "ask" in so many words is the same.
    l.push(CAROL, &Action::SetState { token: t, state: State::Accept }).unwrap();
    l.push(CAROL, &Action::SetState { token: t, state: State::Ask }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(CAROL), 5).unwrap();
    assert!(rested(&l).is_pending());
    l.check(t);
}

#[test]
fn to_a_balance_that_accepts_it_waits_when_the_sender_asks_for_acknowledgement() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send_ack(&mut l, ALICE, t, BOB, 30).unwrap();
    assert!(rested(&l).is_pending());
    assert_eq!(l.own(BOB, t), 0);
    l.check(t);
}

#[test]
fn to_a_balance_that_rejects_it_fails_even_if_it_would_only_have_waited() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), own(BOB), 30), Err(Error::Rejected));
    assert_eq!(send_ack(&mut l, ALICE, t, BOB, 30), Err(Error::Rejected));
    assert_eq!(l.own(ALICE, t), 1000);
    // It affects new deposits only: what bob then holds is untouched.
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    assert_eq!(l.own(BOB, t), 30);
    send(&mut l, BOB, t, own(BOB), own(ALICE), 10).unwrap();
    l.check(t);
}

#[test]
fn to_an_escrow_that_takes_deposits_it_lands_for_who_may_deposit() {
    let (mut l, t) = world();
    for user in [BOB, CAROL] {
        l.push(user, &Action::SetState { token: t, state: State::Accept }).unwrap();
        send(&mut l, ALICE, t, own(ALICE), own(user), 100).unwrap();
    }
    // Bob opens his escrow at the exchange from its offer, then adds to it.
    let at_exchange = Addr::escrow(EXCHANGE, BOB, TRADING);
    send(&mut l, BOB, t, own(BOB), at_exchange, 40).unwrap();
    send(&mut l, BOB, t, own(BOB), at_exchange, 10).unwrap();
    assert_eq!(rested(&l), at_exchange);
    assert_eq!(l.at(t, &at_exchange), 50);
    // No third-party deposits at an exchange: carol cannot add to bob's.
    assert_eq!(send(&mut l, CAROL, t, own(CAROL), at_exchange, 5), Err(Error::NoDeposits));
    // The trustee always can.
    l.push(EXCHANGE, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(EXCHANGE), 7).unwrap();
    send(&mut l, EXCHANGE, t, own(EXCHANGE), at_exchange, 7).unwrap();
    assert_eq!(l.at(t, &at_exchange), 57);
    // Counted twice, on purpose: the exchange's funds, and bob's portfolio.
    assert_eq!(totals(&l, EXCHANGE, t), (0, 57, 0));
    assert_eq!(totals(&l, BOB, t), (50, 0, 57));
    // Fuel takes third-party deposits: carol funds bob's.
    let fuel = Addr::escrow(VSERVER, BOB, kind::FUEL);
    send(&mut l, CAROL, t, own(CAROL), fuel, 5).unwrap();
    send(&mut l, BOB, t, own(BOB), fuel, 5).unwrap();
    assert_eq!(l.at(t, &fuel), 10);
    // It cannot be withdrawn, so it is not in what is held for bob.
    assert_eq!(totals(&l, BOB, t), (45, 0, 57));
    assert_eq!(totals(&l, VSERVER, t), (0, 10, 0));
    l.check(t);
}

#[test]
fn to_an_escrow_that_does_not_exist_the_trustees_offer_opens_it_on_the_trustees_terms() {
    let (mut l, t) = world();
    let fuel = Addr::escrow(VSERVER, BOB, kind::FUEL);
    // Alice gives bob fuel: he never dealt with the resource service.
    send(&mut l, ALICE, t, own(ALICE), fuel, 20).unwrap();
    assert_eq!(rested(&l), fuel);
    let row = l.row(t, &fuel).unwrap();
    assert_eq!((row.amount, row.settings), (20, setting::FUEL));
    // One-way: the depositor's irrevocable choice, and bob's too.
    assert_eq!(send(&mut l, BOB, t, fuel, own(BOB), 5), Err(Error::MayNotWithdraw));
    assert_eq!(send(&mut l, ALICE, t, fuel, own(ALICE), 5), Err(Error::Unauthorized));
    // The trustee moves what it holds, in part, with the bill in `data`.
    send(&mut l, VSERVER, t, fuel, own(VSERVER), 3).unwrap();
    assert_eq!((l.at(t, &fuel), l.own(VSERVER, t)), (17, 3));
    // Kept at zero: the row and its settings survive being emptied.
    send(&mut l, VSERVER, t, fuel, own(VSERVER), 17).unwrap();
    assert_eq!(l.row(t, &fuel).map(|r| (r.amount, r.settings)), Some((0, setting::FUEL)));
    // The settings come from the offer as it was when the escrow was
    // opened: a later offer does not change an escrow that exists.
    l.push(VSERVER, &Action::SetOffer { token: t, kind: kind::FUEL, settings: Some(setting::EXCHANGE) }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), fuel, 4).unwrap();
    assert_eq!(l.row(t, &fuel).unwrap().settings, setting::FUEL);
    assert_eq!(send(&mut l, BOB, t, fuel, own(BOB), 4), Err(Error::MayNotWithdraw));
    l.check(t);
}

#[test]
fn an_account_that_rejects_a_token_is_not_given_escrows_of_it_that_it_could_withdraw() {
    let (mut l, t) = world();
    // An offer that anyone may fund for anyone, and that can be withdrawn.
    let open = setting::AUTO_DEPOSIT | setting::THIRD_PARTY | setting::PARTIAL;
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: SAVINGS, settings: Some(open) }).unwrap();
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    let care_of = Addr::escrow(EXCHANGE, BOB, SAVINGS);
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), care_of, 5), Err(Error::Rejected));
    // Nobody can block themselves from being given fuel.
    send(&mut l, ALICE, t, own(ALICE), Addr::escrow(VSERVER, BOB, kind::FUEL), 5).unwrap();
    // And carol, who only asks, is given hers.
    let carols = Addr::escrow(EXCHANGE, CAROL, SAVINGS);
    send(&mut l, ALICE, t, own(ALICE), carols, 5).unwrap();
    assert_eq!(totals(&l, CAROL, t), (0, 0, 5));
    // Until she rejects the token: then nobody adds to it either, though
    // she and its trustee still can, and she can still take it home.
    l.push(CAROL, &Action::SetState { token: t, state: State::Reject }).unwrap();
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), carols, 5), Err(Error::Rejected));
    send(&mut l, CAROL, t, carols, own(CAROL), 2).unwrap();
    send(&mut l, CAROL, t, own(CAROL), carols, 1).unwrap();
    assert_eq!(totals(&l, CAROL, t), (1, 0, 4));
    l.check(t);
}

#[test]
fn an_account_that_now_rejects_a_token_still_settles_what_was_waiting() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let first = rested(&l);
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 7).unwrap();
    let second = rested(&l);
    // Bob rejects the token from now on. What already waits is untouched:
    // he can still accept it, which is his own act...
    l.push(BOB, &Action::SetState { token: t, state: State::Reject }).unwrap();
    send(&mut l, BOB, t, first, own(BOB), 30).unwrap();
    assert_eq!(l.own(BOB, t), 30);
    // ...and alice, who now rejects it too, still gets back what he
    // declines and what she cancels: she already held it.
    l.push(ALICE, &Action::SetState { token: t, state: State::Reject }).unwrap();
    send(&mut l, BOB, t, second, own(ALICE), 7).unwrap();
    assert_eq!(rested(&l), own(ALICE));
    assert_eq!((l.own(ALICE, t), totals(&l, ALICE, t).1), (970, 0));
    l.check(t);
}

#[test]
fn a_waiting_transfer_can_be_passed_on_without_being_accepted() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let from_alice = rested(&l);
    // Bob sends it on to carol without taking it into his balance. It
    // waits for carol with bob, who sent it, as the one holding it: he
    // became a trustee without the funds ever being in his balance.
    send(&mut l, BOB, t, from_alice, own(CAROL), 30).unwrap();
    let from_bob = rested(&l);
    assert_eq!((from_bob.trustee, from_bob.beneficiary), (BOB, CAROL));
    assert_eq!(totals(&l, ALICE, t), (970, 0, 0));
    assert_eq!(totals(&l, BOB, t), (0, 30, 0));
    assert_eq!(totals(&l, CAROL, t), (0, 0, 30));
    // Bob's view lists it among what he sent and can take back.
    let bob = snapshot(&l, BOB, 1, &BTreeSet::new());
    assert!(bob.escrows.contains_key(&(t, from_bob)));
    send(&mut l, BOB, t, from_bob, own(BOB), 30).unwrap();
    assert_eq!(l.own(BOB, t), 30);
    l.check(t);
}

#[test]
fn to_an_escrow_an_acknowledgement_cannot_be_asked_for() {
    let (mut l, t) = world();
    let transfer = |to: Addr| Action::Transfer {
        token: t,
        from: own(ALICE),
        to,
        amount: 5,
        memo: String::new(),
        data: Vec::new(),
        require_ack: true,
    };
    assert_eq!(l.push(ALICE, &transfer(Addr::escrow(VSERVER, ALICE, kind::FUEL))), Err(Error::NoAckHere));
    assert_eq!(l.push(ALICE, &transfer(Addr::escrow(ALICE, BOB, SAVINGS))), Err(Error::NoAckHere));
}

#[test]
fn anything_else_fails() {
    let (mut l, t) = world();
    // No such escrow and no offer for it: only its trustee opens it.
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::escrow(BOB, ALICE, SAVINGS), 5), Err(Error::NotOpen));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::escrow(BOB, CAROL, kind::NONE), 5), Err(Error::NotOpen));
    // An escrow its trustee opened takes nobody else's deposits.
    let savings = Addr::escrow(ALICE, BOB, SAVINGS);
    send(&mut l, ALICE, t, own(ALICE), savings, 10).unwrap();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 10).unwrap();
    assert_eq!(send(&mut l, BOB, t, own(BOB), savings, 1), Err(Error::NoDeposits));
    // A waiting transfer is made by a transfer; it is never a destination.
    assert_eq!(
        send(&mut l, ALICE, t, own(ALICE), Addr::tagged(ALICE, BOB, kind::PENDING, 7), 5),
        Err(Error::ReservedType)
    );
    // An offer that does not take deposits opens nothing for anybody else.
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: SAVINGS, settings: Some(setting::PARTIAL) }).unwrap();
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::escrow(EXCHANGE, ALICE, SAVINGS), 5), Err(Error::NoDeposits));
    // Nobody: not an account, and holds nothing.
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), own(NOBODY), 5), Err(Error::NoSuchAccount));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::escrow(VSERVER, NOBODY, kind::FUEL), 5), Err(Error::NoSuchAccount));
    // Not addresses.
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), own(ALICE), 5), Err(Error::SameAddress));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::escrow(0, BOB, SAVINGS), 5), Err(Error::BadAddress));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), Addr::tagged(ALICE, BOB, kind::NONE, 9), 5), Err(Error::BadAddress));
    assert_eq!(l.own(ALICE, t), 980);
    l.check(t);
}

// ---- leaving ----

#[test]
fn funds_leave_by_their_trustee_or_by_a_beneficiary_who_may_withdraw() {
    let (mut l, t) = world();
    // A balance is its owner's alone.
    assert_eq!(send(&mut l, BOB, t, own(ALICE), own(BOB), 5), Err(Error::Unauthorized));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), own(BOB), 1001), Err(Error::Insufficient));
    assert_eq!(send(&mut l, ALICE, t, own(ALICE), own(BOB), 0), Err(Error::ZeroAmount));
    // Alice sets some aside for bob: the default settings.
    let savings = Addr::escrow(ALICE, BOB, SAVINGS);
    send(&mut l, ALICE, t, own(ALICE), savings, 10).unwrap();
    assert_eq!(l.record(BOB, t).unwrap().claimable.len(), 1);
    // A stranger cannot touch it; bob can, and only all of it.
    assert_eq!(send(&mut l, CAROL, t, savings, own(CAROL), 10), Err(Error::Unauthorized));
    assert_eq!(send(&mut l, BOB, t, savings, own(BOB), 4), Err(Error::WholeOnly));
    assert_eq!(send(&mut l, BOB, t, savings, own(BOB), 11), Err(Error::Insufficient));
    send(&mut l, BOB, t, savings, own(BOB), 10).unwrap();
    assert_eq!((l.own(BOB, t), l.at(t, &savings)), (10, 0));
    // It is gone: default settings are not kept at zero.
    assert!(l.record(BOB, t).unwrap().claimable.is_empty());
    assert_eq!(send(&mut l, BOB, t, savings, own(BOB), 1), Err(Error::Insufficient));
    // An exchange's escrow leaves in part, by either side, and stays.
    let at_exchange = Addr::escrow(EXCHANGE, BOB, TRADING);
    send(&mut l, BOB, t, own(BOB), at_exchange, 10).unwrap();
    send(&mut l, BOB, t, at_exchange, own(BOB), 4).unwrap();
    // A trade: the trustee moves between two escrows it holds.
    send(&mut l, EXCHANGE, t, at_exchange, Addr::escrow(EXCHANGE, CAROL, TRADING), 6).unwrap();
    assert_eq!((l.at(t, &at_exchange), l.at(t, &Addr::escrow(EXCHANGE, CAROL, TRADING))), (0, 6));
    assert_eq!(l.record(BOB, t).unwrap().claimable[0].amount, 0);
    assert_eq!(totals(&l, EXCHANGE, t), (0, 6, 0));
    assert_eq!(totals(&l, CAROL, t), (0, 0, 6));
    l.check(t);
}

#[test]
fn an_account_sets_its_own_funds_aside() {
    let (mut l, t) = world();
    let savings = Addr::escrow(ALICE, ALICE, SAVINGS);
    send(&mut l, ALICE, t, own(ALICE), savings, 100).unwrap();
    assert_eq!((l.own(ALICE, t), l.at(t, &savings)), (900, 100));
    // Alice holds it, for alice.
    assert_eq!(totals(&l, ALICE, t), (900, 100, 100));
    send(&mut l, ALICE, t, savings, own(ALICE), 100).unwrap();
    assert_eq!(totals(&l, ALICE, t), (1000, 0, 0));
    l.check(t);
}

// ---- a transfer that waits is an escrow ----

#[test]
fn a_waiting_transfer_is_accepted_cancelled_or_sent_back_and_only_whole() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let first = rested(&l);
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let second = rested(&l);
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 5).unwrap();
    let third = rested(&l);
    // Each transfer is its own escrow, though all else is the same.
    assert!(first != second && second != third);
    assert_eq!(totals(&l, ALICE, t), (935, 65, 0));
    assert_eq!(totals(&l, BOB, t), (0, 0, 65));

    // Accepting is the receiver moving it to its own balance: the
    // account's own act, so it lands although bob only "asks".
    assert_eq!(send(&mut l, BOB, t, first, own(BOB), 10), Err(Error::WholeOnly));
    assert_eq!(send(&mut l, CAROL, t, first, own(CAROL), 30), Err(Error::Unauthorized));
    send(&mut l, BOB, t, first, own(BOB), 30).unwrap();
    assert_eq!(rested(&l), own(BOB));
    assert_eq!((l.own(BOB, t), l.at(t, &first)), (30, 0));
    assert!(l.row(t, &first).is_none());

    // Cancelling is the sender taking it back.
    send(&mut l, ALICE, t, second, own(ALICE), 30).unwrap();
    assert_eq!(rested(&l), own(ALICE));
    // Sending it back is the receiver returning it: it lands with the
    // sender whatever the sender's state for the token, because the
    // sender already held it.
    l.push(ALICE, &Action::SetState { token: t, state: State::Reject }).unwrap();
    send(&mut l, BOB, t, third, own(ALICE), 5).unwrap();
    assert_eq!(rested(&l), own(ALICE));
    assert_eq!(totals(&l, ALICE, t), (970, 0, 0));
    assert_eq!(totals(&l, BOB, t), (30, 0, 0));
    assert!(l.state.rows.is_empty());
    l.check(t);
}

#[test]
fn two_transfers_alike_in_everything_in_one_transaction_wait_as_one() {
    let (mut l, t) = world();
    // The model runs each push as a transaction of its own; two alike in
    // one transaction are played by giving both the same tag.
    l.tags = vec![77, 77];
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let waiting = rested(&l);
    assert_eq!((waiting.tag, l.at(t, &waiting)), (77, 60));
    send(&mut l, BOB, t, waiting, own(BOB), 60).unwrap();
    l.check(t);
}

#[test]
fn two_transfers_in_one_transaction_that_differ_only_in_the_amount_wait_apart() {
    let (mut l, t) = world();
    // The tags are the model's own this time, made from what each transfer
    // is about; the second push is put in the first one's transaction.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    let thirty = rested(&l);
    l.transaction -= 1;
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 40).unwrap();
    let forty = rested(&l);
    assert_ne!(thirty.tag, forty.tag);
    assert_eq!((l.at(t, &thirty), l.at(t, &forty)), (30, 40));
    // Each is taken, or sent back, by itself.
    send(&mut l, BOB, t, thirty, own(BOB), 30).unwrap();
    send(&mut l, BOB, t, forty, own(ALICE), 40).unwrap();
    assert_eq!((l.at(t, &thirty), l.at(t, &forty)), (0, 0));
    l.check(t);

    // Alike in everything, the amount too: one, as before.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 25).unwrap();
    let first = rested(&l);
    l.transaction -= 1;
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 25).unwrap();
    assert_eq!(rested(&l), first);
    assert_eq!(l.at(t, &first), 50);
    l.check(t);
}

#[test]
fn a_withdrawal_to_somebody_else_waits_with_the_one_who_sent_it() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();
    let at_exchange = Addr::escrow(EXCHANGE, BOB, TRADING);
    send(&mut l, BOB, t, own(BOB), at_exchange, 50).unwrap();
    // Bob pays carol straight out of the exchange. Carol asks, so it
    // waits; bob, who sent it, holds it for her, not the exchange.
    send(&mut l, BOB, t, at_exchange, own(CAROL), 20).unwrap();
    let waiting = rested(&l);
    assert_eq!((waiting.trustee, waiting.beneficiary), (BOB, CAROL));
    assert_eq!(totals(&l, EXCHANGE, t), (0, 30, 0));
    assert_eq!(totals(&l, BOB, t), (0, 20, 30));
    send(&mut l, CAROL, t, waiting, own(CAROL), 20).unwrap();
    assert_eq!(l.own(CAROL, t), 20);
    l.check(t);
}

// ---- memo and data ----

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
        require_ack: false,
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

// ---- offers and states ----

#[test]
fn offers() {
    let (mut l, t) = world();
    let offer = |kind: u8, settings: Option<u8>| Action::SetOffer { token: t, kind, settings };
    assert_eq!(l.push(BOB, &offer(kind::PENDING, Some(0))), Err(Error::ReservedType));
    assert_eq!(l.push(BOB, &offer(SAVINGS, Some(0x80))), Err(Error::BadSettings));
    // Third-party deposits mean something only where deposits land.
    assert_eq!(l.push(BOB, &offer(SAVINGS, Some(setting::THIRD_PARTY))), Err(Error::BadSettings));
    assert_eq!(l.push(BOB, &Action::SetOffer { token: 77, kind: SAVINGS, settings: Some(0) }), Err(Error::TokenNotFound));
    l.push(BOB, &offer(SAVINGS, Some(setting::EXCHANGE))).unwrap();
    assert!(matches!(l.events.last().unwrap(), (Audience::Public, Event::OfferSet { trustee: BOB, .. })));
    let before = l.events.len();
    l.push(BOB, &offer(SAVINGS, Some(setting::EXCHANGE))).unwrap();
    assert_eq!(l.events.len(), before, "an offer that does not change says nothing");
    // A record with only an offer in it is stored; withdrawn, it is gone.
    assert!(l.record(BOB, t).is_some());
    l.push(BOB, &offer(SAVINGS, None)).unwrap();
    assert!(l.record(BOB, t).is_none());
    for kind in 0..crate::MAX_INLINE as u8 {
        l.push(BOB, &offer(100 + kind, Some(0))).unwrap();
    }
    assert_eq!(l.push(BOB, &offer(200, Some(0))), Err(Error::TooManyOffers));
}

#[test]
fn a_state_is_the_accounts_own_and_is_told_to_it_alone() {
    let (mut l, t) = world();
    assert_eq!(l.push(BOB, &Action::SetState { token: 77, state: State::Accept }), Err(Error::TokenNotFound));
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    assert_eq!(
        l.events.last().unwrap(),
        &(Audience::of(&[BOB]), Event::StateSet { account: BOB, token: t, state: State::Accept })
    );
    let before = l.events.len();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    assert_eq!(l.events.len(), before);
    // Back to the default: nothing is stored for it.
    l.push(BOB, &Action::SetState { token: t, state: State::Ask }).unwrap();
    assert!(l.record(BOB, t).is_none());
}

// ---- tokens ----

#[test]
fn mint_burn_and_recall() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    assert_eq!(l.push(BOB, &Action::Mint { token: t, amount: 1, memo: String::new() }), Err(Error::NotOwner));
    assert_eq!(l.push(ALICE, &Action::Mint { token: t, amount: 1_000_000, memo: String::new() }), Err(Error::SupplyExceeded));
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 40).unwrap();
    l.push(BOB, &Action::Burn { token: t, amount: 10, memo: String::new() }).unwrap();
    assert_eq!(l.push(BOB, &Action::Burn { token: t, amount: 31, memo: String::new() }), Err(Error::Insufficient));
    // The owner recalls from an address: a balance, or an escrow.
    let recall = |from: Addr, amount| Action::Recall { token: t, from, amount, memo: String::new() };
    assert_eq!(l.push(BOB, &recall(own(BOB), 5)), Err(Error::NotOwner));
    l.push(ALICE, &recall(own(BOB), 5)).unwrap();
    assert_eq!(l.events[l.events.len() - 2].0, Audience::of(&[ALICE, BOB]));
    send(&mut l, BOB, t, own(BOB), own(CAROL), 20).unwrap();
    let waiting = rested(&l);
    // Part of a transfer that otherwise moves only in full.
    l.push(ALICE, &recall(waiting, 8)).unwrap();
    assert_eq!(l.events[l.events.len() - 2].0, Audience::of(&[ALICE, BOB, CAROL]));
    assert_eq!(l.at(t, &waiting), 12);
    assert_eq!(l.push(ALICE, &recall(waiting, 13)), Err(Error::Insufficient));
    assert_eq!(l.push(ALICE, &recall(Addr::escrow(BOB, CAROL, SAVINGS), 1)), Err(Error::Insufficient));
    let tok = l.token(t).unwrap();
    assert_eq!((tok.issued, tok.burned), (100, 23));
    l.check(t);

    l.push(ALICE, &Action::SetTokenConf { token: t, index: 0, enabled: true }).unwrap();
    assert_eq!(l.push(ALICE, &recall(own(BOB), 1)), Err(Error::Unrecallable));
    assert_eq!(l.push(ALICE, &Action::SetTokenConf { token: t, index: 0, enabled: false }), Err(Error::OneWayFlag));
    assert_eq!(l.push(ALICE, &Action::SetTokenConf { token: t, index: 1, enabled: true }), Err(Error::BadFlag));
    assert_eq!(l.token(t).unwrap().flags, token_flag::UNRECALLABLE);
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

// ---- events ----

#[test]
fn packed_events_carry_their_readers_and_read_back() {
    let (mut l, t) = world();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 30).unwrap();
    send(&mut l, ALICE, t, own(ALICE), Addr::escrow(VSERVER, CAROL, kind::FUEL), 3).unwrap();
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
        from_settings: setting::ALL,
        from_has_row: true,
        to: Addr::tagged(4, 5, 6, u128::MAX),
        amount: u64::MAX,
        to_settings: setting::ALL,
        to_has_row: true,
        memo: "é".repeat(40),
        data: vec![7; 256],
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
fn a_record_that_is_full_of_escrows_refuses_nobody() {
    let (mut l, t) = world();
    l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 50).unwrap();

    // Alice, as a trustee, offers sixteen types that stay when empty, and
    // opens and empties one of each in bob's name. It costs her nothing:
    // she has her unit back each time. Bob's record is full of them.
    for k in 0..crate::MAX_INLINE as u8 {
        let kind = kind::FIRST_FREE + 2 + k;
        let hers = Addr::escrow(ALICE, BOB, kind);
        l.push(ALICE, &Action::SetOffer { token: t, kind, settings: Some(setting::KEEP_ZERO) }).unwrap();
        send(&mut l, ALICE, t, own(ALICE), hers, 1).unwrap();
        send(&mut l, ALICE, t, hers, own(ALICE), 1).unwrap();
    }
    assert_eq!(l.record(BOB, t).unwrap().claimable.len(), crate::MAX_INLINE);
    assert_eq!(totals(&l, BOB, t), (50, 0, 0));
    l.take_events();

    // Bob's own deposit at the exchange still opens: in a row of its own,
    // which behaves as it would have in the record.
    let mut view = snapshot(&l, BOB, 0, &BTreeSet::new());
    let trading = Addr::escrow(EXCHANGE, BOB, TRADING);
    send(&mut l, BOB, t, own(BOB), trading, 5).unwrap();
    assert_eq!(l.record(BOB, t).unwrap().claimable.len(), crate::MAX_INLINE);
    let row = l.row(t, &trading).expect("the escrow has a row");
    assert_eq!((row.amount, row.settings, row.memo.as_str()), (5, setting::EXCHANGE, ""));
    assert_eq!(totals(&l, BOB, t), (45, 0, 5));
    // More goes in, and part comes out.
    send(&mut l, BOB, t, own(BOB), trading, 3).unwrap();
    send(&mut l, BOB, t, trading, own(BOB), 2).unwrap();
    assert_eq!(l.row(t, &trading).unwrap().amount, 6);
    assert_eq!(totals(&l, BOB, t), (44, 0, 6));
    // And what bob's page shows follows it, event by event.
    let emitted = l.take_events();
    deliver(&mut view, 1, &emitted, &l);
    assert_eq!(view, View { since: view.since, moves: view.moves, ..snapshot(&l, BOB, 1, &BTreeSet::new()) });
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
    let savings = setting::EXCHANGE;
    l.push(EXCHANGE, &Action::SetOffer { token: t, kind: SAVINGS, settings: Some(savings) }).unwrap();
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
    let shown = |view: &View| view.holdings.get(&t).map(|h| (h.own, h.held_for_others, h.held_for_me));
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
fn a_view_that_holds_part_of_a_list_takes_the_events_inside_it_and_leaves_the_rest() {
    let mut l = ledger();
    // Four tokens of alice's. Bob accepts the first, the third and the
    // fourth and has some of each; of the second he has nothing and has
    // said nothing. (Alice accepts the fourth, to be paid back in it.)
    let tokens: Vec<Tid> = (0..4).map(|_| token(&mut l, ALICE, 1000)).collect();
    for t in [tokens[0], tokens[2], tokens[3]] {
        l.push(BOB, &Action::SetState { token: t, state: State::Accept }).unwrap();
        send(&mut l, ALICE, t, own(ALICE), own(BOB), 10).unwrap();
    }
    l.push(ALICE, &Action::SetState { token: tokens[3], state: State::Accept }).unwrap();
    l.take_events();
    let mine = |emitted: &[(Audience, Event)]| -> Vec<Event> {
        emitted.iter().filter(|(audience, _)| audience.includes(Some(BOB))).map(|(_, e)| e.clone()).collect()
    };
    let settle = |view: &mut View, l: &MemLedger| {
        for id in view.missing_tokens() {
            view.supply_token(id, read_token(l, id).unwrap());
        }
    };

    // Pages of two: bob's records for the first and the third token, and
    // the view knows it holds his records through the third.
    let mut bob = snapshot_first(&l, BOB, 1, &BTreeSet::new(), 2);
    assert_eq!(bob.holdings.keys().copied().collect::<Vec<_>>(), vec![tokens[0], tokens[2]]);
    assert_eq!(bob.reach.holdings, Some(tokens[2]));
    // One that reads a hundred rows holds all three and says so.
    let whole = snapshot(&l, BOB, 1, &BTreeSet::new());
    assert_eq!((whole.holdings.len(), whole.reach), (3, Reach::default()));

    // A payment in a token the view holds: applied.
    send(&mut l, ALICE, tokens[0], own(ALICE), own(BOB), 5).unwrap();
    // One in a token inside what it holds, of which bob had nothing: it
    // had nothing, so this is all of it. (It waits: bob asks for this
    // token, so the transfer is in the list of what waits for him, which
    // the view holds whole, and in the record's total.)
    send(&mut l, ALICE, tokens[1], own(ALICE), own(BOB), 7).unwrap();
    // One in the fourth token, past what it holds: nothing here changes,
    // though it is a movement of bob's all the same.
    send(&mut l, ALICE, tokens[3], own(ALICE), own(BOB), 9).unwrap();
    assert!(bob.apply_block(2, &mine(&l.take_events())));
    settle(&mut bob, &l);
    assert_eq!(bob.holdings[&tokens[0]].own, 15);
    assert_eq!(bob.holdings[&tokens[1]].held_for_me, 7);
    assert!(!bob.holdings.contains_key(&tokens[3]));
    assert_eq!(bob.moves, 3);
    assert_eq!(bob, View { since: 1, moves: 3, ..snapshot_within(&l, BOB, 2, &BTreeSet::new(), &bob.reach) });

    // Out of the fourth token and gone: the view never held it and is
    // not told it missed anything.
    send(&mut l, BOB, tokens[3], own(BOB), own(ALICE), 19).unwrap();
    assert!(bob.apply_block(3, &mine(&l.take_events())));
    assert_eq!(bob, View { since: 1, moves: 4, ..snapshot_within(&l, BOB, 3, &BTreeSet::new(), &bob.reach) });

    // The lists of escrows have their own reach. Three transfers wait for
    // carol; a view of pages of two holds the first two.
    for t in &tokens[..3] {
        send(&mut l, ALICE, *t, own(ALICE), own(CAROL), 1).unwrap();
    }
    l.take_events();
    let mut carol = snapshot_first(&l, CAROL, 3, &BTreeSet::new(), 2);
    assert_eq!(carol.escrows.len(), 2);
    let (last, _) = carol.escrows.iter().next_back().unwrap();
    assert_eq!(carol.reach.waiting_for_me, Some((last.0, ALICE, last.1.tag)));
    // She takes the third, which the view does not hold: its record for
    // that token is past what it holds too, so nothing changes. Then the
    // first, which it holds: that one goes, and her balance comes.
    let waiting = |l: &MemLedger, t: Tid| {
        l.state.rows.keys().find(|key| key.0 == t && key.1.is_pending() && key.1.beneficiary == CAROL).unwrap().1
    };
    let third = waiting(&l, tokens[2]);
    send(&mut l, CAROL, tokens[2], third, own(CAROL), 1).unwrap();
    let first = waiting(&l, tokens[0]);
    send(&mut l, CAROL, tokens[0], first, own(CAROL), 1).unwrap();
    assert!(carol.apply_block(4, &mine_of(&l.take_events(), CAROL)), "an event past the view's reach was taken for a gap");
    assert_eq!(carol.escrows.len(), 1);
    assert_eq!(carol.holdings[&tokens[0]].own, 1);
    assert_eq!(carol, View { since: 3, moves: 2, ..snapshot_within(&l, CAROL, 4, &BTreeSet::new(), &carol.reach) });
    // Held as bytes, it still knows how far it reaches.
    assert_eq!(View::from_bytes(&carol.to_bytes()).unwrap(), carol);
}

#[test]
fn an_escrow_in_a_row_because_its_record_was_full_is_held_by_the_list_of_rows() {
    let (mut l, t) = world();
    // Alice, as a trustee, opens eighteen escrows for bob, each of a type
    // of her own, with no tag and his to withdraw from. Sixteen fill his
    // record; the last two, which would have been kept there too, have
    // rows of their own.
    let kinds: Vec<u8> = (0..crate::MAX_INLINE as u8 + 2).map(|k| kind::FIRST_FREE + 2 + k).collect();
    for kind in &kinds {
        send(&mut l, ALICE, t, own(ALICE), Addr::escrow(ALICE, BOB, *kind), 1).unwrap();
    }
    let (first_row, second_row) = (Addr::escrow(ALICE, BOB, kinds[16]), Addr::escrow(ALICE, BOB, kinds[17]));
    assert_eq!(l.record(BOB, t).unwrap().claimable.len(), crate::MAX_INLINE);
    assert!(l.row(t, &first_row).is_some() && l.row(t, &second_row).is_some());
    l.take_events();

    // A view with pages of one row: bob's one record, whole, with the
    // sixteen kept in it; and the first of the two rows.
    let mut bob = snapshot_first(&l, BOB, 0, &BTreeSet::new(), 1);
    assert_eq!(bob.reach, Reach { held: Some((t, ALICE, kinds[16], 0)), ..Reach::default() });
    assert_eq!(bob.escrows.len(), crate::MAX_INLINE + 1);
    assert_eq!(bob.holdings[&t].held_for_me, 18);

    // Into the second row, which the view does not hold: the record's
    // total moves, since the view holds the record, and no escrow appears
    // (an escrow with no tag that can be withdrawn from is not thereby in
    // the record: the event says where it is).
    send(&mut l, ALICE, t, own(ALICE), second_row, 2).unwrap();
    // Into the first row, which it holds.
    send(&mut l, ALICE, t, own(ALICE), first_row, 3).unwrap();
    // Bob takes what is in the second row.
    send(&mut l, BOB, t, second_row, own(BOB), 3).unwrap();
    assert!(bob.apply_block(1, &mine_of(&l.take_events(), BOB)), "a row past the view's reach was taken for a gap");
    assert!(!bob.escrows.contains_key(&(t, second_row)));
    assert_eq!(bob.escrows[&(t, first_row)].amount, 4);
    assert_eq!((bob.holdings[&t].own, bob.holdings[&t].held_for_me), (3, 20));
    assert_eq!(bob, View { since: 0, moves: 3, ..snapshot_within(&l, BOB, 1, &BTreeSet::new(), &bob.reach) });
}

fn mine_of(emitted: &[(Audience, Event)], reader: Account) -> Vec<Event> {
    emitted.iter().filter(|(audience, _)| audience.includes(Some(reader))).map(|(_, e)| e.clone()).collect()
}

// ---- reading one escrow ----

/// An escrow is found by its address wherever it is kept: in its
/// beneficiary's record (no tag, and the beneficiary may withdraw) or in
/// a row of its own (a tag, or one-way).
#[test]
fn an_escrow_is_read_by_its_address_wherever_it_is_kept() {
    use crate::ledger::escrow_at;
    let (mut l, t) = world();
    // The exchange's offer: the user's own deposits land, and the user
    // may withdraw. No tag, so it is kept in alice's record.
    let traded = Addr::escrow(EXCHANGE, ALICE, TRADING);
    send(&mut l, ALICE, t, own(ALICE), traded, 40).unwrap();
    assert!(l.row(t, &traded).is_none() && l.record(ALICE, t).unwrap().inline(EXCHANGE, TRADING).is_some());
    let found = escrow_at(&l, t, &traded).unwrap();
    assert_eq!((found.amount, found.settings, found.memo.as_str()), (40, setting::EXCHANGE, ""));
    // Fuel is one-way: a row of its own, with the memo it was opened with.
    let fuel = Addr::escrow(VSERVER, BOB, kind::FUEL);
    send(&mut l, ALICE, t, own(ALICE), fuel, 7).unwrap();
    let found = escrow_at(&l, t, &fuel).unwrap();
    assert_eq!((found.amount, found.settings, found.memo.as_str()), (7, setting::FUEL, "memo"));
    // A tag: a row, whatever its settings.
    let tagged = Addr::tagged(ALICE, BOB, 30, 5);
    send(&mut l, ALICE, t, own(ALICE), tagged, 3).unwrap();
    assert_eq!(escrow_at(&l, t, &tagged).unwrap().amount, 3);
    // None there, another token, and a balance, which is no escrow.
    assert!(escrow_at(&l, t, &Addr::escrow(EXCHANGE, CAROL, TRADING)).is_none());
    assert!(escrow_at(&l, t, &Addr::tagged(ALICE, BOB, 30, 6)).is_none());
    assert!(escrow_at(&l, t + 1, &traded).is_none());
    assert!(escrow_at(&l, t, &own(ALICE)).is_none());
    l.check(t);
}

// ---- an account's own pockets ----

/// What the earlier service called sub-accounts: escrows an account
/// holds for itself under a type of its own, told apart by a tag. With
/// no offer for the type they open with the default settings and empty
/// only whole; the account's own offer for the type is the settings of
/// the pockets it opens from then on, and while that offer takes no
/// deposits nobody else can open one or add to one.
#[test]
fn an_account_keeps_pockets_of_its_own_under_a_type_and_a_tag() {
    let (mut l, t) = world();
    const POCKET: u8 = 20;
    let rent = Addr::tagged(ALICE, ALICE, POCKET, 1);
    let trip = Addr::tagged(ALICE, ALICE, POCKET, 2);
    // No offer: she alone opens one (she is its trustee), with the
    // default settings. It counts on both sides of her totals, since she
    // holds it and it is held for her; and it leaves only whole.
    send(&mut l, ALICE, t, own(ALICE), rent, 300).unwrap();
    assert_eq!(l.row(t, &rent).unwrap().settings, 0);
    assert_eq!(totals(&l, ALICE, t), (700, 300, 300));
    assert_eq!(send(&mut l, ALICE, t, rent, own(ALICE), 100), Err(Error::WholeOnly));
    assert_eq!(send(&mut l, BOB, t, rent, own(BOB), 300), Err(Error::Unauthorized));
    send(&mut l, ALICE, t, rent, own(ALICE), 300).unwrap();
    assert!(l.row(t, &rent).is_none(), "emptied, it is gone");
    assert_eq!(totals(&l, ALICE, t), (1000, 0, 0));

    // Her own offer for the type: in part, and kept when empty.
    let settings = setting::PARTIAL | setting::KEEP_ZERO;
    l.push(ALICE, &Action::SetOffer { token: t, kind: POCKET, settings: Some(settings) }).unwrap();
    send(&mut l, ALICE, t, own(ALICE), rent, 300).unwrap();
    send(&mut l, ALICE, t, own(ALICE), trip, 50).unwrap();
    assert_eq!((l.row(t, &rent).unwrap().settings, l.row(t, &trip).unwrap().settings), (settings, settings));
    // The offer takes no deposits, so it is hers alone to use: bob, who
    // has funds, can neither add to a pocket of hers nor have her hold
    // one for him.
    send(&mut l, ALICE, t, own(ALICE), own(BOB), 10).unwrap();
    let waiting = rested(&l);
    send(&mut l, BOB, t, waiting, own(BOB), 10).unwrap();
    assert_eq!(send(&mut l, BOB, t, own(BOB), rent, 1), Err(Error::NoDeposits));
    assert_eq!(send(&mut l, BOB, t, own(BOB), Addr::tagged(ALICE, BOB, POCKET, 9), 1), Err(Error::NoDeposits));
    // From pocket to pocket, out in part, and down to nothing: the
    // pocket stays, empty.
    send(&mut l, ALICE, t, rent, trip, 120).unwrap();
    send(&mut l, ALICE, t, trip, own(ALICE), 170).unwrap();
    assert_eq!((l.row(t, &rent).unwrap().amount, l.row(t, &trip).unwrap().amount), (180, 0));
    assert_eq!(totals(&l, ALICE, t), (810, 180, 180));
    // Both are in her list of what is held for her: by herself.
    let held: Vec<crate::ledger::HeldKey> =
        l.held_for(ALICE, &Slice::first(10)).rows.into_iter().map(|(key, _)| key).collect();
    assert_eq!(held, [(t, ALICE, POCKET, 1), (t, ALICE, POCKET, 2)]);
    l.check(t);
}

// ---- who controls which token ----

/// `account`'s list, whole: each token and whether it is only offered.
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
        l.push(EXCHANGE, &Action::SetOffer { token: t, kind: TRADING, settings: Some(setting::EXCHANGE) }).unwrap();
        l.push(VSERVER, &Action::SetOffer { token: t, kind: kind::FUEL, settings: Some(setting::FUEL) }).unwrap();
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
                    // A reader is someone the event is about, or the
                    // owner who recalled; everyone it is about is a reader.
                    let parties = event.parties();
                    for reader in readers {
                        let owner_recalled = matches!(event, Event::Recalled { token, .. }
                            if l.nft_owner(l.token(*token).unwrap().nft) == Some(*reader));
                        assert!(parties.contains(reader) || owner_recalled, "{event:?} to {reader}");
                    }
                    for party in parties {
                        assert!(readers.contains(&party), "{event:?} not to {party}");
                    }
                }
            }
            assert!(event.data().len() <= events::MAX_EVENT_DATA);
            assert_eq!(event.kind() == Kind::History, event.index() <= events::LAST_HISTORY);
            if let Event::Transferred { from, to, to_settings, .. } = event {
                let label = match (from.is_own(), to.is_own(), to.is_pending(), from.is_pending()) {
                    (true, true, _, _) => "landed",
                    (true, false, true, _) => "waits",
                    (_, true, _, true) => "left-waiting",
                    (false, true, _, _) => "withdrawn",
                    (true, false, false, _) => "deposited",
                    _ => "between-escrows",
                };
                *counts.entry(format!("moved:{label}")).or_default() += 1;
                assert!(to.is_own() == (*to_settings == 0 && to.is_own()) || !to.is_own());
            }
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
        "Create", "Mint", "Burn", "Recall", "Transfer", "SetState", "SetOffer", "SetTokenConf",
        "SetIcon", "RemoveIcon", "SetSymbol",
    ] {
        let n = counts.get(kind).copied().unwrap_or(0);
        assert!(n >= 20, "{kind} succeeded only {n} times: {counts:?}");
    }
    // And many of the views held only part of what their reader had.
    let partial = counts.get("partial-views").copied().unwrap_or(0);
    assert!(partial >= 2_000, "only {partial} views held part of a list: {counts:?}");
    for way in ["landed", "waits", "left-waiting", "withdrawn", "deposited", "between-escrows"] {
        let n = counts.get(&format!("moved:{way}")).copied().unwrap_or(0);
        assert!(n >= 300, "funds {way} only {n} times: {counts:?}");
    }
}
