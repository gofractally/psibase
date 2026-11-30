//! The invariant, and the rules.
//!
//! `query(n+1) == apply(query(n), events(n+1))`, for every account and
//! for a reader who is not signed in, over long random sequences of
//! actions, with the events taken through their bytes and through the
//! same audience check a node makes.

use crate::actions::Action;
use crate::events::{self, Audience, Event, Kind, Source};
use crate::ledger::{IconType, Ledger};
use crate::model::{MemLedger, Policy, SERVICE};
use crate::view::{read_token, snapshot, View};
use crate::{hook, token_flag, user_flag, Account, Amount, Error, Tid};
use std::collections::BTreeSet;

const ALICE: Account = 10;
const BOB: Account = 11;
const CAROL: Account = 12;
const DAVE: Account = 13;
const USERS: [Account; 4] = [ALICE, BOB, CAROL, DAVE];
const VETO: Account = 20;
const FEE: Account = 21;
const BAD: Account = 22;
const TREASURY: Account = 23;
const NOBODY: Account = 99; // does not exist

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend(USERS);
    l.accounts.extend([SERVICE, VETO, FEE, BAD, TREASURY]);
    l.policies.insert(
        VETO,
        Policy::Veto { hooks: hook::CREDIT | hook::DEBIT | hook::MINT | hook::BURN, blocked: DAVE },
    );
    l.policies.insert(FEE, Policy::Fee { treasury: TREASURY, one_in: 10 });
    l.policies.insert(BAD, Policy::BadSkip);
    l.files.insert([1; 32], 1000);
    l.files.insert([2; 32], 32 * 1024);
    l.files.insert([3; 32], 32 * 1024 + 1);
    l
}

fn memo() -> String {
    "m".to_string()
}

/// A token of `owner`'s with `amount` minted to the owner.
fn token(l: &mut MemLedger, owner: Account, amount: Amount) -> Tid {
    let id = l.push(owner, &Action::Create { precision: 4, max_issued: 1_000_000 }).unwrap().unwrap();
    if amount > 0 {
        l.push(owner, &Action::Mint { token: id, amount, memo: memo() }).unwrap();
    }
    id
}

fn credit(l: &mut MemLedger, from: Account, to: Account, token: Tid, amount: Amount) -> crate::Result<Option<Tid>> {
    l.push(from, &Action::Credit { token, to, amount, memo: memo() })
}

fn bal(l: &MemLedger, account: Account, token: Tid) -> Amount {
    l.balance(account, token).unwrap_or(0)
}

// ---- the rules ----

#[test]
fn credit_waits_unless_the_receiver_asked_otherwise() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    credit(&mut l, ALICE, BOB, t, 30).unwrap();
    assert_eq!((bal(&l, ALICE, t), bal(&l, BOB, t), l.pending(ALICE, BOB, t)), (70, 0, 30));
    assert!(matches!(l.events.last().unwrap().1, Event::Credited { .. }));

    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 10, memo: memo() }).unwrap();
    assert_eq!((bal(&l, BOB, t), l.pending(ALICE, BOB, t)), (10, 20));
    l.push(ALICE, &Action::Uncredit { token: t, to: BOB, amount: 500, memo: memo() }).unwrap();
    assert_eq!((bal(&l, ALICE, t), l.pending(ALICE, BOB, t)), (90, 0));

    // Accepting automatically is said for one token; there is no way to
    // say it for all: accepting a token is agreeing to its terms.
    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: true }).unwrap();
    credit(&mut l, ALICE, BOB, t, 5).unwrap();
    assert_eq!((bal(&l, BOB, t), l.pending(ALICE, BOB, t)), (15, 0));
    assert!(matches!(l.events.last().unwrap().1, Event::Transferred { .. }));
    // It does not carry over to another token.
    let other = token(&mut l, ALICE, 100);
    credit(&mut l, ALICE, BOB, other, 5).unwrap();
    assert_eq!((bal(&l, BOB, other), l.pending(ALICE, BOB, other)), (0, 5));
    // Nor can it be said for a token the account has not agreed to: it
    // has to accept that token once first.
    assert_eq!(
        l.push(BOB, &Action::SetAutoAccept { token: other, enabled: true }),
        Err(Error::NotAgreed)
    );

    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: false }).unwrap();
    credit(&mut l, ALICE, BOB, t, 5).unwrap();
    assert_eq!(l.pending(ALICE, BOB, t), 5);
    l.push(BOB, &Action::Reject { token: t, from: ALICE, memo: memo() }).unwrap();
    assert_eq!((bal(&l, ALICE, t), l.pending(ALICE, BOB, t)), (85, 0));
}

/// Agreeing to a token's terms and accepting it automatically are two
/// things. An account agrees once, by its own act; after that it accepts
/// each transfer itself, or says it accepts them all.
#[test]
fn agreeing_is_once_and_is_not_accepting_automatically() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    let agreed_events = |l: &MemLedger, who: Account| {
        l.events
            .iter()
            .filter(|(_, e)| matches!(e, Event::Agreed { account, token } if *account == who && *token == t))
            .count()
    };
    // Whoever makes the supply is bound by the terms.
    assert!(l.agreed(ALICE, t));
    assert_eq!(agreed_events(&l, ALICE), 1);

    // Being sent a token is not agreeing to it, and nobody can agree for
    // somebody else.
    credit(&mut l, ALICE, BOB, t, 30).unwrap();
    assert!(!l.agreed(BOB, t));
    assert_eq!(l.push(BOB, &Action::SetAutoAccept { token: t, enabled: true }), Err(Error::NotAgreed));
    // Turning it off needs no agreement.
    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: false }).unwrap();
    // An acceptance that fails agrees to nothing.
    assert_eq!(
        l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 31, memo: memo() }),
        Err(Error::Insufficient)
    );
    assert!(!l.agreed(BOB, t));

    // The first acceptance is the agreement, told to the account alone.
    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 10, memo: memo() }).unwrap();
    assert!(l.agreed(BOB, t));
    assert_eq!(agreed_events(&l, BOB), 1);
    let (audience, _) = l.events.iter().find(|(_, e)| matches!(e, Event::Agreed { account, .. } if *account == BOB)).unwrap();
    assert_eq!(*audience, Audience::of(&[BOB]));
    // Later acceptances accept a payment and say nothing more.
    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 10, memo: memo() }).unwrap();
    assert_eq!(agreed_events(&l, BOB), 1);
    // Having agreed does not make anything arrive by itself.
    credit(&mut l, ALICE, BOB, t, 5).unwrap();
    assert_eq!(l.pending(ALICE, BOB, t), 15);

    // Now the account may say it accepts this token automatically, and
    // may take that back; neither touches the agreement, and nor does
    // removing its settings for the token.
    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: true }).unwrap();
    credit(&mut l, ALICE, BOB, t, 5).unwrap();
    assert_eq!((bal(&l, BOB, t), l.pending(ALICE, BOB, t)), (25, 15));
    l.push(BOB, &Action::DelBalConf { token: t }).unwrap();
    assert!(l.agreed(BOB, t));
    credit(&mut l, ALICE, BOB, t, 5).unwrap();
    assert_eq!(l.pending(ALICE, BOB, t), 20);
    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: true }).unwrap();
    assert_eq!(agreed_events(&l, BOB), 1);

    // A view started before any of it and one started now agree.
    let fresh = snapshot(&l, BOB, 1, &BTreeSet::new());
    assert!(fresh.agreed.contains(&t));
    assert_eq!(View::from_bytes(&fresh.to_bytes()), Some(fresh));
}

#[test]
fn refusals() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    assert_eq!(credit(&mut l, ALICE, ALICE, t, 1), Err(Error::SelfTransfer));
    assert_eq!(credit(&mut l, ALICE, BOB, t, 0), Err(Error::ZeroAmount));
    assert_eq!(credit(&mut l, ALICE, BOB, t, 101), Err(Error::Insufficient));
    assert_eq!(credit(&mut l, ALICE, NOBODY, t, 1), Err(Error::NoSuchAccount));
    assert_eq!(credit(&mut l, ALICE, BOB, 77, 1), Err(Error::TokenNotFound));
    assert_eq!(credit(&mut l, BOB, ALICE, t, 1), Err(Error::Insufficient));
    let long = "x".repeat(81);
    assert_eq!(
        l.push(ALICE, &Action::Credit { token: t, to: BOB, amount: 1, memo: long }),
        Err(Error::MemoTooLong)
    );
    assert_eq!(l.push(BOB, &Action::Mint { token: t, amount: 1, memo: memo() }), Err(Error::NotOwner));
    assert_eq!(
        l.push(ALICE, &Action::Mint { token: t, amount: 1_000_000, memo: memo() }),
        Err(Error::SupplyExceeded)
    );
    assert_eq!(
        l.push(ALICE, &Action::Mint { token: t, amount: u64::MAX, memo: memo() }),
        Err(Error::SupplyExceeded)
    );
    assert_eq!(
        l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 1, memo: memo() }),
        Err(Error::Insufficient)
    );
    assert_eq!(
        l.push(ALICE, &Action::Uncredit { token: t, to: BOB, amount: 1, memo: memo() }),
        Err(Error::NothingPending)
    );
    assert_eq!(l.push(ALICE, &Action::Create { precision: 19, max_issued: 1 }), Err(Error::BadPrecision));
    assert_eq!(l.push(ALICE, &Action::Create { precision: 0, max_issued: 0 }), Err(Error::ZeroAmount));
    assert_eq!(l.push(ALICE, &Action::SetTokenConf { token: t, index: 3, enabled: true }), Err(Error::BadFlag));
    assert_eq!(l.push(ALICE, &Action::SetTokenConf { token: t, index: 200, enabled: true }), Err(Error::BadFlag));
    assert_eq!(l.push(ALICE, &Action::SetAutoAccept { token: 77, enabled: true }), Err(Error::TokenNotFound));
    assert_eq!(l.push(ALICE, &Action::SetSysToken { token: t }), Err(Error::Unauthorized));
    // A refused action leaves nothing behind.
    assert_eq!((bal(&l, ALICE, t), l.circulation(t)), (100, (100, 100)));
}

#[test]
fn burn_and_recall_reduce_supply() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    credit(&mut l, ALICE, BOB, t, 40).unwrap();
    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 30, memo: memo() }).unwrap();
    l.push(BOB, &Action::Hold { token: t, account: CAROL, amount: 10 }).unwrap();
    l.push(BOB, &Action::Burn { token: t, amount: 5, memo: memo() }).unwrap();
    let recall = |source| Action::Recall { token: t, from: BOB, source, amount: 3, memo: memo() };
    assert_eq!(l.push(BOB, &recall(Source::Balance)), Err(Error::NotOwner));
    l.push(ALICE, &recall(Source::Balance)).unwrap();
    l.push(ALICE, &recall(Source::Held(CAROL))).unwrap();
    l.push(
        ALICE,
        &Action::Recall { token: t, from: ALICE, source: Source::Pending(BOB), amount: 4, memo: memo() },
    )
    .unwrap();
    let tok = l.token(t).unwrap();
    assert_eq!((tok.issued, tok.burned), (100, 15));
    assert_eq!((bal(&l, BOB, t), l.held(BOB, CAROL, t), l.pending(ALICE, BOB, t)), (12, 7, 6));
    assert_eq!(l.circulation(t), (85, 85));

    l.push(ALICE, &Action::SetTokenConf { token: t, index: 1, enabled: true }).unwrap();
    assert_eq!(l.push(ALICE, &recall(Source::Balance)), Err(Error::Unrecallable));
    assert_eq!(
        l.push(ALICE, &Action::SetTokenConf { token: t, index: 1, enabled: false }),
        Err(Error::OneWayFlag)
    );
}

#[test]
fn untransferable_lets_only_the_owner_credit() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    credit(&mut l, ALICE, BOB, t, 10).unwrap();
    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 10, memo: memo() }).unwrap();
    l.push(ALICE, &Action::SetTokenConf { token: t, index: 0, enabled: true }).unwrap();
    assert_eq!(credit(&mut l, BOB, CAROL, t, 1), Err(Error::Untransferable));
    credit(&mut l, ALICE, CAROL, t, 1).unwrap();
    l.push(ALICE, &Action::SetTokenConf { token: t, index: 0, enabled: false }).unwrap();
    credit(&mut l, BOB, CAROL, t, 1).unwrap();
}

#[test]
fn a_custodian_holds_tokens_for_others() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    // Bob deposits with alice; alice records it as held for bob.
    assert_eq!(l.push(ALICE, &Action::Hold { token: t, account: ALICE, amount: 1 }), Err(Error::SelfTransfer));
    assert_eq!(l.push(ALICE, &Action::Hold { token: t, account: NOBODY, amount: 1 }), Err(Error::NoSuchAccount));
    assert_eq!(l.push(ALICE, &Action::Hold { token: t, account: BOB, amount: 0 }), Err(Error::ZeroAmount));
    assert_eq!(l.push(ALICE, &Action::Hold { token: t, account: BOB, amount: 101 }), Err(Error::Insufficient));
    l.push(ALICE, &Action::Hold { token: t, account: BOB, amount: 30 }).unwrap();
    l.push(ALICE, &Action::Hold { token: t, account: CAROL, amount: 20 }).unwrap();
    assert_eq!((bal(&l, ALICE, t), l.held(ALICE, BOB, t), l.held(ALICE, CAROL, t)), (50, 30, 20));
    // What is held for one depositor cannot be taken as another's.
    assert_eq!(
        l.push(ALICE, &Action::Release { token: t, account: CAROL, amount: 21 }),
        Err(Error::Insufficient)
    );
    // The depositor has no authority over it: only the custodian releases.
    assert_eq!(
        l.push(BOB, &Action::Release { token: t, account: BOB, amount: 1 }),
        Err(Error::Insufficient)
    );
    // A withdrawal: released to the custodian, then sent.
    l.push(ALICE, &Action::Release { token: t, account: BOB, amount: 30 }).unwrap();
    assert_eq!((bal(&l, ALICE, t), l.held(ALICE, BOB, t)), (80, 0));
    assert_eq!(l.circulation(t), (100, 100));
    // Both the custodian and the depositor are told, and nobody else.
    let (audience, event) = l.events.last().unwrap().clone();
    assert_eq!(audience, Audience::of(&[ALICE, BOB]));
    assert!(matches!(event, Event::Released { custodian: ALICE, account: BOB, amount: 30, .. }));
    // The depositor sees what is held for them.
    let carol = snapshot(&l, CAROL, 0, &BTreeSet::new());
    assert_eq!(carol.held.get(&(ALICE, CAROL, t)), Some(&20));
    assert!(carol.balances.is_empty());
}

#[test]
fn keep_zero_keeps_the_row_and_nothing_else_differs() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 10);
    l.push(ALICE, &Action::Burn { token: t, amount: 10, memo: memo() }).unwrap();
    assert_eq!(l.balance(ALICE, t), None);
    l.push(ALICE, &Action::Mint { token: t, amount: 10, memo: memo() }).unwrap();
    l.push(ALICE, &Action::SetKeepZero { token: 0, enabled: true }).unwrap();
    l.push(ALICE, &Action::Burn { token: t, amount: 10, memo: memo() }).unwrap();
    assert_eq!(l.balance(ALICE, t), Some(0));
    assert_eq!(snapshot(&l, ALICE, 0, &BTreeSet::new()).balances.len(), 0);
}

#[test]
fn icons() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 0);
    let set = |hash| Action::SetIcon { token: t, hash, kind: IconType::Png };
    assert_eq!(l.push(BOB, &set([1; 32])), Err(Error::NotOwner));
    assert_eq!(l.push(ALICE, &set([9; 32])), Err(Error::IconMissing));
    assert_eq!(l.push(ALICE, &set([3; 32])), Err(Error::IconTooLarge));
    l.push(ALICE, &set([2; 32])).unwrap();
    assert_eq!((l.icon(t), l.state.links[&t]), (Some([2; 32]), (IconType::Png, [2; 32])));
    l.push(ALICE, &Action::RemoveIcon { token: t }).unwrap();
    assert_eq!(l.push(ALICE, &Action::RemoveIcon { token: t }), Err(Error::NoIcon));
    assert!(l.state.links.is_empty());
}

#[test]
fn a_policy_can_refuse() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    l.push(ALICE, &Action::SetPolicy { token: t, policy: VETO }).unwrap();
    credit(&mut l, ALICE, BOB, t, 10).unwrap();
    assert_eq!(credit(&mut l, ALICE, DAVE, t, 10), Err(Error::PolicyRefused));
    // The receiving side of a direct transfer is asked about as a debit.
    l.push(ALICE, &Action::SetPolicy { token: t, policy: 0 }).unwrap();
    credit(&mut l, ALICE, DAVE, t, 10).unwrap();
    l.push(ALICE, &Action::SetPolicy { token: t, policy: VETO }).unwrap();
    assert_eq!(
        l.push(DAVE, &Action::Debit { token: t, from: ALICE, amount: 10, memo: memo() }),
        Err(Error::PolicyRefused)
    );
    // Locked: the owner can no longer take the policy off.
    l.push(ALICE, &Action::SetTokenConf { token: t, index: 2, enabled: true }).unwrap();
    assert_eq!(l.push(ALICE, &Action::SetPolicy { token: t, policy: 0 }), Err(Error::PolicyLocked));
    assert_eq!(l.push(BOB, &Action::SetPolicy { token: t, policy: 0 }), Err(Error::NotOwner));
}

#[test]
fn an_overriding_policy_acts_in_place_of_the_action() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    l.push(ALICE, &Action::SetPolicy { token: t, policy: FEE }).unwrap();
    credit(&mut l, ALICE, BOB, t, 50).unwrap();
    // The policy decided what left alice. It did not decide for the
    // receivers: its moves are offers, and wait like any credit.
    assert_eq!((bal(&l, ALICE, t), bal(&l, BOB, t), bal(&l, TREASURY, t)), (50, 0, 0));
    assert_eq!((l.pending(ALICE, BOB, t), l.pending(ALICE, TREASURY, t)), (45, 5));
    l.push(BOB, &Action::Debit { token: t, from: ALICE, amount: 45, memo: memo() }).unwrap();
    // A receiver that accepts this token directly gets it directly.
    l.push(BOB, &Action::SetAutoAccept { token: t, enabled: true }).unwrap();
    credit(&mut l, ALICE, BOB, t, 10).unwrap();
    assert_eq!((bal(&l, ALICE, t), bal(&l, BOB, t), l.pending(ALICE, TREASURY, t)), (40, 54, 6));
    assert_eq!(l.circulation(t), (100, 100));
    // If the policy's own moves fail, the action fails and nothing stays.
    assert_eq!(credit(&mut l, ALICE, BOB, t, 41), Err(Error::PolicyRefused));
    assert_eq!(bal(&l, ALICE, t), 40);

    // Only the policy may use the policy-only actions, and only for its token.
    let steal = Action::PolicyMove { token: t, from: BOB, to: CAROL, amount: 1, memo: memo() };
    assert_eq!(l.push(CAROL, &steal), Err(Error::NotPolicy));
    assert_eq!(l.push(ALICE, &steal), Err(Error::NotPolicy));
    let other = token(&mut l, ALICE, 10);
    assert_eq!(
        l.push(FEE, &Action::PolicyMint { token: other, to: FEE, amount: 1, memo: memo() }),
        Err(Error::NotPolicy)
    );
    // A policy that may move any balance and "unrecallable" exclude each other.
    assert_eq!(
        l.push(ALICE, &Action::SetTokenConf { token: t, index: 1, enabled: true }),
        Err(Error::OverrideNeedsRecallable)
    );
    l.push(ALICE, &Action::SetTokenConf { token: other, index: 1, enabled: true }).unwrap();
    assert_eq!(
        l.push(ALICE, &Action::SetPolicy { token: other, policy: FEE }),
        Err(Error::OverrideNeedsRecallable)
    );
}

#[test]
fn skip_needs_the_capability() {
    let mut l = ledger();
    let t = token(&mut l, ALICE, 100);
    l.push(ALICE, &Action::SetPolicy { token: t, policy: BAD }).unwrap();
    assert_eq!(credit(&mut l, ALICE, BOB, t, 1), Err(Error::PolicyMayNotSkip));
}

// ---- the bytes ----

#[test]
fn packed_events_carry_their_readers_and_read_back() {
    let ev = Event::TokenFlagsSet { token: 7, flags: 2 };
    let packed = events::pack(&Audience::of(&[ALICE, BOB]), &ev);
    let (audience, body) = events::unpack(&packed).unwrap();
    assert_eq!(audience, Audience::of(&[ALICE, BOB]));
    // The node writes the service and the kind bits into the body.
    let mut body = body.to_vec();
    body[2..10].copy_from_slice(&SERVICE.to_le_bytes());
    body[17] |= 1 << (ev.kind() as u8);
    assert_eq!(events::unpack_body(&body), Some((SERVICE, ev.clone())));

    let public = events::pack(&Audience::Public, &ev);
    assert_eq!(events::unpack(&public).unwrap().0, Audience::Public);
}

#[test]
fn malformed_bodies_are_refused() {
    let ev = Event::Credited { token: 1, creditor: ALICE, debitor: BOB, amount: 5, memo: memo() };
    let packed = events::pack(&Audience::of(&[ALICE]), &ev);
    let (_, body) = events::unpack(&packed).unwrap();
    assert!(events::unpack_body(body).is_some());
    for cut in 0..body.len() {
        assert_eq!(events::unpack_body(&body[..cut]), None, "cut at {cut}");
    }
    let mut longer = body.to_vec();
    longer.push(0);
    assert_eq!(events::unpack_body(&longer), None);
}

// ---- the invariant ----

use crate::model::fuzz::{likely_action, random_action, Cast, Rng};

const CAST: Cast = Cast {
    users: USERS,
    service: SERVICE,
    policies: [0, VETO, FEE, BAD, NOBODY],
    fee: FEE,
    treasury: TREASURY,
    nobody: NOBODY,
};

/// What a node does with a block's events for one connection, and what
/// the page does with what it is sent.
fn deliver(view: &mut View, block: u32, emitted: &[(Audience, Event)], l: &MemLedger) {
    let reader = (view.me != 0).then_some(view.me);
    let mut received = Vec::new();
    for (audience, event) in emitted {
        // Through the bytes, both ways, as on the wire.
        let packed = events::pack(audience, event);
        let (audience, body) = events::unpack(&packed).expect("the node accepts the event");
        if !audience.includes(reader) {
            continue;
        }
        let mut body = body.to_vec();
        body[2..10].copy_from_slice(&SERVICE.to_le_bytes());
        body[17] |= 1 << (event.kind() as u8);
        let (service, event) = events::unpack_body(&body).expect("the page reads the event");
        assert_eq!(service, SERVICE);
        received.push(event);
    }
    assert!(view.apply_block(block, &received), "{} was sent an event it could not apply", view.me);
    for id in view.missing_tokens() {
        view.supply_token(id, read_token(l, id).expect("a mentioned token exists"));
    }
}

fn run(seed: u64, blocks: u32, accepted_by_kind: &mut std::collections::BTreeMap<String, usize>) -> usize {
    let mut r = Rng(seed);
    let mut l = ledger();
    let mut tokens = vec![
        token(&mut l, ALICE, 500),
        token(&mut l, BOB, 500),
        token(&mut l, ALICE, 500),
    ];
    l.push(ALICE, &Action::SetPolicy { token: tokens[2], policy: FEE }).unwrap();
    l.take_events();

    // Each account, twice (one also watching a token it may not hold),
    // and a reader who is not signed in watching every token.
    let mut views: Vec<View> = Vec::new();
    for user in USERS {
        views.push(snapshot(&l, user, 0, &BTreeSet::new()));
        views.push(snapshot(&l, user, 0, &BTreeSet::from([tokens[1]])));
    }
    views.push(snapshot(&l, TREASURY, 0, &BTreeSet::new()));
    views.push(snapshot(&l, 0, 0, &tokens.iter().copied().collect()));
    views.push(snapshot(&l, 0, 0, &BTreeSet::new()));

    let mut accepted = 0;
    for block in 1..=blocks {
        for _ in 0..=r.below(4) {
            let (sender, action) = match (r.below(2) == 0).then(|| likely_action(&mut r, &CAST, &l)).flatten() {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &tokens),
            };
            if let Ok(done) = l.push(sender, &action) {
                accepted += 1;
                let name = format!("{action:?}");
                let name = name.split([' ', '{']).next().unwrap().to_string();
                *accepted_by_kind.entry(name).or_default() += 1;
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
                    // owner who recalled.
                    let parties = event.parties();
                    for reader in readers {
                        let owner_recalled = matches!(event, Event::Recalled { token, .. }
                            if l.nft_owner(l.token(*token).unwrap().nft) == Some(*reader));
                        assert!(parties.contains(reader) || owner_recalled, "{event:?} to {reader}");
                    }
                    // Everyone it is about is a reader.
                    for party in parties {
                        assert!(readers.contains(&party), "{event:?} not to {party}");
                    }
                }
            }
            assert!(events::pack(audience, event).len() <= 2591);
            assert_eq!(event.kind() == Kind::History, event.index() <= 12);
        }

        for view in &mut views {
            deliver(view, block, &emitted, &l);
            let fresh = snapshot(&l, view.me, block, &view.watched);
            assert_eq!(*view, fresh, "seed {seed} block {block} reader {}", view.me);
            // Held as bytes between blocks, as a page holds it.
            *view = View::from_bytes(&view.to_bytes()).expect("a view reads its own bytes");
            assert_eq!(*view, fresh);
        }
        for id in &tokens {
            let (circulating, held) = l.circulation(*id);
            assert_eq!(circulating, held, "seed {seed} block {block} token {id}");
            let t = l.token(*id).unwrap();
            assert!(t.issued <= t.max_issued);
            assert!(t.hooks & hook::OVERRIDE == 0 || t.flags & token_flag::UNRECALLABLE == 0);
        }
        for flags in l.state.user_flags.values().chain(l.state.bal_flags.values()) {
            assert_eq!(flags & !user_flag::ALL, 0);
        }
        // Nothing is accepted automatically that was not agreed to.
        for ((account, token), flags) in &l.state.bal_flags {
            assert!(
                flags & user_flag::AUTO_DEBIT == 0 || l.agreed(*account, *token),
                "seed {seed} block {block}: {account} accepts {token} automatically without having agreed"
            );
        }
        for (_, event) in &emitted {
            if matches!(event, Event::Transferred { .. } | Event::Agreed { .. }) {
                let name = format!("event:{event:?}");
                *accepted_by_kind.entry(name.split([' ', '{']).next().unwrap().to_string()).or_default() += 1;
            }
        }
    }
    accepted
}

#[test]
fn query_plus_events_is_the_next_query() {
    let mut by_kind = std::collections::BTreeMap::new();
    let mut accepted = 0;
    for seed in 1..=300 {
        accepted += run(seed * 0x9E37_79B9_7F4A_7C15, 200, &mut by_kind);
    }
    // The sequences must actually do things, not only be refused: every
    // kind of action has to have succeeded many times.
    assert!(accepted > 20_000, "only {accepted} actions were accepted");
    let kinds = [
        "Create", "Mint", "Burn", "Recall", "Credit", "Uncredit", "Debit", "Reject", "Hold",
        "Release", "SetAutoAccept", "SetKeepZero", "DelBalConf",
        "SetTokenConf", "SetIcon", "RemoveIcon", "SetSysToken", "SetPolicy", "PolicyMove",
        "PolicyMint", "PolicyBurn",
    ];
    for kind in kinds {
        let n = by_kind.get(kind).copied().unwrap_or(0);
        assert!(n >= 30, "{kind} succeeded only {n} times: {by_kind:?}");
    }
    // Transfers must still arrive directly often (a receiver has to have
    // agreed and then said so), and agreements have to have been made.
    for event in ["event:Transferred", "event:Agreed"] {
        let n = by_kind.get(event).copied().unwrap_or(0);
        assert!(n >= 300, "{event} happened only {n} times: {by_kind:?}");
    }
}
