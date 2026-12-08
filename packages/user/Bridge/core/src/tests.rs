//! The bridge's rules over the real token rule, on several chains at
//! once, with a relay that keeps no message and calls nobody: whoever
//! carries a message calls the bridge's `receive`, which has relay accept
//! it, and applies it or REFUSES it (nothing is kept then, and it can be
//! tried again until it expires). A message that expired can be voided
//! where it was for, and its notice, carried home, refunds its sender.
//! `World::check` is THE INVARIANT (vault for B = wrapped supply on B + on
//! its way to B + on its way from B, for every home token and every
//! foreign chain; a transfer is on its way until it is applied or
//! refunded) and is asserted after every step.

use crate::model::*;
use crate::*;
use tokens_core::actions::Action as T;
use tokens_core::token_flag;

const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
const ALICE: Account = USERS[0];
const BOB: Account = USERS[1];

fn text(e: Error) -> String {
    e.message()
}

fn all_endorsed(chains: usize) -> World {
    World::new(chains, |_, _| true)
}

fn lock(home: usize, token: Tid, amount: Amount, receiver: Account, sender: Option<Account>) -> Vec<u8> {
    payload::pack(&BridgePayload::Lock(Lock { token: TokenRef { home: chain_id(home), token }, precision: 2, maxIssued: SUPPLY, amount, receiver, sender })).unwrap()
}

fn ret(home: usize, token: Tid, amount: Amount, receiver: Account, sender: Option<Account>) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: chain_id(home), token }, amount, receiver, sender })).unwrap()
}

fn lock_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    lock(home, token, amount, receiver, Some(ALICE))
}

fn return_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    ret(home, token, amount, receiver, Some(BOB))
}

/// A message a faulty chain's producers forged: proven, and never sent
/// by any honest bridge. It does not expire soon.
fn forged(from: usize, to: usize, seq: u64, payload: Vec<u8>) -> Msg {
    Msg { from_chain: chain_id(from), to_chain: chain_id(to), seq, from_service: BRIDGE, to_service: BRIDGE, expires: i64::MAX / 2, payload }
}

/// A notice a faulty chain's producers forged: that this chain's message
/// `seq` to them, with this payload, was voided there.
fn forged_notice(from: usize, to: usize, seq: u64, voided_seq: u64, voided: Vec<u8>) -> Msg {
    Msg { from_service: RELAY, ..forged(from, to, seq, payload::pack_voided(&payload::Voided { seq: voided_seq, payload: voided })) }
}

/// The bridge refuses, with this reason; and NOTHING OF THE NODE CHANGED.
#[track_caller]
fn refused(w: &mut World, on: usize, msg: &Msg, channel: &ChannelId, why: u8) {
    let before = w.nodes[on].clone();
    assert_eq!(w.nodes[on].receive(msg, channel), Err(No::Bridge(Error::Refused(why))), "{}", reason::words(why));
    assert!(w.nodes[on].same(&before), "a refusal keeps nothing");
}

fn issued(node: &Node, token: Tid) -> Amount {
    node.l.state.totals[&token].issued
}

// ---- the two flows ----

#[test]
fn to_a_foreign_chain_and_back() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.check();

    // Lock on A: out of alice's balance, through her deposit, into the vault for B.
    let seq = w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    assert_eq!(seq, 0);
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_000);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 0);
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // The message says who sent it, and expires a day on.
    let sent = w.nodes[A].outbox[0].clone();
    assert_eq!((sent.from_service, sent.to_service, sent.expires), (BRIDGE, BRIDGE, w.nodes[A].now + DAY));
    assert_eq!(payload::unpack(&sent.payload), Some(BridgePayload::Lock(Lock { token: TokenRef { home: chain_id(A), token: t }, precision: 2, maxIssued: SUPPLY, amount: 1000, receiver: BOB, sender: Some(ALICE) })));

    // Carried to B: the bridge's `receive`, in the carrier's transaction.
    // Into bob's deposit, not his balance.
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(w.nodes[B].processed[&(chain_id(A), 0)], Mark::Accepted);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();

    // The wrapped token has the original's precision and room, and the
    // bridge, its issuer, can never take, freeze or cancel.
    let info = w.nodes[B].token(wt).unwrap();
    assert_eq!((info.precision, info.max_issued, info.flags, info.issued), (2, SUPPLY, WRAPPED_FLAGS, 1000));
    assert_eq!(w.nodes[B].home(wt), Some(Wrapped { home_chain: chain_id(A), home_token: t, local: wt }));

    // Bob takes it into his balance.
    assert_eq!(w.nodes[B].take_out(BOB, wt), Ok(1000));
    assert_eq!(w.nodes[B].l.own(BOB, wt), 1000);
    w.check();

    // Back: 400 on B is TAKEN BACK INTO THE POOL, not burned; released
    // on A into alice's deposit.
    w.nodes[B].deposit_and_send(BOB, wt, 400, &chain_id(A), ALICE).unwrap();
    assert_eq!(w.nodes[B].l.at(wt, &pool(BRIDGE)), 400);
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].l.state.totals[&wt].retired), (1000, 0), "nothing was burned");
    assert_eq!(w.quantities(A, t, B), (1000, 600, 0, 400));
    w.check();
    assert_eq!(w.receive(B, 0, A), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (600, 600, 0, 0));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 400);
    w.check();
    assert_eq!(w.nodes[A].take_out(ALICE, t), Ok(400));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_400);
    w.check();

    // A second Lock gives out the same wrapped token: FROM THE POOL
    // first. Nothing is minted while the pool covers it.
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(w.wrapped_on(B, A, t), Some(wt));
    assert_eq!(w.nodes[B].supply(wt), 650);
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].l.at(wt, &pool(BRIDGE))), (1000, 350));
    w.check();
    // One for more than the pool has: the pool, and the rest minted.
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 2, B), Ok(Outcome::Applied));
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].l.at(wt, &pool(BRIDGE)), w.nodes[B].supply(wt)), (1150, 0, 1150));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 550);
    w.check();
}

#[test]
fn a_second_receive_of_the_same_message_answers_nothing_and_fails_nobody() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    // Two carriers raced: the second's transaction does not fail, and nothing is done twice.
    let before = w.nodes[B].clone();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Nothing));
    assert!(w.nodes[B].same(&before));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].supply(wt), 1000);
    w.check();
}

#[test]
fn messages_arrive_in_any_order() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    for amount in [10, 20, 30] {
        w.nodes[A].deposit_and_send(ALICE, t, amount, &chain_id(B), BOB).unwrap();
    }
    // The last first: it creates the wrapped token, since every Lock says how.
    for index in [2, 0, 1] {
        assert_eq!(w.receive(A, index, B), Ok(Outcome::Applied));
        w.check();
    }
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t).unwrap()), 60);
}

#[test]
fn a_message_not_carried_stays_locked_and_is_carried_any_time_before_it_expires() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send_for(ALICE, t, 700, &chain_id(B), BOB, 22).unwrap();
    assert_eq!(w.quantities(A, t, B), (700, 0, 700, 0));
    w.check();
    w.nodes[A].deposit_and_send(ALICE, t, 1, &chain_id(B), BOB).unwrap();
    // Three weeks on (the second, given a day, is long expired).
    w.pass(21 * DAY);
    assert_eq!(w.quantities(A, t, B), (701, 0, 701, 0));
    w.check();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (701, 700, 1, 0));
    w.check();
}

// ---- the rules table, a test a row: each a REFUSAL, with nothing kept ----

#[test]
fn rule_a_message_is_accepted_only_from_the_bridge_of_the_sending_chain() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let channel = channel_id(B, A, 0);
    // A message some other service of chain A sent, really proven.
    let mut msg = forged(A, B, 100, lock_bytes(A, t, 5, BOB));
    msg.from_service = ALICE;
    refused(&mut w, B, &msg, &channel, reason::NOT_BRIDGE);
    assert_eq!(reason::words(reason::NOT_BRIDGE), "a message is accepted only from the bridge of the sending chain");
    assert_eq!(w.wrapped_on(B, A, t), None);
    assert!(!w.nodes[B].processed.contains_key(&(chain_id(A), 100)), "relay's mark went with the refusal");
    w.check();
}

#[test]
fn rule_a_payload_that_is_not_a_bridge_message_is_refused() {
    let mut w = all_endorsed(2);
    let channel = channel_id(B, A, 0);
    // Bytes that say they are a Lock or a Return and are not; nothing at
    // all; more than a payload can be.
    for (i, bytes) in [vec![], vec![0], vec![1, 0x34], vec![0, 0x3d, 1, 2, 3], vec![0; 2000], vec![7; 2000]].into_iter().enumerate() {
        refused(&mut w, B, &forged(A, B, 100 + i as u64, bytes), &channel, reason::MALFORMED);
    }
    assert_eq!(reason::words(reason::MALFORMED), "this is not a bridge message");
    // An alternative this version does not know: refused too, and it can
    // be tried again (by a version that knows it) until it expires.
    for (i, bytes) in [vec![2], vec![7], vec![2, 0, 0, 0, 0], vec![0xff; 40]].into_iter().enumerate() {
        refused(&mut w, B, &forged(A, B, 200 + i as u64, bytes), &channel, reason::UNKNOWN_ALTERNATIVE);
    }
    assert_eq!(reason::words(reason::UNKNOWN_ALTERNATIVE), "this version of the bridge cannot read it");
    // A real message is received all the same.
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 5, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    w.check();
}

#[test]
fn rule_a_lock_is_accepted_only_from_the_tokens_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    // Chain C's bridge (or its faulty producers) says a token of chain A
    // is on its way to B.
    let msg = forged(C, B, 100, lock_bytes(A, t, 500, BOB));
    refused(&mut w, B, &msg, &channel_id(B, C, 0), reason::LOCK_NOT_FROM_HOME);
    assert_eq!(reason::words(reason::LOCK_NOT_FROM_HOME), "a token arrives only from its home chain");
    assert!(w.nodes[B].wrapped.is_empty());
    w.check();
}

#[test]
fn rule_a_return_is_accepted_only_on_the_tokens_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(C), BOB).unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    // A Return of A's token carried to C, which is not its home.
    refused(&mut w, C, &forged(B, C, 100, return_bytes(A, t, 100, BOB)), &channel_id(C, B, 0), reason::RETURN_NOT_HOME);
    assert_eq!(reason::words(reason::RETURN_NOT_HOME), "a wrapped token returns only to its home chain, and this is not it");
    // A Return naming a wrapped token of the receiving chain as if it were its own; and no token.
    let wt = w.wrapped_on(C, A, t).unwrap();
    refused(&mut w, C, &forged(B, C, 101, return_bytes(C, wt, 100, BOB)), &channel_id(C, B, 0), reason::NOT_A_HOME_TOKEN);
    refused(&mut w, C, &forged(B, C, 102, return_bytes(C, 999, 100, BOB)), &channel_id(C, B, 0), reason::NOT_A_HOME_TOKEN);
    assert_eq!(reason::words(reason::NOT_A_HOME_TOKEN), "this chain is not the home of that token");
    w.check();
}

#[test]
fn rule_a_wrapped_token_goes_only_to_its_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    w.nodes[B].take_out(BOB, wt).unwrap();
    let e = w.nodes[B].deposit_and_send(BOB, wt, 100, &chain_id(C), ALICE).unwrap_err();
    assert_eq!(text(e), "a wrapped token can be sent only to its home chain");
    assert_eq!(w.nodes[B].l.own(BOB, wt), 500, "nothing left his balance");
    assert!(w.nodes[B].outbox.is_empty());
    w.check();
    // Home it goes.
    w.nodes[B].deposit_and_send(BOB, wt, 100, &chain_id(A), ALICE).unwrap();
    w.check();
}

#[test]
fn rule_a_return_from_b_is_paid_from_the_vault_for_b_and_no_other() {
    // BR-R3: chain B's producers are faulty and forge messages.
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    let u = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 300, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 5000, &chain_id(C), BOB).unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    let (from_b, from_c) = (channel_id(A, B, 0), channel_id(A, C, 0));
    let locked = |w: &World| (w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].locked(t, &chain_id(C)));
    assert_eq!(locked(&w), (300, 5000));

    // More than was ever sent to B: refused, though A holds 5000 more for C.
    refused(&mut w, A, &forged(B, A, 100, return_bytes(A, t, 301, BOB)), &from_b, reason::VAULT_SHORT);
    assert_eq!(reason::words(reason::VAULT_SHORT), "the vault for that chain holds too little");
    // A token B was never sent.
    refused(&mut w, A, &forged(B, A, 101, return_bytes(A, u, 1, BOB)), &from_b, reason::VAULT_SHORT);
    assert_eq!(locked(&w), (300, 5000));
    w.check();

    // All that was sent to B: that much B's producers can take, and no more.
    assert_eq!(w.nodes[A].receive(&forged(B, A, 102, return_bytes(A, t, 300, BOB)), &from_b), Ok(Outcome::Applied));
    refused(&mut w, A, &forged(B, A, 103, return_bytes(A, t, 1, BOB)), &from_b, reason::VAULT_SHORT);
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 300);
    // Chain C is whole: its side of the invariant still holds.
    let (vault, supply, to_c, from_c_) = w.quantities(A, t, C);
    assert_eq!(vault, supply + to_c + from_c_);
    // And B cannot have its forgery proven over the channel for C: that is
    // relay's refusal, the channel being of another chain.
    assert_eq!(w.nodes[A].receive(&forged(B, A, 104, return_bytes(A, t, 1, BOB)), &from_c), Err(No::Relay(RelayNo::NotThatChainsChannel)));
}

#[test]
fn rule_a_transfer_to_an_account_that_does_not_exist_or_into_a_frozen_address_is_refused_and_stays_on_its_way() {
    let mut w = all_endorsed(2);
    // A token its issuer can still freeze (and can neither take back nor cancel).
    let t = freezable(&mut w);
    w.nodes[A].deposit_and_send_for(ALICE, t, 300, &chain_id(B), BOB, 5).unwrap();
    w.nodes[A].deposit_and_send_for(ALICE, t, 40, &chain_id(B), NOBODY, 5).unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    let (on_a, on_b) = (channel_id(A, B, 0), channel_id(B, A, 0));

    // NO SUCH ACCOUNT on B: refused; nothing is minted; it is still on its way.
    let to_nobody = w.nodes[A].outbox[1].clone();
    refused(&mut w, B, &to_nobody, &on_b, reason::NO_ACCOUNT);
    assert_eq!(reason::words(reason::NO_ACCOUNT), "its receiver is not an account here");
    assert_eq!(w.quantities(A, t, B), (340, 300, 40, 0));
    w.check();
    // An account of that name is made in time: the same message is received then.
    w.nodes[B].l.accounts.insert(NOBODY);
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, NOBODY)), 40);
    w.check();

    // THE VAULT IS FROZEN by the token's issuer: bob's Return is refused, not lost.
    let the_vault = vault(BRIDGE, &chain_id(B));
    w.nodes[A].freeze(t, &the_vault, true).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 100, &chain_id(A), ALICE, 5)).unwrap();
    let home = w.nodes[B].outbox[0].clone();
    refused(&mut w, A, &home, &on_a, reason::FROZEN);
    assert_eq!(reason::words(reason::FROZEN), "the token's issuer has frozen it");
    assert_eq!(w.quantities(A, t, B), (340, 240, 0, 100));
    w.check();
    w.nodes[A].freeze(t, &the_vault, false).unwrap();
    // THE RECEIVER'S DEPOSIT is frozen instead (it holds something).
    w.nodes[A].pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 1).unwrap();
    w.nodes[A].freeze(t, &deposit(BRIDGE, ALICE), true).unwrap();
    refused(&mut w, A, &home, &on_a, reason::FROZEN);
    w.nodes[A].freeze(t, &deposit(BRIDGE, ALICE), false).unwrap();
    assert_eq!(w.receive(B, 0, A), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (240, 240, 0, 0));
    w.check();
}

#[test]
fn the_other_refusals_of_a_forged_transfer_each_with_its_words() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let on_b = channel_id(B, A, 0);
    let lock_with = |change: &dyn Fn(&mut Lock)| {
        let mut lock = Lock { token: TokenRef { home: chain_id(A), token: t }, precision: 2, maxIssued: SUPPLY, amount: 5, receiver: BOB, sender: Some(ALICE) };
        change(&mut lock);
        payload::pack(&BridgePayload::Lock(lock)).unwrap()
    };
    let cases: [(Vec<u8>, u8, &str); 4] = [
        (lock_with(&|l| l.amount = 0), reason::ZERO_AMOUNT, "its amount is nothing"),
        (lock_with(&|l| l.receiver = 0), reason::NO_RECEIVER, "it names no receiver"),
        (lock_with(&|l| l.precision = tokens_core::MAX_PRECISION + 1), reason::BAD_PRECISION, "its token has more decimal places than a token can"),
        (lock_with(&|l| l.amount = SUPPLY), reason::PAST_MAXIMUM, "it is for more than the token can ever be issued"),
    ];
    for (i, (bytes, why, words)) in cases.into_iter().enumerate() {
        refused(&mut w, B, &forged(A, B, 100 + i as u64, bytes), &on_b, why);
        assert_eq!(reason::words(why), words);
    }
    w.check();
}

#[test]
fn rule_arrivals_go_to_a_deposit_which_the_receiver_cannot_refuse() {
    // BR-R4.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    // First arrival: bob has never seen the wrapped token. It still lands in his deposit.
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    w.nodes[B].l.push(BOB, &T::Accept { token: wt }).unwrap();
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Reject }).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 150);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();
    // The same on the home chain, for a Return.
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Ask }).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 150, &chain_id(A), ALICE, 1)).unwrap();
    w.nodes[A].l.push(ALICE, &T::SetState { token: t, state: tokens_core::State::Reject }).unwrap();
    assert_eq!(w.receive(B, 0, A), Ok(Outcome::Applied));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 150);
    w.check();
}

#[test]
fn rule_only_a_token_its_issuer_cannot_take_or_cancel_is_accepted_for_sending() {
    let mut w = all_endorsed(2);
    let cases = [
        (0, "only a token its issuer can no longer take back (unrecallable) can be sent to another chain"),
        (token_flag::UNCANCELLABLE, "only a token its issuer can no longer take back (unrecallable) can be sent to another chain"),
        (token_flag::UNRECALLABLE, "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain"),
        (token_flag::UNRECALLABLE | token_flag::UNFREEZABLE, "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain"),
    ];
    for (flags, message) in cases {
        let t = w.nodes[A].new_token(flags);
        // The bridge does not even open deposits of it.
        assert_eq!(text(open(&mut w.nodes[A], t).unwrap_err()), message);
        let e = w.nodes[A].tx(|n| send(n, ALICE, t, 10, &chain_id(B), BOB, 1)).unwrap_err();
        assert_eq!(text(e), message);
        // Once the issuer gives both rights up, it can be sent.
        for bit in [token_flag::UNRECALLABLE, token_flag::UNCANCELLABLE] {
            w.nodes[A].l.push(ISSUER, &T::SetTokenConf { token: t, index: token_flag::index(bit), enabled: true }).unwrap();
        }
        open(&mut w.nodes[A], t).unwrap();
        w.tokens[A].push(t);
        w.nodes[A].deposit_and_send(ALICE, t, 10, &chain_id(B), BOB).unwrap();
        w.check();
    }
    let e = w.nodes[A].tx(|n| send(n, ALICE, 999, 10, &chain_id(B), BOB, 1)).unwrap_err();
    assert_eq!(text(e), "token not found");
}

#[test]
fn send_refuses_what_makes_no_sense() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let a = &mut w.nodes[A];
    assert_eq!(text(a.deposit_and_send(ALICE, t, 10, &chain_id(A), BOB).unwrap_err()), "that is this chain: name another chain");
    assert_eq!(text(a.tx(|n| send(n, ALICE, t, 0, &chain_id(B), BOB, 1)).unwrap_err()), "amount must be more than zero");
    assert_eq!(text(a.deposit_and_send(ALICE, t, 10, &chain_id(B), 0).unwrap_err()), "name the account that is to receive");
    // More than the sender's deposit holds: the token ledger's own refusal.
    assert_eq!(text(a.tx(|n| send(n, ALICE, t, 10, &chain_id(B), BOB, 1)).unwrap_err()), "insufficient balance");
    a.pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 10).unwrap();
    assert_eq!(text(a.tx(|n| send(n, ALICE, t, 11, &chain_id(B), BOB, 1)).unwrap_err()), "insufficient balance");
    // Nobody sends out of somebody else's deposit.
    assert_eq!(text(a.tx(|n| send(n, BOB, t, 10, &chain_id(B), BOB, 1)).unwrap_err()), "insufficient balance");
    assert!(a.outbox.is_empty());
    // A chain no channel leads to.
    // A chain this one holds no channel for.
    a.pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 10).unwrap();
    assert_eq!(a.tx(|n| send(n, ALICE, t, 10, &[9; 32], BOB, 1)), Err(Error::NoEndorsedChannel));
    w.check();
}

#[test]
fn the_bridge_takes_from_a_deposit_only_in_its_owners_send_and_never_from_a_balance() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    w.nodes[B].take_out(BOB, wt).unwrap();
    // The bridge is the wrapped token's issuer and has no right over a
    // holder's balance: the token is unrecallable from its creation.
    let e = w.nodes[B].pay(BRIDGE, wt, Addr::own(BOB), Addr::own(BRIDGE), 1).unwrap_err();
    assert_eq!(e, Error::Token(tokens_core::Error::Unauthorized));
    // Nor can anybody but the bridge move what is in a vault.
    let vault = vault(BRIDGE, &chain_id(B));
    for who in [ALICE, BOB, ISSUER] {
        assert!(w.nodes[A].pay(who, t, vault, Addr::own(who), 1).is_err());
    }
    w.check();
}

// ---- the channel: the endorsed one and no other ----

const NONE_ENDORSED: &str = "this chain's producers have endorsed no channel to that chain, and bridge uses no other";

/// A token of chain A its issuer can still freeze (and can neither take
/// back nor cancel: it can be sent), opened at the bridge.
fn freezable(w: &mut World) -> Tid {
    let token = w.nodes[A].new_token(HOME_TOKEN_MUST);
    open(&mut w.nodes[A], token).unwrap();
    w.tokens[A].push(token);
    token
}

#[test]
fn rule_bridge_sends_only_to_a_chain_with_an_endorsed_channel_and_receives_only_on_it() {
    // Neither chain's producers have endorsed a channel for the other yet.
    let mut w = World::new(2, |_, _| false);
    let t = w.home_token(A);
    let u = w.home_token(B);

    // No send: what came back could never be accepted.
    let e = w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap_err();
    assert_eq!(text(e), NONE_ENDORSED);
    assert_eq!(w.nodes[A].l.own(ALICE, t), 100_000, "nothing left her balance");
    assert!(w.nodes[A].outbox.is_empty() && w.nodes[A].listening.is_empty());

    // A's producers endorse their channel for B: A sends. B's have not
    // endorsed theirs for A: the Lock, proven on B on either channel, is
    // refused. It stays locked, on its way.
    assert!(w.nodes[A].endorse(&channel_id(A, B, 0)));
    w.nodes[A].deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 3).unwrap();
    for v in [0, 1] {
        let before = w.nodes[B].clone();
        assert_eq!(w.receive_over(A, 0, B, &channel_id(B, A, v)), Err(No::Bridge(Error::NoEndorsedChannel)));
        assert!(w.nodes[B].same(&before));
    }
    assert!(w.nodes[B].wrapped.is_empty() && w.nodes[B].listening.is_empty());
    assert_eq!(w.quantities(A, t, B), (100, 0, 100, 0));
    w.check();
    // Nor does B send its own tokens to A.
    assert_eq!(w.nodes[B].deposit_and_send(BOB, u, 5, &chain_id(A), ALICE), Err(Error::NoEndorsedChannel));

    // B's producers endorse: THE SAME MESSAGE is received then, on that
    // channel and no other.
    assert!(w.nodes[B].endorse(&channel_id(B, A, 0)));
    let msg = w.nodes[A].outbox[0].clone();
    refused(&mut w, B, &msg, &channel_id(B, A, 1), reason::WRONG_CHANNEL);
    assert_eq!(reason::words(reason::WRONG_CHANNEL), "bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from");
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (100, 100, 0, 0));
    w.check();

    // An endorsement is for good: relay refuses a second for the chain.
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 1)));
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(w.nodes[B].endorsed_for(&chain_id(A)), Some(channel_id(B, A, 0)));
}

#[test]
fn the_bridge_declares_the_endorsed_channel_to_relay_when_it_sends_and_when_it_first_receives() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    assert!(w.nodes.iter().all(|n| n.listening.is_empty()), "nothing is declared before the bridge has anything to do with a chain");

    // A SEND ALONE declares the channel of the chain it sends to: the
    // bridge is listening for the notice, should the transfer be voided.
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.nodes[A].listening, [(chain_id(B), channel_id(A, B, 0))].into());
    // A second send declares nothing new, and is not refused for it.
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.nodes[A].listening.len(), 1);

    // B's bridge never sent to A nor received from it: its FIRST RECEIVE declares.
    assert!(w.nodes[B].listening.is_empty());
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(w.nodes[B].listening, [(chain_id(A), channel_id(B, A, 0))].into());
    // A receive that is refused declares nothing: it keeps nothing.
    w.nodes[A].deposit_and_send(ALICE, t, 5, &chain_id(C), NOBODY).unwrap();
    let msg = w.nodes[A].outbox[2].clone();
    refused(&mut w, C, &msg, &channel_id(C, A, 0), reason::NO_ACCOUNT);
    assert!(w.nodes[C].listening.is_empty());
    // Anybody has the bridge declare, with `listen`.
    assert_eq!(w.nodes[C].listen(&chain_id(A)), Ok(channel_id(C, A, 0)));
    assert_eq!(w.nodes[C].listen(&chain_id(A)), Ok(channel_id(C, A, 0)));
    assert_eq!(w.nodes[C].listening, [(chain_id(A), channel_id(C, A, 0))].into());
    w.check();
}

#[test]
fn attack_a_token_cannot_be_forged_over_a_false_channel_and_sent_home_into_the_vault() {
    // The two chains endorse channel 0 for each other. 1000 of A's token
    // is locked for B, and bob holds the wrapped token.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let real = w.wrapped_on(B, A, t).unwrap();

    // MALLORY registers a channel of her own on B for chain A's id, with
    // producers that are hers (channel 1 here), and forges a Lock of A's
    // token for herself, proven by them. WERE IT MINTED, she would send it
    // home, B's honest bridge would send a true Return, and A would pay
    // her out of the vault behind bob's token.
    let mallory = USERS[3];
    let hers = channel_id(B, A, 1);
    let msg = forged(A, B, 50, lock_bytes(A, t, 1000, mallory));
    // The bridge refuses it: it is not the channel B's producers endorsed.
    refused(&mut w, B, &msg, &hers, reason::WRONG_CHANNEL);
    // And relay, asked to void it there: the bridge never declared that channel.
    let expired = Msg { expires: w.nodes[B].now, ..msg.clone() };
    assert_eq!(w.nodes[B].void(&expired, &hers), Err(RelayNo::NotDeclared));
    // Nothing was minted: no second wrapped token, no more of the first,
    // nothing in her deposit. So there is nothing for her to send home.
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    assert_eq!((w.nodes[B].supply(real), issued(&w.nodes[B], real)), (1000, 1000));
    assert_eq!(w.nodes[B].l.at(real, &deposit(BRIDGE, mallory)), 0);
    let e = w.nodes[B].tx(|n| send(n, mallory, real, 1000, &chain_id(A), mallory, 1)).unwrap_err();
    assert_eq!(text(e), "insufficient balance");
    assert!(w.nodes[B].outbox.is_empty(), "no Return left B");
    // The same forgery in the other direction: a Return proven on a false
    // channel for B on A takes nothing from the vault.
    let msg = forged(B, A, 50, return_bytes(A, t, 1000, mallory));
    refused(&mut w, A, &msg, &channel_id(A, B, 1), reason::WRONG_CHANNEL);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 1000);
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
    // Bob's wrapped token still goes home in full.
    w.nodes[B].tx(|n| send(n, BOB, real, 1000, &chain_id(A), BOB, 1)).unwrap();
    assert_eq!(w.receive(B, 0, A), Ok(Outcome::Applied));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 1000);
    w.check();
}

#[test]
fn attack_one_message_proven_on_two_channels_of_one_chain_id_counts_once() {
    // B holds two channels for chain A's id, both of A's true producers
    // (two registrations made at different times): channel 0, endorsed,
    // and channel 1. A real message can be proven on either.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let (first, second) = (channel_id(B, A, 0), channel_id(B, A, 1));
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 30, &chain_id(B), BOB).unwrap();
    let locks = w.nodes[A].outbox.clone();
    assert_eq!(w.receive_over(A, 0, B, &first), Ok(Outcome::Applied));
    // The same real Lock, proven on the second channel: refused by the bridge.
    refused(&mut w, B, &locks[0], &second, reason::WRONG_CHANNEL);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].supply(wt), 500);
    // In the other order: first tried on the second channel, then received on the endorsed one, once.
    refused(&mut w, B, &locks[1], &second, reason::WRONG_CHANNEL);
    assert_eq!(w.receive_over(A, 1, B, &first), Ok(Outcome::Applied));
    assert_eq!(w.receive_over(A, 1, B, &first), Ok(Outcome::Nothing));
    refused(&mut w, B, &locks[1], &second, reason::WRONG_CHANNEL);
    assert_eq!(w.nodes[B].supply(wt), 530);
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    // Relay's mark is by the sending chain and the number, whatever the channel.
    assert_eq!(w.nodes[B].processed.keys().copied().collect::<Vec<_>>(), [(chain_id(A), 0), (chain_id(A), 1)]);
    w.check();

    // The same for a Return at home: released once, on the endorsed channel.
    w.nodes[B].tx(|n| send(n, BOB, wt, 200, &chain_id(A), ALICE, 1)).unwrap();
    let home = w.nodes[B].outbox[0].clone();
    refused(&mut w, A, &home, &channel_id(A, B, 1), reason::WRONG_CHANNEL);
    assert_eq!(w.receive_over(B, 0, A, &channel_id(A, B, 0)), Ok(Outcome::Applied));
    refused(&mut w, A, &home, &channel_id(A, B, 1), reason::WRONG_CHANNEL);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 330);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 200);
    w.check();

    // AND THE ENDORSEMENT CANNOT MOVE to the second channel: relay refuses.
    assert!(!w.nodes[B].endorse(&second));
    refused(&mut w, B, &locks[0], &second, reason::WRONG_CHANNEL);
    assert_eq!(w.nodes[B].supply(wt), 330);
    w.check();
}

#[test]
fn a_chain_whose_id_shares_a_vaults_16_bytes_is_refused() {
    // A vault's tag is the first 16 bytes of a chain id. Chain C's id was
    // ground to share them with chain B's; A's producers endorsed both.
    let mut w = all_endorsed(3);
    let mut twin = chain_id(B);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(C, twin);
    assert_eq!(vault(BRIDGE, &chain_id(B)), vault(BRIDGE, &twin));
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 900, &chain_id(B), BOB).unwrap();
    // No send to the twin: it would lock into B's vault.
    let e = w.nodes[A].deposit_and_send(ALICE, t, 5, &twin, BOB).unwrap_err();
    assert_eq!(text(e), "another chain already uses this vault");
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_100);
    // And the twin's producers cannot have a Return paid out of it, nor a
    // "voided" Lock refunded out of it.
    let msg = Msg { from_chain: twin, ..forged(C, A, 100, return_bytes(A, t, 900, BOB)) };
    refused(&mut w, A, &msg, &channel_id(A, C, 0), reason::VAULT_TAKEN);
    let notice = Msg { from_chain: twin, ..forged_notice(C, A, 101, 0, lock_bytes(A, t, 900, BOB)) };
    refused(&mut w, A, &notice, &channel_id(A, C, 0), reason::VAULT_SHORT);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 900);
    // B's own Return is paid. A wrapped token is keyed by the whole chain
    // id, so the twin's tokens arriving on A are their own.
    w.carry_all(A, B);
    let u = w.home_token(C);
    let v = w.home_token(B);
    w.nodes[C].deposit_and_send(ALICE, u, 10, &chain_id(A), BOB).unwrap();
    w.nodes[B].deposit_and_send(ALICE, v, 20, &chain_id(A), BOB).unwrap();
    assert_eq!(w.carry_all(C, A), [Ok(Outcome::Applied)]);
    assert_eq!(w.carry_all(B, A), [Ok(Outcome::Applied)]);
    assert_ne!(w.wrapped_on(A, C, u), w.wrapped_on(A, B, v));
    w.check();
}

// ---- gofractally/psibase#2457: a wrapped token's issuance is not used up ----

#[test]
fn a_token_goes_there_and_back_far_past_its_maximum() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 90_000, &chain_id(B), BOB).unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].token(wt).unwrap().max_issued, SUPPLY);
    let mut moved = 90_000;
    for round in 0..40 {
        // Home: taken back into the pool on B, released on A.
        w.nodes[B].tx(|n| send(n, BOB, wt, 90_000, &chain_id(A), ALICE, 1)).unwrap();
        w.check();
        assert_eq!(w.receive(B, round, A), Ok(Outcome::Applied));
        w.check();
        // And there again: out of the pool on B. Nothing is minted.
        w.nodes[A].tx(|n| send(n, ALICE, t, 90_000, &chain_id(B), BOB, 1)).unwrap();
        w.check();
        assert_eq!(w.receive(A, round + 1, B), Ok(Outcome::Applied));
        w.check();
        moved += 90_000;
        let info = w.nodes[B].token(wt).unwrap();
        assert_eq!(info.issued, 90_000, "round {round}: issued is the most that ever circulated at once");
        assert!(info.issued <= SUPPLY);
        assert_eq!(w.quantities(A, t, B), (90_000, 90_000, 0, 0));
    }
    assert!(moved > 9 * SUPPLY, "{moved} went to B in all: far past the most the token can ever be issued");
    assert_eq!(w.nodes[B].l.state.totals[&wt].retired, 0);
}

#[test]
fn why_the_bridge_does_not_burn_minting_and_burning_uses_a_tokens_issuance_up_for_good() {
    // The token rule alone: a token's issued total only grows. So an
    // issuer that mints on every arrival and burns on every return runs
    // out, though nothing of the token is left anywhere.
    let mut n = Node::new(chain_id(A));
    let token = n.l.push(ISSUER, &T::Create { precision: 2, max_issued: 1000, flags: WRAPPED_FLAGS, may_proxy: 0 }).unwrap().unwrap();
    let mut trips = 0;
    let stopped = loop {
        match n.l.push(ISSUER, &T::Mint { token, amount: 300, memo: String::new() }) {
            Ok(_) => {}
            Err(e) => break e,
        }
        n.l.push(ISSUER, &T::Burn { token, amount: 300, memo: String::new() }).unwrap();
        trips += 1;
        assert!(trips < 100);
    };
    assert_eq!(trips, 3);
    assert_eq!(stopped.message(), "max issued supply exceeded");
    let totals = n.l.state.totals[&token];
    assert_eq!((totals.issued, totals.retired, totals.issued - totals.retired), (900, 900, 0), "nothing circulates, and 300 more can never be minted");
}

// ---- expiry ----

#[test]
fn a_transfer_is_received_until_the_second_before_it_expires_and_never_after() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    for _ in 0..2 {
        w.nodes[A].deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 3).unwrap();
    }
    let expires = w.nodes[A].outbox[0].expires;
    assert_eq!(expires, w.nodes[A].now + 3 * DAY);
    // One second before its expiry, by the RECEIVING chain's clock: applied.
    w.nodes[B].now = expires - 1;
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    w.check();
    // At its expiry, and after: relay refuses it. Nothing is kept.
    for at in [expires, expires + 1, expires + 30 * DAY] {
        w.nodes[B].now = at;
        let before = w.nodes[B].clone();
        assert_eq!(w.receive(A, 1, B), Err(No::Relay(RelayNo::Expired)));
        assert!(w.nodes[B].same(&before));
        // The amount is still locked, on its way.
        assert_eq!(w.quantities(A, t, B), (200, 100, 100, 0));
        w.check();
    }
    // What was received before is still answered as done: not as expired.
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Nothing));
    // Relay takes 1 to 22 days, and the bridge at least one.
    assert_eq!(w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 0), Err(Error::TooFewDays));
    assert_eq!(text(Error::TooFewDays), "a transfer is given at least a day to be received");
    assert_eq!(w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 23), Err(RELAY_REFUSED));
    assert_eq!(w.nodes[A].relay_said, Some(RelayNo::Days));
    assert_eq!(w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 22), Ok(2));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 100_000 - 201, "what was refused took nothing");
}

// ---- voided, and refunded ----

#[test]
fn a_lock_not_received_in_time_is_voided_and_its_sender_refunded_from_the_vault() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    assert_eq!((w.nodes[A].l.own(ALICE, t), w.quantities(A, t, B)), (99_000, (1000, 0, 1000, 0)));
    // Nobody carries it. A day on it has expired.
    w.pass(DAY);
    assert_eq!(w.receive(A, 0, B), Err(No::Relay(RelayNo::Expired)));
    // The bridge on B has had nothing to do with A: it has declared no
    // channel, and relay voids only on the channel the service declared.
    assert_eq!(w.void(A, 0, B), Err(RelayNo::NotDeclared));
    // Anybody has it declare, and voids.
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    assert_eq!(w.nodes[B].processed[&(chain_id(A), 0)], Mark::Voided);
    // VOIDED, the amount is still locked and still on its way: the vault
    // falls only at the refund.
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // The notice: relay's own message home, with the voided message's payload.
    let n = w.nodes[B].outbox[notice].clone();
    assert_eq!((n.from_service, n.to_service, n.to_chain, n.expires), (RELAY, BRIDGE, chain_id(A), w.nodes[B].now + 22 * DAY));
    assert_eq!(payload::unpack_voided(&n.payload), Some(payload::Voided { seq: 0, payload: w.nodes[A].outbox[0].payload.clone() }));

    // Carried home by bob (anybody): THE SENDER is refunded, into her deposit.
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 0);
    assert_eq!(w.nodes[A].events.last(), Some(&Event::Refunded { to_chain: chain_id(B), seq: 0, token: t, amount: 1000, sender: ALICE }));
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
    assert_eq!(w.nodes[A].take_out(ALICE, t), Ok(1000));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 100_000);

    // The voided Lock can never be received: relay answers that it was
    // processed, and nothing is minted.
    w.nodes[B].now -= DAY;
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Nothing));
    assert!(w.nodes[B].wrapped.is_empty());
    // Nor voided again.
    w.nodes[B].now += DAY;
    assert_eq!(w.void(A, 0, B), Err(RelayNo::Processed));
    w.check();
}

#[test]
fn a_return_not_received_in_time_is_voided_and_its_sender_given_the_wrapped_token_back_from_the_pool() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob sends 300 home; nobody carries it.
    w.nodes[B].tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 2)).unwrap();
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), w.quantities(A, t, B)), (300, (1000, 700, 0, 300)));
    w.pass(2 * DAY);
    // (A's bridge sent to B: it is listening already.)
    let notice = w.void(B, 0, A).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 700, 0, 300));
    w.check();
    // The notice, carried to B: out of the pool, into BOB's deposit. Nothing is minted.
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Refunded));
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)), (0, 1000));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.nodes[B].events.last(), Some(&Event::Refunded { to_chain: chain_id(A), seq: 0, token: wt, amount: 300, sender: BOB }));
    // Nothing was released at home.
    assert_eq!((w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE))), (1000, 0));
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
}

#[test]
fn a_voided_return_is_refunded_by_minting_what_the_pool_has_since_given_to_others() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // 1. Bob sends 300 home: it goes into the pool on B. Nobody carries it.
    w.nodes[B].tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 2)).unwrap();
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)), (300, 1000));
    // 2. A Lock of 250 arrives on B and is PAID OUT OF THAT POOL.
    w.nodes[A].deposit_and_send(ALICE, t, 250, &chain_id(B), USERS[2]).unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)), (50, 1000));
    assert_eq!(w.quantities(A, t, B), (1250, 950, 0, 300));
    w.check();
    // 3. The Return expires and is voided at home.
    w.pass(2 * DAY);
    let notice = w.void(B, 0, A).unwrap();
    w.check();
    // ITS REFUND STILL SUCCEEDS: the 50 the pool has, and 250 MINTED (the
    // original is still locked at home for it).
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Refunded));
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)), (0, 1250));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.quantities(A, t, B), (1250, 1250, 0, 0));
    assert!(issued(&w.nodes[B], wt) <= SUPPLY);
    w.check();
}

#[test]
fn two_notices_of_one_void_refund_once() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let first = w.void(A, 0, B).unwrap();
    // Anybody has relay send the notice again, at any time: another message.
    let second = w.nodes[B].notify(&chain_id(A), 0).unwrap();
    let third = w.nodes[B].notify(&chain_id(A), 0).unwrap();
    assert_eq!(w.nodes[B].outbox.iter().map(|m| (m.seq, m.from_service)).collect::<Vec<_>>(), [(0, RELAY), (1, RELAY), (2, RELAY)]);
    assert_eq!(w.nodes[B].notify(&chain_id(A), 7), Err(RelayNo::NotVoided));
    // The second arrives first: refunded. The others: nothing, and nothing fails.
    assert_eq!(w.receive(B, second, A), Ok(Outcome::Refunded));
    w.check();
    for other in [first, third] {
        let before = w.nodes[A].clone();
        assert_eq!(w.receive(B, other, A), Ok(Outcome::Nothing));
        assert_eq!(w.nodes[A].l.state, before.l.state);
    }
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.nodes[A].events.iter().filter(|e| matches!(e, Event::Refunded { .. })).count(), 1);
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
}

#[test]
fn a_notice_that_cannot_be_refunded_now_is_refused_and_sent_again_later() {
    let mut w = all_endorsed(2);
    let t = freezable(&mut w);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    let the_notice = w.nodes[B].outbox[notice].clone();
    let on_a = channel_id(A, B, 0);

    // THE VAULT IS FROZEN by the token's issuer: the notice is refused, and nothing is kept.
    let the_vault = vault(BRIDGE, &chain_id(B));
    w.nodes[A].freeze(t, &the_vault, true).unwrap();
    refused(&mut w, A, &the_notice, &on_a, reason::FROZEN);
    assert!(w.nodes[A].refunded.is_empty() && !w.nodes[A].processed.contains_key(&(chain_id(B), the_notice.seq)));
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // THE SENDER'S ACCOUNT is gone: refused for that.
    w.nodes[A].freeze(t, &the_vault, false).unwrap();
    w.nodes[A].l.accounts.remove(&ALICE);
    refused(&mut w, A, &the_notice, &on_a, reason::NO_ACCOUNT);
    // Weeks pass: that notice has expired (a notice is never voided).
    w.pass(23 * DAY);
    assert_eq!(w.receive(B, notice, A), Err(No::Relay(RelayNo::Expired)));
    assert_eq!(w.nodes[A].void(&the_notice, &on_a), Err(RelayNo::IsANotice));
    w.nodes[A].l.accounts.insert(ALICE);
    // Anybody has relay send it AGAIN; carried home (by anybody), it refunds THE SENDER.
    let again = w.nodes[B].notify(&chain_id(A), 0).unwrap();
    assert_eq!(w.receive(B, again, A), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
}

#[test]
fn void_is_refused_by_relay_before_expiry_after_the_window_of_what_was_received_and_of_a_notice() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    for _ in 0..4 {
        w.nodes[A].deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 2).unwrap();
    }
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let expires = w.nodes[A].outbox[0].expires;
    // RECEIVED: it is not voided, at any time.
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    // BEFORE ITS EXPIRY: not voided.
    w.nodes[B].now = expires - 1;
    let before = w.nodes[B].clone();
    assert_eq!(w.void(A, 1, B), Err(RelayNo::NotExpired));
    assert_eq!(w.void(A, 0, B), Err(RelayNo::Processed));
    // On a channel the bridge did not declare; on a chain it is not for.
    let msg = w.nodes[A].outbox[1].clone();
    assert_eq!(w.nodes[B].void(&msg, &channel_id(B, A, 1)), Err(RelayNo::NotDeclared));
    assert_eq!(w.nodes[A].void(&msg, &channel_id(A, B, 0)), Err(RelayNo::NotForThisChain));
    assert!(w.nodes[B].same(&before));
    // FROM ITS EXPIRY, for seven days: voided.
    w.nodes[B].now = expires;
    let first = w.void(A, 1, B).unwrap();
    w.nodes[B].now = expires + VOID_WINDOW - 1;
    w.void(A, 2, B).unwrap();
    // AFTER THE WINDOW: never. That amount stays locked, on its way, for good.
    w.nodes[B].now = expires + VOID_WINDOW;
    let before = w.nodes[B].clone();
    assert_eq!(w.void(A, 3, B), Err(RelayNo::WindowPassed));
    assert_eq!(w.receive(A, 3, B), Err(No::Relay(RelayNo::Expired)));
    assert_eq!(w.void(A, 0, B), Err(RelayNo::Processed));
    assert!(w.nodes[B].same(&before));
    // A NOTICE is never voided, expired or not.
    let notice = w.nodes[B].outbox[first].clone();
    w.nodes[A].now = notice.expires + DAY;
    assert_eq!(w.nodes[A].void(&notice, &channel_id(A, B, 0)), Err(RelayNo::IsANotice));
    // And what was voided cannot be received.
    w.nodes[B].now = expires - 1;
    assert_eq!((w.receive(A, 1, B), w.receive(A, 2, B)), (Ok(Outcome::Nothing), Ok(Outcome::Nothing)));
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t).unwrap()), 100);
    assert_eq!(w.quantities(A, t, B), (400, 100, 300, 0));
    w.check();
}

// ---- a faulty chain's notices ----

#[test]
fn a_forged_notice_takes_at_most_what_is_in_the_vault_for_the_chain_that_forged_it() {
    // BR-R3's bound, for notices: chain B's producers are faulty.
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    let mallory = USERS[3];
    w.nodes[A].deposit_and_send(ALICE, t, 300, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 5000, &chain_id(C), BOB).unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    let wt = w.wrapped_on(B, A, t).unwrap();
    let from_b = channel_id(A, B, 0);
    let locked = |w: &World| (w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].locked(t, &chain_id(C)));

    // A NOTICE FOR A REAL MESSAGE THAT WAS RECEIVED: alice's Lock 0 was
    // applied on B, and bob has the wrapped token. B's producers say it
    // was voided. A's bridge cannot know better: ALICE IS REFUNDED, though
    // the wrapped tokens exist.
    let real = w.nodes[A].outbox[0].payload.clone();
    assert_eq!(w.nodes[A].receive(&forged_notice(B, A, 100, 0, real), &from_b), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 300);
    assert_eq!((locked(&w), w.nodes[B].supply(wt)), ((0, 5000), 300), "the vault for B is empty behind 300 wrapped on B");
    // That is all of it: it was B's to ruin. Nothing more comes out for B,
    // whatever its producers say, and the vault for C is untouched.
    // A notice for a message this bridge NEVER SENT (a number it has not reached):
    refused(&mut w, A, &forged_notice(B, A, 101, 77, lock(A, t, 1, mallory, Some(mallory))), &from_b, reason::VAULT_SHORT);
    refused(&mut w, A, &forged_notice(B, A, 102, 78, lock(A, t, 5000, mallory, Some(mallory))), &from_b, reason::VAULT_SHORT);
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), 0);
    // Chain C's side of the invariant still holds.
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C);
    assert_eq!((vault, supply + to_c + from_c), (5000, 5000));
    // And B's notice cannot be proven on the channel for C.
    assert_eq!(w.nodes[A].receive(&forged_notice(B, A, 103, 79, lock(A, t, 1, mallory, Some(mallory))), &channel_id(A, C, 0)), Err(No::Relay(RelayNo::NotThatChainsChannel)));

    // WHILE THE VAULT FOR B HOLDS SOMETHING, a notice for a message never
    // sent pays out of it, to whoever it names: the bridge keeps no record
    // of what it sent, and takes relay's word that the notice is of a
    // message of its own. Still at most what was sent to B.
    w.nodes[A].deposit_and_send(ALICE, t, 40, &chain_id(B), BOB).unwrap();
    assert_eq!(w.nodes[A].receive(&forged_notice(B, A, 104, 80, lock(A, t, 40, mallory, Some(mallory))), &from_b), Ok(Outcome::Refunded));
    assert_eq!((w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), locked(&w)), (40, (0, 5000)));
}

#[test]
fn a_notice_of_a_message_this_bridge_could_not_have_sent_there_is_refused() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    let u = w.home_token(B);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.nodes[B].deposit_and_send(BOB, u, 500, &chain_id(A), ALICE).unwrap();
    w.carry_all(A, B);
    w.carry_all(B, A);
    let wu = w.wrapped_on(A, B, u).unwrap();
    let from_b = channel_id(A, B, 0);
    let cases: Vec<(Vec<u8>, u8)> = vec![
        // A Lock of a token that is not this chain's: of another chain; a
        // wrapped token here named as if it were this chain's own; no token.
        (lock(B, u, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        (lock(A, wu, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        (lock(A, 999, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        // A Return of a token whose home is not the chain that voided: of
        // this chain; of a third; of the voiding chain, with no wrapped form here.
        (ret(A, t, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        (ret(C, 1, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        (ret(B, 999, 5, BOB, Some(ALICE)), reason::NOT_OURS),
        // It names nobody who sent it; nobody that is an account; nothing.
        (lock(A, t, 5, BOB, None), reason::NO_SENDER),
        (lock(A, t, 5, BOB, Some(0)), reason::NO_SENDER),
        (lock(A, t, 5, BOB, Some(NOBODY)), reason::NO_ACCOUNT),
        (lock(A, t, 0, BOB, Some(ALICE)), reason::ZERO_AMOUNT),
        // More than the vault for that chain holds.
        (lock(A, t, 1001, BOB, Some(ALICE)), reason::VAULT_SHORT),
        // More of the wrapped token than can ever be issued.
        (ret(B, u, SUPPLY, BOB, Some(ALICE)), reason::PAST_MAXIMUM),
        // Not a message; not a notice.
        (vec![0, 1, 2], reason::MALFORMED),
    ];
    for (i, (voided, why)) in cases.into_iter().enumerate() {
        refused(&mut w, A, &forged_notice(B, A, 100 + i as u64, 50 + i as u64, voided), &from_b, why);
    }
    refused(&mut w, A, &Msg { from_service: RELAY, ..forged(B, A, 200, vec![1, 2, 3]) }, &from_b, reason::MALFORMED);
    assert_eq!(reason::words(reason::NOT_OURS), "the voided transfer is not one this chain's bridge sent to that chain");
    assert_eq!(reason::words(reason::NO_SENDER), "the voided transfer does not say who sent it");
    assert!(w.nodes[A].refunded.is_empty());
    w.check();
    // A Return of B's token that its producers say was voided: the wrapped
    // token is given out to its "sender" (B's own token: theirs to ruin).
    assert_eq!(w.nodes[A].receive(&forged_notice(B, A, 300, 90, ret(B, u, 7, ALICE, Some(BOB))), &from_b), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(wu, &deposit(BRIDGE, BOB)), 7);
}

// ---- the bytes ----

#[test]
fn the_payloads_bytes() {
    let token = TokenRef { home: [0xaa; 32], token: 7 };
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let lock = |sender| BridgePayload::Lock(Lock { token, precision: 4, maxIssued: 1_000_000, amount: 10_0000, receiver: 0x0102030405060708, sender });
    let ret = |sender| BridgePayload::Return(Return { token, amount: 4_0000, receiver: 0x0102030405060708, sender });
    let all = [("a Lock", lock(Some(0x1112131415161718))), ("a Return", ret(Some(0x1112131415161718))), ("a Lock with no sender", lock(None)), ("a Return with no sender", ret(None))];
    for (what, p) in &all {
        println!("{what}: {}", hex(&payload::pack(p).unwrap()));
    }
    // WITH its sender: what every send carries.
    assert_eq!(hex(&payload::pack(&all[0].1).unwrap()), LOCK_WITH_SENDER);
    assert_eq!(hex(&payload::pack(&all[1].1).unwrap()), RETURN_WITH_SENDER);
    // Without one (no honest bridge sends this).
    assert_eq!(hex(&payload::pack(&all[2].1).unwrap()), LOCK_BEFORE_SENDER);
    assert_eq!(hex(&payload::pack(&all[3].1).unwrap()), RETURN_BEFORE_SENDER);
    for (_, p) in all {
        let bytes = payload::pack(&p).unwrap();
        assert!(bytes.len() <= 255, "{}", bytes.len());
        assert_eq!(payload::unpack(&bytes), Some(p));
    }
    // An alternative this bridge does not know is not read.
    let mut unknown = payload::pack(&ret(None)).unwrap();
    unknown[0] = 2;
    assert_eq!(payload::unpack(&unknown), None);

    // A NOTICE's payload: the voided message's number, and its payload.
    let notice = payload::Voided { seq: 42, payload: payload::pack(&ret(Some(0x1112131415161718))).unwrap() };
    let bytes = payload::pack_voided(&notice);
    println!("a notice: {}", hex(&bytes));
    assert_eq!(hex(&bytes), NOTICE);
    assert_eq!(payload::unpack_voided(&bytes), Some(notice));
    // (A notice cut short is a notice of a payload cut short, which is no message.)
    let cut = payload::unpack_voided(&bytes[..bytes.len() - 1]).unwrap();
    assert_eq!(payload::unpack(&cut.payload), None);
}

/// What the payloads were BEFORE `sender` was added (pinned then): an
/// absent trailing optional adds nothing to them, and the old bytes are
/// read as a message with no sender.
const LOCK_BEFORE_SENDER: &str = "003daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201";
const RETURN_BEFORE_SENDER: &str = "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201";
// The alternative's number, the record's fixed size in one byte, the
// members in order; a sender that is there: its offset, then its number.
const LOCK_WITH_SENDER: &str = "003eaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a08601000000000008070605040302013e1817161514131211";
const RETURN_WITH_SENDER: &str = "0135aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201351817161514131211";
// The two members' fixed part (the number, the payload's offset), then the payload with its length.
const NOTICE: &str = "0c0000002a000000000000000c0000000135aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201351817161514131211";

// ---- random runs ----

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<V: Copy>(&mut self, items: &[V]) -> V {
        items[self.below(items.len())]
    }
}

// ---- the invariant over long random runs of honest chains ----

type Counts = std::collections::BTreeMap<String, u32>;

fn count(counts: &mut Counts, what: impl Into<String>) {
    *counts.entry(what.into()).or_default() += 1;
}

/// A refusal as a counter's name: whose it is, and why.
fn no(refusal: &No) -> String {
    match refusal {
        No::Relay(why) => format!("relay refused: {why:?}"),
        No::Bridge(error) => format!("bridge refused: {}", error.message()),
    }
}

/// WHAT AN HONEST RUN'S BRIDGE MAY REFUSE A MESSAGE FOR: the channel is
/// not the endorsed one (a carrier's choice), no channel is endorsed yet,
/// the receiver (or, for a notice, the sender) is not an account now, the
/// issuer has frozen the vault or the deposit. Never because a vault is
/// short, a token's issuance is used up, or a message is not what an
/// honest bridge sends.
fn honest(refusal: &No) {
    if let No::Bridge(error) = refusal {
        let fine = matches!(error, Error::NoEndorsedChannel | Error::Refused(reason::WRONG_CHANNEL | reason::NO_ACCOUNT | reason::FROZEN));
        assert!(fine, "between honest chains the bridge refused: {}", error.message());
    }
}

/// Five HONEST chains, the last with an id ground to share its first 16
/// bytes with chain 0's; every two with two channels each way. No channel
/// is endorsed at the start; producers endorse channel 0 as the run goes
/// (and try to endorse a second, which relay refuses). THE CLOCK GOES ON:
/// transfers are given 1 to 22 days and expire. Carriers carry any
/// message to any chain on either channel, in any order, again and again;
/// anybody voids, in and out of the window, transfers and notices,
/// received or not; anybody has a notice sent again, and the bridge
/// declare. Accounts come and go; an issuer freezes and unfreezes. Each
/// chain has a token that can be frozen and one that cannot, ALL OF EACH
/// ISSUED: a wrapped token's maximum is what its original has in use.
///
/// Answers (how many transfers, how many of them were lost for good, the
/// amount lost): LOST is what expired and was not voided within its window.
fn random_run(seed: u64, steps: usize, counts: &mut Counts) -> (u32, u32, Amount) {
    const N: usize = 5;
    let mut r = Rng(seed);
    let mut w = World::new(N, |_, _| false);
    let mut twin = chain_id(0);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(4, twin);
    let chain_id = |n: usize| if n == 4 { twin } else { chain_id(n) };
    let mut can_freeze: Vec<Tid> = Vec::new();
    for chain in 0..N {
        w.home_token(chain);
        let token = w.nodes[chain].new_token(HOME_TOKEN_MUST);
        open(&mut w.nodes[chain], token).unwrap();
        w.tokens[chain].push(token);
        can_freeze.push(token);
    }
    w.check();
    // The last user's account comes and goes on every chain.
    let flaky = USERS[3];
    let receivers = [USERS[0], USERS[1], USERS[2], USERS[3], USERS[0], USERS[1], NOBODY];
    let days = [1u16, 1, 2, 2, 3, 5, 22];
    for _ in 0..steps {
        let chain = r.below(N);
        let user = r.pick(&USERS);
        let is_account = w.nodes[chain].l.accounts.contains(&user);
        match r.below(100) {
            // Lock: a home token to a foreign chain.
            0..=19 if is_account => {
                let token = r.pick(&w.tokens[chain]);
                let to = (chain + 1 + r.below(N - 1)) % N;
                let amount = 1 + r.below(900) as u64;
                match w.nodes[chain].deposit_and_send_for(user, token, amount, &chain_id(to), r.pick(&receivers), r.pick(&days)) {
                    Ok(_) => count(counts, "sent: locked"),
                    Err(Error::NoEndorsedChannel) => count(counts, "send refused: no endorsed channel"),
                    Err(Error::VaultTaken) => {
                        assert!(to == 0 || to == 4);
                        count(counts, "send refused: another chain already uses the vault");
                    }
                    Err(Error::Token(tokens_core::Error::Insufficient)) => {}
                    Err(Error::Token(tokens_core::Error::Frozen)) => count(counts, "send refused: the vault or the deposit is frozen"),
                    Err(e) => panic!("lock: {e:?}"),
                }
            }
            // A carrier carries a message, any message, to any chain, on
            // either channel: in any order, again, where it is not for.
            20..=44 => {
                let from = r.below(N);
                if w.nodes[from].outbox.is_empty() {
                    continue;
                }
                let index = r.below(w.nodes[from].outbox.len());
                let msg = w.nodes[from].outbox[index].clone();
                let to = if r.below(10) == 0 { chain } else { w.index_of(&msg.to_chain) };
                if to == from {
                    continue;
                }
                let v = (r.below(4) == 0) as u8;
                let before = w.nodes[to].clone();
                let kind = if msg.from_service == RELAY { "a notice" } else { "a transfer" };
                match w.receive_over(from, index, to, &channel_id(to, from, v)) {
                    Ok(outcome) => {
                        assert_eq!(v, 0, "acted on a channel that is not endorsed");
                        count(counts, format!("{kind} carried: {outcome:?}"));
                    }
                    Err(refusal) => {
                        honest(&refusal);
                        assert!(w.nodes[to].same(&before), "a refused receive changed something");
                        count(counts, format!("{kind} carried: {}", no(&refusal)));
                    }
                }
            }
            // Anybody asks relay to void a message, any message, where it
            // is for: expired or not, received or not, a notice or not.
            45..=54 => {
                let from = r.below(N);
                if w.nodes[from].outbox.is_empty() {
                    continue;
                }
                let index = r.below(w.nodes[from].outbox.len());
                let msg = w.nodes[from].outbox[index].clone();
                let to = w.index_of(&msg.to_chain);
                let before = w.nodes[to].clone();
                match w.nodes[to].void(&msg, &channel_id(to, from, (r.below(8) == 0) as u8)) {
                    Ok(_) => count(counts, "voided"),
                    Err(why) => {
                        assert!(w.nodes[to].same(&before), "a refused void changed something");
                        count(counts, format!("void refused: {why:?}"));
                    }
                }
            }
            // Anybody has relay send a notice again.
            55..=57 => {
                let voids: Vec<(ChainId, u64)> = w.nodes[chain].voids.keys().copied().collect();
                if voids.is_empty() {
                    assert_eq!(w.nodes[chain].notify(&chain_id((chain + 1) % N), 3), Err(RelayNo::NotVoided));
                    continue;
                }
                let (of, seq) = r.pick(&voids);
                w.nodes[chain].notify(&of, seq).unwrap();
                count(counts, "a notice sent again");
            }
            // Anybody has the bridge declare the channel it listens on.
            58..=59 => {
                let of = (chain + 1 + r.below(N - 1)) % N;
                match w.nodes[chain].listen(&chain_id(of)) {
                    Ok(_) => count(counts, "the bridge declared its channel"),
                    Err(Error::NoEndorsedChannel) => {}
                    Err(e) => panic!("listen: {e:?}"),
                }
            }
            // TIME PASSES: up to eight hours.
            60..=63 => {
                w.pass(r.below(8 * 3600) as i64);
                count(counts, "time passed");
            }
            // Take what arrived out of the deposit.
            64..=72 if is_account => {
                let tokens: Vec<Tid> = w.nodes[chain].l.state.tokens.keys().copied().collect();
                let token = r.pick(&tokens);
                if w.nodes[chain].l.at(token, &deposit(BRIDGE, user)) > 0 {
                    match w.nodes[chain].take_out(user, token) {
                        Ok(_) => count(counts, "taken out of a deposit"),
                        Err(Error::Token(tokens_core::Error::Frozen)) => {}
                        Err(e) => panic!("take out: {e:?}"),
                    }
                }
            }
            // Return: a wrapped token home (and, sometimes, tried to a third chain).
            73..=88 if is_account => {
                let wrapped: Vec<Wrapped> = w.nodes[chain].homes.values().copied().collect();
                if wrapped.is_empty() {
                    continue;
                }
                let wt = r.pick(&wrapped);
                // From the balance, or straight out of the deposit it arrived in.
                let node = &mut w.nodes[chain];
                let (own, dep) = (node.l.own(user, wt.local), node.l.at(wt.local, &deposit(BRIDGE, user)));
                if own + dep == 0 {
                    continue;
                }
                let third = (0..N).find(|n| *n != chain && chain_id(*n) != wt.home_chain && node.endorsed_for(&chain_id(*n)).is_some());
                let to_chain = match third {
                    Some(third) if r.below(6) == 0 => chain_id(third),
                    _ => wt.home_chain,
                };
                let (receiver, given) = (r.pick(&receivers), r.pick(&days));
                let done = if dep > 0 && r.below(2) == 0 {
                    let amount = 1 + r.below(dep as usize) as u64;
                    node.tx(|n| send(n, user, wt.local, amount, &to_chain, receiver, given))
                } else if own > 0 {
                    node.deposit_and_send_for(user, wt.local, 1 + r.below(own as usize) as u64, &to_chain, receiver, given)
                } else {
                    continue;
                };
                match done {
                    Ok(_) => {
                        assert_eq!(to_chain, wt.home_chain);
                        count(counts, "sent: a wrapped token home, taken back into the pool");
                    }
                    Err(Error::WrappedGoesHome) => {
                        assert_ne!(to_chain, wt.home_chain);
                        count(counts, "send refused: a wrapped token to a third chain");
                    }
                    Err(e) => panic!("return: {e:?}"),
                }
            }
            // The producers endorse a channel for a chain: channel 0 if
            // none is yet; a second is refused.
            89..=92 => {
                let of = (chain + 1 + r.below(N - 1)) % N;
                let had = w.nodes[chain].endorsed_for(&chain_id(of)).is_some();
                let did = w.nodes[chain].endorse(&channel_id(chain, of, if had { r.below(2) as u8 } else { 0 }));
                assert_eq!(did, !had);
                count(counts, if did { "a channel endorsed" } else { "a second endorsement refused" });
            }
            // An account goes, or is there again.
            93..=95 => {
                if w.nodes[chain].l.accounts.remove(&flaky) {
                    count(counts, "an account removed");
                } else {
                    w.nodes[chain].l.accounts.insert(flaky);
                }
            }
            // The issuer of a token that can be frozen freezes or
            // unfreezes the vault for a chain, or somebody's deposit.
            _ => {
                let token = can_freeze[chain];
                let addr = if r.below(2) == 0 { vault(BRIDGE, &chain_id((chain + 1 + r.below(N - 1)) % N)) } else { deposit(BRIDGE, user) };
                if w.nodes[chain].freeze(token, &addr, r.below(2) == 0).is_ok() {
                    count(counts, "an issuer froze or unfroze a vault or a deposit");
                }
            }
        }
        w.check();
        // #2457: no wrapped token is ever issued past its original's supply.
        for node in &w.nodes {
            for wrapped in node.homes.values() {
                assert!(node.l.state.totals[&wrapped.local].issued <= SUPPLY);
            }
        }
    }

    // THE END: every channel 0 endorsed, every bridge listening, every
    // account back, nothing frozen. Then, as time goes on for a month:
    // everything that can still be received is carried; what expires is
    // voided within its window; every void's notice is sent again and
    // carried home.
    let pairs: Vec<(usize, usize)> = (0..N).flat_map(|a| (0..N).map(move |b| (a, b))).filter(|(a, b)| a != b).collect();
    for &(a, b) in &pairs {
        w.nodes[a].endorse(&channel_id(a, b, 0));
        w.nodes[a].listen(&chain_id(b)).unwrap();
    }
    for chain in 0..N {
        w.nodes[chain].l.accounts.insert(flaky);
        let frozen: Vec<Addr> = w.nodes[chain].l.state.rows.iter().filter(|((token, _), row)| *token == can_freeze[chain] && row.orders & tokens_core::orders::FROZEN != 0).map(|((_, addr), _)| *addr).collect();
        for addr in frozen {
            w.nodes[chain].freeze(can_freeze[chain], &addr, false).unwrap();
        }
    }
    for _half_day in 0..70 {
        for &(from, to) in &pairs {
            let to_id = w.nodes[to].id;
            let from_id = w.nodes[from].id;
            // Transfers of `from` for `to` that relay there has not processed.
            for index in 0..w.nodes[from].outbox.len() {
                let msg = w.nodes[from].outbox[index].clone();
                if msg.to_chain != to_id || msg.from_service != BRIDGE || w.nodes[to].processed.contains_key(&(from_id, msg.seq)) {
                    continue;
                }
                let now = w.nodes[to].now;
                if now < msg.expires {
                    // Still receivable: only an account that never is one refuses it now.
                    match w.receive(from, index, to) {
                        Ok(outcome) => assert_eq!(outcome, Outcome::Applied),
                        Err(refusal) => assert_eq!(refusal, No::Bridge(Error::Refused(reason::NO_ACCOUNT))),
                    }
                } else if now < msg.expires + VOID_WINDOW {
                    w.void(from, index, to).unwrap();
                }
            }
            // Every void made on `to` of a message of `from`, not yet
            // refunded there: its notice again, and carried home.
            let voids: Vec<u64> = w.nodes[to].voids.keys().filter(|(of, _)| *of == from_id).map(|(_, seq)| *seq).collect();
            for seq in voids {
                if w.nodes[from].refunded.contains(&(to_id, seq)) {
                    continue;
                }
                let notice = w.nodes[to].notify(&from_id, seq).unwrap();
                assert_eq!(w.receive(to, notice, from), Ok(Outcome::Refunded));
            }
        }
        w.check();
        w.pass(DAY / 2);
    }
    // EVERY AMOUNT ENDED APPLIED OR REFUNDED, except what expired and was
    // not voided within its window: that stays locked (or in the pool),
    // on its way, for good.
    let (mut transfers, mut lost, mut lost_amount) = (0, 0, 0);
    for node in &w.nodes {
        for msg in node.outbox.iter().filter(|m| m.from_service == BRIDGE) {
            transfers += 1;
            let to = &w.nodes[w.index_of(&msg.to_chain)];
            let applied = to.applied.contains(&(msg.from_chain, msg.seq));
            let refunded = node.refunded.contains(&(msg.to_chain, msg.seq));
            assert!(!(applied && refunded), "applied AND refunded: {msg:?}");
            if applied || refunded {
                count(counts, if applied { "in the end: applied" } else { "in the end: refunded" });
                continue;
            }
            assert!(!to.processed.contains_key(&(msg.from_chain, msg.seq)), "processed, and neither applied nor refunded: {msg:?}");
            assert!(to.now >= msg.expires + VOID_WINDOW, "neither applied nor refunded, and not past its window: {msg:?}");
            count(counts, "in the end: LOST (expired, and not voided within its window)");
            lost += 1;
            lost_amount += match payload::unpack(&msg.payload).unwrap() {
                BridgePayload::Lock(m) => m.amount,
                BridgePayload::Return(m) => m.amount,
            };
        }
    }
    // The invariant, with what is on its way being exactly what was lost.
    let mut on_its_way = 0;
    for home in 0..N {
        for &token in &w.tokens[home] {
            for b in (0..N).filter(|b| *b != home) {
                let (vault, supply, to_b, from_b) = w.quantities(home, token, b);
                assert_eq!(vault, supply + to_b + from_b);
                on_its_way += to_b + from_b;
            }
        }
    }
    assert_eq!(on_its_way, lost_amount);
    (transfers, lost, lost_amount)
}

#[test]
fn the_invariant_holds_over_long_random_runs_of_honest_chains() {
    let mut counts = Counts::new();
    let (mut transfers, mut lost, mut lost_amount) = (0, 0, 0);
    for seed in 1..=12u64 {
        let (t, l, a) = random_run(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1, 2500, &mut counts);
        transfers += t;
        lost += l;
        lost_amount += a;
    }
    for (what, n) in &counts {
        println!("{n:>7}  {what}");
    }
    println!("{transfers} transfers; {lost} of them LOST for good (expired, and not voided within the 7 days after), {lost_amount} in all");
    // Every way a step can go happened often.
    let often = [
        "sent: locked",
        "sent: a wrapped token home, taken back into the pool",
        "a transfer carried: Applied",
        "a transfer carried: Nothing",
        "a transfer carried: relay refused: Expired",
        "a transfer carried: relay refused: NotForThisChain",
        "a transfer carried: bridge refused: its receiver is not an account here",
        "a notice carried: Refunded",
        "voided",
        "void refused: NotExpired",
        "void refused: Processed",
        "void refused: IsANotice",
        "a notice sent again",
        "time passed",
        "send refused: a wrapped token to a third chain",
        "send refused: no endorsed channel",
        "send refused: another chain already uses the vault",
        "taken out of a deposit",
        "a channel endorsed",
        "a second endorsement refused",
        "an account removed",
        "an issuer froze or unfroze a vault or a deposit",
        "in the end: applied",
        "in the end: refunded",
    ];
    for what in often {
        let n = counts.get(what).copied().unwrap_or(0);
        assert!(n >= 100, "{what}: only {n}");
    }
    // What is rarer, but must have happened.
    for what in [
        "a notice carried: Nothing",
        "a notice carried: bridge refused: the token's issuer has frozen it",
        "a notice carried: bridge refused: its receiver is not an account here",
        "a transfer carried: bridge refused: the token's issuer has frozen it",
        "void refused: WindowPassed",
        "void refused: NotDeclared",
        "in the end: LOST (expired, and not voided within its window)",
    ] {
        assert!(counts.get(what).copied().unwrap_or(0) >= 1, "never: {what}");
    }
}
