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

fn name(a: Account) -> String {
    format!("account{a}")
}

fn text(e: Error) -> String {
    e.message(name)
}

fn all_endorsed(chains: usize) -> World {
    World::new(chains, |_, _| true)
}

const DEFAULT: Lane = Lane::DEFAULT;

fn lock_on(lane: Lane, home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    let lock = Lock { token: TokenRef { home: chain_id(home), token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver, homeChannel: lane.home, foreignChannel: lane.foreign };
    payload::pack(&BridgePayload::Lock(lock)).unwrap()
}

fn lock_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    lock_on(DEFAULT, home, token, amount, receiver)
}

fn return_on(lane: Lane, home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    let ret = Return { token: TokenRef { home: chain_id(home), token }, amount, receiver, homeChannel: lane.home, foreignChannel: lane.foreign };
    payload::pack(&BridgePayload::Return(ret)).unwrap()
}

fn return_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    return_on(DEFAULT, home, token, amount, receiver)
}

/// The lane between chains `home` and `foreign` over their channels `v`.
fn lane(home: usize, foreign: usize, v: u8) -> Lane {
    Lane { home: Some(channel_id(home, foreign, v)), foreign: Some(channel_id(foreign, home, v)) }
}

/// `user` on chain `on` chooses, for chain `of`, the lane over the two channels `v`.
fn choose(w: &mut World, on: usize, user: Account, of: usize, v: u8) {
    use_channel(&mut w.nodes[on], user, &chain_id(of), Some(&channel_id(on, of, v)), Some(&channel_id(of, on, v))).unwrap();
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
    assert_eq!(w.quantities(A, t, B, &DEFAULT), (1000, 0, 1000, 0));
    w.check();

    // Mint on B, into bob's deposit: not his balance.
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
    assert_eq!(w.quantities(A, t, B, &DEFAULT), (1000, 1000, 0, 0));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();

    // The wrapped token has the original's precision and room, and the
    // bridge, its issuer, can never take, freeze or cancel.
    let info = w.nodes[B].token(wt).unwrap();
    assert_eq!((info.precision, info.max_issued, info.flags), (2, 1_000_000_000, WRAPPED_FLAGS));
    assert_eq!(w.nodes[B].home(wt), Some(Wrapped { home_chain: chain_id(A), lane: DEFAULT, home_token: t, local: wt }));

    // Bob takes it into his balance.
    assert_eq!(w.nodes[B].take_out(BOB, wt), Ok(1000));
    assert_eq!(w.nodes[B].l.own(BOB, wt), 1000);
    w.check();

    // Back: burn 400 on B, release on A into alice's deposit.
    w.nodes[B].deposit_and_send(BOB, wt, 400, &chain_id(A), ALICE).unwrap();
    assert_eq!(w.quantities(A, t, B, &DEFAULT), (1000, 600, 0, 400));
    w.check();
    assert_eq!(w.carry(B, 0, A), Outcome::Delivered);
    assert_eq!(w.quantities(A, t, B, &DEFAULT), (600, 600, 0, 0));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 400);
    w.check();
    assert_eq!(w.nodes[A].take_out(ALICE, t), Ok(400));
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_400);
    w.check();

    // A second Lock mints the same wrapped token.
    w.nodes[A].deposit_and_send(ALICE, t, 50, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry(A, 1, B), Outcome::Delivered);
    assert_eq!(w.wrapped_on(B, A, t, &DEFAULT), Some(wt));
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
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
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
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t, &DEFAULT).unwrap()), 60);
}

#[test]
fn a_message_never_carried_stays_locked() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 700, &chain_id(B), BOB).unwrap();
    assert_eq!(w.quantities(A, t, B, &DEFAULT), (700, 0, 700, 0));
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
    b.delivering = Some(channel_id(B, A, 0));
    // Anybody else calling `onMessage`, even while the relay delivers.
    for caller in [ALICE, ISSUER, BRIDGE] {
        let e = on_message(b, caller, &chain_id(A), BRIDGE, &bytes).unwrap_err();
        assert_eq!(text(e), "only relay delivers a message to bridge");
    }
    // The relay, with a message some other service of chain A sent.
    let e = on_message(b, RELAY, &chain_id(A), ALICE, &bytes).unwrap_err();
    assert_eq!(text(e), "a message is accepted only from the bridge of the sending chain");
    b.delivering = None;
    // The same through the relay: the delivery fails and nothing is minted.
    let mut msg = forged(A, B, 0, bytes);
    msg.from_service = ALICE;
    assert_eq!(w.nodes[B].deliver(&msg, &channel_id(B, A, 0)), Outcome::Failed(Error::OnlyBridge));
    assert_eq!(w.wrapped_on(B, A, t, &DEFAULT), None);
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
    assert_eq!(w.wrapped_on(B, A, t, &DEFAULT), None);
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
    let wt = w.wrapped_on(C, A, t, &DEFAULT).unwrap();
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
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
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
    let locked = |w: &World| (w.nodes[A].locked(t, &chain_id(B), &DEFAULT), w.nodes[A].locked(t, &chain_id(C), &DEFAULT));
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
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C, &DEFAULT);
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
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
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
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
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

// ---- the channel: endorsed by default ----

#[test]
fn an_unendorsed_channel_is_used_only_by_explicit_choice() {
    // Neither chain's producers endorsed a channel for the other (two
    // single-producer chains).
    let mut w = World::new(2, |_, _| false);
    let t = w.home_token(A);
    let l = lane(A, B, 0);

    // By default the bridge uses only an endorsed channel: refused.
    let e = w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap_err();
    assert_eq!(text(e), "no channel to that chain is endorsed by this chain's producers; choose a channel explicitly to use one that is not");
    assert_eq!(w.nodes[A].l.own(ALICE, t), 100_000);

    // A channel that is not one, or is of another chain, or this chain itself, cannot be chosen.
    let a = &mut w.nodes[A];
    assert_eq!(text(use_channel(a, ALICE, &chain_id(B), Some(&[5; 32]), None).unwrap_err()), "no such channel to that chain");
    assert_eq!(use_channel(a, ALICE, &chain_id(C), Some(&channel_id(A, B, 0)), None), Err(Error::NoSuchChannel));
    assert_eq!(use_channel(a, ALICE, &chain_id(A), None, Some(&[5; 32])), Err(Error::ThisChain));

    // Alice names the lane: her send goes, and only hers.
    choose(&mut w, A, ALICE, B, 0);
    w.nodes[A].deposit_and_send(ALICE, t, 100, &chain_id(B), BOB).unwrap();
    assert_eq!(w.nodes[A].deposit_and_send(BOB, t, 100, &chain_id(B), BOB), Err(Error::NoEndorsedChannel));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B), &l), 100);
    assert_eq!(w.nodes[A].locked(t, &chain_id(B), &DEFAULT), 0);
    w.check();

    // On B the transfer is on a lane B's producers did not endorse: bob
    // has not asked for it, and nothing is minted for him.
    assert_eq!(w.carry(A, 0, B), Outcome::Failed(Error::NotChosen(BOB)));
    assert_eq!(text(Error::NotChosen(BOB)), "account11 has not chosen to accept transfers over this channel");
    assert!(w.nodes[B].wrapped.is_empty());
    // Nor if he chose another lane.
    choose(&mut w, B, BOB, A, 1);
    assert_eq!(w.carry(A, 0, B), Outcome::Failed(Error::NotChosen(BOB)));
    w.check();

    // Bob names it; THE SAME PROOF is delivered then.
    choose(&mut w, B, BOB, A, 0);
    assert_eq!(w.carry(A, 0, B), Outcome::Delivered);
    let wt = w.wrapped_on(B, A, t, &l).unwrap();
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 100);
    w.check();

    // Back: a wrapped token knows its lane; the receiver at home must
    // have chosen it, which alice has and carol has not.
    w.nodes[B].tx(|n| send(n, BOB, wt, 40, &chain_id(A), USERS[2], 1)).unwrap();
    assert_eq!(w.carry(B, 0, A), Outcome::Failed(Error::NotChosen(USERS[2])));
    w.nodes[B].tx(|n| send(n, BOB, wt, 60, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry(B, 1, A), Outcome::Delivered);
    assert_eq!(w.quantities(A, t, B, &l), (40, 0, 0, 40));
    w.check();

    // Going back to the default takes the choice away.
    use_channel(&mut w.nodes[A], ALICE, &chain_id(B), None, None).unwrap();
    assert_eq!(w.nodes[A].deposit_and_send(ALICE, t, 1, &chain_id(B), BOB), Err(Error::NoEndorsedChannel));
    w.check();
}

#[test]
fn attack_a_token_forged_over_a_false_channel_cannot_be_burned_into_the_endorsed_vault() {
    // The two chains endorse channel 0 for each other. 1000 of A's token
    // is locked for B on the default lane, and bob holds the wrapped token.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A].deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB).unwrap();
    w.carry_all(A, B);
    let real = w.wrapped_on(B, A, t, &DEFAULT).unwrap();

    // MALLORY registers a channel of her own on B for chain A's id, with
    // producers that are hers (channel 1 here), and forges a Lock of A's
    // token for herself, proven by them.
    let mallory = USERS[3];
    let hers = channel_id(B, A, 1);
    // Said to be on the default lane: it was not proven on the endorsed channel.
    let msg = forged(A, B, 50, lock_bytes(A, t, 1000, mallory));
    assert_eq!(w.nodes[B].deliver(&msg, &hers), Outcome::Failed(Error::WrongChannel));
    assert_eq!(text(Error::WrongChannel), "this transfer must be proven on another channel than the one it was delivered on");
    // Said to be on her lane: she must have chosen it, and has.
    let hers_lane = Lane { home: None, foreign: Some(hers) };
    use_channel(&mut w.nodes[B], mallory, &chain_id(A), Some(&hers), None).unwrap();
    let msg = forged(A, B, 50, lock_on(hers_lane, A, t, 1000, mallory));
    assert_eq!(w.nodes[B].deliver(&msg, &hers), Outcome::Delivered);
    // What she got is a wrapped token of its own, not the one bob holds.
    let fake = w.wrapped_on(B, A, t, &hers_lane).unwrap();
    assert_ne!(fake, real);
    assert_eq!((w.nodes[B].supply(real), w.nodes[B].supply(fake)), (1000, 1000));

    // She burns it: B's honest bridge sends a real Return, which names
    // the lane of what was burned.
    let seq = w.nodes[B].tx(|n| send(n, mallory, fake, 1000, &chain_id(A), mallory, 1)).unwrap();
    let index = w.nodes[B].outbox.iter().position(|m| m.seq == seq && m.to_chain == chain_id(A)).unwrap();
    assert_eq!(lane_of(&w.nodes[B].outbox[index]), Some((hers_lane, false)));
    // On A it is proven on the endorsed channel, as it must be; she has
    // not chosen the lane there...
    assert_eq!(w.carry(B, index, A), Outcome::Failed(Error::NotChosen(mallory)));
    // ... and when she has, IT IS PAID FROM HER LANE'S VAULT, WHICH IS
    // EMPTY. The 1000 behind bob's wrapped token is not touched.
    use_channel(&mut w.nodes[A], mallory, &chain_id(B), None, Some(&hers)).unwrap();
    assert_eq!(w.carry(B, index, A), Outcome::Failed(Error::VaultShort));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B), &DEFAULT), 1000);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), 0);
    let (vault, supply, to_b, from_b) = w.quantities(A, t, B, &DEFAULT);
    assert_eq!((vault, supply, to_b, from_b), (1000, 1000, 0, 0));
    // Bob's wrapped token still goes home in full.
    w.nodes[B].tx(|n| send(n, BOB, real, 1000, &chain_id(A), BOB, 1)).unwrap();
    assert_eq!(*w.carry_all(B, A).last().unwrap(), Outcome::Delivered);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 1000);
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
    assert_eq!(w.carry_over(A, 0, B, &first), Outcome::Delivered);
    // The same real Lock, proven on the second channel: refused by the
    // bridge, even for a receiver who chose that channel.
    assert_eq!(w.carry_over(A, 0, B, &second), Outcome::Failed(Error::WrongChannel));
    use_channel(&mut w.nodes[B], BOB, &chain_id(A), Some(&second), None).unwrap();
    assert_eq!(w.carry_over(A, 0, B, &second), Outcome::Failed(Error::WrongChannel));
    use_channel(&mut w.nodes[B], BOB, &chain_id(A), None, None).unwrap();
    assert_eq!(w.nodes[B].supply(w.wrapped_on(B, A, t, &DEFAULT).unwrap()), 500);
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    w.check();

    // The same for a Return at home: once on the endorsed channel, never
    // again on another channel of B's chain id.
    let wt = w.wrapped_on(B, A, t, &DEFAULT).unwrap();
    w.nodes[B].tx(|n| send(n, BOB, wt, 200, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 0)), Outcome::Delivered);
    assert_eq!(w.carry_over(B, 0, A, &channel_id(A, B, 1)), Outcome::Failed(Error::WrongChannel));
    assert_eq!(w.nodes[A].locked(t, &chain_id(B), &DEFAULT), 300);
    w.check();

    // AND AGAIN AFTER THE ENDORSEMENT MOVES. B's producers endorse the
    // second channel. The Lock delivered on the first is not minted again
    // on the second: the default lane keeps to the channel it first used,
    // and stops.
    w.nodes[B].endorse(&second);
    let out = w.carry_over(A, 0, B, &second);
    assert_eq!(out, Outcome::Failed(Error::EndorsementMoved));
    assert_eq!(
        text(Error::EndorsementMoved),
        "this chain's producers now endorse another channel to that chain than the one bridge first used; transfers on the endorsed channel are stopped"
    );
    assert_eq!(w.nodes[B].supply(wt), 300);
    // A new Lock on the default lane is not minted either, on either channel, while it stays moved...
    w.nodes[A].deposit_and_send(ALICE, t, 7, &chain_id(B), BOB).unwrap();
    assert_eq!(w.carry_over(A, 1, B, &second), Outcome::Failed(Error::EndorsementMoved));
    assert_eq!(w.carry_over(A, 1, B, &first), Outcome::Failed(Error::EndorsementMoved));
    // ... nor does a default send leave B's own tokens; a wrapped token still goes home.
    let u = w.home_token(B);
    assert_eq!(w.nodes[B].deposit_and_send(BOB, u, 5, &chain_id(A), ALICE), Err(Error::EndorsementMoved));
    w.nodes[B].tx(|n| send(n, BOB, wt, 100, &chain_id(A), ALICE, 1)).unwrap();
    assert_eq!(w.carry(B, 1, A), Outcome::Delivered);
    // The endorsement back on the first channel: the waiting Lock is delivered, once.
    w.nodes[B].endorse(&first);
    assert_eq!(w.carry_over(A, 1, B, &first), Outcome::Delivered);
    assert_eq!(w.carry_over(A, 1, B, &second), Outcome::Failed(Error::WrongChannel));
    assert_eq!(w.nodes[B].supply(wt), 207);
    w.check();
}

// ---- the bytes ----

#[test]
fn the_payloads_bytes() {
    let token = TokenRef { home: [0xaa; 32], token: 7 };
    let lock = Lock { token, precision: 4, maxIssued: 1_000_000, amount: 10_0000, receiver: 0x0102030405060708, homeChannel: None, foreignChannel: None };
    let ret = Return { token, amount: 4_0000, receiver: 0x0102030405060708, homeChannel: None, foreignChannel: None };
    // On the default lane the bytes are bridge.md's: the two channels are
    // trailing optional members, and absent they add nothing.
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(&payload::pack(&BridgePayload::Lock(lock)).unwrap()),
        "003daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201"
    );
    assert_eq!(
        hex(&payload::pack(&BridgePayload::Return(ret)).unwrap()),
        "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201"
    );
    let named = Lock { homeChannel: Some([0xbb; 32]), foreignChannel: Some([0xcc; 32]), ..lock };
    let named_ret = Return { homeChannel: None, foreignChannel: Some([0xcc; 32]), ..ret };
    for p in [BridgePayload::Lock(lock), BridgePayload::Return(ret), BridgePayload::Lock(named), BridgePayload::Return(named_ret)] {
        let bytes = payload::pack(&p).unwrap();
        assert!(bytes.len() <= 255, "{}", bytes.len());
        assert_eq!(payload::unpack(&bytes), Some(p));
        // Any cut of it is not a message.
        for cut in 0..bytes.len() {
            assert_eq!(payload::unpack(&bytes[..cut]), None, "cut at {cut}");
        }
        println!("{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    // An alternative this bridge does not know fails the delivery.
    let mut unknown = payload::pack(&BridgePayload::Return(ret)).unwrap();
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
    locked_on_a_chosen_lane: u32,
    minted: u32,
    burned: u32,
    released: u32,
    skipped: u32,
    refused_by_relay: u32,
    failed_no_account: u32,
    failed_not_chosen: u32,
    failed_wrong_channel: u32,
    delivered_after_failing: u32,
    wrapped_to_third_chain: u32,
    no_endorsed_channel: u32,
    taken_out: u32,
    forged_refused: u32,
}

impl Seen {
    fn all(&self) -> [(&'static str, u32); 15] {
        [
            ("locked", self.locked),
            ("locked on a chosen lane", self.locked_on_a_chosen_lane),
            ("minted", self.minted),
            ("burned", self.burned),
            ("released", self.released),
            ("skipped", self.skipped),
            ("refused by relay", self.refused_by_relay),
            ("failed: no such account", self.failed_no_account),
            ("failed: lane not chosen", self.failed_not_chosen),
            ("failed: proven on the wrong channel", self.failed_wrong_channel),
            ("delivered after failing", self.delivered_after_failing),
            ("wrapped to a third chain", self.wrapped_to_third_chain),
            ("no endorsed channel", self.no_endorsed_channel),
            ("taken out", self.taken_out),
            ("forged, refused", self.forged_refused),
        ]
    }
}

/// Four chains, every two with two channels each way. 0, 1 and 2 endorse
/// channel 0 for each other; chain 3 is a single-producer chain: no
/// channel to it or from it is endorsed. Accounts choose lanes and go
/// back to the default; carriers prove messages on the right channel
/// and on wrong ones, in any order, again and again.
fn random_run(seed: u64, steps: usize) -> Seen {
    const N: usize = 4;
    let mut r = Rng(seed);
    let mut w = World::new(N, |a, b| a != 3 && b != 3);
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
            // Lock: a home token to a foreign chain, on the sender's lane.
            0..=24 => {
                let token = r.pick(&w.tokens[chain]);
                let to = (chain + 1 + r.below(N - 1)) % N;
                let amount = 1 + r.below(900) as u64;
                let chosen = w.nodes[chain].choices.contains_key(&(user, chain_id(to)));
                match w.nodes[chain].deposit_and_send(user, token, amount, &chain_id(to), r.pick(&receivers)) {
                    Ok(_) => {
                        seen.locked += 1;
                        seen.locked_on_a_chosen_lane += chosen as u32;
                    }
                    Err(Error::NoEndorsedChannel) => seen.no_endorsed_channel += 1,
                    Err(Error::Token(tokens_core::Error::Insufficient)) => {}
                    Err(e) => panic!("lock: {e:?}"),
                }
            }
            // Carry a message, any message, to any chain, proven on any
            // channel: in any order, again, where it is not for.
            25..=59 => {
                let from = r.below(N);
                if w.nodes[from].outbox.is_empty() {
                    continue;
                }
                let index = r.below(w.nodes[from].outbox.len());
                let msg = w.nodes[from].outbox[index].clone();
                // Mostly where it is for, mostly on its lane's channel.
                let to = if r.below(10) == 0 { chain } else { w.index_of(&msg.to_chain) };
                if to == from {
                    continue;
                }
                let key = (from, index);
                let out = if r.below(4) == 0 { w.carry_over(from, index, to, &channel_id(to, from, r.below(2) as u8)) } else { w.carry(from, index, to) };
                match out {
                    Outcome::Delivered => {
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
                    Outcome::Failed(Error::NotChosen(_)) => {
                        failed_once.insert(key);
                        seen.failed_not_chosen += 1;
                    }
                    Outcome::Failed(Error::WrongChannel | Error::NoEndorsedChannel) => seen.failed_wrong_channel += 1,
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
            70..=87 => {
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
                let to_chain = if r.below(8) == 0 { chain_id((chain + 1 + r.below(N - 1)) % N) } else { wt.home_chain };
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
            // An account chooses a lane for a chain (both channels named,
            // or one side left to the endorsed), or goes back to the default.
            88..=95 => {
                let of = (chain + 1 + r.below(N - 1)) % N;
                let v = r.below(2) as u8;
                let (mine, theirs) = (channel_id(chain, of, v), channel_id(of, chain, v));
                let (mine, theirs) = match r.below(8) {
                    0 => (None, None),
                    1 => (Some(&mine), None),
                    2 => (None, Some(&theirs)),
                    _ => (Some(&mine), Some(&theirs)),
                };
                use_channel(&mut w.nodes[chain], user, &chain_id(of), mine, theirs).unwrap();
            }
            // Somebody who is not the relay, or a message of another
            // service: never accepted.
            _ => {
                let from = (chain + 1 + r.below(N - 1)) % N;
                let token = r.pick(&w.tokens[from]);
                let bytes = lock_bytes(from, token, 1_000_000, user);
                let node = &mut w.nodes[chain];
                node.delivering = Some(channel_id(chain, from, 0));
                assert_eq!(node.tx(|n| on_message(n, user, &chain_id(from), BRIDGE, &bytes)), Err(Error::OnlyRelay));
                assert_eq!(node.tx(|n| on_message(n, RELAY, &chain_id(from), user, &bytes)), Err(Error::OnlyBridge));
                node.delivering = None;
                seen.forged_refused += 1;
            }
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
        total.locked_on_a_chosen_lane += seen.locked_on_a_chosen_lane;
        total.minted += seen.minted;
        total.burned += seen.burned;
        total.released += seen.released;
        total.skipped += seen.skipped;
        total.refused_by_relay += seen.refused_by_relay;
        total.failed_no_account += seen.failed_no_account;
        total.failed_not_chosen += seen.failed_not_chosen;
        total.failed_wrong_channel += seen.failed_wrong_channel;
        total.delivered_after_failing += seen.delivered_after_failing;
        total.wrapped_to_third_chain += seen.wrapped_to_third_chain;
        total.no_endorsed_channel += seen.no_endorsed_channel;
        total.taken_out += seen.taken_out;
        total.forged_refused += seen.forged_refused;
    }
    // Every way a step can go happened often.
    for (what, count) in total.all() {
        println!("{count:>6}  {what}");
        assert!(count >= 100, "{what}: only {count}");
    }
}
