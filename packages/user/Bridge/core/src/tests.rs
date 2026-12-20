//! The bridge's rules over the real token rule, on several chains at
//! once, with a relay that NEVER SEES A BODY and calls nobody: it numbers
//! and proves records, each naming a body's hash. Whoever carries a
//! record brings its body and calls the bridge's `receive`, which has
//! relay accept the record, checks the body against it, and applies it
//! or REFUSES it (nothing is kept then, and it can be tried again until
//! it expires). A record that expired can be voided where it was for; its
//! notice, carried home, is recorded there; and `refund`, by anyone who
//! brings the voided transfer's body, gives its sender the amount back.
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

fn lock(
    home: usize,
    token: Tid,
    amount: Amount,
    receiver: Account,
    sender: Option<Account>,
) -> Vec<u8> {
    payload::pack(&BridgePayload::Lock(Lock {
        token: TokenRef {
            home: chain_id(home),
            token,
        },
        precision: 2,
        maxIssued: SUPPLY,
        amount,
        receiver,
        name: payload::NO_NAME,
        issuer: ISSUER,
        sender,
    }))
    .unwrap()
}

fn ret(
    home: usize,
    token: Tid,
    amount: Amount,
    receiver: Account,
    sender: Option<Account>,
) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return {
        token: TokenRef {
            home: chain_id(home),
            token,
        },
        amount,
        receiver,
        sender,
    }))
    .unwrap()
}

fn lock_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    lock(home, token, amount, receiver, Some(ALICE))
}

fn return_bytes(home: usize, token: Tid, amount: Amount, receiver: Account) -> Vec<u8> {
    ret(home, token, amount, receiver, Some(BOB))
}

/// THE BODY REBUILT FROM WHAT THE SENDER KNOWS, with no log at all: a
/// Lock's from the home chain, the token, the token's precision and
/// maximum AS THE LEDGER HAS THEM, the amount, the receiver and the sender.
fn lock_rebuilt(
    home: &Node,
    token: Tid,
    amount: Amount,
    receiver: Account,
    sender: Account,
) -> Vec<u8> {
    use tokens_core::ledger::Ledger;
    let info = home.l.token(token).unwrap();
    payload::pack(&BridgePayload::Lock(Lock {
        token: TokenRef {
            home: home.id,
            token,
        },
        precision: info.precision,
        maxIssued: info.max_issued,
        amount,
        receiver,
        name: payload::NO_NAME,
        issuer: ISSUER,
        sender: Some(sender),
    }))
    .unwrap()
}

/// A Return's: the home chain, the home token, the amount, the receiver, the sender.
fn return_rebuilt(
    home: ChainId,
    home_token: Tid,
    amount: Amount,
    receiver: Account,
    sender: Account,
) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return {
        token: TokenRef {
            home,
            token: home_token,
        },
        amount,
        receiver,
        sender: Some(sender),
    }))
    .unwrap()
}

/// A record a faulty chain's producers forged, with its body: proven, and
/// never sent by any honest bridge. It does not expire soon.
fn forged(from: usize, to: usize, seq: u64, body: Vec<u8>) -> Msg {
    Msg {
        from_chain: chain_id(from),
        to_chain: chain_id(to),
        seq,
        from_service: BRIDGE,
        to_service: BRIDGE,
        expires: i64::MAX / 2,
        body_hash: hash(&body),
        body,
    }
}

/// A notice a faulty chain's producers forged: that this chain's record
/// `voided_seq` to them, naming this body hash, was voided there.
fn forged_notice(from: usize, to: usize, seq: u64, voided_seq: u64, body_hash: [u8; 32]) -> Msg {
    Msg {
        from_service: RELAY,
        ..forged(
            from,
            to,
            seq,
            payload::pack_voided(&payload::Voided {
                seq: voided_seq,
                bodyHash: body_hash,
            }),
        )
    }
}

/// A record offered to the bridge with the body that lies beside it.
fn offer(
    w: &mut World,
    on: usize,
    msg: &Msg,
    channel: &ChannelId,
) -> core::result::Result<Outcome, No> {
    w.nodes[on].receive(msg, channel, &msg.body)
}

/// The bridge refuses, with this reason; and NOTHING OF THE NODE CHANGED.
#[track_caller]
fn refused(w: &mut World, on: usize, msg: &Msg, channel: &ChannelId, why: u8) {
    refused_with(w, on, msg, channel, &msg.body, why)
}

/// The same, of a record offered with a body of the carrier's choosing.
#[track_caller]
fn refused_with(w: &mut World, on: usize, msg: &Msg, channel: &ChannelId, body: &[u8], why: u8) {
    let before = w.nodes[on].clone();
    assert_eq!(
        w.nodes[on].receive(msg, channel, body),
        Err(No::Bridge(Error::Refused(why))),
        "{}",
        reason::words(why)
    );
    assert!(w.nodes[on].same(&before), "a refusal keeps nothing");
}

/// `refund` is refused, with this reason; and NOTHING OF THE NODE CHANGED.
#[track_caller]
fn no_refund(w: &mut World, on: usize, channel: &ChannelId, seq: u64, body: &[u8], why: u8) {
    let before = w.nodes[on].clone();
    assert_eq!(
        w.nodes[on].refund(channel, seq, body),
        Err(Error::Refused(why)),
        "{}",
        reason::words(why)
    );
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
    let seq = w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(seq, 0);
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_000);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 0);
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // The record says who sent it, expires a day on, and names the hash
    // of the body; the body is in the bridge's own event.
    let sent = w.nodes[A].outbox[0].clone();
    assert_eq!(
        (sent.from_service, sent.to_service, sent.expires),
        (BRIDGE, BRIDGE, w.nodes[A].now + DAY)
    );
    assert_eq!(sent.body_hash, hash(&sent.body));
    assert!(
        matches!(w.nodes[A].events.last(), Some(Event::Sent { seq: 0, body, .. }) if *body == sent.body)
    );
    assert_eq!(
        payload::unpack(&sent.body),
        Some(BridgePayload::Lock(Lock {
            token: TokenRef {
                home: chain_id(A),
                token: t
            },
            precision: 2,
            maxIssued: SUPPLY,
            amount: 1000,
            receiver: BOB,
            name: payload::NO_NAME,
            issuer: ISSUER,
            sender: Some(ALICE)
        }))
    );

    // Carried to B: the bridge's `receive`, in the carrier's transaction.
    // Into bob's deposit, not his balance.
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(
        w.nodes[B].processed[&(channel_id(B, A, 0), 0)],
        Mark::Accepted
    );
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();

    // The wrapped token has the original's precision and room, and the
    // bridge, its issuer, can never take, freeze or cancel.
    let info = w.nodes[B].token(wt).unwrap();
    assert_eq!(
        (info.precision, info.max_issued, info.flags, info.issued),
        (2, SUPPLY, WRAPPED_FLAGS, 1000)
    );
    assert_eq!(
        w.nodes[B].home(wt),
        Some(Wrapped {
            home_chain: chain_id(A),
            home_token: t,
            local: wt
        })
    );

    // Bob takes it into his balance.
    assert_eq!(w.nodes[B].take_out(BOB, wt), Ok(1000));
    assert_eq!(w.nodes[B].l.own(BOB, wt), 1000);
    w.check();

    // Back: 400 on B is TAKEN BACK INTO THE POOL, not burned; released
    // on A into alice's deposit.
    w.nodes[B]
        .deposit_and_send(BOB, wt, 400, &chain_id(A), ALICE)
        .unwrap();
    assert_eq!(w.nodes[B].l.at(wt, &pool(BRIDGE)), 400);
    assert_eq!(
        (
            issued(&w.nodes[B], wt),
            w.nodes[B].l.state.totals[&wt].retired
        ),
        (1000, 0),
        "nothing was burned"
    );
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
    w.nodes[A]
        .deposit_and_send(ALICE, t, 50, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(w.wrapped_on(B, A, t), Some(wt));
    assert_eq!(w.nodes[B].supply(wt), 650);
    assert_eq!(
        (issued(&w.nodes[B], wt), w.nodes[B].l.at(wt, &pool(BRIDGE))),
        (1000, 350)
    );
    w.check();
    // One for more than the pool has: the pool, and the rest minted.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 500, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 2, B), Ok(Outcome::Applied));
    assert_eq!(
        (
            issued(&w.nodes[B], wt),
            w.nodes[B].l.at(wt, &pool(BRIDGE)),
            w.nodes[B].supply(wt)
        ),
        (1150, 0, 1150)
    );
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 550);
    w.check();
}

#[test]
fn a_second_receive_of_the_same_message_answers_nothing_and_fails_nobody() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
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
        w.nodes[A]
            .deposit_and_send(ALICE, t, amount, &chain_id(B), BOB)
            .unwrap();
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
    w.nodes[A]
        .deposit_and_send_for(ALICE, t, 700, &chain_id(B), BOB, 22)
        .unwrap();
    assert_eq!(w.quantities(A, t, B), (700, 0, 700, 0));
    w.check();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1, &chain_id(B), BOB)
        .unwrap();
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
    assert_eq!(
        reason::words(reason::NOT_BRIDGE),
        "it was not sent by the bridge of the chain it came from"
    );
    assert_eq!(w.wrapped_on(B, A, t), None);
    assert!(
        !w.nodes[B].processed.contains_key(&(channel, 100)),
        "relay's mark went with the refusal"
    );
    w.check();
}

#[test]
fn rule_a_body_that_is_not_a_bridge_message_is_refused() {
    let mut w = all_endorsed(2);
    let channel = channel_id(B, A, 0);
    // Bytes that say they are a Lock or a Return and are not; nothing at
    // all; a great many. (Each is the body its forged record names.)
    for (i, bytes) in [
        vec![],
        vec![0],
        vec![1, 0x34],
        vec![0, 0x3d, 1, 2, 3],
        vec![0; 2000],
        vec![1; 2000],
    ]
    .into_iter()
    .enumerate()
    {
        refused(
            &mut w,
            B,
            &forged(A, B, 100 + i as u64, bytes),
            &channel,
            reason::MALFORMED,
        );
    }
    assert_eq!(reason::words(reason::MALFORMED), "this is not a transfer");
    // An alternative this version does not know: refused too, and it can
    // be tried again (by a version that knows it) until it expires.
    for (i, bytes) in [
        vec![2],
        vec![7],
        vec![2, 0, 0, 0, 0],
        vec![0xff; 40],
        vec![7; 2000],
    ]
    .into_iter()
    .enumerate()
    {
        refused(
            &mut w,
            B,
            &forged(A, B, 200 + i as u64, bytes),
            &channel,
            reason::UNKNOWN_ALTERNATIVE,
        );
    }
    assert_eq!(
        reason::words(reason::UNKNOWN_ALTERNATIVE),
        "this version of the bridge cannot read it"
    );
    // A real message is received all the same.
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 5, &chain_id(B), BOB)
        .unwrap();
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
    refused(
        &mut w,
        B,
        &msg,
        &channel_id(B, C, 0),
        reason::LOCK_NOT_FROM_HOME,
    );
    assert_eq!(
        reason::words(reason::LOCK_NOT_FROM_HOME),
        "a token arrives only from its home chain"
    );
    assert!(w.nodes[B].wrapped.is_empty());
    w.check();
}

#[test]
fn rule_a_return_is_accepted_only_on_the_tokens_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 500, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 500, &chain_id(C), BOB)
        .unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    // A Return of A's token carried to C, which is not its home.
    refused(
        &mut w,
        C,
        &forged(B, C, 100, return_bytes(A, t, 100, BOB)),
        &channel_id(C, B, 0),
        reason::RETURN_NOT_HOME,
    );
    assert_eq!(
        reason::words(reason::RETURN_NOT_HOME),
        "a wrapped token returns only to its home chain, and this is not it"
    );
    // A Return naming a wrapped token of the receiving chain as if it were its own; and no token.
    let wt = w.wrapped_on(C, A, t).unwrap();
    refused(
        &mut w,
        C,
        &forged(B, C, 101, return_bytes(C, wt, 100, BOB)),
        &channel_id(C, B, 0),
        reason::NOT_A_HOME_TOKEN,
    );
    refused(
        &mut w,
        C,
        &forged(B, C, 102, return_bytes(C, 999, 100, BOB)),
        &channel_id(C, B, 0),
        reason::NOT_A_HOME_TOKEN,
    );
    assert_eq!(
        reason::words(reason::NOT_A_HOME_TOKEN),
        "this chain is not the home of that token"
    );
    w.check();
}

#[test]
fn rule_a_wrapped_token_goes_only_to_its_home_chain() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 500, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    w.nodes[B].take_out(BOB, wt).unwrap();
    let e = w.nodes[B]
        .deposit_and_send(BOB, wt, 100, &chain_id(C), ALICE)
        .unwrap_err();
    assert_eq!(
        text(e),
        "a wrapped token can be sent only to its home chain"
    );
    assert_eq!(w.nodes[B].l.own(BOB, wt), 500, "nothing left his balance");
    assert!(w.nodes[B].outbox.is_empty());
    w.check();
    // Home it goes.
    w.nodes[B]
        .deposit_and_send(BOB, wt, 100, &chain_id(A), ALICE)
        .unwrap();
    w.check();
}

#[test]
fn rule_a_return_from_b_is_paid_from_the_vault_for_b_and_no_other() {
    // BR-R3: chain B's producers are faulty and forge messages.
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    let u = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 300, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 5000, &chain_id(C), BOB)
        .unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    let (from_b, from_c) = (channel_id(A, B, 0), channel_id(A, C, 0));
    let locked = |w: &World| {
        (
            w.nodes[A].locked(t, &chain_id(B)),
            w.nodes[A].locked(t, &chain_id(C)),
        )
    };
    assert_eq!(locked(&w), (300, 5000));

    // More than was ever sent to B: refused, though A holds 5000 more for C.
    refused(
        &mut w,
        A,
        &forged(B, A, 100, return_bytes(A, t, 301, BOB)),
        &from_b,
        reason::VAULT_SHORT,
    );
    assert_eq!(
        reason::words(reason::VAULT_SHORT),
        "the vault for that chain holds too little"
    );
    // A token B was never sent.
    refused(
        &mut w,
        A,
        &forged(B, A, 101, return_bytes(A, u, 1, BOB)),
        &from_b,
        reason::VAULT_SHORT,
    );
    assert_eq!(locked(&w), (300, 5000));
    w.check();

    // All that was sent to B: that much B's producers can take, and no more.
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged(B, A, 102, return_bytes(A, t, 300, BOB)),
            &from_b
        ),
        Ok(Outcome::Applied)
    );
    refused(
        &mut w,
        A,
        &forged(B, A, 103, return_bytes(A, t, 1, BOB)),
        &from_b,
        reason::VAULT_SHORT,
    );
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 300);
    // Chain C is whole: its side of the invariant still holds.
    let (vault, supply, to_c, from_c_) = w.quantities(A, t, C);
    assert_eq!(vault, supply + to_c + from_c_);
    // And B cannot have its forgery proven over the channel for C: that is
    // relay's refusal, the channel being of another chain.
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged(B, A, 104, return_bytes(A, t, 1, BOB)),
            &from_c
        ),
        Err(No::Relay(RelayNo::NotThatChainsChannel))
    );
}

#[test]
fn rule_a_transfer_to_an_account_that_does_not_exist_or_into_a_frozen_address_is_refused_and_stays_on_its_way(
) {
    let mut w = all_endorsed(2);
    // A token its issuer can still freeze (and can neither take back nor cancel).
    let t = freezable(&mut w);
    w.nodes[A]
        .deposit_and_send_for(ALICE, t, 300, &chain_id(B), BOB, 5)
        .unwrap();
    w.nodes[A]
        .deposit_and_send_for(ALICE, t, 40, &chain_id(B), NOBODY, 5)
        .unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    let (on_a, on_b) = (channel_id(A, B, 0), channel_id(B, A, 0));

    // NO SUCH ACCOUNT on B: refused; nothing is minted; it is still on its way.
    let to_nobody = w.nodes[A].outbox[1].clone();
    refused(&mut w, B, &to_nobody, &on_b, reason::NO_ACCOUNT);
    assert_eq!(
        reason::words(reason::NO_ACCOUNT),
        "its receiver is not an account here"
    );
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
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 100, &chain_id(A), ALICE, 5))
        .unwrap();
    let home = w.nodes[B].outbox[0].clone();
    refused(&mut w, A, &home, &on_a, reason::FROZEN);
    assert_eq!(
        reason::words(reason::FROZEN),
        "the token's issuer has frozen it"
    );
    assert_eq!(w.quantities(A, t, B), (340, 240, 0, 100));
    w.check();
    w.nodes[A].freeze(t, &the_vault, false).unwrap();
    // THE RECEIVER'S DEPOSIT is frozen instead (it holds something).
    w.nodes[A]
        .pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 1)
        .unwrap();
    w.nodes[A].freeze(t, &deposit(BRIDGE, ALICE), true).unwrap();
    refused(&mut w, A, &home, &on_a, reason::FROZEN);
    w.nodes[A]
        .freeze(t, &deposit(BRIDGE, ALICE), false)
        .unwrap();
    assert_eq!(w.receive(B, 0, A), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (240, 240, 0, 0));
    w.check();
}

#[test]
fn the_other_refusals_of_a_forged_transfer_each_with_its_words() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let on_b = channel_id(B, A, 0);
    let lock_with = |change: &dyn Fn(&mut Lock)| {
        let mut lock = Lock {
            token: TokenRef {
                home: chain_id(A),
                token: t,
            },
            precision: 2,
            maxIssued: SUPPLY,
            amount: 5,
            receiver: BOB,
            name: payload::NO_NAME,
            issuer: ISSUER,
            sender: Some(ALICE),
        };
        change(&mut lock);
        payload::pack(&BridgePayload::Lock(lock)).unwrap()
    };
    let cases: [(Vec<u8>, u8, &str); 4] = [
        (
            lock_with(&|l| l.amount = 0),
            reason::ZERO_AMOUNT,
            "its amount is nothing",
        ),
        (
            lock_with(&|l| l.receiver = 0),
            reason::NO_RECEIVER,
            "it names no receiver",
        ),
        (
            lock_with(&|l| l.precision = tokens_core::MAX_PRECISION + 1),
            reason::BAD_PRECISION,
            "its token has more decimal places than a token can",
        ),
        (
            lock_with(&|l| l.amount = SUPPLY),
            reason::PAST_MAXIMUM,
            "it is for more than the token can ever be issued",
        ),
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
    w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    w.nodes[B].l.push(BOB, &T::Accept { token: wt }).unwrap();
    w.nodes[B]
        .l
        .push(
            BOB,
            &T::SetState {
                token: wt,
                state: tokens_core::State::Reject,
            },
        )
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 50, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 150);
    assert_eq!(w.nodes[B].l.own(BOB, wt), 0);
    w.check();
    // The same on the home chain, for a Return.
    w.nodes[B]
        .l
        .push(
            BOB,
            &T::SetState {
                token: wt,
                state: tokens_core::State::Ask,
            },
        )
        .unwrap();
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 150, &chain_id(A), ALICE, 1))
        .unwrap();
    w.nodes[A]
        .l
        .push(
            ALICE,
            &T::SetState {
                token: t,
                state: tokens_core::State::Reject,
            },
        )
        .unwrap();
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
        let e = w.nodes[A]
            .tx(|n| send(n, ALICE, t, 10, &chain_id(B), BOB, 1))
            .unwrap_err();
        assert_eq!(text(e), message);
        // Once the issuer gives both rights up, it can be sent.
        for bit in [token_flag::UNRECALLABLE, token_flag::UNCANCELLABLE] {
            w.nodes[A]
                .l
                .push(
                    ISSUER,
                    &T::SetTokenConf {
                        token: t,
                        setting: bit,
                    },
                )
                .unwrap();
        }
        open(&mut w.nodes[A], t).unwrap();
        w.tokens[A].push(t);
        w.nodes[A]
            .deposit_and_send(ALICE, t, 10, &chain_id(B), BOB)
            .unwrap();
        w.check();
    }
    let e = w.nodes[A]
        .tx(|n| send(n, ALICE, 999, 10, &chain_id(B), BOB, 1))
        .unwrap_err();
    assert_eq!(text(e), "token not found");
}

#[test]
fn send_refuses_what_makes_no_sense() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let a = &mut w.nodes[A];
    assert_eq!(
        text(
            a.deposit_and_send(ALICE, t, 10, &chain_id(A), BOB)
                .unwrap_err()
        ),
        "that is this chain: name another chain"
    );
    assert_eq!(
        text(
            a.tx(|n| send(n, ALICE, t, 0, &chain_id(B), BOB, 1))
                .unwrap_err()
        ),
        "amount must be more than zero"
    );
    assert_eq!(
        text(
            a.deposit_and_send(ALICE, t, 10, &chain_id(B), 0)
                .unwrap_err()
        ),
        "name the account that is to receive"
    );
    // More than the sender's deposit holds: the token ledger's own refusal.
    assert_eq!(
        text(
            a.tx(|n| send(n, ALICE, t, 10, &chain_id(B), BOB, 1))
                .unwrap_err()
        ),
        "insufficient balance"
    );
    a.pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 10)
        .unwrap();
    assert_eq!(
        text(
            a.tx(|n| send(n, ALICE, t, 11, &chain_id(B), BOB, 1))
                .unwrap_err()
        ),
        "insufficient balance"
    );
    // Nobody sends out of somebody else's deposit.
    assert_eq!(
        text(
            a.tx(|n| send(n, BOB, t, 10, &chain_id(B), BOB, 1))
                .unwrap_err()
        ),
        "insufficient balance"
    );
    assert!(a.outbox.is_empty());
    // A chain no channel leads to.
    // A chain this one holds no channel for.
    a.pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 10)
        .unwrap();
    assert_eq!(
        a.tx(|n| send(n, ALICE, t, 10, &[9; 32], BOB, 1)),
        Err(Error::NoEndorsedChannel)
    );
    w.check();
}

#[test]
fn the_bridge_takes_from_a_deposit_only_in_its_owners_send_and_never_from_a_balance() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    w.nodes[B].take_out(BOB, wt).unwrap();
    // The bridge is the wrapped token's issuer and has no right over a
    // holder's balance: the token is unrecallable from its creation.
    let e = w.nodes[B]
        .pay(BRIDGE, wt, Addr::own(BOB), Addr::own(BRIDGE), 1)
        .unwrap_err();
    assert_eq!(e, Error::Token(tokens_core::Error::Unauthorized));
    // Nor can anybody but the bridge move what is in a vault.
    let vault = vault(BRIDGE, &chain_id(B));
    for who in [ALICE, BOB, ISSUER] {
        assert!(w.nodes[A].pay(who, t, vault, Addr::own(who), 1).is_err());
    }
    w.check();
}

// ---- the channel: the endorsed one and no other ----

const NONE_ENDORSED: &str =
    "this chain's producers have endorsed no channel to that chain, and bridge uses no other";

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
    let e = w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap_err();
    assert_eq!(text(e), NONE_ENDORSED);
    assert_eq!(
        w.nodes[A].l.own(ALICE, t),
        100_000,
        "nothing left her balance"
    );
    assert!(w.nodes[A].outbox.is_empty() && w.nodes[A].listening.is_empty());

    // A's producers endorse their channel for B: A sends. B's have not
    // endorsed theirs for A: the Lock, proven on B on either channel, is
    // refused. It stays locked, on its way.
    assert!(w.nodes[A].endorse(&channel_id(A, B, 0)));
    w.nodes[A]
        .deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 3)
        .unwrap();
    for v in [0, 1] {
        let before = w.nodes[B].clone();
        assert_eq!(
            w.receive_over(A, 0, B, &channel_id(B, A, v)),
            Err(No::Bridge(Error::NoEndorsedChannel))
        );
        assert!(w.nodes[B].same(&before));
    }
    assert!(w.nodes[B].wrapped.is_empty() && w.nodes[B].listening.is_empty());
    assert_eq!(w.quantities(A, t, B), (100, 0, 100, 0));
    w.check();
    // Nor does B send its own tokens to A.
    assert_eq!(
        w.nodes[B].deposit_and_send(BOB, u, 5, &chain_id(A), ALICE),
        Err(Error::NoEndorsedChannel)
    );

    // B's producers endorse: THE SAME MESSAGE is received then, on that
    // channel and no other.
    assert!(w.nodes[B].endorse(&channel_id(B, A, 0)));
    let msg = w.nodes[A].outbox[0].clone();
    refused(&mut w, B, &msg, &channel_id(B, A, 1), reason::WRONG_CHANNEL);
    assert_eq!(reason::words(reason::WRONG_CHANNEL), "this chain accepts transfers from that chain only on the channel its producers endorsed, and this came on another");
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(w.quantities(A, t, B), (100, 100, 0, 0));
    w.check();

    // An endorsement is for good: relay refuses a second for the chain.
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 1)));
    assert!(!w.nodes[B].endorse(&channel_id(B, A, 0)));
    assert_eq!(
        w.nodes[B].endorsed_for(&chain_id(A)),
        Some(channel_id(B, A, 0))
    );
}

#[test]
fn the_bridge_declares_the_endorsed_channel_to_relay_when_it_sends_and_when_it_first_receives() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    assert!(
        w.nodes.iter().all(|n| n.listening.is_empty()),
        "nothing is declared before the bridge has anything to do with a chain"
    );

    // A SEND ALONE declares the channel of the chain it sends to: the
    // bridge is listening for the notice, should the transfer be voided.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(
        w.nodes[A].listening,
        [(chain_id(B), channel_id(A, B, 0))].into()
    );
    // A second send declares nothing new, and is not refused for it.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.nodes[A].listening.len(), 1);

    // B's bridge never sent to A nor received from it: its FIRST RECEIVE declares.
    assert!(w.nodes[B].listening.is_empty());
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    assert_eq!(
        w.nodes[B].listening,
        [(chain_id(A), channel_id(B, A, 0))].into()
    );
    // A receive that is refused declares nothing: it keeps nothing.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 5, &chain_id(C), NOBODY)
        .unwrap();
    let msg = w.nodes[A].outbox[2].clone();
    refused(&mut w, C, &msg, &channel_id(C, A, 0), reason::NO_ACCOUNT);
    assert!(w.nodes[C].listening.is_empty());
    // Anybody has the bridge declare, with `listen`.
    assert_eq!(w.nodes[C].listen(&chain_id(A)), Ok(channel_id(C, A, 0)));
    assert_eq!(w.nodes[C].listen(&chain_id(A)), Ok(channel_id(C, A, 0)));
    assert_eq!(
        w.nodes[C].listening,
        [(chain_id(A), channel_id(C, A, 0))].into()
    );
    w.check();
}

#[test]
fn attack_a_token_cannot_be_forged_over_a_false_channel_and_sent_home_into_the_vault() {
    // The two chains endorse channel 0 for each other. 1000 of A's token
    // is locked for B, and bob holds the wrapped token.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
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
    let expired = Msg {
        expires: w.nodes[B].now,
        ..msg.clone()
    };
    assert_eq!(w.nodes[B].void(&expired, &hers), Err(RelayNo::NotDeclared));
    // Nothing was minted: no second wrapped token, no more of the first,
    // nothing in her deposit. So there is nothing for her to send home.
    assert_eq!(w.nodes[B].wrapped.len(), 1);
    assert_eq!(
        (w.nodes[B].supply(real), issued(&w.nodes[B], real)),
        (1000, 1000)
    );
    assert_eq!(w.nodes[B].l.at(real, &deposit(BRIDGE, mallory)), 0);
    let e = w.nodes[B]
        .tx(|n| send(n, mallory, real, 1000, &chain_id(A), mallory, 1))
        .unwrap_err();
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
    w.nodes[B]
        .tx(|n| send(n, BOB, real, 1000, &chain_id(A), BOB, 1))
        .unwrap();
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
    w.nodes[A]
        .deposit_and_send(ALICE, t, 500, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 30, &chain_id(B), BOB)
        .unwrap();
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
    // Relay's marks are under the one channel the bridge listens on for that chain.
    assert_eq!(
        w.nodes[B].processed.keys().copied().collect::<Vec<_>>(),
        [(first, 0), (first, 1)]
    );
    w.check();

    // The same for a Return at home: released once, on the endorsed channel.
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 200, &chain_id(A), ALICE, 1))
        .unwrap();
    let home = w.nodes[B].outbox[0].clone();
    refused(
        &mut w,
        A,
        &home,
        &channel_id(A, B, 1),
        reason::WRONG_CHANNEL,
    );
    assert_eq!(
        w.receive_over(B, 0, A, &channel_id(A, B, 0)),
        Ok(Outcome::Applied)
    );
    refused(
        &mut w,
        A,
        &home,
        &channel_id(A, B, 1),
        reason::WRONG_CHANNEL,
    );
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
fn a_chain_whose_id_shares_a_vaults_8_bytes_is_refused() {
    // A vault's tag is the first 8 bytes of a chain id, as one number.
    assert_eq!(
        vault_tag(&chain_id(B)),
        u64::from_be_bytes(chain_id(B)[..8].try_into().unwrap())
    );
    // CHAINS WHOSE IDS DIFFER IN THOSE BYTES HAVE EACH THEIR OWN VAULT:
    // in the last of the eight, too.
    let mut near = chain_id(B);
    near[7] ^= 1;
    assert_ne!(vault_tag(&chain_id(B)), vault_tag(&near));
    assert_ne!(vault(BRIDGE, &chain_id(B)), vault(BRIDGE, &near));
    assert_ne!(vault_tag(&chain_id(A)), vault_tag(&chain_id(B)));
    // Chain C's id was ground to share them with chain B's (it differs
    // from the ninth byte on); A's producers endorsed both.
    let mut w = all_endorsed(3);
    let mut twin = chain_id(B);
    twin[8..].copy_from_slice(&[0x77; 24]);
    w.rename(C, twin);
    assert_eq!(vault(BRIDGE, &chain_id(B)), vault(BRIDGE, &twin));
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 900, &chain_id(B), BOB)
        .unwrap();
    // No send to the twin: it would lock into B's vault.
    let e = w.nodes[A]
        .deposit_and_send(ALICE, t, 5, &twin, BOB)
        .unwrap_err();
    assert_eq!(text(e), "another chain already uses this vault");
    assert_eq!(w.nodes[A].l.own(ALICE, t), 99_100);
    // And the twin's producers cannot have a Return paid out of it, nor a
    // "voided" Lock refunded out of it.
    let msg = Msg {
        from_chain: twin,
        ..forged(C, A, 100, return_bytes(A, t, 900, BOB))
    };
    refused(&mut w, A, &msg, &channel_id(A, C, 0), reason::VAULT_TAKEN);
    // (The twin's notice is recorded, as any proven notice is: under the
    // twin's channel. Its refund finds the vault another chain's.)
    let body = w.nodes[A].outbox[0].body.clone();
    let notice = Msg {
        from_chain: twin,
        ..forged_notice(C, A, 101, 0, hash(&body))
    };
    assert_eq!(
        offer(&mut w, A, &notice, &channel_id(A, C, 0)),
        Ok(Outcome::Voided)
    );
    no_refund(
        &mut w,
        A,
        &channel_id(A, C, 0),
        0,
        &body,
        reason::VAULT_SHORT,
    );
    assert_eq!(w.nodes[A].locked(t, &chain_id(B)), 900);
    // B's own Return is paid. A wrapped token is keyed by the whole chain
    // id, so the twin's tokens arriving on A are their own.
    w.carry_all(A, B);
    let u = w.home_token(C);
    let v = w.home_token(B);
    w.nodes[C]
        .deposit_and_send(ALICE, u, 10, &chain_id(A), BOB)
        .unwrap();
    w.nodes[B]
        .deposit_and_send(ALICE, v, 20, &chain_id(A), BOB)
        .unwrap();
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
    w.nodes[A]
        .deposit_and_send(ALICE, t, 90_000, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(w.nodes[B].token(wt).unwrap().max_issued, SUPPLY);
    let mut moved = 90_000;
    for round in 0..40 {
        // Home: taken back into the pool on B, released on A.
        w.nodes[B]
            .tx(|n| send(n, BOB, wt, 90_000, &chain_id(A), ALICE, 1))
            .unwrap();
        w.check();
        assert_eq!(w.receive(B, round, A), Ok(Outcome::Applied));
        w.check();
        // And there again: out of the pool on B. Nothing is minted.
        w.nodes[A]
            .tx(|n| send(n, ALICE, t, 90_000, &chain_id(B), BOB, 1))
            .unwrap();
        w.check();
        assert_eq!(w.receive(A, round + 1, B), Ok(Outcome::Applied));
        w.check();
        moved += 90_000;
        let info = w.nodes[B].token(wt).unwrap();
        assert_eq!(
            info.issued, 90_000,
            "round {round}: issued is the most that ever circulated at once"
        );
        assert!(info.issued <= SUPPLY);
        assert_eq!(w.quantities(A, t, B), (90_000, 90_000, 0, 0));
    }
    assert!(
        moved > 9 * SUPPLY,
        "{moved} went to B in all: far past the most the token can ever be issued"
    );
    assert_eq!(w.nodes[B].l.state.totals[&wt].retired, 0);
}

#[test]
fn why_the_bridge_does_not_burn_minting_and_burning_uses_a_tokens_issuance_up_for_good() {
    // The token rule alone: a token's issued total only grows. So an
    // issuer that mints on every arrival and burns on every return runs
    // out, though nothing of the token is left anywhere.
    let mut n = Node::new(chain_id(A));
    let token =
        n.l.push(
            ISSUER,
            &T::Create {
                precision: 2,
                max_issued: 1000,
                flags: WRAPPED_FLAGS,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    let mut trips = 0;
    let stopped = loop {
        match n.l.push(
            ISSUER,
            &T::Mint {
                token,
                amount: 300,
                memo: String::new(),
            },
        ) {
            Ok(_) => {}
            Err(e) => break e,
        }
        n.l.push(
            ISSUER,
            &T::Burn {
                token,
                amount: 300,
                memo: String::new(),
            },
        )
        .unwrap();
        trips += 1;
        assert!(trips < 100);
    };
    assert_eq!(trips, 3);
    assert_eq!(stopped.message(), "max issued supply exceeded");
    let totals = n.l.state.totals[&token];
    assert_eq!(
        (
            totals.issued,
            totals.retired,
            totals.issued - totals.retired
        ),
        (900, 900, 0),
        "nothing circulates, and 300 more can never be minted"
    );
}

// ---- expiry ----

#[test]
fn a_transfer_is_received_until_the_second_before_it_expires_and_never_after() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    for _ in 0..2 {
        w.nodes[A]
            .deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 3)
            .unwrap();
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
    assert_eq!(
        w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 0),
        Err(Error::TooFewDays)
    );
    assert_eq!(
        text(Error::TooFewDays),
        "a transfer is given at least a day to be received"
    );
    assert_eq!(
        w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 23),
        Err(RELAY_REFUSED)
    );
    assert_eq!(w.nodes[A].relay_said, Some(RelayNo::Days));
    assert_eq!(
        w.nodes[A].deposit_and_send_for(ALICE, t, 1, &chain_id(B), BOB, 22),
        Ok(2)
    );
    assert_eq!(
        w.nodes[A].l.own(ALICE, t),
        100_000 - 201,
        "what was refused took nothing"
    );
}

// ---- the body: relay proves a hash, and the bridge checks the bytes ----

/// A transfer's body with something in it changed.
fn altered(body: &[u8], change: impl Fn(&mut BridgePayload)) -> Vec<u8> {
    let mut message = payload::unpack(body).unwrap();
    change(&mut message);
    payload::pack(&message).unwrap()
}

/// A Lock's body with one member changed.
fn other_lock(body: &[u8], change: impl Fn(&mut Lock)) -> Vec<u8> {
    altered(body, |message| match message {
        BridgePayload::Lock(lock) => change(lock),
        BridgePayload::Return(_) => panic!("a Lock"),
    })
}

#[test]
fn a_body_that_does_not_hash_to_the_record_is_refused() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let record = w.nodes[A].outbox[0].clone();
    let on_b = channel_id(B, A, 0);
    let mallory = USERS[3];
    // A TRUE RECORD, really proven, and beside it a body of the carrier's
    // choosing: a larger amount; another receiver; one byte changed;
    // a byte more; a byte less; nothing.
    let mut one_byte = record.body.clone();
    *one_byte.last_mut().unwrap() ^= 1;
    let mut longer = record.body.clone();
    longer.push(0);
    let others = [
        other_lock(&record.body, |l| l.amount = 100_000),
        other_lock(&record.body, |l| l.receiver = mallory),
        other_lock(&record.body, |l| l.sender = Some(mallory)),
        one_byte,
        longer,
        record.body[..record.body.len() - 1].to_vec(),
        vec![],
    ];
    for other in &others {
        refused_with(&mut w, B, &record, &on_b, other, reason::NOT_THE_BODY);
        assert!(
            w.nodes[B].processed.is_empty(),
            "relay's mark went with the refusal"
        );
        assert!(w.nodes[B].wrapped.is_empty());
        assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
        w.check();
    }
    assert_eq!(
        reason::words(reason::NOT_THE_BODY),
        "this is not the transfer that was sent"
    );
    // THE SAME RECORD WITH ITS TRUE BODY is then received.
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(
        (
            w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)),
            w.nodes[B].l.at(wt, &deposit(BRIDGE, mallory))
        ),
        (1000, 0)
    );
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
    // (Once relay has processed the record, any body beside it answers
    // Nothing: nothing is done, and nothing is read.)
    assert_eq!(w.receive_with(A, 0, B, &others[0]), Ok(Outcome::Nothing));

    // THE SAME FOR A NOTICE: a true notice record with a body naming
    // another number, or another hash, records nothing.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 50, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 60, &chain_id(B), BOB)
        .unwrap();
    w.pass(DAY);
    let notice = w.void(A, 1, B).unwrap();
    let n = w.nodes[B].outbox[notice].clone();
    let on_a = channel_id(A, B, 0);
    for other in [
        payload::Voided {
            seq: 2,
            bodyHash: w.nodes[A].outbox[1].body_hash,
        },
        payload::Voided {
            seq: 1,
            bodyHash: w.nodes[A].outbox[2].body_hash,
        },
    ] {
        refused_with(
            &mut w,
            A,
            &n,
            &on_a,
            &payload::pack_voided(&other),
            reason::NOT_THE_BODY,
        );
    }
    assert!(w.nodes[A].voided.is_empty());
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    w.check();
}

#[test]
fn without_its_body_a_transfer_is_neither_received_nor_refunded_and_stays_on_its_way() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let record = w.nodes[A].outbox[0].clone();
    // NOBODY BRINGS THE BODY. There is no call without one: with no bytes,
    // or with the record's hash in their place, it is not received.
    refused_with(
        &mut w,
        B,
        &record,
        &channel_id(B, A, 0),
        &[],
        reason::NOT_THE_BODY,
    );
    refused_with(
        &mut w,
        B,
        &record,
        &channel_id(B, A, 0),
        &record.body_hash,
        reason::NOT_THE_BODY,
    );
    // It expires, and is voided: relay needs no body for that. The notice
    // comes home and is recorded.
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    // NOR REFUNDED with any other bytes: none; the hash; the notice's own body.
    let on_a = channel_id(A, B, 0);
    let notice_body = w.nodes[B].outbox[notice].body.clone();
    for bytes in [&[][..], &record.body_hash[..], &notice_body[..]] {
        no_refund(&mut w, A, &on_a, 0, bytes, reason::NOT_THE_BODY);
    }
    // The amount stays locked, on its way, until somebody brings the body.
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    assert_eq!(w.nodes[A].voided[&(on_a, 0)].paid, false);
    w.check();
}

// ---- voided, and refunded ----

#[test]
fn a_lock_not_received_in_time_is_voided_its_notice_recorded_at_home_and_its_sender_refunded_from_the_vault(
) {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(
        (w.nodes[A].l.own(ALICE, t), w.quantities(A, t, B)),
        (99_000, (1000, 0, 1000, 0))
    );
    let body = w.nodes[A].outbox[0].body.clone();
    // Nobody carries it. A day on it has expired.
    w.pass(DAY);
    assert_eq!(w.receive(A, 0, B), Err(No::Relay(RelayNo::Expired)));
    // The bridge on B has had nothing to do with A: it has declared no
    // channel, and relay voids only on the channel the service declared.
    assert_eq!(w.void(A, 0, B), Err(RelayNo::NotDeclared));
    // Anybody has it declare, and voids: with the record alone.
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    assert_eq!(
        w.nodes[B].processed[&(channel_id(B, A, 0), 0)],
        Mark::Voided
    );
    assert_eq!(
        w.nodes[B].voids[&(channel_id(B, A, 0), 0)],
        (BRIDGE, hash(&body)),
        "relay kept who sent it and its body hash: no body"
    );
    // VOIDED, the amount is still locked and still on its way.
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
    // The notice: relay's own record home, whose body is the voided
    // record's number and its body hash.
    let n = w.nodes[B].outbox[notice].clone();
    assert_eq!(
        (n.from_service, n.to_service, n.to_chain, n.expires),
        (RELAY, BRIDGE, chain_id(A), w.nodes[B].now + 22 * DAY)
    );
    assert_eq!(
        payload::unpack_voided(&n.body),
        Some(payload::Voided {
            seq: 0,
            bodyHash: hash(&body)
        })
    );
    assert_eq!(n.body_hash, hash(&n.body));

    // Carried home (by anybody): THE VOID IS RECORDED, under the channel
    // it was accepted on. Nothing is paid yet: it is still on its way.
    let on_a = channel_id(A, B, 0);
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    assert_eq!(
        w.nodes[A].voided,
        [(
            (on_a, 0),
            VoidedRow {
                chain: chain_id(B),
                hash: hash(&body),
                paid: false
            }
        )]
        .into()
    );
    assert_eq!(
        w.nodes[A].events.last(),
        Some(&Event::Voided {
            channel: on_a,
            seq: 0,
            to_chain: chain_id(B)
        })
    );
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 0);
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();

    // REFUND, by anybody who brings the body (the model's call names no
    // caller: the rule asks for none): THE SENDER has it, in her deposit.
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)), 0);
    assert_eq!(
        w.nodes[A].events.last(),
        Some(&Event::Refunded {
            channel: on_a,
            seq: 0,
            to_chain: chain_id(B),
            token: t,
            amount: 1000,
            sender: ALICE
        })
    );
    assert_eq!(w.nodes[A].voided[&(on_a, 0)].paid, true);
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
fn a_return_not_received_in_time_is_voided_and_its_sender_given_the_wrapped_token_back_from_the_pool(
) {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // Bob sends 300 home; nobody carries it.
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 2))
        .unwrap();
    let body = w.nodes[B].outbox[0].body.clone();
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), w.quantities(A, t, B)),
        (300, (1000, 700, 0, 300))
    );
    w.pass(2 * DAY);
    // (A's bridge sent to B: it is listening already.)
    let notice = w.void(B, 0, A).unwrap();
    assert_eq!(w.quantities(A, t, B), (1000, 700, 0, 300));
    w.check();
    // The notice, carried to B, is recorded; nothing moves.
    let on_b = channel_id(B, A, 0);
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Voided));
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), w.quantities(A, t, B)),
        (300, (1000, 700, 0, 300))
    );
    w.check();
    // The refund: out of the pool, into BOB's deposit. Nothing is minted.
    assert_eq!(w.nodes[B].refund(&on_b, 0, &body), Ok(Outcome::Refunded));
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)),
        (0, 1000)
    );
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(
        w.nodes[B].events.last(),
        Some(&Event::Refunded {
            channel: on_b,
            seq: 0,
            to_chain: chain_id(A),
            token: wt,
            amount: 300,
            sender: BOB
        })
    );
    // Nothing was released at home.
    assert_eq!(
        (
            w.nodes[A].locked(t, &chain_id(B)),
            w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE))
        ),
        (1000, 0)
    );
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
}

#[test]
fn a_voided_return_is_refunded_by_minting_what_the_pool_has_since_given_to_others() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    // 1. Bob sends 300 home: it goes into the pool on B. Nobody carries it.
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 2))
        .unwrap();
    let body = w.nodes[B].outbox[0].body.clone();
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)),
        (300, 1000)
    );
    // 2. A Lock of 250 arrives on B and is PAID OUT OF THAT POOL.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 250, &chain_id(B), USERS[2])
        .unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)),
        (50, 1000)
    );
    assert_eq!(w.quantities(A, t, B), (1250, 950, 0, 300));
    w.check();
    // 3. The Return expires and is voided at home; its notice is recorded on B.
    w.pass(2 * DAY);
    let notice = w.void(B, 0, A).unwrap();
    w.check();
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Voided));
    w.check();
    // ITS REFUND STILL SUCCEEDS: the 50 the pool has, and 250 MINTED (the
    // original is still locked at home for it).
    assert_eq!(
        w.nodes[B].refund(&channel_id(B, A, 0), 0, &body),
        Ok(Outcome::Refunded)
    );
    assert_eq!(
        (w.nodes[B].l.at(wt, &pool(BRIDGE)), issued(&w.nodes[B], wt)),
        (0, 1250)
    );
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.quantities(A, t, B), (1250, 1250, 0, 0));
    assert!(issued(&w.nodes[B], wt) <= SUPPLY);
    w.check();
}

/// What a person's history shows of a token: the bridge's transfers into
/// or out of that person's holding, as (amount, memo).
fn history_of(n: &Node, token: Tid, account: Account) -> Vec<(Amount, String)> {
    let holding = deposit(BRIDGE, account);
    n.moved
        .iter()
        .filter(|m| m.0 == token && (m.1 == holding || m.2 == holding))
        .map(|m| (m.3, m.4.clone()))
        .collect()
}

#[test]
fn what_arrives_is_one_movement_of_the_whole_amount_named_by_the_network_it_is_from() {
    let mut w = all_endorsed(2);
    w.nodes[B]
        .network_names
        .insert(chain_id(A), "open-net".to_string());
    let t = w.home_token(A);
    // 1. Nothing in the pool: all 400 is issued, INTO THE POOL, and given
    // out of it as one transfer.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 400, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(
        history_of(&w.nodes[B], wt, BOB),
        vec![(400, "from open-net".to_string())]
    );
    w.check();
    // 2. Bob sends 400 home (the pool has 400), then 700 arrives for Carol:
    // 400 OF THE POOL AND 300 ISSUED, and her history has ONE entry of 700.
    let carol = USERS[2];
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 400, &chain_id(A), ALICE, 2))
        .unwrap();
    assert_eq!(
        history_of(&w.nodes[B], wt, BOB).last().unwrap(),
        &(400, "to open-net".to_string())
    );
    w.nodes[A]
        .deposit_and_send(ALICE, t, 700, &chain_id(B), carol)
        .unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(
        history_of(&w.nodes[B], wt, carol),
        vec![(700, "from open-net".to_string())]
    );
    assert_eq!(
        (
            w.nodes[B].l.at(wt, &pool(BRIDGE)),
            w.nodes[B].l.at(wt, &Addr::own(BRIDGE)),
            issued(&w.nodes[B], wt)
        ),
        (0, 0, 700)
    );
    // What the bridge issued went bridge -> pool, and nowhere else.
    let own = Addr::own(BRIDGE);
    assert!(w.nodes[B]
        .moved
        .iter()
        .filter(|m| m.1 == own)
        .all(|m| m.2 == pool(BRIDGE) && m.4 == memo::ISSUED));
    w.check();
    // 3. The Return is voided at home: Bob's refund is one movement too
    // (the pool has nothing: all of it issued into the pool first).
    let body = w.nodes[B].outbox[0].body.clone();
    w.pass(2 * DAY);
    let notice = w.void(B, 0, A).unwrap();
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Voided));
    assert_eq!(
        w.nodes[B].refund(&channel_id(B, A, 0), 0, &body),
        Ok(Outcome::Refunded)
    );
    assert_eq!(
        history_of(&w.nodes[B], wt, BOB).last().unwrap(),
        &(
            400,
            "returned: not received on open-net in time".to_string()
        )
    );
    assert_eq!(history_of(&w.nodes[B], wt, BOB).len(), 3);
    w.check();
}

#[test]
fn a_memo_names_no_network_where_none_is_confirmed_and_cuts_a_long_name_never_its_words() {
    assert_eq!(memo::from(""), "from another network");
    assert_eq!(memo::to(""), "to another network");
    assert_eq!(
        memo::returned(""),
        "returned: not received on another network in time"
    );
    let long = "n".repeat(200);
    for text in [memo::from(&long), memo::to(&long), memo::returned(&long)] {
        assert_eq!(text.len(), memo::MOST);
    }
    assert!(memo::from(&long).starts_with("from n"));
    assert!(
        memo::returned(&long).starts_with("returned: not received on n")
            && memo::returned(&long).ends_with("n in time")
    );
    // Cut on a whole character.
    assert!(memo::from(&"é".repeat(60)).len() <= memo::MOST);
}

#[test]
fn the_totals_of_a_network_and_token_count_every_crossing_each_way_and_the_day_of_the_last() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let tally = |transfers: u64, units: u128| Tally { transfers, units };
    // Nothing crossed: all zero, on both.
    assert_eq!(w.nodes[A].totals(&chain_id(B), t), Totals::default());
    // 1. Two transfers A -> B on one day: counted as SENT on A when they leave, as RECEIVED on B when they arrive.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 400, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 100, &chain_id(B), BOB)
        .unwrap();
    let day = (w.nodes[A].now / DAY) as u32;
    assert_eq!(
        w.nodes[A].totals(&chain_id(B), t),
        Totals {
            sent: tally(2, 500),
            day,
            sent_that_day: tally(2, 500),
            ..Totals::default()
        }
    );
    let wt_none = w.wrapped_on(B, A, t);
    assert_eq!(wt_none, None);
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();
    assert_eq!(
        w.nodes[B].totals(&chain_id(A), wt),
        Totals {
            received: tally(2, 500),
            day,
            received_that_day: tally(2, 500),
            ..Totals::default()
        }
    );
    // 2. THE NEXT DAY one goes back: the day's figures are of that day; the totals keep everything.
    w.pass(DAY);
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 2))
        .unwrap();
    assert_eq!(
        w.nodes[B].totals(&chain_id(A), wt),
        Totals {
            sent: tally(1, 300),
            received: tally(2, 500),
            day: day + 1,
            sent_that_day: tally(1, 300),
            ..Totals::default()
        }
    );
    // 3. NOT RECEIVED IN TIME, voided and given back: it stays counted as sent, and is counted as returned.
    let body = w.nodes[B].outbox[0].body.clone();
    w.pass(2 * DAY);
    let notice = w.void(B, 0, A).unwrap();
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Voided));
    assert_eq!(
        w.nodes[B].refund(&channel_id(B, A, 0), 0, &body),
        Ok(Outcome::Refunded)
    );
    let after = w.nodes[B].totals(&chain_id(A), wt);
    assert_eq!(
        (after.sent, after.returned, after.received),
        (tally(1, 300), tally(1, 300), tally(2, 500))
    );
    // (It came back two days later: the day is that day, on which nothing was sent or received.)
    assert_eq!(
        (after.day, after.sent_that_day, after.received_that_day),
        (day + 3, tally(0, 0), tally(0, 0))
    );
    // A refused transaction counts nothing.
    let before = w.nodes[A].totals(&chain_id(B), t);
    assert!(w.nodes[A]
        .tx(|n| send(n, ALICE, t, 0, &chain_id(B), BOB, 7))
        .is_err());
    assert_eq!(w.nodes[A].totals(&chain_id(B), t), before);
    // Amounts are 128 bits wide: the largest 64-bit amount, many times, is exact.
    let mut big = Totals::default();
    for _ in 0..3 {
        big = big.with(Crossing::Sent, u64::MAX, 5);
    }
    assert_eq!(big.sent, tally(3, 3 * (u64::MAX as u128)));
    w.check();
}

#[test]
fn two_notices_of_one_void_record_once_and_one_refund_pays() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let body = w.nodes[A].outbox[0].body.clone();
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let (on_a, on_b) = (channel_id(A, B, 0), channel_id(B, A, 0));
    let first = w.void(A, 0, B).unwrap();
    // Anybody has relay send the notice again, at any time: another
    // record, with the same body. By channel and number.
    let second = w.nodes[B].notify(&on_b, 0).unwrap();
    let third = w.nodes[B].notify(&on_b, 0).unwrap();
    assert_eq!(
        w.nodes[B]
            .outbox
            .iter()
            .map(|m| (m.seq, m.from_service))
            .collect::<Vec<_>>(),
        [(0, RELAY), (1, RELAY), (2, RELAY)]
    );
    assert!(w.nodes[B]
        .outbox
        .iter()
        .all(|m| m.body == w.nodes[B].outbox[0].body));
    assert_eq!(w.nodes[B].notify(&on_b, 7), Err(RelayNo::NotVoided));
    assert_eq!(
        w.nodes[B].notify(&channel_id(B, A, 1), 0),
        Err(RelayNo::NotVoided)
    );
    // The second arrives first: recorded. The others: nothing, and nothing fails.
    assert_eq!(w.receive(B, second, A), Ok(Outcome::Voided));
    w.check();
    let recorded = w.nodes[A].voided.clone();
    for other in [first, third] {
        assert_eq!(w.receive(B, other, A), Ok(Outcome::Nothing));
    }
    assert_eq!(w.nodes[A].voided, recorded);
    assert_eq!(
        w.nodes[A]
            .events
            .iter()
            .filter(|e| matches!(e, Event::Voided { .. }))
            .count(),
        1
    );
    // ONE REFUND PAYS. A second answers Nothing, and nothing fails; so
    // does a notice that comes after.
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Refunded));
    let before = w.nodes[A].clone();
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Nothing));
    assert!(w.nodes[A].same(&before));
    let fourth = w.nodes[B].notify(&on_b, 0).unwrap();
    assert_eq!(w.receive(B, fourth, A), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Nothing));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(
        w.nodes[A]
            .events
            .iter()
            .filter(|e| matches!(e, Event::Refunded { .. }))
            .count(),
        1
    );
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
}

#[test]
fn refund_is_refused_before_a_notice_with_another_body_and_while_it_cannot_be_paid_then_pays_the_sender_once(
) {
    let mut w = all_endorsed(2);
    let t = freezable(&mut w);
    let on_a = channel_id(A, B, 0);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let body = w.nodes[A].outbox[0].body.clone();

    // BEFORE ANY NOTICE: while it can still be received; expired; voided
    // on B, its notice not yet home.
    no_refund(&mut w, A, &on_a, 0, &body, reason::NOT_VOIDED);
    w.pass(DAY);
    no_refund(&mut w, A, &on_a, 0, &body, reason::NOT_VOIDED);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    no_refund(&mut w, A, &on_a, 0, &body, reason::NOT_VOIDED);
    assert_eq!(reason::words(reason::NOT_VOIDED), "that transfer cannot be given back yet: this chain has not been told that it was not received");
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    // Another number; the other channel of that chain.
    no_refund(&mut w, A, &on_a, 1, &body, reason::NOT_VOIDED);
    no_refund(
        &mut w,
        A,
        &channel_id(A, B, 1),
        0,
        &body,
        reason::NOT_VOIDED,
    );

    // ANOTHER BODY, or the true one altered in one member.
    let mallory = USERS[3];
    let notice_body = w.nodes[B].outbox[notice].body.clone();
    let mut longer = body.clone();
    longer.push(0);
    let others = [
        other_lock(&body, |l| l.amount = 1001),
        other_lock(&body, |l| l.amount = 999),
        other_lock(&body, |l| l.receiver = mallory),
        other_lock(&body, |l| l.sender = Some(mallory)),
        other_lock(&body, |l| l.sender = None),
        other_lock(&body, |l| l.token.token += 1),
        other_lock(&body, |l| l.token.home = chain_id(B)),
        other_lock(&body, |l| l.precision = 3),
        other_lock(&body, |l| l.maxIssued += 1),
        ret(A, t, 1000, BOB, Some(ALICE)),
        lock(A, t, 1, mallory, Some(mallory)),
        longer,
        body[..body.len() - 1].to_vec(),
        notice_body,
        vec![],
    ];
    for other in &others {
        no_refund(&mut w, A, &on_a, 0, other, reason::NOT_THE_BODY);
    }

    // THE VAULT IS FROZEN by the token's issuer: refused; nothing is lost.
    let the_vault = vault(BRIDGE, &chain_id(B));
    w.nodes[A].freeze(t, &the_vault, true).unwrap();
    no_refund(&mut w, A, &on_a, 0, &body, reason::FROZEN);
    w.nodes[A].freeze(t, &the_vault, false).unwrap();
    // THE SENDER'S DEPOSIT is frozen (it holds something).
    w.nodes[A]
        .pay(ALICE, t, Addr::own(ALICE), deposit(BRIDGE, ALICE), 1)
        .unwrap();
    w.nodes[A].freeze(t, &deposit(BRIDGE, ALICE), true).unwrap();
    no_refund(&mut w, A, &on_a, 0, &body, reason::FROZEN);
    w.nodes[A]
        .freeze(t, &deposit(BRIDGE, ALICE), false)
        .unwrap();
    // THE SENDER IS NOT AN ACCOUNT now.
    w.nodes[A].l.accounts.remove(&ALICE);
    no_refund(&mut w, A, &on_a, 0, &body, reason::SENDER_GONE);
    w.nodes[A].l.accounts.insert(ALICE);
    // Weeks on, all of it still stands: the row does not expire.
    w.pass(60 * DAY);
    assert_eq!(
        w.nodes[A].voided[&(on_a, 0)],
        VoidedRow {
            chain: chain_id(B),
            hash: hash(&body),
            paid: false
        }
    );
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();

    // THEN MADE: to THE SENDER (her deposit had 1), whoever calls.
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Refunded));
    assert_eq!(
        (
            w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)),
            w.nodes[A].l.at(t, &deposit(BRIDGE, BOB)),
            w.nodes[A].l.at(t, &deposit(BRIDGE, mallory))
        ),
        (1001, 0, 0)
    );
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
    // A SECOND answers Nothing, whatever is brought; nothing is paid twice.
    let before = w.nodes[A].clone();
    for bytes in [&body, &others[0], &others[14]] {
        assert_eq!(w.nodes[A].refund(&on_a, 0, bytes), Ok(Outcome::Nothing));
        assert!(w.nodes[A].same(&before));
    }
}

#[test]
fn a_notice_that_expired_unreceived_is_sent_again_and_is_never_voided() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let body = w.nodes[A].outbox[0].body.clone();
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();
    let the_notice = w.nodes[B].outbox[notice].clone();
    let (on_a, on_b) = (channel_id(A, B, 0), channel_id(B, A, 0));
    // Weeks pass before anybody carries it: that notice has expired.
    w.pass(23 * DAY);
    assert_eq!(w.receive(B, notice, A), Err(No::Relay(RelayNo::Expired)));
    assert_eq!(w.nodes[A].void(&the_notice, &on_a), Err(RelayNo::IsANotice));
    assert!(w.nodes[A].voided.is_empty());
    // Anybody has relay send it AGAIN; carried home, it is recorded, and the refund is made.
    let again = w.nodes[B].notify(&on_b, 0).unwrap();
    assert_eq!(w.receive(B, again, A), Ok(Outcome::Voided));
    assert_eq!(w.nodes[A].refund(&on_a, 0, &body), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 1000);
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
}

#[test]
fn the_body_is_rebuilt_from_what_the_sender_knows_and_refunds() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let (on_a, on_b) = (channel_id(A, B, 0), channel_id(B, A, 0));
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    w.carry_all(A, B);
    let wt = w.wrapped_on(B, A, t).unwrap();

    // A LOCK: alice sent 777 of her token to bob on B. It was voided.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 777, &chain_id(B), BOB)
        .unwrap();
    // A RETURN: bob sent 300 of the wrapped token home, to alice. Voided too.
    w.nodes[B]
        .tx(|n| send(n, BOB, wt, 300, &chain_id(A), ALICE, 1))
        .unwrap();
    w.pass(DAY);
    let notice = w.void(A, 1, B).unwrap();
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    let notice = w.void(B, 0, A).unwrap();
    assert_eq!(w.receive(A, notice, B), Ok(Outcome::Voided));
    assert_eq!(w.quantities(A, t, B), (1777, 700, 777, 300));
    w.check();
    // NO LOG AT ALL: every event and every body is gone from both chains.
    for node in &mut w.nodes {
        node.events.clear();
    }
    let (kept_a, kept_b) = (
        w.nodes[A].outbox[1].body.clone(),
        w.nodes[B].outbox[0].body.clone(),
    );

    // The Lock's body, from the home chain, the token, its precision and
    // maximum as the ledger has them, the amount, the receiver, the sender.
    // A WRONG AMOUNT or A WRONG RECEIVER entered: refused, and nothing is harmed.
    for wrong in [
        lock_rebuilt(&w.nodes[A], t, 778, BOB, ALICE),
        lock_rebuilt(&w.nodes[A], t, 777, ALICE, ALICE),
        lock_rebuilt(&w.nodes[A], t, 777, BOB, BOB),
    ] {
        no_refund(&mut w, A, &on_a, 1, &wrong, reason::NOT_THE_BODY);
    }
    let rebuilt = lock_rebuilt(&w.nodes[A], t, 777, BOB, ALICE);
    assert_eq!(rebuilt, kept_a, "byte for byte what was sent");
    assert_eq!(w.nodes[A].refund(&on_a, 1, &rebuilt), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 777);
    w.check();

    // The Return's, from the home chain, the HOME token, the amount, the
    // receiver, the sender.
    for wrong in [
        return_rebuilt(chain_id(A), t, 301, ALICE, BOB),
        return_rebuilt(chain_id(A), t, 300, BOB, BOB),
        return_rebuilt(chain_id(A), t + 7, 300, ALICE, BOB),
        return_rebuilt(chain_id(B), t, 300, ALICE, BOB),
    ] {
        no_refund(&mut w, B, &on_b, 0, &wrong, reason::NOT_THE_BODY);
    }
    let rebuilt = return_rebuilt(chain_id(A), t, 300, ALICE, BOB);
    assert_eq!(rebuilt, kept_b);
    assert_eq!(w.nodes[B].refund(&on_b, 0, &rebuilt), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[B].l.at(wt, &deposit(BRIDGE, BOB)), 1000);
    assert_eq!(w.quantities(A, t, B), (1000, 1000, 0, 0));
    w.check();
}

#[test]
fn attack_a_notice_forged_on_a_false_channel_cannot_take_the_true_voids_place() {
    // A holds two channels for chain B's id: channel 0, endorsed, of B's
    // true producers; channel 1, MALLORY'S, with producers that are hers.
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    let mallory = USERS[3];
    let (endorsed, hers) = (channel_id(A, B, 0), channel_id(A, B, 1));
    // Alice's Lock, message 0 for B, is not received, and is voided there.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let body = w.nodes[A].outbox[0].body.clone();
    w.pass(DAY);
    w.nodes[B].listen(&chain_id(A)).unwrap();
    let notice = w.void(A, 0, B).unwrap();

    // BEFORE THE TRUE NOTICE IS HOME, mallory has hers proven on her
    // channel: that message 0 was voided, naming THE HASH OF A BODY OF
    // HERS (the same amount, refunded to her). Were it recorded where the
    // true one goes, she would be paid and alice never.
    let her_body = other_lock(&body, |l| l.sender = Some(mallory));
    let her_notice = forged_notice(B, A, 500, 0, hash(&her_body));
    refused(&mut w, A, &her_notice, &hers, reason::WRONG_CHANNEL);
    // REFUSED BEFORE ANYTHING IS WRITTEN: no row, under either channel.
    assert!(w.nodes[A].voided.is_empty() && w.nodes[A].processed.is_empty());
    no_refund(&mut w, A, &hers, 0, &her_body, reason::NOT_VOIDED);
    no_refund(&mut w, A, &endorsed, 0, &her_body, reason::NOT_VOIDED);

    // The true notice, on the endorsed channel, is recorded.
    assert_eq!(w.receive(B, notice, A), Ok(Outcome::Voided));
    assert_eq!(
        w.nodes[A].voided.keys().copied().collect::<Vec<_>>(),
        [(endorsed, 0)]
    );
    // Hers again, after: still refused, still nothing under her channel.
    refused(&mut w, A, &her_notice, &hers, reason::WRONG_CHANNEL);
    // `refund` naming her channel is refused, with either body; and her
    // body is not the one the true row names.
    no_refund(&mut w, A, &hers, 0, &her_body, reason::NOT_VOIDED);
    no_refund(&mut w, A, &hers, 0, &body, reason::NOT_VOIDED);
    no_refund(&mut w, A, &endorsed, 0, &her_body, reason::NOT_THE_BODY);

    // AND WERE A ROW UNDER HER CHANNEL THERE ALL THE SAME (put straight
    // into the table here: no call writes it), `refund` on it pays
    // nothing: it is not the channel the bridge accepts for that chain.
    for seq in [0, 9] {
        w.nodes[A].voided.insert(
            (hers, seq),
            VoidedRow {
                chain: chain_id(B),
                hash: hash(&her_body),
                paid: false,
            },
        );
    }
    for seq in [0, 9] {
        no_refund(&mut w, A, &hers, seq, &her_body, reason::WRONG_CHANNEL);
        no_refund(&mut w, A, &hers, seq, &body, reason::WRONG_CHANNEL);
    }
    assert_eq!(
        (
            w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)),
            w.nodes[A].locked(t, &chain_id(B))
        ),
        (0, 1000)
    );
    // Her rows are not the model's to account for: taken out again.
    for seq in [0, 9] {
        w.nodes[A].voided.remove(&(hers, seq));
    }
    w.check();

    // THE TRUE REFUND IS MADE: to alice.
    assert_eq!(
        w.nodes[A].refund(&endorsed, 0, &body),
        Ok(Outcome::Refunded)
    );
    assert_eq!(
        (
            w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)),
            w.nodes[A].l.at(t, &deposit(BRIDGE, mallory))
        ),
        (1000, 0)
    );
    assert_eq!(w.quantities(A, t, B), (0, 0, 0, 0));
    w.check();
}

#[test]
fn void_is_refused_by_relay_before_expiry_after_the_window_of_what_was_received_and_of_a_notice() {
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    for _ in 0..4 {
        w.nodes[A]
            .deposit_and_send_for(ALICE, t, 100, &chain_id(B), BOB, 2)
            .unwrap();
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
    assert_eq!(
        w.nodes[B].void(&msg, &channel_id(B, A, 1)),
        Err(RelayNo::NotDeclared)
    );
    assert_eq!(
        w.nodes[A].void(&msg, &channel_id(A, B, 0)),
        Err(RelayNo::NotForThisChain)
    );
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
    assert_eq!(
        w.nodes[A].void(&notice, &channel_id(A, B, 0)),
        Err(RelayNo::IsANotice)
    );
    // And what was voided cannot be received.
    w.nodes[B].now = expires - 1;
    assert_eq!(
        (w.receive(A, 1, B), w.receive(A, 2, B)),
        (Ok(Outcome::Nothing), Ok(Outcome::Nothing))
    );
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
    w.nodes[A]
        .deposit_and_send(ALICE, t, 300, &chain_id(B), BOB)
        .unwrap();
    w.nodes[A]
        .deposit_and_send(ALICE, t, 5000, &chain_id(C), BOB)
        .unwrap();
    w.carry_all(A, B);
    w.carry_all(A, C);
    let wt = w.wrapped_on(B, A, t).unwrap();
    let from_b = channel_id(A, B, 0);
    let locked = |w: &World| {
        (
            w.nodes[A].locked(t, &chain_id(B)),
            w.nodes[A].locked(t, &chain_id(C)),
        )
    };

    // A NOTICE FOR A REAL MESSAGE THAT WAS RECEIVED: alice's Lock 0 was
    // applied on B, and bob has the wrapped token. B's producers say it
    // was voided. A's bridge cannot know better: ALICE IS REFUNDED, though
    // the wrapped tokens exist.
    let real = w.nodes[A].outbox[0].body.clone();
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 100, 0, hash(&real)),
            &from_b
        ),
        Ok(Outcome::Voided)
    );
    assert_eq!(w.nodes[A].refund(&from_b, 0, &real), Ok(Outcome::Refunded));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, ALICE)), 300);
    assert_eq!(
        (locked(&w), w.nodes[B].supply(wt)),
        ((0, 5000), 300),
        "the vault for B is empty behind 300 wrapped on B"
    );

    // That is all of it: it was B's to ruin. A NOTICE NAMING THE HASH OF A
    // BODY THIS BRIDGE NEVER SENT (a number it has not reached) is
    // recorded, as any proven notice is: the bridge keeps no record of
    // what it sent. Its refund finds the vault for B empty, whatever the
    // vault for C holds.
    let (one, much) = (
        lock(A, t, 1, mallory, Some(mallory)),
        lock(A, t, 5000, mallory, Some(mallory)),
    );
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 101, 77, hash(&one)),
            &from_b
        ),
        Ok(Outcome::Voided)
    );
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 102, 78, hash(&much)),
            &from_b
        ),
        Ok(Outcome::Voided)
    );
    no_refund(&mut w, A, &from_b, 77, &one, reason::VAULT_SHORT);
    no_refund(&mut w, A, &from_b, 78, &much, reason::VAULT_SHORT);
    assert_eq!(locked(&w), (0, 5000));
    assert_eq!(w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), 0);
    // Chain C's side of the invariant still holds.
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C);
    assert_eq!((vault, supply + to_c + from_c), (5000, 5000));
    // B's notice cannot be proven on the channel for C; and a refund
    // naming the channel for C finds no such void.
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 103, 79, hash(&one)),
            &channel_id(A, C, 0)
        ),
        Err(No::Relay(RelayNo::NotThatChainsChannel))
    );
    no_refund(
        &mut w,
        A,
        &channel_id(A, C, 0),
        78,
        &much,
        reason::NOT_VOIDED,
    );

    // WHILE THE VAULT FOR B HOLDS SOMETHING, such a refund pays out of
    // it, to whoever the body names. Still at most what was sent to B.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 40, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.nodes[A].refund(&from_b, 77, &one), Ok(Outcome::Refunded));
    let rest = lock(A, t, 39, mallory, Some(mallory));
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 104, 80, hash(&rest)),
            &from_b
        ),
        Ok(Outcome::Voided)
    );
    assert_eq!(w.nodes[A].refund(&from_b, 80, &rest), Ok(Outcome::Refunded));
    assert_eq!(
        (w.nodes[A].l.at(t, &deposit(BRIDGE, mallory)), locked(&w)),
        (40, (0, 5000))
    );
    no_refund(&mut w, A, &from_b, 78, &much, reason::VAULT_SHORT);
    let (vault, supply, to_c, from_c) = w.quantities(A, t, C);
    assert_eq!((vault, supply + to_c + from_c), (5000, 5000));
}

#[test]
fn a_faulty_chains_notice_naming_a_false_hash_for_a_true_message_bars_its_refund() {
    // WHAT THE ROW'S KEY COSTS, pinned: chain B's producers (and only
    // they: it is on the endorsed channel) say alice's Lock 0 was voided,
    // naming a hash that is not its body's. The first notice of a number
    // is the one recorded: a true notice after it answers Nothing, and
    // alice's true body is not the one the row names. No body hashes to
    // it: nobody is paid. (No more than B's producers can do by never
    // voiding at all: it stays locked, on its way.)
    let mut w = all_endorsed(2);
    let t = w.home_token(A);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let body = w.nodes[A].outbox[0].body.clone();
    let from_b = channel_id(A, B, 0);
    assert_eq!(
        offer(&mut w, A, &forged_notice(B, A, 100, 0, [0x5a; 32]), &from_b),
        Ok(Outcome::Voided)
    );
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 101, 0, hash(&body)),
            &from_b
        ),
        Ok(Outcome::Nothing)
    );
    no_refund(&mut w, A, &from_b, 0, &body, reason::NOT_THE_BODY);
    assert_eq!(
        w.nodes[A].voided[&(from_b, 0)],
        VoidedRow {
            chain: chain_id(B),
            hash: [0x5a; 32],
            paid: false
        }
    );
    assert_eq!(w.quantities(A, t, B), (1000, 0, 1000, 0));
    w.check();
}

#[test]
fn a_refund_of_a_transfer_this_bridge_could_not_have_sent_there_is_refused() {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    let u = w.home_token(B);
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    w.nodes[B]
        .deposit_and_send(BOB, u, 500, &chain_id(A), ALICE)
        .unwrap();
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
        (lock(A, t, 5, BOB, Some(NOBODY)), reason::SENDER_GONE),
        (lock(A, t, 0, BOB, Some(ALICE)), reason::ZERO_AMOUNT),
        // More than the vault for that chain holds.
        (lock(A, t, 1001, BOB, Some(ALICE)), reason::VAULT_SHORT),
        // More of the wrapped token than can ever be issued.
        (ret(B, u, SUPPLY, BOB, Some(ALICE)), reason::PAST_MAXIMUM),
        // Not a transfer at all.
        (vec![0, 1, 2], reason::MALFORMED),
        (vec![], reason::MALFORMED),
    ];
    // B's producers say each was voided: every notice is recorded, and
    // every refund refused.
    for (i, (voided, why)) in cases.into_iter().enumerate() {
        let seq = 50 + i as u64;
        assert_eq!(
            offer(
                &mut w,
                A,
                &forged_notice(B, A, 100 + i as u64, seq, hash(&voided)),
                &from_b
            ),
            Ok(Outcome::Voided)
        );
        no_refund(&mut w, A, &from_b, seq, &voided, why);
    }
    // A notice that is not one.
    refused(
        &mut w,
        A,
        &Msg {
            from_service: RELAY,
            ..forged(B, A, 200, vec![1, 2, 3])
        },
        &from_b,
        reason::MALFORMED,
    );
    refused(
        &mut w,
        A,
        &Msg {
            from_service: RELAY,
            ..forged(B, A, 201, lock(A, t, 5, BOB, Some(ALICE)))
        },
        &from_b,
        reason::MALFORMED,
    );
    assert_eq!(
        reason::words(reason::NOT_OURS),
        "the voided transfer is not one this chain's bridge sent to that chain"
    );
    assert_eq!(
        reason::words(reason::NO_SENDER),
        "the voided transfer does not say who sent it"
    );
    assert!(w.nodes[A].voided.values().all(|row| !row.paid));
    w.check();
    // A Return of B's token that its producers say was voided: the wrapped
    // token is given out to its "sender" (B's own token: theirs to ruin).
    let theirs = ret(B, u, 7, ALICE, Some(BOB));
    assert_eq!(
        offer(
            &mut w,
            A,
            &forged_notice(B, A, 300, 90, hash(&theirs)),
            &from_b
        ),
        Ok(Outcome::Voided)
    );
    assert_eq!(
        w.nodes[A].refund(&from_b, 90, &theirs),
        Ok(Outcome::Refunded)
    );
    assert_eq!(w.nodes[A].l.at(wu, &deposit(BRIDGE, BOB)), 7);
}

// ---- names ----

/// The name the model's token ledger holds for a wrapped token on `on`.
fn named(w: &World, on: usize, token: Tid) -> Option<String> {
    w.nodes[on]
        .names
        .get(&token)
        .map(|name| payload::name_text(*name).expect("a name's code"))
}

/// A name's number.
fn nn(text: &str) -> u64 {
    let number = payload::name_number(text);
    assert_ne!(number, 0, "{text} is a name");
    number
}

/// [`wrapped_names`], as texts.
fn names_for(network: &str, home: &str) -> Vec<String> {
    wrapped_names(network, nn(home))
        .into_iter()
        .map(|name| payload::name_text(name).expect("a name's code"))
        .collect()
}

/// What the rule is held to for every list it gives: each a name of at
/// most 18 characters that ends in `-<home name>` WHOLE, with a network
/// part that is a cut of the network's (and a digit, after the first);
/// and THE LONGEST such cut: one more character of the network's part
/// would be no name.
fn held(network: &str, home: &str, names: &[String]) {
    let part = network_part(network);
    for (at, name) in names.iter().enumerate() {
        assert!(name.len() <= NAME_MOST, "{name}");
        let front = name
            .strip_suffix(&format!("-{home}"))
            .unwrap_or_else(|| panic!("{name} does not keep {home} whole"));
        let kept = match at {
            0 => front,
            _ => front
                .strip_suffix(|c: char| ('2'..='9').contains(&c))
                .unwrap_or_else(|| panic!("{name}: no digit")),
        };
        assert!(!kept.is_empty() && part.starts_with(kept), "{name}");
        if kept.len() < part.len() {
            let longer = format!("{}{}-{home}", &part[..kept.len() + 1], &front[kept.len()..]);
            assert_eq!(
                payload::name_number(&longer),
                0,
                "{name} is cut more than it must be: {longer} is a name"
            );
        }
    }
}

#[test]
fn a_wrapped_tokens_name_is_its_networks_part_a_hyphen_and_its_home_name_as_one_name() {
    // THE COMPOSITION, and the digits in their order.
    assert_eq!(
        names_for("open", "gold"),
        [
            "open-gold",
            "open2-gold",
            "open3-gold",
            "open4-gold",
            "open5-gold",
            "open6-gold",
            "open7-gold",
            "open8-gold",
            "open9-gold"
        ]
    );
    assert_eq!(names_for("closed-network", "psi")[0], "closed-psi");
    // The home name may have hyphens of its own: still one name (and here
    // one that needs more than 64 bits whole, so the network gives a letter).
    assert_eq!(payload::name_number("closed-usd-main"), 0);
    assert_eq!(names_for("closed-network", "usd-main")[0], "close-usd-main");
    // THE NETWORK PART: the first word of what the network calls itself, in lower case, from its first letter.
    for (network, part) in [
        ("open", "open"),
        ("Closed", "closed"),
        ("open-network", "open"),
        ("closed-network", "closed"),
        ("open.localhost", "open"),
        ("averyveryverylongname", "averyveryverylon"),
        ("42 Net2 x", "net2"),
        ("", ""),
        ("***", ""),
        ("7", ""),
    ] {
        assert_eq!(network_part(network), part, "{network}");
    }
    // A network whose name gives no part: no name.
    assert_eq!(names_for("***", "gold"), [] as [&str; 0]);
    assert_eq!(names_for("", "gold"), [] as [&str; 0]);
}

#[test]
fn the_network_part_is_cut_first_and_the_home_name_is_kept_whole() {
    // 18 CHARACTERS: sixteen of the network, a hyphen, one of the name fit; a name of two takes one from the network.
    let long = "ererererererererererer";
    assert_eq!(names_for(long, "e")[0], "erererererererer-e");
    assert_eq!(names_for(long, "er")[0], "ererererererere-er");
    // 64 BITS: most texts need more than a name's number long before 18 characters, and the cut is the same one.
    assert_eq!(names_for("averyveryverylongname", "a")[0], "averyveryver-a");
    assert_eq!(names_for("zqxjkvzqxjkv", "gold")[0], "zqxjk-gold");
    // A DIGIT NEEDS ROOM: the part gives it.
    assert_eq!(names_for("zqxjkvzqxjkv", "gold")[1], "zqx2-gold");
    assert_eq!(names_for("zqxjkvzqxjkv", "gold")[8], "zqx9-gold");
    // DOWN TO ONE CHARACTER, the home name still whole; and no digit where even one character with it is too much.
    assert_eq!(
        names_for("averyveryverylongname", "usd-savings"),
        ["a-usd-savings"]
    );
    for (network, home) in [
        (long, "e"),
        (long, "er"),
        ("averyveryverylongname", "a"),
        ("zqxjkvzqxjkv", "gold"),
        ("averyveryverylongname", "usd-savings"),
        ("open", "gold"),
        ("closed-network", "psi"),
    ] {
        let names = names_for(network, home);
        assert!(!names.is_empty(), "{network} {home}");
        held(network, home, &names);
    }
    // A HOME NAME THAT LEAVES NO ROOM for one character and a hyphen: no name (it is never cut).
    for home in [
        "ererererererererer",
        "inininininininini",
        "stestestestestest",
    ] {
        assert_eq!(names_for("open", home), [] as [&str; 0], "{home}");
    }
}

#[test]
fn a_number_that_is_no_names_code_is_no_name() {
    // What a name's number is: the text encodes back to it.
    assert_eq!(payload::name_text(nn("psi")).as_deref(), Some("psi"));
    assert_eq!(
        payload::name_text(nn("usd-savings")).as_deref(),
        Some("usd-savings")
    );
    // 0 is no name; 1 decodes to a text that is another number's (or none's); so does the number after psi's.
    for number in [payload::NO_NAME, 1, u64::MAX, nn("psi") + 1] {
        assert_eq!(payload::name_text(number), None, "{number}");
        assert_eq!(wrapped_names("open", number), [] as [u64; 0], "{number}");
    }
    // Texts that are no name have the number 0.
    for text in ["", "PSI", "1ab", "a--b", "a b", "abcdefghijklmnopqrs"] {
        assert_eq!(payload::name_number(text), payload::NO_NAME, "{text}");
    }

    // A SENDING BRIDGE does not send such a number as a name, and a token with no name is sent with none.
    let mut w = all_endorsed(2);
    let (odd, none) = (w.home_token(A), w.home_token(A));
    w.nodes[A].home_names.insert(odd, 1);
    w.nodes[B]
        .network_names
        .insert(chain_id(A), "open".to_string());
    for (at, token) in [odd, none].into_iter().enumerate() {
        w.nodes[A]
            .deposit_and_send(ALICE, token, 10, &chain_id(B), BOB)
            .unwrap();
        let Some(BridgePayload::Lock(lock)) = payload::unpack(&w.nodes[A].outbox[at].body) else {
            panic!("a Lock")
        };
        assert_eq!(lock.name, payload::NO_NAME);
        // Received all the same, and unnamed; nothing fails.
        assert_eq!(w.receive(A, at, B), Ok(Outcome::Applied));
        let wrapped = w.wrapped_on(B, A, token).unwrap();
        assert_eq!(named(&w, B, wrapped), None);
        assert_eq!(w.nodes[B].tx(|n| name(n, wrapped)), Ok(false));
    }
    w.check();
}

#[test]
fn a_lock_carries_the_home_tokens_name_and_issuer_as_the_bridge_read_them_and_the_wrapped_token_is_named_from_them(
) {
    let mut w = all_endorsed(3);
    let t = w.home_token(A);
    w.nodes[A].home_names.insert(t, nn("psi"));
    // B has proven what A calls itself; C has not.
    w.nodes[B]
        .network_names
        .insert(chain_id(A), "Open".to_string());
    w.nodes[A]
        .deposit_and_send(ALICE, t, 1000, &chain_id(B), BOB)
        .unwrap();
    let Some(BridgePayload::Lock(lock)) = payload::unpack(&w.nodes[A].outbox[0].body) else {
        panic!("a Lock")
    };
    assert_eq!(
        (payload::name_text(lock.name).as_deref(), lock.issuer),
        (Some("psi"), ISSUER)
    );
    assert_eq!(w.receive(A, 0, B), Ok(Outcome::Applied));
    let wt = w.wrapped_on(B, A, t).unwrap();
    // NAMED AT ITS FIRST ARRIVAL: the network's confirmed name, a hyphen, its home name.
    assert_eq!(named(&w, B, wt).as_deref(), Some("open-psi"));
    assert_eq!(
        w.nodes[B].heard[&wt],
        Heard {
            name: nn("psi"),
            issuer: ISSUER
        }
    );
    // A second arrival changes nothing (a name is given once).
    w.nodes[A]
        .deposit_and_send(ALICE, t, 5, &chain_id(B), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 1, B), Ok(Outcome::Applied));
    assert_eq!(named(&w, B, wt).as_deref(), Some("open-psi"));
    w.check();

    // THE NETWORK'S NAME NOT PROVEN YET (on C): received all the same, unnamed; named later by anyone, once it is.
    w.nodes[A]
        .deposit_and_send(ALICE, t, 7, &chain_id(C), BOB)
        .unwrap();
    assert_eq!(w.receive(A, 2, C), Ok(Outcome::Applied));
    let wc = w.wrapped_on(C, A, t).unwrap();
    assert_eq!(named(&w, C, wc), None);
    assert_eq!(w.nodes[C].tx(|n| name(n, wc)), Ok(false));
    w.nodes[C]
        .network_names
        .insert(chain_id(A), "open-network".to_string());
    assert_eq!(w.nodes[C].tx(|n| name(n, wc)), Ok(true));
    assert_eq!(
        named(&w, C, wc).as_deref(),
        Some("open-psi"),
        "the first word of the network's name"
    );
    // A token the bridge did not make is not named by it.
    assert_eq!(w.nodes[A].tx(|n| name(n, t)), Err(Error::NotWrapped));
    w.check();
}

/// `count` tokens of chain `from`, each called `home` there, sent to
/// chain `to` and received; the wrapped tokens, in order.
fn arrive(w: &mut World, from: usize, to: usize, home: &str, count: usize) -> Vec<Tid> {
    (0..count)
        .map(|_| {
            let token = w.home_token(from);
            w.nodes[from].home_names.insert(token, nn(home));
            w.nodes[from]
                .deposit_and_send(ALICE, token, 10, &chain_id(to), BOB)
                .unwrap();
            let seq = w.nodes[from].outbox.len() - 1;
            assert_eq!(w.receive(from, seq, to), Ok(Outcome::Applied));
            w.wrapped_on(to, from, token).unwrap()
        })
        .collect()
}

#[test]
fn a_name_the_bridge_already_has_gets_a_digit_2_to_9_and_after_those_the_token_stays_unnamed() {
    let mut w = all_endorsed(2);
    w.nodes[B]
        .network_names
        .insert(chain_id(A), "open".to_string());
    // TEN TOKENS OF ONE NETWORK, each called gold at home (ten issuers' names there, say).
    let golds = arrive(&mut w, A, B, "gold", 10);
    let names: Vec<_> = golds.iter().map(|token| named(&w, B, *token)).collect();
    assert_eq!(
        names[..9],
        [
            "open-gold",
            "open2-gold",
            "open3-gold",
            "open4-gold",
            "open5-gold",
            "open6-gold",
            "open7-gold",
            "open8-gold",
            "open9-gold"
        ]
        .map(|name| Some(name.to_string()))
    );
    // THE TENTH: received, and left unnamed; `name` says so and nothing fails.
    assert_eq!(names[9], None);
    assert_eq!(w.nodes[B].tx(|n| name(n, golds[9])), Ok(false));
    // The names already given do not move: a later arrival of the first changes nothing.
    assert_eq!(w.nodes[B].tx(|n| name(n, golds[0])), Ok(true));
    assert_eq!(named(&w, B, golds[0]).as_deref(), Some("open-gold"));
    w.check();
}

#[test]
fn two_tokens_of_one_network_have_one_network_part_and_one_home_name_from_two_networks_is_told_apart_by_a_digit(
) {
    let mut w = all_endorsed(3);
    // A and B both call themselves "open", as C has proven of each.
    w.nodes[C]
        .network_names
        .insert(chain_id(A), "open".to_string());
    w.nodes[C]
        .network_names
        .insert(chain_id(B), "Open-Network".to_string());
    // TWO TOKENS OF ONE NETWORK: the same part, by the same rule.
    let psi_a = arrive(&mut w, A, C, "psi", 1)[0];
    let gold_a = arrive(&mut w, A, C, "gold", 1)[0];
    assert_eq!(named(&w, C, psi_a).as_deref(), Some("open-psi"));
    assert_eq!(named(&w, C, gold_a).as_deref(), Some("open-gold"));
    // THE SAME HOME NAME FROM THE OTHER NETWORK: a digit, for that name only.
    let psi_b = arrive(&mut w, B, C, "psi", 1)[0];
    assert_eq!(named(&w, C, psi_b).as_deref(), Some("open2-psi"));
    // ITS OTHER TOKENS have the plain part: nothing here says "open2" is network B.
    let silver_b = arrive(&mut w, B, C, "silver", 1)[0];
    assert_eq!(named(&w, C, silver_b).as_deref(), Some("open-silver"));
    // A HOME NAME SO LONG THAT NO DIGIT HAS ROOM: one name only, the first to arrive has it, the other stays unnamed.
    assert_eq!(names_for("open", "usd-savings"), ["o-usd-savings"]);
    let savings_a = arrive(&mut w, A, C, "usd-savings", 1)[0];
    let savings_b = arrive(&mut w, B, C, "usd-savings", 1)[0];
    assert_eq!(named(&w, C, savings_a).as_deref(), Some("o-usd-savings"));
    assert_eq!(named(&w, C, savings_b), None);
    assert_eq!(w.nodes[C].tx(|n| name(n, savings_b)), Ok(false));
    // Which network each is of is the bridge's record, not its name.
    assert_eq!(w.nodes[C].homes[&psi_b].home_chain, chain_id(B));
    assert_eq!(w.nodes[C].homes[&psi_a].home_chain, chain_id(A));
    w.check();
}

// ---- the bytes ----

#[test]
fn the_bodies_bytes() {
    let token = TokenRef {
        home: [0xaa; 32],
        token: 7,
    };
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let lock = |sender| {
        BridgePayload::Lock(Lock {
            token,
            precision: 4,
            maxIssued: 1_000_000,
            amount: 10_0000,
            receiver: 0x0102030405060708,
            name: nn("psi"),
            issuer: 0x2122232425262728,
            sender,
        })
    };
    let ret = |sender| {
        BridgePayload::Return(Return {
            token,
            amount: 4_0000,
            receiver: 0x0102030405060708,
            sender,
        })
    };
    let all = [
        ("a Lock", lock(Some(0x1112131415161718))),
        ("a Return", ret(Some(0x1112131415161718))),
        ("a Lock with no sender", lock(None)),
        ("a Return with no sender", ret(None)),
    ];
    for (what, p) in &all {
        println!("{what}: {}", hex(&payload::pack(p).unwrap()));
    }
    // THE EXACT SIZES: the alternative's number, the record's fixed size
    // in one byte, then the record: 36 of the token, 1, 8, 8, 8, the 8 of
    // the name's number, 8 of the issuer (77); a sender adds its offset
    // (1) and its 8.
    assert_eq!(payload::pack(&all[2].1).unwrap().len(), 2 + 77);
    assert_eq!(payload::pack(&all[0].1).unwrap().len(), 2 + 78 + 8);
    // The name's number, least significant byte first, where the name is.
    assert_eq!(
        payload::pack(&all[0].1).unwrap()[2 + 61..2 + 69],
        nn("psi").to_le_bytes()
    );
    // WITH its sender: what every send carries.
    assert_eq!(hex(&payload::pack(&all[0].1).unwrap()), LOCK_WITH_SENDER);
    assert_eq!(hex(&payload::pack(&all[1].1).unwrap()), RETURN_WITH_SENDER);
    // Without one (no honest bridge sends this).
    assert_eq!(hex(&payload::pack(&all[2].1).unwrap()), LOCK_BEFORE_SENDER);
    assert_eq!(
        hex(&payload::pack(&all[3].1).unwrap()),
        RETURN_BEFORE_SENDER
    );
    for (_, p) in all {
        let bytes = payload::pack(&p).unwrap();
        assert_eq!(payload::unpack(&bytes), Some(p));
    }
    // An alternative this bridge does not know is not read.
    let mut unknown = payload::pack(&ret(None)).unwrap();
    unknown[0] = 2;
    assert_eq!(payload::unpack(&unknown), None);

    // A NOTICE's body: the voided record's number, and its body hash:
    // 40 bytes, and nothing before them.
    let notice = payload::Voided {
        seq: 42,
        bodyHash: [0xbb; 32],
    };
    let bytes = payload::pack_voided(&notice);
    println!("a notice: {}", hex(&bytes));
    assert_eq!(hex(&bytes), NOTICE);
    assert_eq!(bytes.len(), 40);
    assert_eq!(payload::unpack_voided(&bytes), Some(notice));
    // Cut short, or a byte more: not a notice.
    assert_eq!(payload::unpack_voided(&bytes[..39]), None);
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(payload::unpack_voided(&longer), None);
    // And a transfer's body is not a notice's, nor a notice's a transfer's.
    assert_eq!(
        payload::unpack_voided(&payload::pack(&ret(Some(1))).unwrap()),
        None
    );
    assert_eq!(payload::unpack(&bytes), None);
}

/// The bodies WITHOUT a sender: an absent trailing optional adds nothing
/// to them, and they are read as a message with no sender.
const LOCK_BEFORE_SENDER: &str = "004daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201ce5f2000000000002827262524232221";
const RETURN_BEFORE_SENDER: &str = "0134aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201";
// The alternative's number, the record's fixed size in one byte, the
// members in order; a sender that is there: its offset, then its number.
const LOCK_WITH_SENDER: &str = "004eaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa070000000440420f0000000000a0860100000000000807060504030201ce5f20000000000028272625242322214e1817161514131211";
const RETURN_WITH_SENDER: &str = "0135aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa07000000409c0000000000000807060504030201351817161514131211";
// The number, the 32 bytes of the hash.
const NOTICE: &str =
    "2a00000000000000bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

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

/// WHAT AN HONEST RUN'S BRIDGE MAY REFUSE A RECORD FOR: the channel is
/// not the endorsed one (a carrier's choice), no channel is endorsed yet,
/// the receiver is not an account now, the issuer has frozen the vault or
/// the deposit; and, only when the carrier brought ANOTHER BODY, that it
/// is not the body. Never because a vault is short, a token's issuance is
/// used up, or a message is not what an honest bridge sends.
fn honest(refusal: &No, true_body: bool) {
    if let No::Bridge(error) = refusal {
        let fine = matches!(
            error,
            Error::NoEndorsedChannel
                | Error::Refused(reason::WRONG_CHANNEL | reason::NO_ACCOUNT | reason::FROZEN)
        ) || (!true_body && *error == Error::Refused(reason::NOT_THE_BODY));
        assert!(
            fine,
            "between honest chains the bridge refused: {}",
            error.message()
        );
    }
}

/// A TRANSFER'S BODY REBUILT from the bridge's `sent` event WITHOUT ITS
/// `body`: what the sender knows (the chain, the token, the amount, the
/// receiver, itself), and what the ledger has of the token.
fn rebuilt_from_what_was_sent(node: &Node, to_chain: &ChainId, seq: u64) -> Vec<u8> {
    let sent = node
        .events
        .iter()
        .find(
            |e| matches!(e, Event::Sent { seq: s, to_chain: c, .. } if *s == seq && c == to_chain),
        )
        .expect("it was sent");
    let Event::Sent {
        token,
        amount,
        sender,
        receiver,
        locked,
        ..
    } = sent
    else {
        unreachable!()
    };
    if *locked {
        lock_rebuilt(node, *token, *amount, *receiver, *sender)
    } else {
        let home = node.homes[token];
        return_rebuilt(
            home.home_chain,
            home.home_token,
            *amount,
            *receiver,
            *sender,
        )
    }
}

/// Bytes that are not `body`: one byte of it changed, nothing, a byte
/// more, or its amount one more.
fn another_body(r: &mut Rng, body: &[u8]) -> Vec<u8> {
    let mut other = body.to_vec();
    match r.below(4) {
        0 if !other.is_empty() => {
            let at = r.below(other.len());
            other[at] ^= 1 << r.below(8);
        }
        1 => other.clear(),
        2 if payload::unpack(body).is_some() => {
            other = altered(body, |message| match message {
                BridgePayload::Lock(m) => m.amount += 1,
                BridgePayload::Return(m) => m.amount += 1,
            })
        }
        _ => other.push(0),
    }
    assert_ne!(other, body);
    other
}

/// Five HONEST chains, the last with an id ground to share its first 8
/// bytes with chain 0's; every two with two channels each way. No channel
/// is endorsed at the start; producers endorse channel 0 as the run goes
/// (and try to endorse a second, which relay refuses). THE CLOCK GOES ON:
/// transfers are given 1 to 22 days and expire. Carriers carry any
/// record to any chain on either channel, in any order, again and again,
/// with its body or with another; anybody voids, in and out of the
/// window, transfers and notices, received or not; anybody has a notice
/// sent again, the bridge declare, and a void refunded: with the body
/// from the log, with one rebuilt from what the sender knows, with
/// another, on either channel. Accounts come and go; an issuer freezes and unfreezes. Each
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
    twin[8..].copy_from_slice(&[0x77; 24]);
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
    let receivers = [
        USERS[0], USERS[1], USERS[2], USERS[3], USERS[0], USERS[1], NOBODY,
    ];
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
                match w.nodes[chain].deposit_and_send_for(
                    user,
                    token,
                    amount,
                    &chain_id(to),
                    r.pick(&receivers),
                    r.pick(&days),
                ) {
                    Ok(_) => count(counts, "sent: locked"),
                    Err(Error::NoEndorsedChannel) => {
                        count(counts, "send refused: no endorsed channel")
                    }
                    Err(Error::VaultTaken) => {
                        assert!(to == 0 || to == 4);
                        count(counts, "send refused: another chain already uses the vault");
                    }
                    Err(Error::Token(tokens_core::Error::Insufficient)) => {}
                    Err(Error::Token(tokens_core::Error::Frozen)) => {
                        count(counts, "send refused: the vault or the deposit is frozen")
                    }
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
                let to = if r.below(10) == 0 {
                    chain
                } else {
                    w.index_of(&msg.to_chain)
                };
                if to == from {
                    continue;
                }
                let v = (r.below(4) == 0) as u8;
                let before = w.nodes[to].clone();
                let kind = if msg.from_service == RELAY {
                    "a notice"
                } else {
                    "a transfer"
                };
                // One time in six the carrier brings ANOTHER BODY.
                let true_body = r.below(6) != 0;
                let body = if true_body {
                    msg.body.clone()
                } else {
                    another_body(&mut r, &msg.body)
                };
                let with = if true_body { "" } else { " with another body" };
                match w.nodes[to].receive(&msg, &channel_id(to, from, v), &body) {
                    Ok(outcome) => {
                        assert_eq!(v, 0, "acted on a channel that is not endorsed");
                        // Another body does nothing: at most relay says the record was processed.
                        assert!(
                            true_body || outcome == Outcome::Nothing,
                            "acted on a body the record does not name"
                        );
                        count(counts, format!("{kind} carried{with}: {outcome:?}"));
                    }
                    Err(refusal) => {
                        honest(&refusal, true_body);
                        assert!(
                            w.nodes[to].same(&before),
                            "a refused receive changed something"
                        );
                        count(counts, format!("{kind} carried{with}: {}", no(&refusal)));
                    }
                }
            }
            // Anybody asks relay to void a message, any message, where it
            // is for: expired or not, received or not, a notice or not.
            45..=51 => {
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
                        assert!(
                            w.nodes[to].same(&before),
                            "a refused void changed something"
                        );
                        count(counts, format!("void refused: {why:?}"));
                    }
                }
            }
            // Anybody has relay send a notice again.
            55..=57 => {
                let voids: Vec<(ChannelId, u64)> = w.nodes[chain].voids.keys().copied().collect();
                if voids.is_empty() {
                    assert_eq!(
                        w.nodes[chain].notify(&channel_id(chain, (chain + 1) % N, 0), 3),
                        Err(RelayNo::NotVoided)
                    );
                    continue;
                }
                let (on, seq) = r.pick(&voids);
                w.nodes[chain].notify(&on, seq).unwrap();
                count(counts, "a notice sent again");
            }
            // ANYBODY HAS A VOID REFUNDED: one recorded here, mostly; with
            // the body from the log, one rebuilt, or another; sometimes
            // naming the other channel, or a number nothing is recorded for.
            52..=54 => {
                let rows: Vec<((ChannelId, u64), VoidedRow)> = w.nodes[chain]
                    .voided
                    .iter()
                    .map(|(k, row)| (*k, *row))
                    .collect();
                let before = w.nodes[chain].clone();
                if rows.is_empty() || r.below(8) == 0 {
                    let of = (chain + 1 + r.below(N - 1)) % N;
                    let seq = 1000 + r.below(5) as u64;
                    assert_eq!(
                        w.nodes[chain].refund(&channel_id(chain, of, r.below(2) as u8), seq, &[]),
                        Err(Error::Refused(reason::NOT_VOIDED))
                    );
                    assert!(w.nodes[chain].same(&before));
                    count(counts, "refund refused: no notice of that void");
                    continue;
                }
                let ((channel, seq), row) = r.pick(&rows);
                let of = w.index_of(&row.chain);
                assert_eq!(
                    channel,
                    channel_id(chain, of, 0),
                    "a void was recorded under a channel that is not endorsed"
                );
                let logged = w.nodes[chain]
                    .outbox
                    .iter()
                    .find(|m| m.to_chain == row.chain && m.seq == seq && m.from_service == BRIDGE)
                    .expect("a void of a transfer that was sent")
                    .body
                    .clone();
                let rebuilt = rebuilt_from_what_was_sent(&w.nodes[chain], &row.chain, seq);
                assert_eq!(
                    rebuilt, logged,
                    "what the sender knows gives the body, byte for byte"
                );
                assert_eq!(hash(&logged), row.hash);
                let (how, body) = match r.below(4) {
                    0 => ("another body", another_body(&mut r, &logged)),
                    1 => ("the body from the log", logged),
                    _ => ("the body rebuilt", rebuilt),
                };
                // One time in eight on the other channel of that chain.
                if r.below(8) == 0 {
                    assert_eq!(
                        w.nodes[chain].refund(&channel_id(chain, of, 1), seq, &body),
                        Err(Error::Refused(reason::NOT_VOIDED))
                    );
                    assert!(w.nodes[chain].same(&before));
                    count(counts, "refund refused: on the other channel");
                    continue;
                }
                match w.nodes[chain].refund(&channel, seq, &body) {
                    Ok(Outcome::Refunded) => {
                        assert!(!row.paid && how != "another body");
                        count(counts, format!("refunded, with {how}"));
                    }
                    Ok(Outcome::Nothing) => {
                        assert!(row.paid && w.nodes[chain].same(&before));
                        count(counts, "refund: Nothing (made before)");
                    }
                    Ok(other) => panic!("refund: {other:?}"),
                    Err(Error::Refused(why)) => {
                        assert!(
                            !row.paid && w.nodes[chain].same(&before),
                            "a refused refund changed something"
                        );
                        match why {
                            reason::NOT_THE_BODY => assert_eq!(how, "another body"),
                            reason::SENDER_GONE | reason::FROZEN => assert_ne!(how, "another body"),
                            _ => panic!(
                                "between honest chains a refund was refused: {}",
                                reason::words(why)
                            ),
                        }
                        count(counts, format!("refund refused: {}", reason::words(why)));
                    }
                    Err(e) => panic!("refund: {e:?}"),
                }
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
                let (own, dep) = (
                    node.l.own(user, wt.local),
                    node.l.at(wt.local, &deposit(BRIDGE, user)),
                );
                if own + dep == 0 {
                    continue;
                }
                let third = (0..N).find(|n| {
                    *n != chain
                        && chain_id(*n) != wt.home_chain
                        && node.endorsed_for(&chain_id(*n)).is_some()
                });
                let to_chain = match third {
                    Some(third) if r.below(6) == 0 => chain_id(third),
                    _ => wt.home_chain,
                };
                let (receiver, given) = (r.pick(&receivers), r.pick(&days));
                let done = if dep > 0 && r.below(2) == 0 {
                    let amount = 1 + r.below(dep as usize) as u64;
                    node.tx(|n| send(n, user, wt.local, amount, &to_chain, receiver, given))
                } else if own > 0 {
                    node.deposit_and_send_for(
                        user,
                        wt.local,
                        1 + r.below(own as usize) as u64,
                        &to_chain,
                        receiver,
                        given,
                    )
                } else {
                    continue;
                };
                match done {
                    Ok(_) => {
                        assert_eq!(to_chain, wt.home_chain);
                        count(
                            counts,
                            "sent: a wrapped token home, taken back into the pool",
                        );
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
                let did = w.nodes[chain].endorse(&channel_id(
                    chain,
                    of,
                    if had { r.below(2) as u8 } else { 0 },
                ));
                assert_eq!(did, !had);
                count(
                    counts,
                    if did {
                        "a channel endorsed"
                    } else {
                        "a second endorsement refused"
                    },
                );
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
                let addr = if r.below(2) == 0 {
                    vault(BRIDGE, &chain_id((chain + 1 + r.below(N - 1)) % N))
                } else {
                    deposit(BRIDGE, user)
                };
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
    // everything that can still be received is carried with its body;
    // what expires is voided within its window; every void's notice is
    // sent again and carried home, and its refund made.
    let pairs: Vec<(usize, usize)> = (0..N)
        .flat_map(|a| (0..N).map(move |b| (a, b)))
        .filter(|(a, b)| a != b)
        .collect();
    for &(a, b) in &pairs {
        w.nodes[a].endorse(&channel_id(a, b, 0));
        w.nodes[a].listen(&chain_id(b)).unwrap();
    }
    for chain in 0..N {
        w.nodes[chain].l.accounts.insert(flaky);
        let frozen: Vec<Addr> = w.nodes[chain]
            .l
            .state
            .rows
            .iter()
            .filter(|((token, _), row)| {
                *token == can_freeze[chain] && row.orders & tokens_core::orders::FROZEN != 0
            })
            .map(|((_, addr), _)| *addr)
            .collect();
        for addr in frozen {
            w.nodes[chain]
                .freeze(can_freeze[chain], &addr, false)
                .unwrap();
        }
    }
    for _half_day in 0..70 {
        for &(from, to) in &pairs {
            let to_id = w.nodes[to].id;
            let (on_to, on_from) = (channel_id(to, from, 0), channel_id(from, to, 0));
            // Transfers of `from` for `to` that relay there has not processed.
            for index in 0..w.nodes[from].outbox.len() {
                let msg = w.nodes[from].outbox[index].clone();
                if msg.to_chain != to_id
                    || msg.from_service != BRIDGE
                    || w.nodes[to].processed.contains_key(&(on_to, msg.seq))
                {
                    continue;
                }
                let now = w.nodes[to].now;
                if now < msg.expires {
                    // Still receivable: only an account that never is one refuses it now.
                    match w.receive(from, index, to) {
                        Ok(outcome) => assert_eq!(outcome, Outcome::Applied),
                        Err(refusal) => {
                            assert_eq!(refusal, No::Bridge(Error::Refused(reason::NO_ACCOUNT)))
                        }
                    }
                } else if now < msg.expires + VOID_WINDOW {
                    w.void(from, index, to).unwrap();
                }
            }
            // Every void made on `to` of a message of `from`, not yet
            // refunded there: its notice again, and carried home.
            let voids: Vec<u64> = w.nodes[to]
                .voids
                .keys()
                .filter(|(on, _)| *on == on_to)
                .map(|(_, seq)| *seq)
                .collect();
            for seq in voids {
                if w.nodes[from].refunded(&to_id, seq) {
                    continue;
                }
                if !w.nodes[from].voided.contains_key(&(on_from, seq)) {
                    let notice = w.nodes[to].notify(&on_to, seq).unwrap();
                    assert_eq!(w.receive(to, notice, from), Ok(Outcome::Voided));
                }
                let body = rebuilt_from_what_was_sent(&w.nodes[from], &to_id, seq);
                assert_eq!(
                    w.nodes[from].refund(&on_from, seq, &body),
                    Ok(Outcome::Refunded)
                );
            }
        }
        w.check();
        w.pass(DAY / 2);
    }
    // EVERY AMOUNT ENDED APPLIED OR REFUNDED, except what expired and was
    // not voided within its window: that stays locked (or in the pool),
    // on its way, for good.
    let (mut transfers, mut lost, mut lost_amount) = (0, 0, 0);
    for (from, node) in w.nodes.iter().enumerate() {
        for msg in node.outbox.iter().filter(|m| m.from_service == BRIDGE) {
            transfers += 1;
            let to_index = w.index_of(&msg.to_chain);
            let to = &w.nodes[to_index];
            let applied = to.applied.contains(&(msg.from_chain, msg.seq));
            let refunded = node.refunded(&msg.to_chain, msg.seq);
            assert!(!(applied && refunded), "applied AND refunded: {msg:?}");
            if applied || refunded {
                count(
                    counts,
                    if applied {
                        "in the end: applied"
                    } else {
                        "in the end: refunded"
                    },
                );
                continue;
            }
            assert!(
                !to.processed
                    .contains_key(&(channel_id(to_index, from, 0), msg.seq)),
                "processed, and neither applied nor refunded: {msg:?}"
            );
            assert!(
                to.now >= msg.expires + VOID_WINDOW,
                "neither applied nor refunded, and not past its window: {msg:?}"
            );
            count(
                counts,
                "in the end: LOST (expired, and not voided within its window)",
            );
            lost += 1;
            lost_amount += match payload::unpack(&msg.body).unwrap() {
                BridgePayload::Lock(m) => m.amount,
                BridgePayload::Return(m) => m.amount,
            };
        }
    }
    // Nothing was ever recorded under a channel that is not endorsed,
    // and every void recorded was refunded.
    for (n, node) in w.nodes.iter().enumerate() {
        for ((channel, _), row) in &node.voided {
            assert_eq!(*channel, channel_id(n, w.index_of(&row.chain), 0));
            assert!(row.paid);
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
        "a transfer carried with another body: Nothing",
        "a transfer carried with another body: bridge refused: this is not the transfer that was sent",
        "a notice carried: Voided",
        "a notice carried: Nothing",
        "refund: Nothing (made before)",
        "refund refused: no notice of that void",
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
        "a notice carried with another body: bridge refused: this is not the transfer that was sent",
        "refunded, with the body rebuilt",
        "refunded, with the body from the log",
        "refund refused: this is not the transfer that was sent",
        "refund refused: on the other channel",
        "refund refused: the token's issuer has frozen it",
        "refund refused: the one who sent the voided transfer is not an account here",
        "a transfer carried: bridge refused: the token's issuer has frozen it",
        "void refused: WindowPassed",
        "void refused: NotDeclared",
        "in the end: LOST (expired, and not voided within its window)",
    ] {
        assert!(counts.get(what).copied().unwrap_or(0) >= 1, "never: {what}");
    }
}
