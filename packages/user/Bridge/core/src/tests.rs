//! The bridge's rules over the real token rule, on several chains at
//! once. `World::check` is THE INVARIANT (vault for B = wrapped supply on
//! B + on its way to B + on its way from B, for every home token and
//! every foreign chain) and is asserted after every step.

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

fn lock_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    payload::pack(&BridgePayload::Lock(Lock { token: TokenRef { home: chain_id(home), token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver })).unwrap()
}

fn return_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: chain_id(home), token }, amount, receiver })).unwrap()
}

/// A message a faulty chain's producers forged: proven, and never sent
/// by any honest bridge.
fn forged(from: usize, to: usize, seq: u64, payload: Vec<u8>) -> Msg {
    Msg { from_chain: chain_id(from), to_chain: chain_id(to), seq, from_service: BRIDGE, to_service: BRIDGE, payload }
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

    // Mint on B, into bob's deposit: not his balance.
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();

    // The wrapped token has the original's precision and room, and the
    // bridge, its issuer, can never take, freeze or cancel.
    let info = w.nodes[B].token(wt).unwrap();
    assert_eq!((info.precision, info.max_issued, info.flags), (2, 1_000_000_000, WRAPPED_FLAGS));
    assert_eq!(w.nodes[B].home(wt), Some(Wrapped { home_chain: chain_id(A), home_token: t, local: wt }));

    // Bob takes it into his balance.
    assert_eq!(w.nodes[B].take_out(BOB, wt), Ok(1000));
    assert_eq!(w.nodes[B].l.own(BOB, wt), 1000);
    w.check();

    // Back: burn 400 on B, release on A into alice's deposit.
    w.nodes[B].deposit_and_send(BOB, wt, 400, &chain_id(A), ALICE).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 600, 0, 400));
    w.check();
    assert_eq!(w.carry(B, 0, A), Outcome::Delivered);
    assert_eq!(w.quantities(A, t, B), (600, 600, 0, 0));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 400);
    w.check();
    assert_eq!(w.nodes[A].take_out(ALICE, t), Ok(400));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_400);
    w.check();

    // A second Lock mints the same wrapped token.
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Delivered);
    assert_eq!(w.wrapped_on(B, A, t), Some(wt));
    assert_eq!(w.nodes[B].supply(wt), 650);
    w.check();
}

#[test]
fn a_second_delivery_of_the_same_message_is_skipped() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    assert_eq!(w.carry(A, 0, B), Outcome::Skipped);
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
        assert_eq!(w.carry(A, index, B), Outcome::Delivered);
        w.check();
    }
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t).unwrap()), 60);
}

#[test]
fn a_message_never_carried_stays_locked() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 700, &chain_id(B), BOB).unwrap();
    assert_eq!(w.quantities(A, t, B), (700, 0, 700, 0));
    w.check();
    // ... and can be carried at any later time.
    w.nodes[A].deposit_and_send(ALICE, t, 1, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    w.check();
}

// ---- the rules table, a test a row ----

#[test]
fn rule_a_message_is_accepted_only_from_relay_and_only_from_bridge() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let bytes = lock_bytes(A, t, 5, BOB);
    let b = &mut w.nodes[B];
    let channel = channel_id(B, A, 0);
    // Anybody else calling `onMessage`, with the endorsed channel's id.
    for caller in [ALICE, ISSUER, BRIDGE] {
        let e = on_message(b, caller, &channel, &chain_id(A), BRIDGE, &bytes).unwrap_err();
        assert_eq!(text(e), "only relay delivers a message to bridge");
    }
    // The relay, with a message some other service of chain A sent.
    let e = on_message(b, RELAY, &channel, &chain_id(A), ALICE, &bytes).unwrap_err();
    assert_eq!(text(e), "a message is accepted only from the bridge of the sending chain");
    // The same through the relay: the delivery fails and nothing is minted.
    let mut msg = forged(A, B, 0, bytes);
    msg.from_service = ALICE;
    assert_eq!(w.nodes[B].deliver(&msg, &channel_id(B, A, 0)), Outcome::Failed(Error::OnlyBridge));
    assert_eq!(w.wrapped_on(B, A, t), None);
    w.check();
}

#[test]
fn rule_a_payload_that_is_not_a_bridge_message_fails_the_delivery() {
    let mut w = all_endorsed(2);
    for bytes in [vec![], vec![7], vec![2, 0, 0, 0, 0], vec![0xff; 40], vec![0; 2000]] {
        let msg = forged(A, B, 0, bytes);
        let out = w.nodes[B].deliver(&msg, &channel_id(B, A, 0));
        assert_eq!(out, Outcome::Failed(Error::BadPayload));
    }
    assert_eq!(text(Error::BadPayload), "this is not a bridge message");
    // Not marked: a real message with that number is still deliverable.
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 5, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    w.check();
}

#[test]
fn rule_a_lock_is_accepted_only_from_the_tokens_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    // Chain C's bridge (or its faulty producers) says a token of chain A
    // is on its way to B.
    let msg = forged(C, B, 0, lock_bytes(A, t, 500, BOB));
    assert_eq!(w.nodes[B].deliver(&msg, &channel_id(B, C, 0)), Outcome::Failed(Error::LockNotFromHome));
    assert_eq!(text(Error::LockNotFromHome), "a token arrives only from its home chain");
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
    let msg = forged(B, C, 0, return_bytes(A, t, 100, BOB));
    assert_eq!(w.nodes[C].deliver(&msg, &channel_id(C, B, 0)), Outcome::Failed(Error::ReturnNotHome));
    assert_eq!(text(Error::ReturnNotHome), "a wrapped token returns only to its home chain, and this is not it");
    // A Return naming a wrapped token of the receiving chain as if it were its own.
    let wt = w.wrapped_on(C, A, t).unwrap();
    let msg = forged(B, C, 0, return_bytes(C, wt, 100, BOB));
    assert_eq!(w.nodes[C].deliver(&msg, &channel_id(C, B, 0)), Outcome::Failed(Error::NotAHomeToken));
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

    // More than was ever sent to B: fails, though A holds 5000 more for C.
    let msg = forged(B, A, 0, return_bytes(A, t, 301, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_b), Outcome::Failed(Error::VaultShort));
    assert_eq!(text(Error::VaultShort), "the vault for that chain holds too little");
    // A token B was never sent.
    let msg = forged(B, A, 0, return_bytes(A, u, 1, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_b), Outcome::Failed(Error::VaultShort));
    assert_eq!(locked(&w), (300, 5000));
    w.check();

    // All that was sent to B: that much B's producers can take, and no more.
    let msg = forged(B, A, 0, return_bytes(A, t, 300, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_b), Outcome::Delivered);
    let msg = forged(B, A, 1, return_bytes(A, t, 1, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_b), Outcome::Failed(Error::VaultShort));
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 300);
    // Chain C is whole: its side of the invariant still holds.
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C);
    assert_eq!(vault, supply + to_c + from_c);
    // And B cannot have its forgery proven over the channel for C: that is
    // the relay's refusal, the channel being of another chain.
    let msg = forged(B, A, 2, return_bytes(A, t, 1, BOB));
    assert_eq!(w.nodes[A].deliver(&msg, &vault_c), Outcome::Refused);
}

#[test]
fn rule_arrivals_go_to_a_deposit_which_the_receiver_cannot_refuse() {
    // BR-R4.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    // First arrival: bob has never seen the wrapped token. It still lands in his deposit.
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    w.nodes[B].l.push(BOB, &T::Accept { token: wt }).unwrap();
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Reject }).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Delivered);
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 150);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();
    // The same on the home chain, for a Return.
    w.nodes[B].l.push(BOB, &T::SetState { token: wt, state: tokens_core::State::Ask }).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 150, &chain_id(A), ALICE, 1)).unwrap();
    w.nodes[A].l.push(ALICE, &T::SetState { token: t, state: tokens_core::State::Reject }).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Delivered);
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

const NOT_ENDORSED: &str = "bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from";
const NONE_ENDORSED: &str = "this chain's producers have endorsed no channel to that chain, and bridge uses no other";

#[test]
fn rule_bridge_sends_only_to_a_chain_with_an_endorsed_channel_and_accepts_only_on_it() {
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
    // and not acted on. It stays locked, on its way.
    assert!(w.nodes[A].endorse(&channel_id(A, B, 0)));
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    for v in [0, 1] {
        assert_eq!(w.carry_over(A, 0, B, &channel_id(B, A, v)), Outcome::Failed(Error::NotEndorsed));
    }
    assert_eq!(text(Error::NotEndorsed), NOT_ENDORSED);
    assert!(w.nodes[B].wrapped.is_empty());
    assert_eq!(w.quantities(A, t, B), (100, 0, 100, 0));
    w.check();
    // Nor does B send its own tokens to A.
    assert_eq!(w.nodes[B].deposit_and_send(BOB, u, 5, &chain_id(A), ALICE), Err(Error::NoEndorsedChannel));

    // B's producers endorse: THE SAME PROOF is delivered then, on that
    // channel and no other.
    assert!(w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(w.carry_over(A, 0, B, &channel_id(B, A, 1)), Outcome::Failed(Error::NotEndorsed));
    assert_eq!(w.carry_over(A, 0, B, &channel_id(B, A, 0)), Outcome::Delivered);
    assert_eq!(w.quantities(A, t, B), (100, 100, 0, 0));
    w.check();

    // An endorsement is for good: the relay refuses a second for the chain.
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 1)));
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(w.nodes[B].endorsed_for(&chain_id(A)), Some(channel_id(B, A, 0)));
}

#[test]
fn attack_a_token_cannot_be_forged_over_a_false_channel_and_burned_into_the_vault() {
    // The two chains endorse channel 0 for each other. 1000 of A's token
    // is locked for B, and bob holds the wrapped token.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let real = w.wrapped_on(B, A, t).unwrap();

    // MALLORY registers a channel of her own on B for chain A's id, with
    // producers that are hers (channel 1 here), and forges a Lock of A's
    // token for herself, proven by them. The relay delivers it: the proof
    // is good for her channel. WERE IT MINTED, she would burn it, B's
    // honest bridge would send a true Return, and A would pay her out of
    // the vault behind bob's token.
    let mallory = USERS[3];
    let hers = channel_id(B, A, 1);
    let msg = forged(A, B, 50, lock_bytes(A, t, 1000, mallory));
    assert_eq!(w.nodes[B].deliver(&msg, &hers), Outcome::Failed(Error::NotEndorsed));
    // Nothing was minted: no second wrapped token, no more of the first,
    // nothing in her deposit. So there is nothing for her to burn.
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    assert_eq!(w.nodes[B].supply(real), 1000);
    assert_eq!(w.nodes[B].l.at(real, &deposit(BRIDGE, mallory)), 0);
    let e = w.nodes[B].tx(|n| send(n, mallory, real, 1000, &chain_id(A), mallory, 1)).unwrap_err();
    assert_eq!(text(e), "insufficient balance");
    assert!(w.nodes[B].outbox.is_empty(), "no Return left B");
    // The same forgery in the other direction: a Return proven on a false
    // channel for B on A takes nothing from the vault.
    let msg = forged(B, A, 50, return_bytes(A, t, 1000, mallory));
    assert_eq!(w.nodes[A].deliver(&msg, &channel_id(A, B, 1)), Outcome::Failed(Error::NotEndorsed));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 1000);
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
    // Bob's wrapped token still goes home in full.
    w.nodes[B].tx(|n| send(n, BOB, real, 1000, &chain_id(A), BOB, 1)).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Delivered);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 1000);
    w.check();
}

#[test]
fn attack_one_message_delivered_on_two_channels_of_one_chain_id_counts_once() {
    // B holds two channels for chain A's id, both of A's true producers
    // (two registrations made at different times): channel 0, endorsed,
    // and channel 1. The relay marks a delivery per channel, so a real
    // message reaches `onMessage` once on EACH.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let (first, second) = (channel_id(B, A, 0), channel_id(B, A, 1));
    w.nodes[A].deposit_and_send(ALICE, t, 500, &chain_id(B), BOB).unwrap();
    w.nodes[A].deposit_and_send(ALICE, t, 30, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry_over(A, 0, B, &first), Outcome::Delivered);
    // The same real Lock, proven on the second channel: it reaches the
    // bridge (the relay has no mark for it there) and is refused.
    assert!(!w.nodes[B].delivered.contains(&(second, 0)));
    assert_eq!(w.carry_over(A, 0, B, &second), Outcome::Failed(Error::NotEndorsed));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].supply(wt), 500);
    // In the other order: first tried on the second channel, then delivered on the endorsed one, once.
    assert_eq!(w.carry_over(A, 1, B, &second), Outcome::Failed(Error::NotEndorsed));
    assert_eq!(w.carry_over(A, 1, B, &first), Outcome::Delivered);
    assert_eq!(w.carry_over(A, 1, B, &first), Outcome::Skipped);
    assert_eq!(w.carry_over(A, 1, B, &second), Outcome::Failed(Error::NotEndorsed));
    assert_eq!(w.nodes[B].supply(wt), 530);
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    w.check();

    // The same for a Return at home: released once, on the endorsed
    // channel, never again on another channel of B's chain id.
    w.nodes[B].tx(|n| send(n, BOB, wt, 200, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 0)), Outcome::Delivered);
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 1)), Outcome::Failed(Error::NotEndorsed));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 330);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 200);
    w.check();

    // AND THE ENDORSEMENT CANNOT MOVE to the second channel, which would
    // let the first Lock be minted again there: the relay refuses.
    assert!(!w.nodes[B].endorse(&second));
    assert_eq!(w.carry_over(A, 0, B, &second), Outcome::Failed(Error::NotEndorsed));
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
    // And the twin's producers cannot have a Return paid out of it.
    let msg = Msg { from_chain: twin, to_chain: chain_id(A), seq: 0, from_service: BRIDGE, to_service: BRIDGE, payload: return_bytes(A, t, 900, BOB) };
    assert_eq!(w.nodes[A].deliver(&msg, &channel_id(A, C, 0)), Outcome::Failed(Error::VaultTaken));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 900);
    // B's own Return is paid. A wrapped token is keyed by the whole chain
    // id, so the twin's tokens arriving on A are their own.
    w.carry_all(A, B);
    let u = w.home_token(C);
    let v = w.home_token(B);
    w.nodes[C].deposit_and_send(ALICE, u, 10, &chain_id(A), BOB).unwrap();
    w.nodes[B].deposit_and_send(ALICE, v, 20, &chain_id(A), BOB).unwrap();
    assert_eq!(w.carry_all(C, A), [Outcome::Delivered]);
    assert_eq!(w.carry_all(B, A), [Outcome::Delivered]);
    assert_ne!(w.wrapped_on(A, C, u), w.wrapped_on(A, B, v));
    w.check();
}

// ---- the bytes ----

#[test]
fn the_payloads_bytes() {
    let token = TokenRef { home: [0xaa; 32], token: 7 };
    let lock = BridgePayload::Lock(Lock { token, precision: 4, maxIssued: 1_000_000, amount: 10_0000, receiver: 0x0102030405060708 });
    let ret = BridgePayload::Return(Return { token, amount: 4_0000, receiver: 0x0102030405060708 });
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // The alternative's number, the record's fixed size in one byte, then
    // the members in order.
    assert_eq!(
        hex(&payload::pack(&lock).unwrap()),
        "003daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201"
    );
    assert_eq!(
        hex(&payload::pack(&ret).unwrap()),
        "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201"
    );
    for p in [lock, ret] {
        let bytes = payload::pack(&p).unwrap();
        assert!(bytes.len() <= 255, "{}", bytes.len());
        assert_eq!(payload::unpack(&bytes), Some(p));
        // Any cut of it is not a message.
        for cut in 0..bytes.len() {
            assert_eq!(payload::unpack(&bytes[..cut]), None, "cut at {cut}");
        }
    }
    // An alternative this bridge does not know fails the delivery.
    let mut unknown = payload::pack(&ret).unwrap();
    unknown[0] = 2;
    assert_eq!(payload::unpack(&unknown), None);
}

// ---- the invariant over long random runs ----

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

#[derive(Default, Debug)]
struct Seen {
    locked: u32,
    minted: u32,
    burned: u32,
    released: u32,
    skipped: u32,
    refused_by_relay: u32,
    failed_no_account: u32,
    failed_not_endorsed: u32,
    delivered_after_failing: u32,
    wrapped_to_third_chain: u32,
    no_endorsed_channel: u32,
    taken_out: u32,
    forged_refused: u32,
    vault_taken: u32,
    endorsed: u32,
    endorse_refused: u32,
}

impl Seen {
    fn all(&self) -> [(&'static str, u32); 16] {
        [
            ("locked", self.locked),
            ("minted", self.minted),
            ("burned", self.burned),
            ("released", self.released),
            ("a second delivery skipped", self.skipped),
            ("refused by relay (not for this chain)", self.refused_by_relay),
            ("failed: no such account", self.failed_no_account),
            ("failed: not the endorsed channel", self.failed_not_endorsed),
            ("delivered after failing", self.delivered_after_failing),
            ("wrapped to a third chain, refused", self.wrapped_to_third_chain),
            ("send with no endorsed channel, refused", self.no_endorsed_channel),
            ("taken out of a deposit", self.taken_out),
            ("not relay or not bridge, refused", self.forged_refused),
            ("refused: another chain already uses the vault", self.vault_taken),
            ("a channel endorsed", self.endorsed),
            ("a second endorsement refused", self.endorse_refused),
        ]
    }
}

/// Five chains, the last with an id ground to share its first 16 bytes
/// with chain 0's; every two with two channels each way. No channel is
/// endorsed at the start; producers endorse channel 0 as the run goes
/// (and try to endorse a second, which the relay refuses). Carriers
/// prove messages on either channel, in any order, again and again, and
/// on chains they are not for.
fn random_run(seed: u64, steps: usize) -> Seen {
    const N: usize = 5;
    let mut r = Rng(seed);
    let mut w = World::new(N, |_, _| false);
    let mut twin = chain_id(0);
    twin[16..].copy_from_slice(&[0x77; 16]);
    w.rename(4, twin);
    let chain_id = |n: usize| if n == 4 { twin } else { chain_id(n) };
    for chain in 0..N {
        w.home_token(chain);
        w.home_token(chain);
    }
    w.check();
    let mut seen = Seen::default();
    let mut failed_once = std::collections::BTreeSet::new();
    let receivers = [USERS[0], USERS[1], USERS[2], USERS[3], USERS[0], USERS[1], NOBODY];
    for _ in 0..steps {
        let chain = r.below(N);
        let user = r.pick(&USERS);
        match r.below(100) {
            // Lock: a home token to a foreign chain.
            0..=24 => {
                let token = r.pick(&w.tokens[chain]);
                let to = (chain + 1 + r.below(N - 1)) % N;
                let amount = 1 + r.below(900) as u64;
                match w.nodes[chain].deposit_and_send(user, token, amount, &chain_id(to), r.pick(&receivers)) {
                    Ok(_) => seen.locked += 1,
                    Err(Error::NoEndorsedChannel) => seen.no_endorsed_channel += 1,
                    Err(Error::VaultTaken) => {
                        assert!(to == 0 || to == 4);
                        seen.vault_taken += 1;
                    }
                    Err(Error::Token(tokens_core::Error::Insufficient)) => {}
                    Err(e) => panic!("lock: {e:?}"),
                }
            }
            // Carry a message, any message, to any chain, proven on
            // either channel: in any order, again, where it is not for.
            25..=59 => {
                let from = r.below(N);
                if w.nodes[from].outbox.is_empty() {
                    continue;
                }
                let index = r.below(w.nodes[from].outbox.len());
                let msg = w.nodes[from].outbox[index].clone();
                // Mostly where it is for, mostly on channel 0.
                let to = if r.below(10) == 0 { chain } else { w.index_of(&msg.to_chain) };
                if to == from {
                    continue;
                }
                let key = (from, index);
                let v = (r.below(4) == 0) as u8;
                match w.carry_over(from, index, to, &channel_id(to, from, v)) {
                    Outcome::Delivered => {
                        assert_eq!(v, 0, "acted on a channel that is not endorsed");
                        if failed_once.contains(&key) {
                            seen.delivered_after_failing += 1;
                        }
                        match payload::unpack(&msg.payload).unwrap() {
                            BridgePayload::Lock(_) => seen.minted += 1,
                            BridgePayload::Return(_) => seen.released += 1,
                        }
                    }
                    Outcome::Skipped => seen.skipped += 1,
                    Outcome::Refused => seen.refused_by_relay += 1,
                    Outcome::Failed(Error::Token(tokens_core::Error::NoSuchAccount)) => seen.failed_no_account += 1,
                    Outcome::Failed(Error::NotEndorsed) => {
                        failed_once.insert(key);
                        seen.failed_not_endorsed += 1;
                    }
                    Outcome::Failed(e) => panic!("deliver: {e:?}"),
                }
            }
            // Take what arrived out of the deposit.
            60..=69 => {
                let tokens: Vec<Tid> = w.nodes[chain].l.state.tokens.keys().copied().collect();
                let token = r.pick(&tokens);
                if w.nodes[chain].l.at(token, &deposit(BRIDGE, user)) > 0 {
                    w.nodes[chain].take_out(user, token).unwrap();
                    seen.taken_out += 1;
                }
            }
            // Return: a wrapped token home (and, sometimes, tried to a third chain).
            70..=89 => {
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
                        seen.burned += 1;
                    }
                    Err(Error::WrappedGoesHome) => {
                        assert_ne!(to_chain, wt.home_chain);
                        seen.wrapped_to_third_chain += 1;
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
                seen.endorsed += did as u32;
                seen.endorse_refused += !did as u32;
            }
            // Somebody who is not the relay, or a message of another
            // service: never accepted.
            _ => {
                let from = (chain + 1 + r.below(N - 1)) % N;
                let token = r.pick(&w.tokens[from]);
                let bytes = lock_bytes(from, token, 1_000_000, user);
                let node = &mut w.nodes[chain];
                let Some(channel) = node.endorsed_for(&chain_id(from)) else { continue };
                assert_eq!(node.tx(|n| on_message(n, user, &channel, &chain_id(from), BRIDGE, &bytes)), Err(Error::OnlyRelay));
                assert_eq!(node.tx(|n| on_message(n, RELAY, &channel, &chain_id(from), user, &bytes)), Err(Error::OnlyBridge));
                seen.forged_refused += 1;
            }
        }
        w.check();
    }
    // What is still on its way stays locked. Once every channel 0 is
    // endorsed and everything is carried, only what was sent to an
    // account that does not exist is still on its way.
    for (a, b) in (0..N).flat_map(|a| (0..N).map(move |b| (a, b))).filter(|(a, b)| a != b) {
        w.nodes[a].endorse(&channel_id(a, b, 0));
    }
    for (from, to) in (0..N).flat_map(|a| (0..N).map(move |b| (a, b))).filter(|(a, b)| a != b) {
        for out in w.carry_all(from, to) {
            assert!(matches!(out, Outcome::Delivered | Outcome::Failed(Error::Token(tokens_core::Error::NoSuchAccount))), "{out:?}");
        }
        w.check();
    }
    seen
}

#[test]
fn the_invariant_holds_over_long_random_runs() {
    let mut total = Seen::default();
    for seed in 1..=12u64 {
        let seen = random_run(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1, 2500);
        total.locked += seen.locked;
        total.minted += seen.minted;
        total.burned += seen.burned;
        total.released += seen.released;
        total.skipped += seen.skipped;
        total.refused_by_relay += seen.refused_by_relay;
        total.failed_no_account += seen.failed_no_account;
        total.failed_not_endorsed += seen.failed_not_endorsed;
        total.delivered_after_failing += seen.delivered_after_failing;
        total.wrapped_to_third_chain += seen.wrapped_to_third_chain;
        total.no_endorsed_channel += seen.no_endorsed_channel;
        total.taken_out += seen.taken_out;
        total.forged_refused += seen.forged_refused;
        total.vault_taken += seen.vault_taken;
        total.endorsed += seen.endorsed;
        total.endorse_refused += seen.endorse_refused;
    }
    // Every way a step can go happened often.
    for (what, count) in total.all() {
        println!("{count:>6}  {what}");
        assert!(count >= 100, "{what}: only {count}");
    }
}
