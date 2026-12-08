//! The bridge's rules over the real token rule, on several chains at
//! once, with relay's INBOX between them: a message is delivered (it
//! waits), and then the bridge RECEIVES it, which never fails: it is
//! applied, sent back, held or dropped. `World::check` is THE INVARIANT
//! (vault for B = wrapped supply on B + on its way to B + on its way from
//! B, for every home token and every foreign chain; a message is on its
//! way until it is applied, sent back or dropped) and is asserted after
//! every step.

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
    lock(home, token, amount, receiver, None)
}

fn return_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    ret(home, token, amount, receiver, None)
}

/// A message a faulty chain's producers forged: proven, and never sent
/// by any honest bridge. (Its number is one no real message of the test
/// has: relay marks a number once on a channel.)
fn forged(from: usize, to: usize, seq: u64, payload: Vec<u8>) -> Msg {
    Msg { from_chain: chain_id(from), to_chain: chain_id(to), seq, from_service: BRIDGE, to_service: BRIDGE, payload }
}

/// Relay delivers `msg` on `channel` of chain `to`, and its bridge receives it.
#[track_caller]
fn put(w: &mut World, to: usize, msg: &Msg, channel: &ChannelId) -> Outcome {
    assert_eq!(w.nodes[to].deliver(msg, channel), Delivery::Delivered);
    w.nodes[to].receive(channel, msg.seq).expect("receive ends without failing")
}

/// The reasons of the node's `Dropped` events, in order; and of its `Held` ones.
fn dropped(node: &Node) -> Vec<u8> {
    node.events.iter().filter_map(|e| if let Event::Dropped { reason, .. } = e { Some(*reason) } else { None }).collect()
}
fn held_events(node: &Node) -> Vec<u8> {
    node.events.iter().filter_map(|e| if let Event::Held { reason, .. } = e { Some(*reason) } else { None }).collect()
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

    // Relay delivers it on B: it waits in the inbox, and is still on its way.
    assert_eq!(w.deliver(A, 0, B), Delivery::Delivered);
    assert_eq!(w.nodes[B].waiting(&channel_id(B, A, 0)), 1);
    assert_eq!(w.wrapped_on(B, A, t), None);
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // The bridge receives it: into bob's deposit, not his balance.
    assert_eq!(w.receive(B, A, 0), Outcome::Applied);
    assert_eq!(w.nodes[B].waiting(&channel_id(B, A, 0)), 0);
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
    assert_eq!(w.carry(B, 0, A), Outcome::Applied);
    assert_eq!(w.quantities(A, t, B), (600, 600, 0, 0));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 400);
    w.check();
    assert_eq!(w.nodes[A].take_out(ALICE, t), Ok(400));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_400);
    w.check();

    // A second Lock gives out the same wrapped token: FROM THE POOL
    // first. Nothing is minted while the pool covers it.
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Applied);
    assert_eq!(w.wrapped_on(B, A, t), Some(wt));
    assert_eq!(w.nodes[B].supply(wt), 650);
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].l.at(wt, &pool(BRIDGE))), (1000, 350));
    w.check();
    // One for more than the pool has: the pool, and the rest minted.
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 2, B), Outcome::Applied);
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].l.at(wt, &pool(BRIDGE)), w.nodes[B].supply(wt)), (1150, 0, 1150));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 550);
    w.check();
}

#[test]
fn a_second_delivery_of_the_same_message_is_skipped_and_a_second_receive_takes_nothing() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    assert_eq!(w.deliver(A, 0, B), Delivery::Delivered);
    // Delivered again while it waits, and after it was taken.
    assert_eq!(w.deliver(A, 0, B), Delivery::Already);
    assert_eq!(w.receive(B, A, 0), Outcome::Applied);
    assert_eq!(w.deliver(A, 0, B), Delivery::Already);
    assert_eq!(w.receive(B, A, 0), Outcome::Nothing);
    // Nor does a receive of what relay never had do anything: nobody
    // makes the bridge act but relay's inbox.
    assert_eq!(w.receive(B, A, 7), Outcome::Nothing);
    assert_eq!(w.nodes[B].receive(&[9; 32], 0), Ok(Outcome::Nothing));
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
    // All delivered; received the last first: it creates the wrapped
    // token, since every Lock says how.
    for index in [1, 2, 0] {
        assert_eq!(w.deliver(A, index, B), Delivery::Delivered);
    }
    for seq in [2, 0, 1] {
        assert_eq!(w.receive(B, A, seq), Outcome::Applied);
        w.check();
    }
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t).unwrap()), 60);
}

#[test]
fn a_message_never_carried_stays_locked_and_one_that_waits_is_on_its_way() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 700, &chain_id(B), BOB).unwrap();
    assert_eq!(w.quantities(A, t, B), (700, 0, 700, 0));
    w.check();
    // ... and can be carried at any later time.
    w.nodes[A].deposit_and_send(ALICE, t, 1, &chain_id(B), BOB).unwrap();
    assert_eq!(w.deliver(A, 0, B), Delivery::Delivered);
    // Delivered and not received: nobody called `receive`. Still on its way.
    assert_eq!(w.quantities(A, t, B), (701, 0, 701, 0));
    w.check();
    assert_eq!(w.receive(B, A, 0), Outcome::Applied);
    assert_eq!(w.quantities(A, t, B), (701, 700, 1, 0));
    w.check();
}

// ---- the rules table, a test a row ----

#[test]
fn rule_a_message_is_acted_on_only_from_relays_inbox_and_only_from_bridge() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let channel = channel_id(B, A, 0);
    // A message some other service of chain A sent, really proven: it is
    // taken, and DROPPED. Nothing is minted.
    let mut msg = forged(A, B, 100, lock_bytes(A, t, 5, BOB));
    msg.from_service = ALICE;
    assert_eq!(put(&mut w, B, &msg, &channel), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[B]), [reason::NOT_BRIDGE]);
    assert_eq!(reason::words(reason::NOT_BRIDGE), "it is not from the bridge of the sending chain");
    assert_eq!(w.wrapped_on(B, A, t), None);
    assert_eq!(w.nodes[B].waiting(&channel), 0, "it does not stay in the inbox");
    assert!(w.nodes[B].held.is_empty());
    // It is gone for good: a second receive takes nothing.
    assert_eq!(w.nodes[B].receive(&channel, 100), Ok(Outcome::Nothing));
    w.check();
}

#[test]
fn rule_a_payload_that_is_not_a_bridge_message_is_dropped_and_an_unknown_alternative_is_held() {
    let mut w = all_endorsed(2);
    let channel = channel_id(B, A, 0);
    // Bytes that say they are a Lock or a Return and are not; nothing at
    // all; more than a payload can be.
    for (i, bytes) in [vec![], vec![0], vec![1, 0x34], vec![0, 0x3d, 1, 2, 3], vec![0; 2000], vec![7; 2000]].into_iter().enumerate() {
        assert_eq!(put(&mut w, B, &forged(A, B, 100 + i as u64, bytes), &channel), Outcome::Dropped);
        assert_eq!(dropped(&w.nodes[B]).last(), Some(&reason::MALFORMED));
    }
    assert_eq!(reason::words(reason::MALFORMED), "it is not a bridge message");
    // An alternative this version does not know: kept for one that does.
    for (i, bytes) in [vec![2], vec![7], vec![2, 0, 0, 0, 0], vec![0xff; 40]].into_iter().enumerate() {
        assert_eq!(put(&mut w, B, &forged(A, B, 200 + i as u64, bytes), &channel), Outcome::Held);
        assert_eq!(w.nodes[B].held[&(channel, 200 + i as u64)].reason, reason::UNKNOWN_ALTERNATIVE);
    }
    assert_eq!(w.nodes[B].waiting(&channel), 0);
    // A real message is delivered and applied all the same.
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 5, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Applied);
    w.check();
}

#[test]
fn rule_a_lock_is_accepted_only_from_the_tokens_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    // Chain C's bridge (or its faulty producers) says a token of chain A
    // is on its way to B.
    let msg = forged(C, B, 100, lock_bytes(A, t, 500, BOB));
    assert_eq!(put(&mut w, B, &msg, &channel_id(B, C, 0)), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[B]), [reason::LOCK_NOT_FROM_HOME]);
    assert_eq!(reason::words(reason::LOCK_NOT_FROM_HOME), "a token arrives only from its home chain");
    assert_eq!(w.wrapped_on(B, A, t), None);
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
    // A Return of A's token delivered to C, which is not its home.
    let msg = forged(B, C, 100, return_bytes(A, t, 100, BOB));
    assert_eq!(put(&mut w, C, &msg, &channel_id(C, B, 0)), Outcome::Dropped);
    assert_eq!(reason::words(reason::RETURN_NOT_HOME), "a wrapped token returns only to its home chain, and this is not it");
    // A Return naming a wrapped token of the receiving chain as if it were its own.
    let wt = w.wrapped_on(C, A, t).unwrap();
    let msg = forged(B, C, 101, return_bytes(C, wt, 100, BOB));
    assert_eq!(put(&mut w, C, &msg, &channel_id(C, B, 0)), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[C]), [reason::RETURN_NOT_HOME, reason::NOT_A_HOME_TOKEN]);
    assert_eq!(w.nodes[C].l.at(wt, &deposit(BRIDGE, BOB)), 500, "nothing more arrived");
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
    let (vault_b, vault_c) = (channel_id(A, B, 0), channel_id(A, C, 0));
    let locked = |w: &World| (w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].locked(t, &chain_id(C)));
    assert_eq!(locked(&w), (300, 5000));

    // More than was ever sent to B: HELD, though A holds 5000 more for C.
    assert_eq!(put(&mut w, A, &forged(B, A, 100, return_bytes(A, t, 301, BOB)), &vault_b), Outcome::Held);
    assert_eq!(reason::words(reason::VAULT_SHORT), "the vault for that chain holds too little");
    // A token B was never sent.
    assert_eq!(put(&mut w, A, &forged(B, A, 101, return_bytes(A, u, 1, BOB)), &vault_b), Outcome::Held);
    assert_eq!(held_events(&w.nodes[A]), [reason::VAULT_SHORT, reason::VAULT_SHORT]);
    assert_eq!(locked(&w), (300, 5000));
    w.check();

    // All that was sent to B: that much B's producers can take, and no more.
    assert_eq!(put(&mut w, A, &forged(B, A, 102, return_bytes(A, t, 300, BOB)), &vault_b), Outcome::Applied);
    assert_eq!(put(&mut w, A, &forged(B, A, 103, return_bytes(A, t, 1, BOB)), &vault_b), Outcome::Held);
    // And what is held for B stays held: trying again takes nothing from C's vault.
    for seq in [100, 101, 103] {
        assert_eq!(w.nodes[A].apply(&vault_b, seq), Ok(Outcome::Held));
    }
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 300);
    // Chain C is whole: its side of the invariant still holds.
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C);
    assert_eq!(vault, supply + to_c + from_c);
    // And B cannot have its forgery proven over the channel for C: that is
    // relay's refusal, the channel being of another chain.
    let msg = forged(B, A, 104, return_bytes(A, t, 1, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_c), Delivery::Refused);
}

#[test]
fn rule_arrivals_go_to_a_deposit_which_the_receiver_cannot_refuse() {
    // BR-R4.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    // First arrival: bob has never seen the wrapped token. It still lands in his deposit.
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Applied);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    w.nodes[B].l.push(BOB, &T::Accept { token: wt }).unwrap();
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Reject }).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Applied);
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 150);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();
    // The same on the home chain, for a Return.
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Ask }).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 150, &chain_id(A), ALICE, 1)).unwrap();
    w.nodes[A].l.push(ALICE, &T::SetState { token: t, state: tokens_core::State::Reject }).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Applied);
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

#[test]
fn rule_bridge_sends_only_to_a_chain_with_an_endorsed_channel_and_takes_nothing_until_one_is() {
    // Neither chain's producers have endorsed a channel for the other yet.
    let mut w = World::new(2, |_, _| false);
    let t = w.home_token(A);
    let u = w.home_token(B);

    // No send: what came back could never be accepted.
    let e = w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap_err();
    assert_eq!(text(e), NONE_ENDORSED);
    assert_eq!(w.nodes[A].l.own(ALICE, t), 100_000, "nothing left her balance");
    assert!(w.nodes[A].outbox.is_empty());

    // A's producers endorse their channel for B: A sends. B's have not
    // endorsed theirs for A: the Lock is proven on B, on either channel,
    // waits in the inbox there, and IS NOT TAKEN. It stays locked, on its way.
    assert!(w.nodes[A].endorse(&channel_id(A, B, 0)));
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    for v in [0, 1] {
        assert_eq!(w.carry_over(A, 0, B, &channel_id(B, A, v)), (Delivery::Delivered, Outcome::Nothing));
        assert_eq!(w.nodes[B].waiting(&channel_id(B, A, v)), 1, "the row still waits");
    }
    assert!(w.nodes[B].wrapped.is_empty() && w.nodes[B].events.is_empty() && w.nodes[B].held.is_empty());
    assert_eq!(w.quantities(A, t, B), (100, 0, 100, 0));
    w.check();
    // Nor does B send its own tokens to A.
    assert_eq!(w.nodes[B].deposit_and_send(BOB, u, 5, &chain_id(A), ALICE), Err(Error::NoEndorsedChannel));

    // B's producers endorse: THE SAME ROW is received then. And the row
    // on the other channel of that chain can never be valid any more: it
    // is taken and dropped.
    assert!(w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(w.nodes[B].receive(&channel_id(B, A, 1), 0), Ok(Outcome::Dropped));
    assert_eq!(dropped(&w.nodes[B]), [reason::WRONG_CHANNEL]);
    assert_eq!(reason::words(reason::WRONG_CHANNEL), "it came on a channel that is not the one this chain's producers endorsed for that chain");
    assert!(w.nodes[B].wrapped.is_empty());
    assert_eq!(w.quantities(A, t, B), (100, 0, 100, 0));
    w.check();
    assert_eq!(w.nodes[B].receive(&channel_id(B, A, 0), 0), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (100, 100, 0, 0));
    assert_eq!((w.nodes[B].waiting(&channel_id(B, A, 0)), w.nodes[B].waiting(&channel_id(B, A, 1))), (0, 0));
    w.check();

    // An endorsement is for good: relay refuses a second for the chain.
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 1)));
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(w.nodes[B].endorsed_for(&chain_id(A)), Some(channel_id(B, A, 0)));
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
    // token for herself, proven by them. Relay puts it in the inbox: the
    // proof is good for her channel. WERE IT MINTED, she would send it
    // home, B's honest bridge would send a true Return, and A would pay
    // her out of the vault behind bob's token.
    let mallory = USERS[3];
    let hers = channel_id(B, A, 1);
    let msg = forged(A, B, 50, lock_bytes(A, t, 1000, mallory));
    // The bridge takes it, and DROPS it.
    assert_eq!(put(&mut w, B, &msg, &hers), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[B]), [reason::WRONG_CHANNEL]);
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
    assert_eq!(put(&mut w, A, &msg, &channel_id(A, B, 1)), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[A]), [reason::WRONG_CHANNEL]);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 1000);
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
    // Bob's wrapped token still goes home in full.
    w.nodes[B].tx(|n| send(n, BOB, real, 1000, &chain_id(A), BOB, 1)).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Applied);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 1000);
    w.check();
}

#[test]
fn attack_one_message_delivered_on_two_channels_of_one_chain_id_counts_once() {
    // B holds two channels for chain A's id, both of A's true producers
    // (two registrations made at different times): channel 0, endorsed,
    // and channel 1. Relay marks a delivery per channel, so a real
    // message waits for the bridge once on EACH.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let (first, second) = (channel_id(B, A, 0), channel_id(B, A, 1));
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 30, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry_over(A, 0, B, &first), (Delivery::Delivered, Outcome::Applied));
    // The same real Lock, proven on the second channel: relay has no mark
    // for it there, so it waits there too. The bridge drops it.
    assert!(!w.nodes[B].delivered.contains(&(second, 0)));
    assert_eq!(w.carry_over(A, 0, B, &second), (Delivery::Delivered, Outcome::Dropped));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].supply(wt), 500);
    // In the other order: first on the second channel, then on the endorsed one, once.
    assert_eq!(w.carry_over(A, 1, B, &second), (Delivery::Delivered, Outcome::Dropped));
    assert_eq!(w.carry_over(A, 1, B, &first), (Delivery::Delivered, Outcome::Applied));
    assert_eq!(w.carry_over(A, 1, B, &first), (Delivery::Already, Outcome::Nothing));
    assert_eq!(w.carry_over(A, 1, B, &second), (Delivery::Already, Outcome::Nothing));
    assert_eq!(w.nodes[B].supply(wt), 530);
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    assert_eq!(dropped(&w.nodes[B]), [reason::WRONG_CHANNEL, reason::WRONG_CHANNEL]);
    w.check();

    // The same for a Return at home: released once, on the endorsed
    // channel, never again on another channel of B's chain id.
    w.nodes[B].tx(|n| send(n, BOB, wt, 200, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 0)), (Delivery::Delivered, Outcome::Applied));
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 1)), (Delivery::Delivered, Outcome::Dropped));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 330);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 200);
    w.check();

    // AND THE ENDORSEMENT CANNOT MOVE to the second channel, which would
    // let the first Lock be applied again there: relay refuses.
    assert!(!w.nodes[B].endorse(&second));
    assert_eq!(w.carry_over(A, 0, B, &second), (Delivery::Already, Outcome::Nothing));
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
    // And the twin's producers cannot have a Return paid out of it: dropped.
    let msg = Msg { from_chain: twin, to_chain: chain_id(A), seq: 100, from_service: BRIDGE, to_service: BRIDGE, payload: return_bytes(A, t, 900, BOB) };
    assert_eq!(put(&mut w, A, &msg, &channel_id(A, C, 0)), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[A]), [reason::VAULT_TAKEN]);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 900);
    // B's own Return is paid. A wrapped token is keyed by the whole chain
    // id, so the twin's tokens arriving on A are their own.
    w.carry_all(A, B);
    let u = w.home_token(C);
    let v = w.home_token(B);
    w.nodes[C].deposit_and_send(ALICE, u, 10, &chain_id(A), BOB).unwrap();
    w.nodes[B].deposit_and_send(ALICE, v, 20, &chain_id(A), BOB).unwrap();
    assert_eq!(w.carry_all(C, A), [Outcome::Applied]);
    assert_eq!(w.carry_all(B, A), [Outcome::Applied]);
    assert_ne!(w.wrapped_on(A, C, u), w.wrapped_on(A, B, v));
    w.check();
}

// ---- gofractally/psibase#2457: a wrapped token's issuance is not used up ----

#[test]
fn a_token_goes_there_and_back_far_past_its_maximum() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 90_000, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Applied);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].token(wt).unwrap().max_issued, SUPPLY);
    let mut moved = 90_000;
    for round in 0..40 {
        // Home: taken back into the pool on B, released on A.
        w.nodes[B].tx(|n| send(n, BOB, wt, 90_000, &chain_id(A), ALICE, 1)).unwrap();
        w.check();
        assert_eq!(w.carry(B, round, A), Outcome::Applied);
        w.check();
        // And there again: out of the pool on B. Nothing is minted.
        w.nodes[A].tx(|n| send(n, ALICE, t, 90_000, &chain_id(B), BOB, 1)).unwrap();
        w.check();
        assert_eq!(w.carry(A, round + 1, B), Outcome::Applied);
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

// ---- a receiver that is not an account: sent back ----

#[test]
fn a_lock_to_an_account_that_does_not_exist_is_sent_back_to_its_sender() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), NOBODY).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    // On B: nothing is minted, and no wrapped token is made for it.
    assert_eq!(w.carry(A, 0, B), Outcome::SentBack);
    assert!(w.nodes[B].wrapped.is_empty() && w.nodes[B].homes.is_empty());
    assert!(w.nodes[B].l.state.tokens.is_empty(), "the first Lock of the token created nothing");
    assert!(w.nodes[B].held.is_empty());
    assert_eq!(w.nodes[B].events, [Event::SentBack { channel: channel_id(B, A, 0), seq: 0, to_chain: chain_id(A), answer: 0, amount: 1000, receiver: ALICE }]);
    // The answer: a Return to the sender, which names no sender itself.
    let answer = w.nodes[B].outbox[0].clone();
    assert_eq!(payload::unpack(&answer.payload), Some(BridgePayload::Return(Return { token: TokenRef { home: chain_id(A), token: t }, amount: 1000, receiver: ALICE, sender: None })));
    // The amount is on its way back now: still locked, still counted.
    assert_eq!(w.quantities(A, t, B), (1000, 0, 0, 1000));
    w.check();
    // At home it is released into THE SENDER's deposit.
    assert_eq!(w.carry(B, 0, A), Outcome::Applied);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();

    // The same where the wrapped token exists: nothing more of it is given out.
    w.nodes[A].tx(|n| send(n, ALICE, t, 600, &chain_id(B), BOB, 1)).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Applied);
    let wt = w.wrapped_on(B, A, t).unwrap();
    w.nodes[A].tx(|n| send(n, ALICE, t, 400, &chain_id(B), NOBODY, 1)).unwrap();
    assert_eq!(w.carry(A, 2, B), Outcome::SentBack);
    assert_eq!((issued(&w.nodes[B], wt), w.nodes[B].supply(wt)), (600, 600));
    assert_eq!(w.quantities(A, t, B), (1000, 600, 0, 400));
    w.check();
    assert_eq!(w.carry(B, 1, A), Outcome::Applied);
    assert_eq!(w.quantities(A, t, B), (600, 600, 0, 0));
    w.check();
}

#[test]
fn a_return_to_an_account_that_does_not_exist_is_sent_back_as_a_lock() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob sends 300 home, to nobody.
    w.nodes[B].tx(|n| send(n, BOB, wt, 300, &chain_id(A), NOBODY, 1)).unwrap();
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), w.quantities(A, t, B)), (300, (1000, 700, 0, 300)));
    // At home: nothing is released. A Lock of it goes back to bob.
    assert_eq!(w.carry(B, 0, A), Outcome::SentBack);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 1000);
    assert!(w.nodes[A].held.is_empty());
    let answer = w.nodes[A].outbox[1].clone();
    assert_eq!(
        payload::unpack(&answer.payload),
        Some(BridgePayload::Lock(Lock { token: TokenRef { home: chain_id(A), token: t }, precision: 2, maxIssued: SUPPLY, amount: 300, receiver: BOB, sender: None }))
    );
    assert_eq!(w.quantities(A, t, B), (1000, 700, 300, 0));
    w.check();
    // On B the wrapped token is given out again, FROM THE POOL: nothing is minted.
    assert_eq!(w.carry(A, 1, B), Outcome::Applied);
    assert_eq!((w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)), (0, 1000));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
}

#[test]
fn an_answer_whose_receiver_is_missing_is_held_never_sent_back_again_and_applied_once_the_account_exists() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), NOBODY).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::SentBack);
    // Meanwhile alice's account is gone from A.
    w.nodes[A].l.accounts.remove(&ALICE);
    let channel = channel_id(A, B, 0);
    assert_eq!(w.carry(B, 0, A), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel, 0)].reason, reason::NO_WAY_BACK);
    assert_eq!(reason::words(reason::NO_WAY_BACK), "its receiver is not an account here, and it cannot be sent back");
    assert_eq!(w.nodes[A].outbox.len(), 1, "an answer is never answered");
    assert_eq!(w.nodes[A].waiting(&channel), 0, "it does not stay in relay's inbox");
    // Held, it is still on its way: the amount stays locked.
    assert_eq!(w.quantities(A, t, B), (1000, 0, 0, 1000));
    w.check();
    // Trying again changes nothing, and says nothing new.
    assert_eq!(w.nodes[A].apply(&channel, 0), Ok(Outcome::Held));
    assert_eq!(held_events(&w.nodes[A]), [reason::NO_WAY_BACK]);
    assert_eq!(w.nodes[A].outbox.len(), 1);
    // The account exists again: applied, by anyone's `apply`, once.
    w.nodes[A].l.accounts.insert(ALICE);
    assert_eq!(w.nodes[A].apply(&channel, 0), Ok(Outcome::Applied));
    assert!(w.nodes[A].held.is_empty());
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
    assert_eq!(w.nodes[A].apply(&channel, 0), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].receive(&channel, 0), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
}

#[test]
fn a_forged_message_with_a_made_up_sender_is_not_bounced_between_the_chains() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let made_up = 77;
    // B's inbox gets a Lock (forged by A's producers) for nobody, from nobody.
    assert_eq!(put(&mut w, B, &forged(A, B, 100, lock(A, t, 10, NOBODY, Some(made_up))), &channel_id(B, A, 0)), Outcome::SentBack);
    // Its answer, at A: the receiver (the made-up sender) is not an
    // account, and an answer names nobody to go back to. HELD: it ends here.
    assert_eq!(w.carry(B, 0, A), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel_id(A, B, 0), 0)].reason, reason::NO_WAY_BACK);
    assert_eq!(w.nodes[A].outbox.len(), 1, "nothing goes back to B");
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 1000);
    // A sender of 0 is no sender; so is none at all.
    for (seq, sender) in [(101, Some(0)), (102, None)] {
        assert_eq!(put(&mut w, B, &forged(A, B, seq, lock(A, t, 10, NOBODY, sender)), &channel_id(B, A, 0)), Outcome::Held);
        assert_eq!(w.nodes[B].held[&(channel_id(B, A, 0), seq)].reason, reason::NO_WAY_BACK);
    }
    assert_eq!(w.nodes[B].outbox.len(), 1);
    // The same for a Return at home.
    assert_eq!(put(&mut w, A, &forged(B, A, 100, ret(A, t, 10, NOBODY, Some(made_up))), &channel_id(A, B, 0)), Outcome::SentBack);
    assert_eq!(w.carry(A, 1, B), Outcome::Held);
    assert_eq!(w.nodes[B].held[&(channel_id(B, A, 0), 1)].reason, reason::NO_WAY_BACK);
    assert_eq!(w.nodes[B].outbox.len(), 1);
}

// ---- held: it cannot be applied now ----

/// A token of chain A its issuer can still freeze (and can neither take
/// back nor cancel: it can be sent), opened at the bridge.
fn freezable(w: &mut World) -> Tid {
    let token = w.nodes[A].new_token(HOME_TOKEN_MUST);
    open(&mut w.nodes[A], token).unwrap();
    w.tokens[A].push(token);
    token
}

#[test]
fn a_return_for_more_than_the_vault_holds_is_held_and_applied_once_the_vault_covers_it() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 300, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let channel = channel_id(A, B, 0);
    // B's producers say 500 comes home.
    assert_eq!(put(&mut w, A, &forged(B, A, 100, return_bytes(A, t, 500, BOB)), &channel), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel, 100)], Held { payload: return_bytes(A, t, 500, BOB), reason: reason::VAULT_SHORT });
    assert_eq!(w.nodes[A].events.last(), Some(&Event::Held { channel, seq: 100, reason: reason::VAULT_SHORT }));
    assert_eq!((w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].waiting(&channel)), (300, 0));
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Held));
    // Nothing is held under another number, or another channel.
    assert_eq!(w.nodes[A].apply(&channel, 101), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].apply(&channel_id(A, B, 1), 100), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].apply(&[9; 32], 100), Ok(Outcome::Nothing));
    // 200 more is locked for B: the vault covers it. Applied, once.
    w.nodes[A].deposit_and_send(ALICE, t, 200, &chain_id(B), BOB).unwrap();
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Applied));
    assert_eq!((w.nodes[A].locked(t, &chain_id(B)), w.nodes[A].l.at(t, &deposit(BRIDGE, BOB))), (0, 500));
    assert!(w.nodes[A].held.is_empty());
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Nothing));
    assert_eq!(held_events(&w.nodes[A]), [reason::VAULT_SHORT], "said once");
}

#[test]
fn an_alternative_this_version_cannot_read_is_held_and_stays_held() {
    let mut w = all_endorsed(2);
    let channel = channel_id(B, A, 0);
    let mut bytes = lock_bytes(A, 1, 5, BOB);
    bytes[0] = 2;
    assert_eq!(put(&mut w, B, &forged(A, B, 100, bytes.clone()), &channel), Outcome::Held);
    for _ in 0..3 {
        assert_eq!(w.nodes[B].apply(&channel, 100), Ok(Outcome::Held));
    }
    assert_eq!(w.nodes[B].held[&(channel, 100)], Held { payload: bytes, reason: reason::UNKNOWN_ALTERNATIVE });
    assert_eq!(held_events(&w.nodes[B]), [reason::UNKNOWN_ALTERNATIVE]);
    assert_eq!(reason::words(reason::UNKNOWN_ALTERNATIVE), "this version of the bridge cannot read it");
    w.check();
}

#[test]
fn a_frozen_vault_or_deposit_holds_a_return_until_it_is_unfrozen() {
    let mut w = all_endorsed(2);
    let t = freezable(&mut w);
    w.nodes[A].deposit_and_send(ALICE, t, 300, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    let channel = channel_id(A, B, 0);
    let the_vault = vault(BRIDGE, &chain_id(B));

    // THE VAULT is frozen by the token's issuer.
    w.nodes[A].freeze(t, &the_vault, true).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 100, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel, 0)].reason, reason::FROZEN);
    assert_eq!(reason::words(reason::FROZEN), "the token's issuer has frozen it");
    assert_eq!(w.quantities(A, t, B), (300, 200, 0, 100));
    w.check();
    assert_eq!(w.nodes[A].apply(&channel, 0), Ok(Outcome::Held));
    w.nodes[A].freeze(t, &the_vault, false).unwrap();
    assert_eq!(w.nodes[A].apply(&channel, 0), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (200, 200, 0, 0));
    w.check();

    // THE RECEIVER'S DEPOSIT is frozen (it holds what just arrived).
    let hers = deposit(BRIDGE, ALICE);
    w.nodes[A].freeze(t, &hers, true).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 50, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry(B, 1, A), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel, 1)].reason, reason::FROZEN);
    // Another receiver's is not held up by it.
    w.nodes[B].tx(|n| send(n, BOB, wt, 20, &chain_id(A), BOB, 1)).unwrap();
    assert_eq!(w.carry(B, 2, A), Outcome::Applied);
    w.check();
    w.nodes[A].freeze(t, &hers, false).unwrap();
    assert_eq!(w.nodes[A].apply(&channel, 1), Ok(Outcome::Applied));
    assert_eq!(w.nodes[A].l.at(t, &hers), 150);
    assert_eq!(w.quantities(A, t, B), (130, 130, 0, 0));
    assert_eq!(held_events(&w.nodes[A]), [reason::FROZEN, reason::FROZEN], "one for each message, once");
    w.check();
}

#[test]
fn a_held_messages_reason_changes_when_the_reason_does_and_is_said_once_each_time() {
    let mut w = all_endorsed(2);
    let t = freezable(&mut w);
    w.nodes[A].deposit_and_send(ALICE, t, 300, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let channel = channel_id(A, B, 0);
    assert_eq!(put(&mut w, A, &forged(B, A, 100, return_bytes(A, t, 500, BOB)), &channel), Outcome::Held);
    assert_eq!(w.nodes[A].held[&(channel, 100)].reason, reason::VAULT_SHORT);
    // The vault comes to cover it, and is frozen: held for that now.
    w.nodes[A].deposit_and_send(ALICE, t, 200, &chain_id(B), BOB).unwrap();
    w.nodes[A].freeze(t, &vault(BRIDGE, &chain_id(B)), true).unwrap();
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Held));
    assert_eq!(w.nodes[A].held[&(channel, 100)].reason, reason::FROZEN);
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Held));
    // Its receiver's account goes: an answer cannot be sent (it names no sender).
    w.nodes[A].l.accounts.remove(&BOB);
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Held));
    assert_eq!(w.nodes[A].held[&(channel, 100)].reason, reason::NO_WAY_BACK);
    assert_eq!(held_events(&w.nodes[A]), [reason::VAULT_SHORT, reason::FROZEN, reason::NO_WAY_BACK]);
    // Everything is put right: applied.
    w.nodes[A].l.accounts.insert(BOB);
    w.nodes[A].freeze(t, &vault(BRIDGE, &chain_id(B)), false).unwrap();
    assert_eq!(w.nodes[A].apply(&channel, 100), Ok(Outcome::Applied));
    assert!(w.nodes[A].held.is_empty());
    assert_eq!(held_events(&w.nodes[A]).len(), 3);
}

// ---- dropped: one case for each reason ----

#[test]
fn every_reason_for_dropping_with_its_number() {
    // A is the home of `t`; B has its wrapped form; C's id shares its
    // vault's 16 bytes with B's.
    let mut w = all_endorsed(3);
    let mut twin = chain_id(B);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(C, twin);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    let (on_b, on_a) = (channel_id(B, A, 0), channel_id(A, B, 0));
    let lock_with = |change: &dyn Fn(&mut Lock)| {
        let mut lock = Lock { token: TokenRef { home: chain_id(A), token: t }, precision: 2, maxIssued: SUPPLY, amount: 5, receiver: BOB, sender: Some(ALICE) };
        change(&mut lock);
        payload::pack(&BridgePayload::Lock(lock)).unwrap()
    };
    let mut not_bridge = forged(A, B, 101, lock_bytes(A, t, 5, BOB));
    not_bridge.from_service = ISSUER;
    let from_twin = Msg { from_chain: twin, to_chain: chain_id(A), seq: 111, from_service: BRIDGE, to_service: BRIDGE, payload: return_bytes(A, t, 5, BOB) };
    // (chain, message, channel, the reason)
    let cases: Vec<(usize, Msg, ChannelId, u8)> = vec![
        (B, not_bridge, on_b, reason::NOT_BRIDGE),
        (B, forged(A, B, 102, lock_bytes(A, t, 5, BOB)), channel_id(B, A, 1), reason::WRONG_CHANNEL),
        (B, forged(A, B, 103, vec![0, 1, 2, 3]), on_b, reason::MALFORMED),
        (B, forged(A, B, 104, lock_with(&|l| l.amount = 0)), on_b, reason::ZERO_AMOUNT),
        (B, forged(A, B, 105, lock_with(&|l| l.receiver = 0)), on_b, reason::NO_RECEIVER),
        (B, forged(A, B, 106, lock_with(&|l| l.token.home = chain_id(B))), on_b, reason::LOCK_NOT_FROM_HOME),
        (A, forged(B, A, 107, return_bytes(B, t, 5, BOB)), on_a, reason::RETURN_NOT_HOME),
        (A, forged(B, A, 108, return_bytes(A, 999, 5, BOB)), on_a, reason::NOT_A_HOME_TOKEN),
        (B, forged(A, B, 109, lock_with(&|l| l.precision = tokens_core::MAX_PRECISION + 1)), on_b, reason::BAD_PRECISION),
        (B, forged(A, B, 110, lock_with(&|l| l.amount = SUPPLY)), on_b, reason::PAST_MAXIMUM),
        (A, from_twin, channel_id(A, C, 0), reason::VAULT_TAKEN),
    ];
    assert_eq!(cases.iter().map(|c| c.3).collect::<Vec<_>>(), (1..=11).collect::<Vec<u8>>(), "every reason below HELD_FIRST");
    assert_eq!(reason::HELD_FIRST, 32);
    let before = (w.nodes[A].l.state.clone(), w.nodes[B].l.state.clone());
    for (on, msg, channel, why) in cases {
        assert_eq!(put(&mut w, on, &msg, &channel), Outcome::Dropped, "{}", reason::words(why));
        assert_eq!(w.nodes[on].events.last(), Some(&Event::Dropped { channel, seq: msg.seq, reason: why }));
        assert_ne!(reason::words(why), "unknown");
        // Gone: not in the inbox, not held, and never taken again.
        assert_eq!(w.nodes[on].waiting(&channel), 0);
        assert!(w.nodes[on].held.is_empty());
        assert_eq!(w.nodes[on].receive(&channel, msg.seq), Ok(Outcome::Nothing));
        assert_eq!(w.nodes[on].apply(&channel, msg.seq), Ok(Outcome::Nothing));
    }
    // Nothing of the token ledgers changed.
    assert!(before == (w.nodes[A].l.state.clone(), w.nodes[B].l.state.clone()));
    assert_eq!(w.nodes[B].supply(wt), 1000);
    w.check();
    // A wrapped token named as if it were this chain's own is no home token either.
    assert_eq!(put(&mut w, B, &forged(A, B, 120, return_bytes(B, wt, 5, BOB)), &on_b), Outcome::Dropped);
    assert_eq!(dropped(&w.nodes[B]).last(), Some(&reason::NOT_A_HOME_TOKEN));
}

// ---- a full inbox ----

#[test]
fn a_full_inbox_is_emptied_by_receive_alone_and_the_next_transfer_goes_through() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let channel = channel_id(B, A, 0);
    w.nodes[B].limit = 6;
    let mallory = USERS[3];
    // DUST: mallory really sends 1 to an account that does not exist, three times.
    for _ in 0..3 {
        w.nodes[A].deposit_and_send(mallory, t, 1, &chain_id(B), NOBODY).unwrap();
    }
    // JUNK: A's producers' doing. Bytes, a Lock for nothing, a Lock from another service.
    let mut other = forged(A, B, 102, lock_bytes(A, t, 5, BOB));
    other.from_service = mallory;
    let junk = [forged(A, B, 100, vec![0xaa; 30]), forged(A, B, 101, lock(A, t, 0, BOB, None)), other];
    for index in 0..3 {
        assert_eq!(w.deliver(A, index, B), Delivery::Delivered);
    }
    for msg in &junk {
        assert_eq!(w.nodes[B].deliver(msg, &channel), Delivery::Delivered);
    }
    assert_eq!(w.nodes[B].waiting(&channel), 6);
    // THE INBOX IS FULL. Alice's real transfer is left out: not marked,
    // nothing kept. It stays locked, on its way.
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    assert_eq!(w.deliver(A, 3, B), Delivery::Full);
    assert_eq!(w.deliver(A, 3, B), Delivery::Full);
    assert!(!w.nodes[B].delivered.contains(&(channel, 3)));
    assert_eq!(w.receive(B, A, 3), Outcome::Nothing);
    assert_eq!(w.quantities(A, t, B), (503, 0, 503, 0));
    w.check();
    // Another channel's inbox is its own: not full.
    assert_eq!(w.deliver_over(A, 3, B, &channel_id(B, A, 1)), Delivery::Delivered);

    // ANYONE EMPTIES IT, with `receive` alone on every waiting row. None fails.
    let waiting: Vec<(ChannelId, u64)> = w.nodes[B].inbox.keys().copied().filter(|key| key.0 == channel).collect();
    let mut outcomes = Vec::new();
    for (channel, seq) in waiting {
        outcomes.push(w.nodes[B].receive(&channel, seq).unwrap());
        w.check();
    }
    // Each dust Lock is sent back, which costs its sender the round trip;
    // the junk is held (bytes of an unknown alternative) or dropped.
    assert_eq!(outcomes, [Outcome::SentBack, Outcome::SentBack, Outcome::SentBack, Outcome::Held, Outcome::Dropped, Outcome::Dropped]);
    assert_eq!(dropped(&w.nodes[B]), [reason::ZERO_AMOUNT, reason::NOT_BRIDGE]);
    assert_eq!(w.nodes[B].waiting(&channel), 0, "no row is left in relay's inbox");
    assert_eq!(w.nodes[B].held.len(), 1, "what is held is in the bridge's own table, which no delivery waits behind");
    assert_eq!(w.nodes[B].outbox.len(), 3);
    assert!(w.nodes[B].wrapped.is_empty(), "the dust made no token");

    // The next real transfer is delivered, and applied.
    assert_eq!(w.deliver(A, 3, B), Delivery::Delivered);
    assert_eq!(w.receive(B, A, 3), Outcome::Applied);
    assert_eq!(w.quantities(A, t, B), (503, 500, 0, 3));
    w.check();
    // And mallory's dust comes home to her deposit, when somebody carries it.
    assert_eq!(w.carry_all(B, A), [Outcome::Applied, Outcome::Applied, Outcome::Applied]);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), 3);
    assert_eq!(w.quantities(A, t, B), (500, 500, 0, 0));
    w.check();
}

// ---- the bytes ----

#[test]
fn the_payloads_bytes() {
    let token = TokenRef { home: [0xaa; 32], token: 7 };
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let lock = |sender| BridgePayload::Lock(Lock { token, precision: 4, maxIssued: 1_000_000, amount: 10_0000, receiver: 0x0102030405060708, sender });
    let ret = |sender| BridgePayload::Return(Return { token, amount: 4_0000, receiver: 0x0102030405060708, sender });
    let all = [("a Lock with its sender", lock(Some(0x1112131415161718))), ("a Return with its sender", ret(Some(0x1112131415161718))), ("an answering Lock", lock(None)), ("an answering Return", ret(None))];
    for (what, p) in &all {
        println!("{what}: {}", hex(&payload::pack(p).unwrap()));
    }
    // WITH a sender: what a person's send carries.
    assert_eq!(hex(&payload::pack(&all[0].1).unwrap()), LOCK_WITH_SENDER);
    assert_eq!(hex(&payload::pack(&all[1].1).unwrap()), RETURN_WITH_SENDER);
    // WITHOUT one: an answer.
    assert_eq!(hex(&payload::pack(&all[2].1).unwrap()), LOCK_ANSWER);
    assert_eq!(hex(&payload::pack(&all[3].1).unwrap()), RETURN_ANSWER);
    for (_, p) in all {
        let bytes = payload::pack(&p).unwrap();
        assert!(bytes.len() <= 255, "{}", bytes.len());
        assert_eq!(payload::unpack(&bytes), Some(p));
    }
    // An alternative this bridge does not know is not read.
    let mut unknown = payload::pack(&ret(None)).unwrap();
    unknown[0] = 2;
    assert_eq!(payload::unpack(&unknown), None);
}

/// What the payloads were BEFORE `sender` was added (pinned then): an
/// absent trailing optional must add nothing to them.
const LOCK_BEFORE_SENDER: &str = "003daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201";
const RETURN_BEFORE_SENDER: &str = "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201";

#[test]
fn a_message_without_a_sender_has_the_bytes_it_had_before_there_was_one() {
    assert_eq!(LOCK_ANSWER, LOCK_BEFORE_SENDER);
    assert_eq!(RETURN_ANSWER, RETURN_BEFORE_SENDER);
    // And the old bytes are read as a message with no sender.
    let unhex = |text: &str| (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
    assert!(matches!(payload::unpack(&unhex(LOCK_BEFORE_SENDER)), Some(BridgePayload::Lock(Lock { sender: None, amount: 10_0000, .. }))));
    assert!(matches!(payload::unpack(&unhex(RETURN_BEFORE_SENDER)), Some(BridgePayload::Return(Return { sender: None, amount: 4_0000, .. }))));
}

// The alternative's number, the record's fixed size in one byte, the
// members in order; a sender that is there: its offset, then its number.
const LOCK_WITH_SENDER: &str = "003eaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a08601000000000008070605040302013e1817161514131211";
const RETURN_WITH_SENDER: &str = "0135aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201351817161514131211";
const LOCK_ANSWER: &str = "003daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201";
const RETURN_ANSWER: &str = "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201";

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

type Counts = std::collections::BTreeMap<String, u32>;

fn count(counts: &mut Counts, what: impl Into<String>) {
    *counts.entry(what.into()).or_default() += 1;
}

/// What a `receive` or an `apply` came to, as a counter's name: with the
/// reason where it was held or dropped.
fn came_to(node: &Node, channel: &ChannelId, seq: u64, outcome: Outcome) -> String {
    match outcome {
        Outcome::Held => format!("held: {}", reason::words(node.held[&(*channel, seq)].reason)),
        Outcome::Dropped => {
            let why = node.events.iter().rev().find_map(|e| match e {
                Event::Dropped { channel: c, seq: s, reason } if c == channel && *s == seq => Some(*reason),
                _ => None,
            });
            format!("dropped: {}", reason::words(why.expect("a drop says why")))
        }
        Outcome::Nothing => "nothing taken".into(),
        Outcome::Applied => "applied".into(),
        Outcome::SentBack => "sent back".into(),
    }
}

// ---- PROPERTY: receive never fails ----

/// A world for forged rows: A's tokens `t` (cannot be frozen) and `f`
/// (can), both locked for B and C in part; a fourth chain whose id shares
/// its vault's 16 bytes with B's; B's token `u` with its wrapped
/// form on A; wrapped forms of `t` and `f` on B with something in B's
/// pool; and `near`, a token of A whose wrapped form on B is at its
/// maximum but for a little.
struct Forgery {
    w: World,
    tokens: Vec<Tid>,
}

fn forgery_world(limit: usize) -> Forgery {
    let mut w = all_endorsed(4);
    // The fourth chain's id shares its vault's 16 bytes with B's. Nothing is sent to it.
    let mut twin = chain_id(B);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(3, twin);
    for node in &mut w.nodes {
        node.limit = limit;
    }
    let t = w.home_token(A);
    let f = freezable(&mut w);
    let near = w.home_token(A);
    let u = w.home_token(B);
    for (token, amount) in [(t, 5000), (f, 3000)] {
        w.nodes[A].deposit_and_send(ALICE, token, amount, &chain_id(B), BOB).unwrap();
        w.nodes[A].deposit_and_send(ALICE, token, amount / 2, &chain_id(C), BOB).unwrap();
    }
    // All but 10 of what `near` can ever be issued is on B.
    for user in USERS {
        let all = w.nodes[A].l.own(user, near) - if user == ALICE { 10 } else { 0 };
        w.nodes[A].deposit_and_send(user, near, all, &chain_id(B), BOB).unwrap();
    }
    w.nodes[B].deposit_and_send(BOB, u, 2000, &chain_id(A), ALICE).unwrap();
    for (from, to) in [(A, B), (A, C), (B, A)] {
        assert!(w.carry_all(from, to).iter().all(|o| *o == Outcome::Applied));
    }
    // Something of each wrapped token is in B's pool: sent home, and carried.
    for token in [t, f] {
        let wt = w.wrapped_on(B, A, token).unwrap();
        w.nodes[B].tx(|n| send(n, BOB, wt, 700, &chain_id(A), ALICE, 1)).unwrap();
    }
    assert!(w.carry_all(B, A).iter().all(|o| *o == Outcome::Applied));
    w.check();
    let mut tokens = vec![t, f, near, u, 0, 999, u32::MAX];
    tokens.extend(w.nodes[B].homes.keys().copied());
    tokens.extend(w.nodes[A].homes.keys().copied());
    Forgery { w, tokens }
}

/// A row for a bridge's inbox, made of anything.
fn forged_row(r: &mut Rng, w: &World, tokens: &[Tid], on: usize) -> (ChannelId, Received) {
    let n = w.nodes.len();
    let from = (on + 1 + r.below(n - 1)) % n;
    let any_chain = |r: &mut Rng| match r.below(8) {
        0 => [r.next() as u8; 32],
        1 => [0; 32],
        _ => w.nodes[r.below(n)].id,
    };
    let channel = match r.below(12) {
        0 => [r.next() as u8; 32],
        1 | 2 => channel_id(on, from, 1),
        _ => channel_id(on, from, 0),
    };
    let from_chain = if r.below(12) == 0 { any_chain(r) } else { w.nodes[from].id };
    let from_service = match r.below(10) {
        0 => r.pick(&USERS),
        1 => 0,
        2 => r.next(),
        _ => BRIDGE,
    };
    let account = |r: &mut Rng| match r.below(12) {
        0 => 0,
        1 => NOBODY,
        2 => BRIDGE,
        3 => ISSUER,
        4 => u64::MAX,
        5 => r.next(),
        _ => r.pick(&USERS),
    };
    let amount = |r: &mut Rng| match r.below(12) {
        0 => 0,
        1 => 1,
        2 => u64::MAX,
        3 => u64::MAX - r.below(1000) as u64,
        4 => SUPPLY,
        5 => SUPPLY + 1,
        6 => r.next(),
        7 => 10 + r.below(3) as u64,
        _ => 1 + r.below(6000) as u64,
    };
    let sender = |r: &mut Rng| match r.below(4) {
        0 => None,
        _ => Some(account(r)),
    };
    let token_ref = |r: &mut Rng| TokenRef { home: if r.below(6) == 0 { any_chain(r) } else if r.below(2) == 0 { w.nodes[from].id } else { w.nodes[on].id }, token: r.pick(tokens) };
    let payload = match r.below(10) {
        // Bytes.
        0 => (0..r.below(80)).map(|_| r.next() as u8).collect(),
        1 => vec![r.below(256) as u8; r.below(3) * 700],
        // A well-formed message, then perhaps damaged.
        kind => {
            let message = if kind % 2 == 0 {
                let precision = if r.below(8) == 0 { r.below(256) as u8 } else { r.below(13) as u8 };
                let max = match r.below(8) {
                    0 => 0,
                    1 => 1,
                    2 => u64::MAX,
                    3 => r.next(),
                    _ => SUPPLY,
                };
                BridgePayload::Lock(Lock { token: token_ref(r), precision, maxIssued: max, amount: amount(r), receiver: account(r), sender: sender(r) })
            } else {
                BridgePayload::Return(Return { token: token_ref(r), amount: amount(r), receiver: account(r), sender: sender(r) })
            };
            let mut bytes = payload::pack(&message).unwrap();
            match r.below(14) {
                // An alternative this version does not know: 2..255.
                0 => bytes[0] = 2 + r.below(254) as u8,
                1 => bytes.truncate(r.below(bytes.len())),
                2 => bytes.extend((0..1 + r.below(9)).map(|_| r.next() as u8)),
                3 => {
                    let at = r.below(bytes.len());
                    bytes[at] ^= 1 << r.below(8);
                }
                _ => {}
            }
            bytes
        }
    };
    (channel, Received { from_chain, from_service, payload })
}

/// Something of the ledgers' state changes, as an issuer, a user or the
/// accounts service might change it.
fn disturb(r: &mut Rng, w: &mut World, tokens: &[Tid]) {
    let on = r.below(w.nodes.len());
    let user = r.pick(&USERS);
    let other = w.nodes[(on + 1 + r.below(w.nodes.len() - 1)) % w.nodes.len()].id;
    let token = r.pick(tokens);
    let node = &mut w.nodes[on];
    match r.below(8) {
        // The issuer freezes or unfreezes a vault or a deposit (refused for a token that cannot be frozen, or where there is no row).
        0 => drop(node.freeze(token, &vault(BRIDGE, &other), r.below(3) != 0)),
        1 => drop(node.freeze(token, &deposit(BRIDGE, user), r.below(3) != 0)),
        2 => drop(node.freeze(token, &pool(BRIDGE), r.below(3) != 0)),
        // An account goes, or is there again.
        3 => drop(node.l.accounts.remove(&user)),
        4 => drop(node.l.accounts.insert(user)),
        // A user who is an account sends something on, or takes it out.
        5 if node.l.accounts.contains(&user) => {
            let has = node.l.at(token, &deposit(BRIDGE, user));
            if has > 0 {
                drop(node.tx(|n| send(n, user, token, 1 + r.below(has as usize) as u64, &other, r.pick(&USERS), 1)));
            }
        }
        6 if node.l.accounts.contains(&user) => drop(node.take_out(user, token)),
        _ => {}
    }
}

#[test]
fn property_receive_and_apply_never_fail_whatever_is_in_the_inbox() {
    let mut counts = Counts::new();
    // Everything `receive` or `apply` answered `Err` for: the case, in full.
    let mut failures: Vec<String> = Vec::new();
    for seed in 1..=40u64 {
        let mut r = Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1);
        let Forgery { mut w, tokens } = forgery_world(usize::MAX);
        let mut seq = 1000;
        for _ in 0..1500 {
            if r.below(4) == 0 {
                disturb(&mut r, &mut w, &tokens);
            }
            let on = r.below(w.nodes.len());
            match r.below(10) {
                // A held row is tried again.
                0 | 1 => {
                    let held: Vec<(ChannelId, u64)> = w.nodes[on].held.keys().copied().collect();
                    if held.is_empty() {
                        continue;
                    }
                    let (channel, at) = r.pick(&held);
                    let before = w.nodes[on].clone();
                    match w.nodes[on].apply(&channel, at) {
                        Ok(outcome) => count(&mut counts, format!("apply: {}", came_to(&w.nodes[on], &channel, at, outcome))),
                        Err(e) => failures.push(format!("seed {seed}: apply({at}) on chain {on} failed with {e:?} ({}); the held row: {:?}", e.message(), before.held[&(channel, at)])),
                    }
                }
                // Messages really sent are carried too.
                2 => {
                    for (from, to) in [(A, B), (B, A), (A, C), (C, A)] {
                        for (index, msg) in w.nodes[from].outbox.clone().iter().enumerate() {
                            let channel = channel_id(to, from, 0);
                            if msg.to_chain != w.nodes[to].id || w.nodes[to].delivered.contains(&(channel, msg.seq)) || r.below(3) != 0 {
                                continue;
                            }
                            w.deliver(from, index, to);
                            match w.nodes[to].receive(&channel, msg.seq) {
                                Ok(outcome) => count(&mut counts, format!("a real message: {}", came_to(&w.nodes[to], &channel, msg.seq, outcome))),
                                Err(e) => failures.push(format!("seed {seed}: receive of the real message {msg:?} on chain {to} failed with {e:?} ({})", e.message())),
                            }
                        }
                    }
                }
                // A forged row, put straight into the inbox (relay checks
                // nothing of it here), and received.
                _ => {
                    seq += 1;
                    let (channel, row) = forged_row(&mut r, &w, &tokens, on);
                    w.nodes[on].inbox.insert((channel, seq), row.clone());
                    match w.nodes[on].receive(&channel, seq) {
                        Ok(outcome) => {
                            count(&mut counts, format!("receive: {}", came_to(&w.nodes[on], &channel, seq, outcome)));
                            // Taken means gone from the inbox; not taken means it still waits.
                            assert_eq!(w.nodes[on].inbox.contains_key(&(channel, seq)), outcome == Outcome::Nothing);
                            assert_eq!(w.nodes[on].held.contains_key(&(channel, seq)), outcome == Outcome::Held);
                            if outcome == Outcome::Nothing {
                                w.nodes[on].inbox.remove(&(channel, seq));
                            }
                        }
                        Err(e) => {
                            let message = payload::unpack(&row.payload);
                            failures.push(format!(
                                "seed {seed}: receive on chain {on} failed with {e:?} ({}); channel {:02x?}.. from chain {:02x?}.. from service {}; the message: {message:?}; its bytes: {:02x?}",
                                e.message(),
                                &channel[..4],
                                &row.from_chain[..2],
                                row.from_service,
                                row.payload
                            ));
                            assert!(w.nodes[on].inbox.contains_key(&(channel, seq)), "a failed receive leaves the row where it was");
                            w.nodes[on].inbox.remove(&(channel, seq));
                        }
                    }
                }
            }
            // The token ledgers' own invariant, whatever was forged.
            for node in &w.nodes {
                for token in node.l.state.tokens.keys() {
                    node.l.check(*token);
                }
            }
        }
    }
    for (what, n) in &counts {
        println!("{n:>7}  {what}");
    }
    failures.sort();
    failures.dedup();
    println!("{} failures of receive or apply", failures.len());
    for failure in &failures {
        println!("FAILED: {failure}");
    }
    // Every way a row can go was reached, each reason included.
    for why in (1..=11).chain(32..=35) {
        let words = reason::words(why);
        assert!(counts.keys().any(|key| key.ends_with(words)), "never reached: {words}");
    }
    for outcome in ["receive: applied", "receive: sent back", "receive: nothing taken", "apply: applied"] {
        assert!(counts.contains_key(outcome), "never reached: {outcome}");
    }
    assert!(failures.is_empty(), "receive or apply failed in {} cases (printed above)", failures.len());
}

// ---- the invariant over long random runs of honest chains ----

/// Five HONEST chains, the last with an id ground to share its first 16
/// bytes with chain 0's; every two with two channels each way. No channel
/// is endorsed at the start; producers endorse channel 0 as the run goes
/// (and try to endorse a second, which relay refuses). Carriers deliver
/// messages on either channel, in any order, again and again, and on
/// chains they are not for; anybody calls `receive` and `apply`, for rows
/// that wait and rows that do not. Inboxes are small, so they fill.
/// Accounts come and go; an issuer freezes and unfreezes. Each chain has
/// a token that can be frozen and one that cannot, ALL OF EACH ISSUED: a
/// wrapped token's maximum is what its original has in use.
fn random_run(seed: u64, steps: usize, counts: &mut Counts) {
    const N: usize = 5;
    const LIMIT: usize = 3;
    let mut r = Rng(seed);
    let mut w = World::new(N, |_, _| false);
    let mut twin = chain_id(0);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(4, twin);
    let chain_id = |n: usize| if n == 4 { twin } else { chain_id(n) };
    // Which tokens of each chain can be frozen.
    let mut can_freeze: Vec<Tid> = Vec::new();
    for chain in 0..N {
        w.nodes[chain].limit = LIMIT;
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
    // WHAT AN HONEST RUN NEVER DOES: drop a message that came on the
    // endorsed channel, or hold one because the vault is short.
    let honest = |w: &World, on: usize, channel: &ChannelId, seq: u64, outcome: Outcome| {
        let node = &w.nodes[on];
        match outcome {
            Outcome::Dropped => {
                let endorsed = node.endorsed_for(&node.channels[channel].0);
                assert_ne!(endorsed, Some(*channel), "an honest message was dropped on the endorsed channel: {}", came_to(node, channel, seq, outcome));
            }
            Outcome::Held => {
                let why = node.held[&(*channel, seq)].reason;
                assert!(matches!(why, reason::FROZEN | reason::NO_WAY_BACK), "an honest message is held: {}", reason::words(why));
            }
            _ => {}
        }
    };
    for _ in 0..steps {
        let chain = r.below(N);
        let user = r.pick(&USERS);
        let is_account = w.nodes[chain].l.accounts.contains(&user);
        match r.below(100) {
            // Lock: a home token to a foreign chain.
            0..=21 if is_account => {
                let token = r.pick(&w.tokens[chain]);
                let to = (chain + 1 + r.below(N - 1)) % N;
                let amount = 1 + r.below(900) as u64;
                match w.nodes[chain].deposit_and_send(user, token, amount, &chain_id(to), r.pick(&receivers)) {
                    Ok(_) => count(counts, "locked"),
                    Err(Error::NoEndorsedChannel) => count(counts, "send with no endorsed channel, refused"),
                    Err(Error::VaultTaken) => {
                        assert!(to == 0 || to == 4);
                        count(counts, "send refused: another chain already uses the vault");
                    }
                    Err(Error::Token(tokens_core::Error::Insufficient)) => {}
                    Err(Error::Token(tokens_core::Error::Frozen)) => count(counts, "send refused: the vault or the deposit is frozen"),
                    Err(e) => panic!("lock: {e:?}"),
                }
            }
            // Relay delivers a message, any message, to any chain, on
            // either channel: in any order, again, where it is not for.
            22..=41 => {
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
                match w.deliver_over(from, index, to, &channel_id(to, from, v)) {
                    Delivery::Delivered => count(counts, "delivered: it waits in the inbox"),
                    Delivery::Already => count(counts, "a second delivery skipped"),
                    Delivery::Refused => count(counts, "refused by relay (not for this chain)"),
                    Delivery::Full => count(counts, "inbox full: left out, not marked"),
                }
            }
            // Anybody calls `receive`: mostly for a row that waits.
            42..=61 => {
                let waiting: Vec<(ChannelId, u64)> = w.nodes[chain].inbox.keys().copied().collect();
                let (channel, seq) = if waiting.is_empty() || r.below(8) == 0 { (channel_id(chain, (chain + 1) % N, r.below(2) as u8), r.below(40) as u64) } else { r.pick(&waiting) };
                let was_waiting = w.nodes[chain].inbox.contains_key(&(channel, seq));
                let outcome = w.nodes[chain].receive(&channel, seq).expect("receive never fails");
                honest(&w, chain, &channel, seq, outcome);
                match (was_waiting, outcome) {
                    (false, _) => {
                        assert_eq!(outcome, Outcome::Nothing);
                        count(counts, "receive of nothing: nothing");
                    }
                    (true, Outcome::Nothing) => {
                        assert!(w.nodes[chain].endorsed_for(&w.nodes[chain].channels[&channel].0).is_none());
                        assert!(w.nodes[chain].inbox.contains_key(&(channel, seq)));
                        count(counts, "not taken: no channel of that chain is endorsed yet");
                    }
                    (true, _) => count(counts, format!("received: {}", came_to(&w.nodes[chain], &channel, seq, outcome))),
                }
            }
            // Anybody calls `apply` for a held row.
            62..=66 => {
                let held: Vec<(ChannelId, u64)> = w.nodes[chain].held.keys().copied().collect();
                if held.is_empty() {
                    assert_eq!(w.nodes[chain].apply(&channel_id(chain, (chain + 1) % N, 0), r.below(40) as u64), Ok(Outcome::Nothing));
                    continue;
                }
                let (channel, seq) = r.pick(&held);
                let outcome = w.nodes[chain].apply(&channel, seq).expect("apply never fails");
                honest(&w, chain, &channel, seq, outcome);
                count(counts, format!("a held message tried again: {}", came_to(&w.nodes[chain], &channel, seq, outcome)));
            }
            // Take what arrived out of the deposit.
            67..=73 if is_account => {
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
            74..=89 if is_account => {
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
                let receiver = r.pick(&receivers);
                let done = if dep > 0 && r.below(2) == 0 {
                    let amount = 1 + r.below(dep as usize) as u64;
                    node.tx(|n| send(n, user, wt.local, amount, &to_chain, receiver, 1))
                } else if own > 0 {
                    node.deposit_and_send(user, wt.local, 1 + r.below(own as usize) as u64, &to_chain, receiver)
                } else {
                    continue;
                };
                match done {
                    Ok(_) => {
                        assert_eq!(to_chain, wt.home_chain);
                        count(counts, "a wrapped token sent home: taken back into the pool");
                    }
                    Err(Error::WrappedGoesHome) => {
                        assert_ne!(to_chain, wt.home_chain);
                        count(counts, "wrapped to a third chain, refused");
                    }
                    Err(e) => panic!("return: {e:?}"),
                }
            }
            // The producers endorse a channel for a chain: channel 0 if
            // none is yet; a second is refused.
            90..=93 => {
                let of = (chain + 1 + r.below(N - 1)) % N;
                let had = w.nodes[chain].endorsed_for(&chain_id(of)).is_some();
                let did = w.nodes[chain].endorse(&channel_id(chain, of, if had { r.below(2) as u8 } else { 0 }));
                assert_eq!(did, !had);
                count(counts, if did { "a channel endorsed" } else { "a second endorsement refused" });
            }
            // An account goes, or is there again.
            94..=96 => {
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
    // THE END: every channel 0 endorsed, every account back, nothing
    // frozen. Then everything is carried, received and applied, the
    // answers too, until nothing moves: NOTHING IS LEFT ON ITS WAY.
    for (a, b) in (0..N).flat_map(|a| (0..N).map(move |b| (a, b))).filter(|(a, b)| a != b) {
        w.nodes[a].endorse(&channel_id(a, b, 0));
    }
    for chain in 0..N {
        w.nodes[chain].l.accounts.insert(flaky);
        let frozen: Vec<Addr> = w.nodes[chain].l.state.rows.iter().filter(|((token, _), row)| *token == can_freeze[chain] && row.orders & tokens_core::orders::FROZEN != 0).map(|((_, addr), _)| *addr).collect();
        for addr in frozen {
            w.nodes[chain].freeze(can_freeze[chain], &addr, false).unwrap();
        }
    }
    for round in 0.. {
        assert!(round < 200, "the run does not come to rest");
        let mut moved = false;
        for chain in 0..N {
            for (channel, seq) in w.nodes[chain].inbox.keys().copied().collect::<Vec<_>>() {
                let outcome = w.nodes[chain].receive(&channel, seq).expect("receive never fails");
                honest(&w, chain, &channel, seq, outcome);
                assert_ne!(outcome, Outcome::Nothing);
                moved = true;
            }
            for (channel, seq) in w.nodes[chain].held.keys().copied().collect::<Vec<_>>() {
                assert!(matches!(w.nodes[chain].apply(&channel, seq), Ok(Outcome::Applied | Outcome::SentBack)));
                moved = true;
            }
        }
        for (from, to) in (0..N).flat_map(|a| (0..N).map(move |b| (a, b))).filter(|(a, b)| a != b) {
            let id = w.nodes[to].id;
            for index in 0..w.nodes[from].outbox.len() {
                if w.nodes[from].outbox[index].to_chain == id {
                    moved |= w.deliver(from, index, to) == Delivery::Delivered;
                }
            }
        }
        w.check();
        if !moved {
            break;
        }
    }
    for node in &w.nodes {
        assert!(node.held.is_empty() && node.inbox.is_empty());
        for msg in &node.outbox {
            assert!(matches!(w.fate(msg), Some(Outcome::Applied | Outcome::SentBack)), "{msg:?}: {:?}", w.fate(msg));
        }
    }
    for home in 0..N {
        for &token in &w.tokens[home] {
            for b in (0..N).filter(|b| *b != home) {
                let (vault, supply, to_b, from_b) = w.quantities(home, token, b);
                assert_eq!((to_b, from_b), (0, 0));
                assert_eq!(vault, supply);
            }
        }
    }
}

#[test]
fn the_invariant_holds_over_long_random_runs_of_honest_chains() {
    let mut counts = Counts::new();
    for seed in 1..=12u64 {
        random_run(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1, 2500, &mut counts);
    }
    for (what, n) in &counts {
        println!("{n:>7}  {what}");
    }
    // Every way a step can go happened often.
    let often = [
        "locked",
        "a wrapped token sent home: taken back into the pool",
        "delivered: it waits in the inbox",
        "a second delivery skipped",
        "refused by relay (not for this chain)",
        "inbox full: left out, not marked",
        "not taken: no channel of that chain is endorsed yet",
        "received: applied",
        "received: sent back",
        "received: dropped: it came on a channel that is not the one this chain's producers endorsed for that chain",
        "wrapped to a third chain, refused",
        "send with no endorsed channel, refused",
        "send refused: another chain already uses the vault",
        "taken out of a deposit",
        "a channel endorsed",
        "a second endorsement refused",
        "an account removed",
        "an issuer froze or unfroze a vault or a deposit",
    ];
    for what in often {
        let n = counts.get(what).copied().unwrap_or(0);
        assert!(n >= 100, "{what}: only {n}");
    }
    // What is rarer, but must have happened.
    for what in ["received: held: the token's issuer has frozen it", "a held message tried again: applied"] {
        assert!(counts.get(what).copied().unwrap_or(0) >= 1, "never: {what}");
    }
    // AN HONEST RUN NEVER DROPS what came on an endorsed channel (checked
    // at every receive above) and never holds for a short vault.
    assert!(!counts.keys().any(|key| key.contains(reason::words(reason::VAULT_SHORT))));
    for (key, _) in counts.iter().filter(|(key, _)| key.contains("dropped")) {
        assert!(key.ends_with(reason::words(reason::WRONG_CHANNEL)), "{key}");
    }
}
