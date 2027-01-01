//! The tests of `logic` (declared in `lib.rs` as `logic_tests`).

use crate::errors::ErrorType;
use crate::logic::*;
use std::collections::{BTreeMap, BTreeSet};
use tokens_core::actions::Action;
use tokens_core::events::{self, Event};
use tokens_core::ledger::{Addr, RowKey};
use tokens_core::model::fuzz::{EXCHANGE_TERMS, FUEL_TERMS, TRADING};
use tokens_core::model::{MemLedger, SERVICE};
use tokens_core::view::{snapshot, snapshot_first};
use tokens_core::view::{TokenInfo, View};
use tokens_core::{kind, orders, terms, token_flag, State};

fn n(name: &str) -> u64 {
    account_value(name).unwrap()
}

/// THE ACCOUNT THE NETWORK OF THIS FILE'S WORLD NAMES AS BILLING: the
/// base's own billing service. `logic` names no account: every function
/// that tells fuel apart is given the account, or takes it from the
/// answer it reads. The tests of that take ANOTHER account too
/// ([`OTHER_BILLS`]), and none: an account written into `logic` again
/// fails them.
const BILLS: &str = "vserver";
/// Another network's billing service.
const OTHER_BILLS: &str = "fuel";

/// A ledger with alice's token (1000 minted), an exchange offering
/// deposits and the billing service offering fuel, under its own kind.
fn world() -> (MemLedger, u32) {
    let mut l = MemLedger::default();
    for name in ["alice", "bob", "carol", "exchange", "vserver"] {
        l.accounts.insert(n(name));
    }
    l.accounts.insert(SERVICE);
    let t = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        n("alice"),
        &Action::Mint {
            token: t,
            amount: 100_000,
            memo: String::new(),
        },
    )
    .unwrap();
    // A trustee has accepted the token it holds for others.
    for trustee in ["exchange", BILLS] {
        l.push(n(trustee), &Action::Accept { token: t }).unwrap();
    }
    l.push(
        n("exchange"),
        &Action::SetOffer {
            token: t,
            kind: TRADING,
            terms: Some(EXCHANGE_TERMS),
        },
    )
    .unwrap();
    l.push(
        n(BILLS),
        &Action::SetOffer {
            token: t,
            kind: FUEL_KIND,
            terms: Some(FUEL_TERMS),
        },
    )
    .unwrap();
    l.take_events();
    (l, t)
}

fn send(l: &mut MemLedger, from: &str, to: Addr, token: u32, amount: u64, memo: &str) {
    l.push(
        n(from),
        &Action::Transfer {
            token,
            from: Addr::own(n(from)),
            to,
            amount,
            memo: memo.into(),
            data: vec![1, 2, 3],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
}

/// A time as the query service writes it: RFC 3339 text, null for none.
fn when(seconds: u32) -> serde_json::Value {
    match seconds {
        0 => serde_json::Value::Null,
        s => serde_json::json!(psibase::BlockTime::from_ticks(s)),
    }
}

/// A token as the query service writes it.
fn token_json(l: &MemLedger, id: u32) -> serde_json::Value {
    match tokens_core::view::read_token(l, id) {
        Some(t) => serde_json::json!({
            "id": id, "precision": t.precision, "flags": t.flags, "proxies": t.proxies, "mayProxy": t.may_proxy, "cancelled": when(t.cancelled), "issuer": account_name(t.issuer),
            "issued": t.issued.to_string(), "retired": t.retired.to_string(),
            "maxIssued": t.max_issued.to_string(),
            "icon": t.icon.as_ref().map(psibase::package_handle_text),
            // (Its text, in small letters; null while the token is unnamed.)
            "name": t.name.and_then(|n| n.text()),
        }),
        None => serde_json::Value::Null,
    }
}

/// What the query service answers [`snapshot_query`] for `me` (0: for
/// nobody) from this ledger, with pages of `limit` rows: each list read
/// as the service reads it, each row with its token.
fn snapshot_json(l: &MemLedger, me: u64, watch: &[u32], limit: usize) -> String {
    use serde_json::{json, Value};
    use tokens_core::ledger::{LedgerRead, Row, Slice};
    let token = |id: u32| match tokens_core::view::read_token(l, id) {
        Some(t) => json!({
            "id": id, "precision": t.precision, "flags": t.flags, "proxies": t.proxies, "mayProxy": t.may_proxy, "cancelled": when(t.cancelled), "issuer": account_name(t.issuer),
            "issued": t.issued.to_string(), "retired": t.retired.to_string(),
            "maxIssued": t.max_issued.to_string(),
            "icon": t.icon.as_ref().map(psibase::package_handle_text),
            // (Its text, in small letters; null while the token is unnamed.)
            "name": t.name.and_then(|n| n.text()),
        }),
        None => Value::Null,
    };
    let row = |t: u32, a: Addr, row: &Row| {
        json!({
            "tokenId": t, "trustee": account_name(a.trustee), "beneficiary": account_name(a.beneficiary),
            "kind": a.kind, "tag": a.tag.to_string(), "amount": row.amount.to_string(),
            "terms": row.terms, "orders": row.orders, "token": token(t),
        })
    };
    let list = |nodes: Vec<Value>, more: bool| {
        let edges: Vec<Value> = nodes
            .into_iter()
            .map(|node| json!({ "node": node }))
            .collect();
        json!({ "edges": edges, "pageInfo": { "hasNextPage": more } })
    };
    let mut data = serde_json::Map::new();
    data.insert("tokens".into(), watch.iter().map(|id| token(*id)).collect());
    if me != 0 {
        let mine = l.mine(me, &Slice::first(limit));
        let nodes = mine.rows.iter().map(|((t, trustee, kind, tag), r)| {
            row(*t, Addr::tagged(*trustee, me, *kind, *tag), r)
        });
        data.insert("mine".into(), list(nodes.collect(), mine.more));
        let held = l.held_by(me, &Slice::first(limit));
        let nodes = held
            .rows
            .iter()
            .map(|((t, to, kind, tag), r)| row(*t, Addr::tagged(me, *to, *kind, *tag), r));
        data.insert("heldByMe".into(), list(nodes.collect(), held.more));
    }
    json!({ "data": data }).to_string()
}

/// What the senders said, from the events a ledger has emitted: as the
/// plugin keeps them for a view that was open while they were sent.
fn memos_of(l: &MemLedger, view: &View) -> Memos {
    let events: Vec<Event> = l.events.iter().map(|(_, event)| event.clone()).collect();
    let mut memos = Memos::new();
    keep_memos(&mut memos, view, &events);
    memos
}

fn shown(l: &MemLedger, view: &View) -> WalletData {
    wallet(view, &memos_of(l, view))
}

#[test]
fn a_view_survives_the_query_and_its_answer() {
    let (mut l, t) = world();
    // A second token, so that a page of one row leaves something out.
    let t2 = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 0,
                max_issued: 1_000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        n("alice"),
        &Action::Mint {
            token: t2,
            amount: 500,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(n("vserver"), &Action::Accept { token: t2 }).unwrap();
    l.push(
        n("vserver"),
        &Action::SetOffer {
            token: t2,
            kind: FUEL_KIND,
            terms: Some(FUEL_TERMS),
        },
    )
    .unwrap();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    send(&mut l, "alice", Addr::own(n("bob")), t2, 5, "more rent");
    send(&mut l, "alice", Addr::own(n("carol")), t, 10, "one");
    send(&mut l, "alice", Addr::own(n("carol")), t2, 1, "two");
    send(
        &mut l,
        "alice",
        Addr::escrow(n("exchange"), n("alice"), TRADING),
        t,
        500,
        "",
    );
    send(
        &mut l,
        "alice",
        Addr::escrow(n("vserver"), n("bob"), FUEL_KIND),
        t,
        30,
        "",
    );
    send(
        &mut l,
        "alice",
        Addr::escrow(n("vserver"), n("bob"), FUEL_KIND),
        t2,
        3,
        "",
    );
    for name in ["alice", "bob", "carol"] {
        // A page that holds everything, and pages that do not: the view
        // read from the answer is the view the ledger gives, with the
        // same lists held as far.
        for limit in [100, 1, 2] {
            let view = snapshot_first(&l, n(name), 7, &BTreeSet::new(), limit);
            let read = view_from_snapshot(&snapshot_json(&l, n(name), &[], limit), n(name), 7, &[])
                .unwrap();
            assert_eq!(read, view, "{name}, pages of {limit}");
        }
    }
    // Bob has two transfers waiting, two fuel escrows and no balance yet,
    // all in the one list of what he is the beneficiary of: a page of one
    // row holds the first and says there are more of everything in it.
    let bob = snapshot_first(&l, n("bob"), 7, &BTreeSet::new(), 1);
    assert_eq!(bob.rows.len(), 1);
    assert!(bob.reach.mine.is_some() && bob.reach.held.is_none());
    let part = shown(&l, &bob);
    assert!(part.more_pending && part.more_held && part.more_balances);
    let all = shown(&l, &snapshot(&l, n("bob"), 7, &BTreeSet::new()));
    assert!(!all.more_pending && !all.more_held && !all.more_balances);
    assert_eq!((all.pending.len(), all.held_for_me.len()), (2, 2));
    let public = snapshot(&l, 0, 7, &BTreeSet::from([t]));
    assert_eq!(
        view_from_snapshot(&snapshot_json(&l, 0, &[t], 100), 0, 7, &[t]).unwrap(),
        public
    );
    assert!(
        view_from_snapshot(r#"{"errors":[{"message":"permission denied"}]}"#, 1, 1, &[]).is_err()
    );
}

#[test]
fn the_wallet_shows_balances_totals_waiting_transfers_and_what_is_held() {
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    send(
        &mut l,
        "alice",
        Addr::escrow(n("exchange"), n("alice"), TRADING),
        t,
        500,
        "",
    );
    send(
        &mut l,
        "alice",
        Addr::escrow(n("vserver"), n("bob"), FUEL_KIND),
        t,
        30,
        "",
    );
    // Before bob accepts the token he has a line for it (something waits
    // for him) and no balance: the line says he has not accepted, and he
    // cannot say what happens to deposits of a token he has not accepted.
    let before = shown(&l, &snapshot(&l, n("bob"), 3, &BTreeSet::new()));
    assert!(!before.balances[0].accepted);
    assert_eq!(
        (
            before.balances[0].amount.as_str(),
            before.balances[0].held_for_me.as_str()
        ),
        ("0.00", "25.50")
    );
    assert_eq!(
        l.push(
            n("bob"),
            &Action::SetState {
                token: t,
                state: State::Reject
            }
        ),
        Err(tokens_core::Error::NotAccepted)
    );
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();

    let alice = shown(&l, &snapshot(&l, n("alice"), 3, &BTreeSet::new()));
    assert_eq!(alice.user, "alice");
    assert_eq!(
        alice.balances,
        vec![BalanceLine {
            token_id: t,
            amount: "969.20".into(),
            held_for_me: "5.00".into(),
            held_for_others: "25.50".into(),
            state: State::Ask,
            frozen: false,
            accepted: true,
        }]
    );
    // What she sent and still waits: hers to take back.
    assert_eq!(alice.pending.len(), 1);
    let sent = &alice.pending[0];
    assert_eq!(
        (
            sent.creditor.as_str(),
            sent.debitor.as_str(),
            sent.amount.as_str(),
            sent.memo.as_str()
        ),
        ("alice", "bob", "25.50", "rent")
    );
    // A waiting transfer's tag is a number, never 0.
    assert_ne!(sent.tag, 0);
    // Her deposit at the exchange: she may take it out, in part.
    assert_eq!(
        alice.held_for_me,
        vec![HeldLine {
            custodian: "exchange".into(),
            account: "alice".into(),
            token_id: t,
            amount: "5.00".into(),
            kind: TRADING,
            tag: 0,
            withdrawable: true,
            whole_only: false,
            frozen: false,
        }]
    );
    // Without the sending event (a wallet opened later, whose history
    // could not be read) the transfer is shown with no memo.
    assert_eq!(
        wallet(
            &snapshot(&l, n("alice"), 3, &BTreeSet::new()),
            &Memos::new()
        )
        .pending[0]
            .memo,
        ""
    );

    let bob = shown(&l, &snapshot(&l, n("bob"), 3, &BTreeSet::new()));
    assert_eq!(bob.balances[0].held_for_me, "25.50");
    assert_eq!(bob.balances[0].state, State::Reject);
    assert!(bob.balances[0].accepted);
    assert_eq!(bob.pending, alice.pending);
    // His fuel: held for him, and not his to take.
    assert_eq!(
        (
            bob.held_for_me[0].custodian.as_str(),
            bob.held_for_me[0].withdrawable
        ),
        ("vserver", false)
    );
    // Nobody signed in sees no balances.
    assert!(shown(&l, &snapshot(&l, 0, 3, &BTreeSet::from([t])))
        .balances
        .is_empty());

    // The issuer freezes bob's waiting transfer and his balance: both say so.
    let waiting = *snapshot(&l, n("bob"), 3, &BTreeSet::new())
        .rows
        .keys()
        .find(|key| key.1.is_pending())
        .unwrap();
    l.push(
        n("alice"),
        &Action::Freeze {
            token: t,
            addr: waiting.1,
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        n("alice"),
        &Action::Freeze {
            token: t,
            addr: Addr::own(n("bob")),
            frozen: true,
        },
    )
    .unwrap();
    let frozen = shown(&l, &snapshot(&l, n("bob"), 3, &BTreeSet::new()));
    assert!(frozen.pending[0].frozen && frozen.balances[0].frozen && !frozen.held_for_me[0].frozen);
    l.push(
        n("alice"),
        &Action::Freeze {
            token: t,
            addr: waiting.1,
            frozen: false,
        },
    )
    .unwrap();
    l.push(
        n("alice"),
        &Action::Freeze {
            token: t,
            addr: Addr::own(n("bob")),
            frozen: false,
        },
    )
    .unwrap();

    // One of several escrows between the same two accounts is told apart
    // by its tag, which is what a withdrawal has to name.
    send(
        &mut l,
        "alice",
        Addr::tagged(n("exchange"), n("alice"), TRADING, 0x4d),
        t,
        100,
        "",
    );
    let both = shown(&l, &snapshot(&l, n("alice"), 4, &BTreeSet::new()));
    let held: Vec<(u64, &str)> = both
        .held_for_me
        .iter()
        .map(|h| (h.tag, h.amount.as_str()))
        .collect();
    assert_eq!(held, vec![(0, "5.00"), (0x4d, "1.00")]);
}

#[test]
fn events_keep_the_wallet_current_through_their_bytes() {
    let (mut l, t) = world();
    let mut bob = snapshot(&l, n("bob"), 1, &BTreeSet::new());
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let waiting = match &l.events.last().unwrap().1 {
        Event::Transferred { to, .. } => *to,
        other => panic!("{other:?}"),
    };
    // Bob has not accepted the token: his claim alone is refused.
    let claim = Action::Transfer {
        token: t,
        from: waiting,
        to: Addr::own(n("bob")),
        amount: 2550,
        memo: String::new(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    };
    assert_eq!(
        l.push(n("bob"), &claim),
        Err(tokens_core::Error::NotAccepted)
    );
    // So the wallet sends two actions in one transaction: he accepts the
    // token, then moves the waiting transfer to his own balance.
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("bob"),
        &Action::Transfer {
            token: t,
            from: waiting,
            to: Addr::own(n("bob")),
            amount: 2550,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let bodies: Vec<Vec<u8>> = l
        .take_events()
        .iter()
        .filter(|(audience, _)| audience.includes(Some(n("bob"))))
        .map(|(audience, event)| {
            let packed = events::pack(audience, event);
            let (_, body) = events::unpack(&packed).unwrap();
            // The node writes the emitting service into the body.
            let mut body = body.to_vec();
            body[2..10].copy_from_slice(&tokens::SERVICE.value.to_le_bytes());
            body
        })
        .collect();
    // The transfer that waited, his acceptance, and the claim.
    assert_eq!(bodies.len(), 3);
    assert!(apply_bodies(&mut bob, 2, &bodies));
    // The token was not in the view: it is missing until supplied.
    assert_eq!(bob.missing_tokens(), vec![t]);
    bob.supply_token(t, tokens_core::view::read_token(&l, t).unwrap());
    assert_eq!(
        bob,
        View {
            since: bob.since,
            moves: bob.moves,
            ..snapshot(&l, n("bob"), 2, &BTreeSet::new())
        }
    );
    let none = Memos::new();
    assert_eq!(wallet(&bob, &none).balances[0].amount, "25.50");
    // A block before the one the view has come to changes nothing, and
    // neither does the block a view was read at.
    assert!(apply_bodies(&mut bob, 1, &bodies));
    assert_eq!(wallet(&bob, &none).balances[0].amount, "25.50");
    let mut read_at_two = snapshot(&l, n("bob"), 2, &BTreeSet::new());
    assert!(apply_bodies(&mut read_at_two, 2, &bodies));
    assert_eq!(wallet(&read_at_two, &none).balances[0].amount, "25.50");
    // A further part of the block the view has come to is applied: the
    // node sends a block's events a transaction at a time, and never the
    // same part twice. (These bodies again are a second transfer of 25.50.)
    assert!(block_events(&bob, 2, &bodies).is_some());
}

#[test]
fn notices_tell_what_somebody_else_did() {
    let (mut l, t) = world();
    let places = BTreeMap::from([(t, (2u8, "CFE".to_string()))]);
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let sent = l.take_events();
    let events: Vec<Event> = sent.iter().map(|(_, e)| e.clone()).collect();
    let waiting = match &events[0] {
        Event::Transferred { to, .. } => *to,
        other => panic!("{other:?}"),
    };
    // Bob is told; alice, who did it, is not.
    assert_eq!(
        notices(n("bob"), &places, &events, &account_name),
        vec![Notice {
            title: "alice sent you 25.50 CFE".into(),
            text: "rent".into(),
            link: "/".into()
        }]
    );
    assert!(notices(n("alice"), &places, &events, &account_name).is_empty());
    assert!(notices(0, &places, &events, &account_name).is_empty());

    // (Bob's own acceptance of the token tells nobody anything.)
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("bob"),
        &Action::Transfer {
            token: t,
            from: waiting,
            to: Addr::own(n("bob")),
            amount: 2550,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let events: Vec<Event> = l.take_events().into_iter().map(|(_, e)| e).collect();
    assert_eq!(
        notices(n("alice"), &places, &events, &account_name)[0].title,
        "bob accepted 25.50 CFE"
    );
    assert!(notices(n("bob"), &places, &events, &account_name).is_empty());

    // A direct transfer, fuel given by somebody else, and the issuer
    // destroying part of what bob holds: a transfer out of bob's own
    // balance that was not bob's act.
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    send(&mut l, "alice", Addr::own(n("bob")), t, 100, "");
    send(
        &mut l,
        "alice",
        Addr::escrow(n("vserver"), n("bob"), FUEL_KIND),
        t,
        30,
        "",
    );
    l.push(
        n("alice"),
        &Action::Transfer {
            token: t,
            from: Addr::own(n("bob")),
            to: Addr::retired(n("alice")),
            amount: 50,
            memo: "oops".into(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let events: Vec<Event> = l.take_events().into_iter().map(|(_, e)| e).collect();
    let told: Vec<String> = notices(n("bob"), &places, &events, &account_name)
        .into_iter()
        .map(|n| n.title)
        .collect();
    assert_eq!(
        told,
        vec![
            "You received 1.00 CFE from alice",
            "vserver now holds 0.30 CFE more for you",
            "The issuer took 0.50 CFE from you",
        ]
    );
    // A token the reader's view has not got yet is written whole.
    assert_eq!(
        notices(n("bob"), &BTreeMap::new(), &events, &account_name)[0].title,
        "You received 100 of token #1 from alice"
    );
}

#[test]
fn another_app_is_given_what_the_user_can_spend_and_nothing_else() {
    let (mut l, t) = world();
    // Alice sends bob some, which waits; bob has chosen to accept nothing
    // yet, so he holds none of it.
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let alice = snapshot(&l, n("alice"), 1, &BTreeSet::new());
    let lines = user_balances(&wallet(&alice, &Memos::new()));
    assert_eq!(
        lines,
        vec![UserBalanceLine {
            token_id: t,
            balance: "974.50".into(),
            label: "alice.#1".into(),
            precision: 2,
            icon: Vec::new(),
        }]
    );
    // What only waits for somebody is not a balance of theirs.
    let bob = snapshot(&l, n("bob"), 1, &BTreeSet::new());
    assert!(wallet(&bob, &Memos::new()).pending.len() == 1);
    assert_eq!(user_balances(&wallet(&bob, &Memos::new())), vec![]);
}

#[test]
fn the_card_lists_balances_by_label_and_counts_what_waits() {
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let alice = snapshot(&l, n("alice"), 1, &BTreeSet::new());
    assert_eq!(
        card(&alice).lines,
        vec![("alice.#1".to_string(), "974.50".to_string())]
    );
    let bob = snapshot(&l, n("bob"), 1, &BTreeSet::new());
    assert_eq!(
        card(&bob).lines,
        vec![("Waiting for you".to_string(), "1".to_string())]
    );
    assert_eq!(grouped("1204567.50"), "1,204,567.50");
}

/// THE LONGEST LABEL (`tokens_core::name::MAX_LABEL`) is made of the
/// rules' own lengths: an account's longest SPELLING (`psibase`'s), a
/// sub-account's suffix, the dot and a name; and the longest label there
/// is reads back. (A name that long is hashed: the text of its NUMBER is
/// `#` and 13 characters, shorter, and is not what a label shown to a
/// person is made of.)
#[test]
fn the_longest_label_is_the_longest_issuer_a_dot_and_the_longest_name() {
    use tokens_core::name::{label, MAX_ISSUER, MAX_LABEL, MAX_NAME};
    assert_eq!(psibase::MAX_ACCOUNT_NAME_LENGTH, 24);
    let account = "a".repeat(psibase::MAX_ACCOUNT_NAME_LENGTH as usize);
    let issuer = format!("{account}+{}", u8::MAX);
    // It is an account's spelling: that sub-account of the account
    // spelled so, whose number does not give the spelling back.
    let number = psibase::AccountNumber::from_exact(&issuer).unwrap();
    assert_eq!(
        number,
        psibase::AccountNumber::from_exact(&account)
            .unwrap()
            .with_subaccount(psibase::Subaccount(u8::MAX))
    );
    assert!(number.is_hashed());
    assert!(number.to_string().len() < issuer.len());
    assert_eq!(issuer.len(), MAX_ISSUER);
    // No spelling is longer.
    assert!(psibase::AccountNumber::from_exact(&format!("a{account}")).is_err());
    // (A name of 18 characters whose code fits 64 bits.)
    let name = "z".repeat(MAX_NAME);
    assert!(tokens_core::name::TokenName::parse(&name).is_some());
    let longest = label(
        &issuer,
        tokens_core::name::TokenName::parse(&name).as_ref(),
        1,
    );
    assert_eq!(longest, format!("{issuer}.{name}"));
    assert_eq!((longest.len(), MAX_LABEL), (47, 47));
    // An unnamed token's label is shorter, whatever its number.
    assert!(label(&issuer, None, u32::MAX).len() < MAX_LABEL);
    // It reads back, and no account's name is longer.
    assert_eq!(
        token_name(&longest).unwrap(),
        TokenName::Named {
            issuer: issuer.clone(),
            name: tokens_core::name::TokenName::parse(&name).unwrap(),
        }
    );
    assert_eq!(
        token_name(&format!("a{longest}")).unwrap_err(),
        ErrorType::NotAToken
    );
}

#[test]
fn a_token_is_typed_as_its_number_or_what_it_is_called_and_one_word_is_the_token_of_that_account() {
    let code = |text: &str| tokens_core::name::TokenName::parse(text).unwrap();
    let named = |issuer: &str, name: &str| TokenName::Named {
        issuer: issuer.to_string(),
        name: code(name),
    };
    // By its number.
    let number = |id: u32, issuer: Option<&str>| TokenName::Number {
        id,
        issuer: issuer.map(str::to_string),
    };
    assert_eq!(token_name("3").unwrap(), number(3, None));
    assert_eq!(token_name(" #12 ").unwrap(), number(12, None));
    // A number written with an issuer keeps it (in small letters): the
    // reader checks it against the token's record.
    assert_eq!(token_name("alice.#3").unwrap(), number(3, Some("alice")));
    assert_eq!(token_name("Alice.#3").unwrap(), number(3, Some("alice")));
    assert_eq!(number_is_of(None, 3, "alice", "alice.#3"), Ok(()));
    assert_eq!(
        number_is_of(Some("alice"), 3, "alice", "alice.gold"),
        Ok(())
    );
    assert_eq!(
        number_is_of(Some("bob"), 3, "alice", "alice.gold")
            .unwrap_err()
            .to_string(),
        "bob.#3 is not a token: token 3 is alice.gold."
    );
    // The two accounts are compared BY NUMBER: a hashed issuer is written
    // by its spelling and recorded as the `#` text of its number.
    let hashed = psibase::AccountNumber::from_exact("tkbznonku").unwrap();
    assert!(hashed.is_hashed());
    assert_eq!(
        token_name("tkbznonku.#3").unwrap(),
        number(3, Some("tkbznonku"))
    );
    assert_eq!(
        number_is_of(Some("tkbznonku"), 3, &hashed.to_string(), "tkbznonku.#3"),
        Ok(())
    );
    assert_eq!(
        number_is_of(Some("tkbznonkuu"), 3, &hashed.to_string(), "tkbznonku.#3")
            .unwrap_err()
            .to_string(),
        "tkbznonkuu.#3 is not a token: token 3 is tkbznonku.#3."
    );
    // A label whose issuer is written as the text of its number names
    // that account's token.
    assert_eq!(
        token_name(&format!("{hashed}.gold")).unwrap(),
        named(&hashed.to_string(), "gold")
    );
    // By its issuer's name of it; the name may have hyphens.
    assert_eq!(token_name("alice.gold").unwrap(), named("alice", "gold"));
    assert_eq!(
        token_name("mybank.usd-savings").unwrap(),
        named("mybank", "usd-savings")
    );
    // ONE WORD is the token of that name issued by the account of that
    // name: the network's token is `psi`.
    assert_eq!(token_name("psi").unwrap(), named("psi", "psi"));
    assert_eq!(token_name("btc").unwrap(), named("btc", "btc"));
    // Letters are read in either case: names have small letters only.
    assert_eq!(token_name("PSI").unwrap(), named("psi", "psi"));
    assert_eq!(token_name("Alice.Gold").unwrap(), named("alice", "gold"));
    // Not a token.
    for bad in [
        "0",
        "#0",
        "alice.#0",
        "",
        "#",
        "alice.",
        ".gold",
        "not a name",
        "not a name!",
        "alice.1gold",
        "alice.go--ld",
        // (19 characters.)
        "alice.abcdefghijklmnopqrs",
        // (Well-formed, and its code does not fit 64 bits.)
        "alice.q9q9q9q9q9q9q9q9q9",
        // (The issuer is no account's name.)
        "not_an_account.gold",
        "not_an_account.#3",
    ] {
        // In a token's words: the number 0 names no token, anything
        // else is not a token (never "Not an account name").
        let zero = matches!(bad, "0" | "#0");
        assert_eq!(
            token_name(bad).unwrap_err(),
            if zero {
                ErrorType::TokenNotFound(0)
            } else {
                ErrorType::NotAToken
            },
            "{bad}"
        );
    }
    assert_eq!(
        ErrorType::NotAToken.to_string(),
        "That is not a token. Write what it is called, like psi or alice.gold, or its number."
    );
    // The node is asked by the two texts.
    assert!(token_by_name_query("mybank", &code("usd-savings"))
        .contains(r#"tokenByName(issuer: "mybank", name: "usd-savings")"#));
}

/// THE ICON is a handle of the content store: the node answers it as the
/// content id's text (null for none), and the plugin hands on its 36
/// bytes (none: no bytes). What is not a content id is an error, never
/// an icon.
#[test]
fn a_tokens_icon_is_read_from_the_content_ids_text_as_its_bytes() {
    let answer = |icon: &str| {
        format!(
            r#"{{"data":{{"token":{{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"0","retired":"0","maxIssued":"100","icon":{icon},"name":null}}}}}}"#
        )
    };
    let image = b"an image's bytes";
    let handle = icon_handle(image);
    assert_eq!(handle, psibase::package_handle(image).to_bytes());
    let text = psibase::package_handle_text(&handle);
    assert_eq!(handle_from_text(&text), Some(handle));
    let (id, info) = token_from_json(&answer(&format!("\"{text}\"")))
        .unwrap()
        .unwrap();
    assert_eq!(info.icon, Some(handle));
    assert_eq!(token_details(id, &info).icon, handle.to_vec());
    assert_eq!(token_details(id, &info).icon.len(), 36);
    // None.
    let (id, info) = token_from_json(&answer("null")).unwrap().unwrap();
    assert_eq!(info.icon, None);
    assert!(token_details(id, &info).icon.is_empty());
    // The old form (a hash in hex) and anything else that is no content id.
    for bad in [&"ab".repeat(32), "", "icon"] {
        assert!(
            token_from_json(&answer(&format!("\"{bad}\""))).is_err(),
            "{bad}"
        );
    }
    // What a person may upload: the plugin's rule, not the service's.
    assert!(check_icon(image, "image/png").is_ok());
    assert!(check_icon(&[], "image/png").is_err());
    assert!(check_icon(&vec![0; MAX_ICON_SIZE + 1], "image/png").is_err());
    assert!(check_icon(image, "image/svg+xml").is_err());
}

#[test]
fn a_token_is_called_by_one_rule_from_what_the_node_answers() {
    let answer = |id: u32, issuer: &str, name: &str| {
        format!(
            r#"{{"data":{{"token":{{"id":{id},"precision":4,"flags":0,"issuer":"{issuer}","issued":"0","retired":"0","maxIssued":"100","icon":null,"name":{name}}}}}}}"#
        )
    };
    let called = |id: u32, issuer: &str, name: &str| {
        let (id, info) = token_from_json(&answer(id, issuer, name)).unwrap().unwrap();
        let details = token_details(id, &info);
        (details.name, details.label)
    };
    // A name that is its issuer's account name: the name alone.
    assert_eq!(
        called(1, "psi", r#""psi""#),
        ("psi".to_string(), "psi".to_string())
    );
    // Any other name: `issuer.name`, in small letters as stored.
    assert_eq!(
        called(5, "mybank", r#""usd-savings""#),
        ("usd-savings".to_string(), "mybank.usd-savings".to_string())
    );
    assert_eq!(
        called(6, "alice", r#""psi""#),
        ("psi".to_string(), "alice.psi".to_string())
    );
    // Not named: `issuer.#number`.
    assert_eq!(
        called(7, "alice", "null"),
        (String::new(), "alice.#7".to_string())
    );
    // The node answers a name's text: anything else is not an answer.
    for bad in [r#""GOLD""#, r#""""#, r#""two words""#] {
        assert!(token_from_json(&answer(7, "alice", bad)).is_err(), "{bad}");
    }
    // A token named with a number that is no name's code (the chain keeps
    // the number as it was given) is called as an unnamed one.
    let odd = tokens_core::name::TokenName::from_number(u64::MAX).unwrap();
    assert_eq!(odd.text(), None);
    let (_, mut info) = token_from_json(&answer(8, "alice", "null"))
        .unwrap()
        .unwrap();
    info.name = Some(odd);
    let details = token_details(8, &info);
    assert_eq!(
        (details.name.as_str(), details.label.as_str()),
        ("", "alice.#8")
    );
}

#[test]
fn history_names_each_movement_by_where_it_went() {
    let own = |a: &'static str| (a, a, kind::NONE);
    let waiting = ("alice", "bob", kind::WAITING);
    let at_exchange = ("exchange", "alice", TRADING);
    let carol_waits = ("exchange", "carol", kind::WAITING);
    // Whose act: here always a party of the address the funds left (its
    // trustee), unless said otherwise.
    let by = |from: (&'static str, &'static str, u8)| from.0;
    // WHO BILLS IS GIVEN: on this network the base's billing service
    // (`BILLS`). On another network, and where nobody bills: the end of
    // the fuel's part below.
    let on = |bills: &'static str| {
        move |from: (&str, &str, u8), to: (&str, &str, u8), by: &str| {
            crate::logic::describe(from, to, by, bills)
        }
    };
    let describe = on(BILLS);
    let unissued = ("alice", "alice", kind::UNISSUED);
    let retired = ("alice", "alice", kind::RETIRED);
    assert_eq!(describe(unissued, own("alice"), by(unissued)), "minted");
    // Into the retired address: a holder's burn, and what the issuer
    // destroys by its right, from a balance or from an escrow.
    assert_eq!(describe(own("alice"), retired, by(own("alice"))), "burned");
    assert_eq!(describe(own("bob"), retired, by(own("bob"))), "burned");
    assert_eq!(describe(waiting, retired, by(waiting)), "burned");
    // Out of an address by an account that is no party of it: the issuer,
    // by its right, whether it destroys what it takes or keeps it.
    assert_eq!(describe(own("bob"), retired, "alice"), "taken");
    assert_eq!(
        describe(("exchange", "bob", TRADING), own("alice"), "alice"),
        "taken"
    );
    assert_eq!(describe(waiting, retired, "carol"), "taken");
    // By its beneficiary it is the beneficiary's own.
    assert_eq!(describe(waiting, own("bob"), "bob"), "debited");
    assert_eq!(
        describe(own("alice"), own("bob"), by(own("alice"))),
        "transferred"
    );
    // Into a transfer that waits, from a balance or from an escrow.
    assert_eq!(
        describe(own("alice"), waiting, by(own("alice"))),
        "credited"
    );
    assert_eq!(
        describe(at_exchange, carol_waits, by(at_exchange)),
        "credited"
    );
    // Out of one: to its receiver, back to its sender, or on to another.
    assert_eq!(describe(waiting, own("bob"), by(waiting)), "debited");
    assert_eq!(describe(waiting, own("alice"), by(waiting)), "returned");
    assert_eq!(describe(waiting, own("carol"), by(waiting)), "released");
    // Into an escrow, whoever paid, and out of one, whoever received.
    for payer in ["alice", "exchange", "carol"] {
        assert_eq!(describe(own(payer), at_exchange, by(own(payer))), "held");
        assert_eq!(
            describe(at_exchange, own(payer), by(at_exchange)),
            "released"
        );
    }
    // Between two, of one trustee or of two.
    assert_eq!(
        describe(at_exchange, ("exchange", "bob", TRADING), by(at_exchange)),
        "moved"
    );
    assert_eq!(
        describe(waiting, ("exchange", "bob", TRADING), by(waiting)),
        "moved"
    );
    // Fuel: what a resource service holds for an account to pay for the
    // account's transactions. Into it, from a balance (bought, or given
    // by somebody else) or from another escrow; out of it to the service
    // itself or to what it holds for whoever is paid the fees is fuel
    // used; back to the account's own balance is an ordinary release.
    let fuel = ("vserver", "alice", FUEL_KIND);
    assert_eq!(describe(own("alice"), fuel, by(own("alice"))), "fueled");
    assert_eq!(describe(own("genesis"), fuel, by(own("genesis"))), "fueled");
    assert_eq!(describe(at_exchange, fuel, by(at_exchange)), "fueled");
    assert_eq!(describe(fuel, own("vserver"), by(fuel)), "fuel-used");
    assert_eq!(
        describe(fuel, ("vserver", "prod", 33), by(fuel)),
        "fuel-used"
    );
    assert_eq!(describe(fuel, own("alice"), by(fuel)), "released");
    // The service gives part of a price back (for what a transaction freed).
    assert_eq!(
        describe(own("vserver"), fuel, by(own("vserver"))),
        "fuel-returned"
    );
    // Fuel is the BILLING SERVICE's escrow of that kind: the same kind
    // number under another trustee is whatever that trustee means by it.
    assert_eq!(
        describe(
            own("alice"),
            ("exchange", "alice", FUEL_KIND),
            by(own("alice"))
        ),
        "held"
    );
    assert_eq!(
        describe(
            ("exchange", "alice", FUEL_KIND),
            own("exchange"),
            by(("exchange", "alice", FUEL_KIND))
        ),
        "released"
    );
    // WHICH ACCOUNT'S ESCROW IS THE FUEL IS THE NETWORK'S TO SAY. On a
    // network that names `fuel` as billing, the same movements with ITS
    // escrow are the fuel's; and the base's billing service's escrow of
    // the same kind is there an escrow as any other. (The fault this
    // catches: an account written into the wallet, which would say the
    // first four of these as plain movements and the last three as fuel.)
    let there = on(OTHER_BILLS);
    let its = (OTHER_BILLS, "alice", FUEL_KIND);
    assert_eq!(there(own("alice"), its, by(own("alice"))), "fueled");
    assert_eq!(there(its, own(OTHER_BILLS), by(its)), "fuel-used");
    assert_eq!(
        there(own(OTHER_BILLS), its, by(own(OTHER_BILLS))),
        "fuel-returned"
    );
    assert_eq!(there(its, own("alice"), by(its)), "released");
    assert_eq!(there(own("alice"), fuel, by(own("alice"))), "held");
    assert_eq!(there(fuel, own("vserver"), by(fuel)), "released");
    assert_eq!(there(own("vserver"), fuel, by(own("vserver"))), "held");
    // And where nobody bills (no account is named), nothing is fuel:
    // either account's escrow of that kind is an escrow.
    let nowhere = on("");
    for escrow in [fuel, its] {
        assert_eq!(nowhere(own("alice"), escrow, by(own("alice"))), "held");
        assert_eq!(nowhere(escrow, own(escrow.0), by(escrow)), "released");
        assert_eq!(nowhere(own(escrow.0), escrow, by(own(escrow.0))), "held");
    }
    assert_eq!(effect_on("alice", own("vserver"), fuel), "neither");
    // Using fuel moves nobody's balance but the service's.
    assert_eq!(effect_on("alice", fuel, own("vserver")), "neither");
    assert_eq!(effect_on("alice", own("alice"), fuel), "outgoing");

    // What each did to one person's own balance: only what arrives in
    // it or leaves it counts.
    assert_eq!(effect_on("alice", unissued, own("alice")), "incoming");
    assert_eq!(effect_on("alice", own("alice"), retired), "outgoing");
    assert_eq!(effect_on("alice", own("alice"), own("bob")), "outgoing");
    assert_eq!(effect_on("bob", own("alice"), own("bob")), "incoming");
    // Sent and waiting: it left alice's balance, and is not yet in bob's.
    assert_eq!(effect_on("alice", own("alice"), waiting), "outgoing");
    assert_eq!(effect_on("bob", own("alice"), waiting), "neither");
    // Accepted: it arrives in bob's; alice's does not move again.
    assert_eq!(effect_on("bob", waiting, own("bob")), "incoming");
    assert_eq!(effect_on("alice", waiting, own("bob")), "neither");
    // A deposit leaves the depositor's balance and nobody else's moves;
    // a withdrawal arrives in the receiver's.
    assert_eq!(effect_on("alice", own("alice"), at_exchange), "outgoing");
    assert_eq!(effect_on("exchange", own("alice"), at_exchange), "neither");
    assert_eq!(effect_on("alice", own("exchange"), at_exchange), "neither");
    assert_eq!(effect_on("alice", at_exchange, own("alice")), "incoming");
    assert_eq!(effect_on("exchange", at_exchange, own("alice")), "neither");
    assert_eq!(
        effect_on("alice", at_exchange, ("exchange", "bob", TRADING)),
        "neither"
    );

    // THE HISTORY AS THE SERVICE ANSWERS IT: newest first, each entry by
    // its number (64 bits, past what a JSON number holds exactly: decimal
    // digits in a string), a movement as `transfer` with its two addresses.
    // A waiting transfer's tag is the number of the transfer that sent it.
    let tag: u64 = 0xab00_0000_0000_00ab;
    let older: u64 = 0xcd;
    let (last, mid, changed) = (tag + 3, tag + 2, tag + 1);
    let json = format!(
        r#"{{"data":{{"history":{{"edges":[
        {{"cursor":"{last}","node":{{"seq":"{last}","transfer":{{"time":"2026-11-30T03:00:00Z","tokenId":1,
          "from":{{"trustee":"alice","beneficiary":"bob","kind":1,"tag":"{tag}"}},"to":{{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"}},
          "amount":"2550","flags":0,"memo":"thanks","by":"bob","waited":{{"memo":"rent"}}}}}}}},
        {{"cursor":"{mid}","node":{{"seq":"{mid}","transfer":{{"time":"2026-11-30T02:00:00Z","tokenId":1,
          "from":{{"trustee":"carol","beneficiary":"bob","kind":1,"tag":{older}}},"to":{{"trustee":"carol","beneficiary":"carol","kind":0,"tag":0}},
          "amount":"100","flags":0,"memo":"not mine","by":"carol","waited":{{"memo":"lunch"}}}}}}}},
        {{"cursor":"{changed}","node":{{"seq":"{changed}","transfer":null}}}},
        {{"cursor":"{tag}","node":{{"seq":"{tag}","transfer":{{"time":"2026-11-30T01:00:00Z","tokenId":1,
          "from":{{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"}},"to":{{"trustee":"alice","beneficiary":"bob","kind":1,"tag":"{tag}"}},
          "amount":"2550","flags":2,"memo":"rent","by":"alice","waited":null}}}}}}
      ],"pageInfo":{{"hasPreviousPage":true,"endCursor":"{tag}"}}}},"headBlock":412}}}}"#
    );
    let raw = history_from_json(&json).unwrap();
    assert_eq!(raw.token_ids(), vec![1]);
    let page = raw.page("bob", &BTreeMap::from([(1, 2)])).unwrap();
    // Newest first, as answered; an entry that is no movement of funds (a
    // token's change) is no line; and more to come after the last read.
    assert_eq!(
        page.items
            .iter()
            .map(|i| i.kind.as_str())
            .collect::<Vec<_>>(),
        vec!["debited", "returned", "credited"]
    );
    // A line's cursor is its entry's number, every digit of it.
    assert_eq!(
        page.items
            .iter()
            .map(|i| i.cursor.clone())
            .collect::<Vec<_>>(),
        vec![last.to_string(), mid.to_string(), tag.to_string()]
    );
    // As bob reads it: it arrived when he accepted it, not when it was sent.
    assert_eq!(
        page.items.iter().map(|i| i.effect).collect::<Vec<_>>(),
        vec!["incoming", "neither", "neither"]
    );
    // An entry carries both places as they were stored: alice held it for
    // bob, and it went to bob's own balance.
    let accepted = &page.items[0];
    assert_eq!(
        (
            accepted.from_holder.as_str(),
            accepted.from_owner.as_str(),
            accepted.to_holder.as_str(),
            accepted.to_owner.as_str()
        ),
        ("alice", "bob", "bob", "bob")
    );
    assert_eq!(
        (accepted.from_kind, accepted.to_kind),
        (kind::WAITING, kind::NONE)
    );
    // A WAITING TRANSFER THAT ENDED IS TWO ENTRIES WITH A MEMO EACH: the
    // acceptance has bob's own and, from the service's `waited` (the
    // transfer whose number is the tag), what alice said.
    assert_eq!(
        (
            accepted.memo.as_str(),
            accepted.sent_memo.as_str(),
            accepted.waiting_tag
        ),
        ("thanks", "rent", tag)
    );
    // The page continues before the last entry the service READ.
    assert_eq!(
        (
            page.items[2].amount.as_str(),
            page.items[2].memo.as_str(),
            page.next.clone()
        ),
        ("25.50", "rent", tag.to_string())
    );
    assert_eq!(
        (page.items[2].sent_memo.as_str(), page.items[2].waiting_tag),
        ("", tag)
    );
    assert_eq!(page.items[2].time, "2026-11-30T01:00:00Z");
    // ONE THAT WAS SENT BEFORE THIS PAGE has its sender's memo too, with
    // the entry that ended it: no second query is made for it.
    assert_eq!(
        (
            page.items[1].memo.as_str(),
            page.items[1].sent_memo.as_str(),
            page.items[1].waiting_tag
        ),
        ("not mine", "lunch", older)
    );
    // The history's own query asks for it, and no query is built of one
    // aliased read for each waiting transfer.
    let asked = history_query("bob", 0, 0, "").unwrap();
    assert!(asked.contains("waited { memo }"), "{asked}");
    assert!(!asked.contains("m0:"), "{asked}");
    // THE MEMOS OF THE TRANSFERS THAT STILL WAIT (rows, not history) are
    // read by their numbers, which are the rows' tags: one query, the
    // service's list form.
    let carol_sent = (1, Addr::tagged(n("carol"), n("bob"), kind::WAITING, older));
    let alice_sent = (1, Addr::tagged(n("alice"), n("bob"), kind::WAITING, tag));
    let query = sent_memos_query("bob", &[carol_sent, alice_sent])
        .unwrap()
        .unwrap();
    assert_eq!(
        query,
        format!(
            r#"query {{ transfers(user: "bob", seqs: ["{older}", "{tag}"]) {{ seq tokenId to memo }} }}"#
        )
    );
    assert!(!query.contains("m0:"));
    let sent = |seq: u64, token: u32, to_kind: u8, to_tag: u64, memo: &str| {
        format!(
            r#"{{"seq":"{seq}","tokenId":{token},"to":{{"trustee":"x","beneficiary":"bob","kind":{to_kind},"tag":"{to_tag}"}},"memo":"{memo}"}}"#
        )
    };
    let answer = format!(
        r#"{{"data":{{"transfers":[{},null]}}}}"#,
        sent(older, 1, 1, older, "lunch")
    );
    // (The second has expired from the log: null in its place, no memo.)
    let memos = sent_memos_from_json(&answer, &[carol_sent, alice_sent]).unwrap();
    assert_eq!(memos, Memos::from([(carol_sent, "lunch".to_string())]));
    // An entry that is not the transfer that made THAT row wait gives no
    // memo: another number, another token, a destination that is no
    // waiting address, or one whose tag is not the number.
    for wrong in [
        sent(tag, 1, 1, tag, "x"),
        sent(older, 2, 1, older, "x"),
        sent(older, 1, 0, older, "x"),
        sent(older, 1, 1, tag, "x"),
    ] {
        let other = format!(r#"{{"data":{{"transfers":[{wrong}]}}}}"#);
        assert!(
            sent_memos_from_json(&other, &[carol_sent])
                .unwrap()
                .is_empty(),
            "{wrong}"
        );
    }
    assert_eq!(sent_memos_query("bob", &[]).unwrap(), None);
    assert!(sent_memos_from_json(
        r#"{"errors":[{"message":"permission denied"}]}"#,
        &[carol_sent]
    )
    .is_err());
    // The block the page was read at, which the query asks for beside it:
    // a reader told of a movement in a later block reads again.
    assert_eq!(page.block, 412);
    assert!(history_query("alice", 0, 0, "")
        .unwrap()
        .ends_with("headBlock }"));
    // An answer without it is not a page: nothing could be said of how
    // far it goes.
    assert!(history_from_json(
        r#"{"data":{"history":{"edges":[],"pageInfo":{"hasPreviousPage":false}}}}"#
    )
    .is_err());

    assert!(history_query("alice", 0, 0, "")
        .unwrap()
        .contains("last: 50"));
    assert!(history_query("alice", 3, 500, "42")
        .unwrap()
        .contains(r#"history(user: "alice", last: 100, tokenId: 3, before: "42")"#));
    assert!(history_query("alice", 0, 0, "4\"2").is_err());
    // THE SERVICE IS ASKED WITH NO FILTER: the query names no address and
    // no billing service. What a view leaves out it leaves out of the
    // page it read (`a_view_keeps_of_a_page_what_it_shows`).
    let asked = history_query("alice", 3, 10, "").unwrap();
    assert!(
        !asked.contains("without") && !asked.contains("address") && !asked.contains("vserver"),
        "{asked}"
    );
    // WHO BILLS IS ASKED BESIDE THE PAGE, of the same block: the account
    // a page's movements of fuel are told apart by is the one its own
    // answer names.
    assert!(
        asked.ends_with("billingService headBlock }") && !asked.contains("fuel"),
        "{asked}"
    );
    // The kind is the billing service's own declaration's.
    assert_eq!(
        FUEL_KIND,
        psibase::services::virtual_server::KIND_FUEL.value()
    );
}

#[test]
fn what_a_person_types_is_checked_before_it_is_sent() {
    assert_eq!(parse_nonzero("1.25", 2).unwrap(), 125);
    assert!(parse_nonzero("0", 2).is_err());
    assert!(parse_amount("1.255", 2).is_err());
    assert!(check_memo(&"é".repeat(40)).is_ok());
    assert!(check_memo(&"é".repeat(41)).is_err());
    assert!(account("").is_err());
    assert_eq!(account(" bob ").unwrap().to_string(), "bob");
    assert_eq!(pending_tag(0x4d).unwrap(), 0x4d);
    assert!(pending_tag(0).is_err());
    // One query: the first page of each of the two lists and the
    // watched tokens. Nobody signed in: the watched tokens only.
    let query = snapshot_query(Some("alice"), &[1, 2]).unwrap();
    for part in [
        r#"mine(user: "alice", first: 100)"#,
        r#"heldByMe(user: "alice", first: 100)"#,
        "amount terms orders",
        "tokens(ids: [1,2])",
        "pageInfo { hasNextPage }",
    ] {
        assert!(query.contains(part), "{part} in {query}");
    }
    let public = snapshot_query(None, &[]).unwrap();
    assert!(
        public.contains("tokens(ids: [])") && !public.contains("user:"),
        "{public}"
    );
    assert_eq!(watch_list(&[3, 0, 3, 1]).unwrap(), vec![1, 3]);
}

#[test]
fn the_tokens_an_account_issues_are_asked_for_and_read_a_page_at_a_time() {
    let first = issued_tokens_query("alice").unwrap();
    assert!(
        first.contains(r#"issuedTokens(user: "alice", first: 100)"#),
        "{first}"
    );
    assert!(
        first.contains("pageInfo { hasNextPage }") && first.contains("issuer"),
        "{first}"
    );
    // Nothing of the list that is gone is asked for.
    assert!(
        !first.contains("ownedTokens")
            && !first.contains("ownershipPending")
            && !first.contains("nft"),
        "{first}"
    );
    // The next page starts after a token's number, and nothing else is a cursor.
    let next = issued_tokens_page_query("alice", 20, "7").unwrap();
    assert!(
        next.contains(r#"issuedTokens(user: "alice", first: 20, after: "7")"#),
        "{next}"
    );
    assert!(issued_tokens_page_query("alice", 20, "7\") { x").is_err());
    assert!(issued_tokens_page_query("alice", 20, "seven").is_err());

    // The answer is what the ledger lists as issued by the account: the
    // tokens it created, by number, each with its issuer and settings.
    let (mut l, t) = world();
    let seen = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 0,
                max_issued: 1_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    let bobs = l
        .push(
            n("bob"),
            &Action::Create {
                precision: 4,
                max_issued: 10,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    let answer = |me: &str, limit: usize| {
        use tokens_core::ledger::{LedgerRead, Slice};
        let rows = l.issued_by(n(me), &Slice::first(limit));
        let edges: Vec<serde_json::Value> = rows
            .rows
            .iter()
            .map(|(id, ())| serde_json::json!({ "node": token_json(&l, *id) }))
            .collect();
        serde_json::json!({ "data": { "issuedTokens": { "edges": edges, "pageInfo": { "hasNextPage": rows.more } } } })
            .to_string()
    };
    let page = issued_page_from_json(&answer("alice", 10)).unwrap();
    assert!(!page.more);
    let read: Vec<(u32, String, bool)> = page
        .tokens
        .iter()
        .map(|(id, info)| {
            let details = token_details(*id, info);
            (*id, details.issuer, details.issuer_sees_all)
        })
        .collect();
    assert_eq!(
        read,
        [
            (t, "alice".to_string(), false),
            (seen, "alice".to_string(), true)
        ]
    );
    // A page of one says there are more; bob's list is bob's.
    let page = issued_page_from_json(&answer("alice", 1)).unwrap();
    assert!(page.more);
    assert_eq!(
        page.tokens.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [t]
    );
    let page = issued_page_from_json(&answer("bob", 10)).unwrap();
    assert_eq!(
        page.tokens.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [bobs]
    );
    assert!(issued_page_from_json(&answer("carol", 10))
        .unwrap()
        .tokens
        .is_empty());
}

#[test]
fn one_tokens_balance_is_asked_for_by_its_key_and_reads_as_its_line_in_the_list() {
    assert!(balance_query("alice", 7).unwrap().contains(
        r#"address(tokenId: 7, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#
    ));
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    // What the service answers for an account's own balance of a token.
    let answer = |me: &str, token: u32| {
        use tokens_core::ledger::Ledger;
        let info = tokens_core::view::read_token(&l, token);
        let row = l.row(token, &Addr::own(n(me))).zip(info).map(|(row, t)| {
            serde_json::json!({ "amount": row.amount.to_string(), "token": {
                "id": token, "precision": t.precision, "flags": t.flags, "proxies": t.proxies, "mayProxy": t.may_proxy, "cancelled": when(t.cancelled), "issuer": account_name(t.issuer),
                "issued": t.issued.to_string(), "retired": t.retired.to_string(),
                "maxIssued": t.max_issued.to_string(),
                "icon": t.icon.as_ref().map(psibase::package_handle_text),
            }})
        });
        serde_json::json!({ "data": { "address": row } }).to_string()
    };
    // Alice has 974.50 left: the same line as in the list of her balances.
    let one = user_balance_from_json(&answer("alice", t))
        .unwrap()
        .unwrap();
    let listed = user_balances(&wallet(
        &snapshot(&l, n("alice"), 1, &BTreeSet::new()),
        &Memos::new(),
    ));
    assert_eq!(listed.len(), 1);
    assert_eq!(one, listed[0]);
    assert_eq!(
        (one.token_id, one.balance.as_str(), one.precision),
        (t, "974.50", 2)
    );
    // Bob has no balance row (the transfer only waits for him), and
    // neither has carol: neither has a balance of it.
    assert_eq!(user_balance_from_json(&answer("bob", t)).unwrap(), None);
    assert_eq!(user_balance_from_json(&answer("carol", t)).unwrap(), None);
    assert_eq!(user_balance_from_json(&answer("alice", 999)).unwrap(), None);
    assert!(user_balance_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}

/// What the service answers [`list_page_query`] for the rows `me` is the
/// beneficiary of: `limit` of them after the key `after`, read at `block`.
fn mine_page_json(l: &MemLedger, me: u64, after: RowKey, limit: usize, block: u32) -> String {
    use serde_json::json;
    use tokens_core::ledger::{LedgerRead, Slice};
    let rows = l.mine(me, &Slice::after(after, limit));
    let edges: Vec<serde_json::Value> = rows
        .rows
        .iter()
        .map(|((t, trustee, kind, tag), row)| {
            let token = tokens_core::view::read_token(l, *t).unwrap();
            json!({ "node": {
                "tokenId": t, "trustee": account_name(*trustee), "beneficiary": account_name(me),
                "kind": kind, "tag": tag.to_string(), "amount": row.amount.to_string(),
                "terms": row.terms, "orders": row.orders,
                "token": {
                    "id": t, "precision": token.precision, "flags": token.flags, "proxies": token.proxies, "mayProxy": token.may_proxy, "cancelled": when(token.cancelled), "issuer": account_name(token.issuer),
                    "issued": token.issued.to_string(), "retired": token.retired.to_string(),
                    "maxIssued": token.max_issued.to_string(),
                    "icon": token.icon.as_ref().map(psibase::package_handle_text),
                },
            }})
        })
        .collect();
    json!({ "data": { "mine": { "edges": edges, "pageInfo": { "hasNextPage": rows.more } }, "headBlock": block } }).to_string()
}

#[test]
fn a_list_goes_on_after_what_the_view_holds_with_no_row_lost_and_none_twice() {
    let (mut l, t) = world();
    let carol = n("carol");
    // Five transfers wait for carol. A view of pages of two holds the
    // first two, by key, and knows it holds the list through the second.
    for amount in 1..=5 {
        send(&mut l, "alice", Addr::own(carol), t, amount, "waits");
    }
    l.take_events();
    let hers = |l: &MemLedger| -> BTreeSet<Addr> {
        l.state
            .rows
            .keys()
            .filter(|key| key.1.beneficiary == carol)
            .map(|key| key.1)
            .collect()
    };
    assert_eq!(hers(&l).len(), 5);
    let mut view = snapshot_first(&l, carol, 1, &BTreeSet::new(), 2);
    assert_eq!(view.rows.len(), 2);
    // The cursor is the key as the service writes it: token, the other
    // account (here the sender), kind, tag.
    let through = view.reach.mine.unwrap();
    assert_eq!(
        held_through(&view, List::Mine),
        Some(format!("{t}/alice/1/{}", through.3))
    );
    // The list it holds whole does not go on.
    assert_eq!(held_through(&view, List::HeldByMe), None);
    assert_eq!(
        held_through(&snapshot(&l, carol, 1, &BTreeSet::new()), List::Mine),
        None
    );

    // She takes the first of the two the view holds. The view, kept
    // current, holds one of them; it still holds the list through the same
    // key. (The service's first page of two, asked again now, is not the
    // rows the view holds: going on after that page would skip one the
    // view never held.) Her balance, which the acceptance made, is a row
    // of the same list: the view has it if its key is within what it holds.
    let first = *view.rows.keys().next().unwrap();
    l.push(carol, &Action::Accept { token: t }).unwrap();
    l.push(
        carol,
        &Action::Transfer {
            token: t,
            from: first.1,
            to: Addr::own(carol),
            amount: l.state.rows[&first].amount,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let events: Vec<Event> = l
        .take_events()
        .into_iter()
        .filter(|(audience, _)| audience.includes(Some(carol)))
        .map(|(_, e)| e)
        .collect();
    assert!(view.apply_block(2, &events));
    assert_eq!(view.rows.keys().filter(|key| key.1.is_pending()).count(), 1);
    assert_eq!(view.reach.mine, Some(through));

    // On from what the view holds, two at a time, to the end.
    let mut seen: BTreeSet<Addr> = view.rows.keys().map(|key| key.1).collect();
    let mut after = view.reach.mine;
    let mut cursor = held_through(&view, List::Mine);
    let mut pages = 0;
    while let (Some(key), Some(text)) = (after, cursor.clone()) {
        let query = list_page_query("carol", List::Mine, 2, &text).unwrap();
        assert!(
            query.contains(&format!(
                r#"mine(user: "carol", first: 2, after: "{text}")"#
            )),
            "{query}"
        );
        assert!(
            query.contains("headBlock") && query.contains("token {"),
            "{query}"
        );
        let (page, block) =
            list_page_from_json(&mine_page_json(&l, carol, key, 2, 9), carol).unwrap();
        assert_eq!(block, 9);
        assert!(!page.rows.is_empty());
        for key in page.rows.keys() {
            assert!(seen.insert(key.1), "a row came twice");
        }
        // Each row has its token.
        assert!(page.tokens.contains_key(&t));
        after = page.reach.mine;
        cursor = held_through(&page, List::Mine);
        pages += 1;
    }
    assert_eq!(pages, 2);
    // Every row of hers was shown, once: the four transfers that still
    // wait, and her balance.
    assert_eq!(seen, hers(&l));
    assert_eq!(seen.len(), 5);

    // What is not a cursor is not put in a query; and an answer that
    // names no block is not a page.
    for bad in ["", "7/alice/\" } evil", "7/Alice/", &"7".repeat(81)] {
        assert!(
            list_page_query("carol", List::Mine, 2, bad).is_err(),
            "{bad}"
        );
    }
    assert!(list_page_from_json(
        r#"{"data":{"mine":{"edges":[],"pageInfo":{"hasNextPage":false}}}}"#,
        carol
    )
    .is_err());
}

/// One trustee's rows within one token (an account's own balance and its
/// own pockets are those it holds for itself): the same fields and the
/// same answer as a page of everything the account is the beneficiary of,
/// asked with the token and the trustee, and from the start when there is
/// no cursor.
#[test]
fn what_one_trustee_holds_for_the_account_in_one_token_is_asked_as_a_page_of_the_same_list() {
    let whole = list_page_query(
        "carol",
        List::Mine,
        5,
        "7/alice/16/000000000000000000000000000000a7",
    )
    .unwrap();
    let within = mine_within_query("carol", 7, "carol", 5, "").unwrap();
    assert!(
        within.contains(r#"mine(user: "carol", tokenId: 7, trustee: "carol", first: 5)"#),
        "{within}"
    );
    // The same fields after the arguments, and the block it was read at.
    let fields = |query: &str| query[query.find(") {").unwrap()..].to_string();
    assert_eq!(fields(&within), fields(&whole));
    let on = mine_within_query(
        "carol",
        7,
        "carol",
        5,
        "7/carol/16/000000000000000000000000000000a7",
    )
    .unwrap();
    assert!(
        on.contains(r#"first: 5, after: "7/carol/16/000000000000000000000000000000a7")"#),
        "{on}"
    );
    // What is not an account or a cursor is not put in a query.
    assert!(mine_within_query("carol", 7, "Carol\"", 5, "").is_err());
    assert!(mine_within_query("car ol", 7, "carol", 5, "").is_err());
    for bad in ["7/carol/\" } evil", "7/Carol/", &"7".repeat(81)] {
        assert!(
            mine_within_query("carol", 7, "carol", 5, bad).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn what_a_custodian_would_take_and_holds_is_one_query_and_the_escrows_own_terms_come_first() {
    let query = custody_query("carol", 7, "exchange", 16).unwrap();
    assert!(
        query.contains(r#"offer(tokenId: 7, account: "exchange", kind: 16)"#),
        "{query}"
    );
    assert!(
        query.contains(r#"address(tokenId: 7, trustee: "exchange", beneficiary: "carol", kind: 16, tag: "0") { amount terms orders }"#),
        "{query}"
    );
    assert!(query.contains("token(tokenId: 7) { precision }"), "{query}");
    // Only a custodian's own kinds, never an account for itself, and
    // nothing that is not an account goes into a query.
    for kind in [0, 1, 2, 3, 15] {
        assert!(
            custody_query("carol", 7, "exchange", kind).is_err(),
            "{kind}"
        );
    }
    assert!(custody_query("carol", 7, "carol", 16).is_err());
    assert!(custody_query("carol", 7, "exchange\" } evil", 16).is_err());
    assert!(custody_query("Car ol", 7, "exchange", 16).is_err());

    let terms_read = |answer: &str| {
        custody_from_json(&format!(r#"{{"data":{answer}}}"#))
            .unwrap()
            .terms
    };
    // (The raw terms are checked by themselves, just below; the cases
    // after that compare everything else.)
    let read = |answer: &str| Custody {
        terms: None,
        ..custody_from_json(&format!(r#"{{"data":{answer}}}"#)).unwrap()
    };
    let exchange = EXCHANGE_TERMS;
    // THE TERMS A DEPOSIT STATES THAT IT EXPECTS: the row's where there is
    // a row, whatever is offered now; else the offer's; else none.
    let row_terms = terms::TRUSTEE_WITHDRAWS | terms::KEEP_ZERO;
    assert_eq!(
        terms_read(&format!(
            r#"{{"offer":{exchange},"address":null,"token":{{"precision":2}}}}"#
        )),
        Some(exchange)
    );
    assert_eq!(
        terms_read(&format!(
            r#"{{"offer":{exchange},"address":{{"amount":"0","terms":{row_terms},"orders":0}},"token":{{"precision":2}}}}"#
        )),
        Some(row_terms)
    );
    assert_eq!(
        terms_read(r#"{"offer":null,"address":null,"token":{"precision":2}}"#),
        None
    );
    let custody = |takes_deposits, withdrawable, whole_only, opened, held: &str| Custody {
        takes_deposits,
        withdrawable,
        whole_only,
        opened,
        frozen: false,
        held: held.into(),
        terms: None,
    };
    // No escrow yet: the offer's terms. An exchange's: taken, the user's
    // to take back, in part.
    assert_eq!(
        read(&format!(
            r#"{{"offer":{exchange},"address":null,"token":{{"precision":2}}}}"#
        )),
        custody(true, true, false, false, "0.00")
    );
    // Neither an offer nor an escrow: nothing is taken, nothing is held.
    assert_eq!(
        read(r#"{"offer":null,"address":null,"token":{"precision":2}}"#),
        custody(false, false, false, false, "0.00")
    );
    // An escrow that exists goes by its own terms, whatever is offered
    // now: here only its trustee withdraws, and only all at once, under an
    // offer that is neither; and its beneficiary's deposit is taken after
    // the offer was withdrawn.
    let one_way = terms::TRUSTEE_WITHDRAWS | terms::ALL_OR_NOTHING;
    assert_eq!(
        read(&format!(
            r#"{{"offer":{exchange},"address":{{"amount":"1250","terms":{one_way},"orders":0}},"token":{{"precision":2}}}}"#
        )),
        custody(true, false, true, true, "12.50")
    );
    assert_eq!(
        read(&format!(
            r#"{{"offer":null,"address":{{"amount":"0","terms":{exchange},"orders":0}},"token":{{"precision":2}}}}"#
        )),
        custody(true, true, false, true, "0.00")
    );
    // The trustee opened it with no offer: either party takes from it, in
    // part, and the user's own deposit lands there.
    let default = terms::DEFAULT;
    assert_eq!(
        read(&format!(
            r#"{{"offer":null,"address":{{"amount":"5","terms":{default},"orders":0}},"token":{{"precision":0}}}}"#
        )),
        custody(true, true, false, true, "5")
    );
    // Frozen by the token's issuer: nothing goes in, and it says so. A
    // standing order for proofs is not a freeze.
    let frozen = orders::FROZEN | orders::TRUSTEE_PROVES;
    assert_eq!(
        read(&format!(
            r#"{{"offer":{exchange},"address":{{"amount":"5","terms":{exchange},"orders":{frozen}}},"token":{{"precision":0}}}}"#
        )),
        Custody {
            takes_deposits: false,
            frozen: true,
            ..custody(false, true, false, true, "5")
        }
    );
    let proves = orders::TRUSTEE_PROVES;
    assert!(!read(&format!(r#"{{"offer":null,"address":{{"amount":"5","terms":{exchange},"orders":{proves}}},"token":{{"precision":0}}}}"#)).frozen);
    // No such token, or the service's refusal: an error, not a guess.
    assert!(custody_from_json(r#"{"data":{"offer":null,"address":null,"token":null}}"#).is_err());
    assert!(custody_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}

#[test]
fn an_address_is_named_asked_for_and_read_with_its_frozen_bit() {
    let bob = address("bob", "bob", 0, 0).unwrap();
    assert_eq!(bob, Addr::own(n("bob")));
    let query = address_query(7, &bob);
    assert!(query.contains(r#"address(tokenId: 7, trustee: "bob", beneficiary: "bob", kind: 0, tag: "0") { amount terms orders }"#), "{query}");
    let tagged = address("exchange", "bob", 16, 0x4d).unwrap();
    assert!(address_query(7, &tagged).contains(r#"kind: 16, tag: "77""#));
    // A tag past what a JSON number holds exactly is written whole.
    let large = address("exchange", "bob", 16, u64::MAX).unwrap();
    assert!(address_query(7, &large).contains(r#"kind: 16, tag: "18446744073709551615""#));
    // Not an address: no account, a tag without a kind, and the token's
    // own two (unissued, retired).
    assert!(address("", "bob", 0, 0).is_err());
    assert!(address("bob", "bob", 0, 0x4d).is_err());
    assert!(address("bob", "bob", kind::UNISSUED, 0).is_err());
    assert!(address("bob", "bob", kind::RETIRED, 0).is_err());

    let frozen = orders::FROZEN;
    let own = terms::OWN;
    let read = address_from_json(&format!(
        r#"{{"data":{{"address":{{"amount":"1250","terms":{own},"orders":{frozen}}},"token":{{"precision":2}}}}}}"#
    ))
    .unwrap();
    assert_eq!(
        (read.amount.as_str(), read.exists, read.frozen),
        ("12.50", true, true)
    );
    // No row: nothing is there and nothing is frozen.
    let none = address_from_json(r#"{"data":{"address":null,"token":{"precision":2}}}"#).unwrap();
    assert_eq!(
        (none.amount.as_str(), none.exists, none.frozen),
        ("0.00", false, false)
    );
    assert!(address_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}

#[test]
fn a_live_wallet_keeps_what_senders_said_between_calls() {
    let (mut l, t) = world();
    let mut live = Live {
        view: snapshot(&l, n("bob"), 1, &BTreeSet::new()),
        memos: Memos::new(),
    };
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent é");
    send(&mut l, "alice", Addr::own(n("bob")), t, 100, "");
    let events: Vec<Event> = l
        .take_events()
        .into_iter()
        .filter(|(audience, _)| audience.includes(Some(n("bob"))))
        .map(|(_, e)| e)
        .collect();
    assert!(live.view.apply_block(2, &events));
    keep_memos(&mut live.memos, &live.view, &events);
    live.view
        .supply_token(t, tokens_core::view::read_token(&l, t).unwrap());
    // The memo of a transfer sent while the wallet is open comes with its
    // event: nothing is asked.
    let shown = wallet(&live.view, &live.memos);
    let said: BTreeSet<&str> = shown.pending.iter().map(|p| p.memo.as_str()).collect();
    assert_eq!(said, BTreeSet::from(["rent é", ""]));
    // Through its bytes, whole; and bytes that are not one are refused.
    let bytes = live.to_bytes();
    assert_eq!(Live::from_bytes(&bytes), Some(live.clone()));
    assert_eq!(Live::from_bytes(&bytes[..bytes.len() - 1]), None);
    assert_eq!(Live::from_bytes(&live.view.to_bytes()), None);
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(Live::from_bytes(&longer), None);
    // The waiting transfers of a wallet opened later are what the one
    // query for their memos is asked about.
    // (By their numbers, which are the tags of their rows: both in the
    // one list.)
    let waits = waiting_in(&live.view);
    assert_eq!(waits.len(), 2);
    let asked = sent_memos_query("bob", &waits).unwrap().unwrap();
    assert!(
        asked.contains(&format!(
            r#"transfers(user: "bob", seqs: ["{}", "{}"])"#,
            waits[0].1.tag, waits[1].1.tag
        )),
        "{asked}"
    );

    // Bob accepts one: its memo is forgotten with its row.
    let (key, _) = live
        .memos
        .iter()
        .find(|(_, memo)| !memo.is_empty())
        .map(|(k, m)| (*k, m.clone()))
        .unwrap();
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("bob"),
        &Action::Transfer {
            token: t,
            from: key.1,
            to: Addr::own(n("bob")),
            amount: 2550,
            memo: "thanks".into(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    let events: Vec<Event> = l
        .take_events()
        .into_iter()
        .filter(|(audience, _)| audience.includes(Some(n("bob"))))
        .map(|(_, e)| e)
        .collect();
    assert!(live.view.apply_block(3, &events));
    keep_memos(&mut live.memos, &live.view, &events);
    assert_eq!(live.memos.len(), 1);
    assert_eq!(wallet(&live.view, &live.memos).pending.len(), 1);
}

#[test]
fn one_tokens_addresses_are_a_page_of_each_list_with_their_terms_in_plain_words() {
    let query = addresses_query("alice", 7, 20, Some(""), Some("7/bob/1/167")).unwrap();
    assert!(query.contains(r#"mine(user: "alice", tokenId: 7, first: 20) { edges { node { tokenId trustee beneficiary kind tag amount terms orders }"#), "{query}");
    assert!(
        query.contains(r#"heldByMe(user: "alice", tokenId: 7, first: 20, after: "7/bob/1/167")"#),
        "{query}"
    );
    assert!(query.ends_with("headBlock }"), "{query}");
    // A list that was read to its end is not asked for again; neither is
    // nothing at all; and what is not a cursor is not put in a query.
    let only = addresses_query("alice", 7, 20, None, Some("")).unwrap();
    assert!(
        !only.contains("mine(") && only.contains("heldByMe("),
        "{only}"
    );
    assert!(addresses_query("alice", 7, 20, None, None).is_err());
    assert!(addresses_query("alice", 7, 20, Some("7/Bob\" }"), None).is_err());

    // From a ledger: alice sent bob a payment that waits, holds a deposit at
    // the exchange and fuel at the billing service, and set an escrow up
    // for carol with a standing order.
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    send(
        &mut l,
        "alice",
        Addr::escrow(n("exchange"), n("alice"), TRADING),
        t,
        500,
        "",
    );
    send(
        &mut l,
        "alice",
        Addr::escrow(n(BILLS), n("alice"), FUEL_KIND),
        t,
        30,
        "",
    );
    let for_carol = Addr::tagged(n("alice"), n("carol"), 20, 0x4d);
    let all_or_nothing = TermsData {
        trustee_withdraws: true,
        all_or_nothing: true,
        ..TermsData::default()
    };
    l.push(
        n("alice"),
        &Action::SetOrder {
            token: t,
            addr: for_carol,
            on: true,
            terms: Some(terms_bits(&all_or_nothing).unwrap()),
        },
    )
    .unwrap();
    let view = snapshot(&l, n("alice"), 5, &BTreeSet::new());
    let page = address_page(&view, 5, 2, &memos_of(&l, &view));
    assert_eq!(
        (page.next_mine.clone(), page.next_held.clone(), page.block),
        (None, None, 5)
    );
    let row = |trustee: &str, beneficiary: &str, kind: u8| {
        page.rows
            .iter()
            .find(|r| r.trustee == trustee && r.beneficiary == beneficiary && r.kind == kind)
            .unwrap_or_else(|| panic!("{trustee} {beneficiary} {kind}"))
    };
    // Her balance: hers to take, and what others send waits (no accept).
    let own = row("alice", "alice", 0);
    assert_eq!(
        (own.amount.as_str(), own.terms.strangers_deposit, own.frozen),
        ("969.20", false, false)
    );
    // The payment that waits: either of the two takes it, whole; with
    // what she said.
    let waits = row("alice", "bob", kind::WAITING);
    assert_eq!(
        (waits.amount.as_str(), waits.memo.as_str(), waits.tag != 0),
        ("25.50", "rent", true)
    );
    assert!(
        waits.terms.trustee_withdraws
            && waits.terms.beneficiary_withdraws
            && waits.terms.all_or_nothing
    );
    // Fuel: only its trustee takes it, and anybody may add to it.
    let fuel = row(BILLS, "alice", FUEL_KIND);
    assert_eq!(
        fuel.terms,
        TermsData {
            trustee_withdraws: true,
            strangers_deposit: true,
            kept_at_zero: true,
            ..TermsData::default()
        }
    );
    // The escrow she set up: empty, on her terms, with her standing order.
    let set_up = row("alice", "carol", 20);
    assert_eq!(
        (
            set_up.amount.as_str(),
            set_up.terms,
            set_up.trustee_proves,
            set_up.beneficiary_proves
        ),
        ("0.00", all_or_nothing, true, false)
    );
    assert_eq!(set_up.tag, 0x4d);

    // Terms nobody could take funds out under are refused before a
    // transaction is made; the bits are the service's.
    assert!(terms_bits(&TermsData {
        strangers_deposit: true,
        ..TermsData::default()
    })
    .is_err());
    let every = TermsData {
        trustee_withdraws: true,
        beneficiary_withdraws: true,
        strangers_deposit: true,
        kept_at_zero: true,
        all_or_nothing: true,
    };
    // (Every term a person sets in the wallet: the bit by which a trustee
    // SERVICE links its rows' transfers by counterparty, `terms::LINKS`,
    // is no choice of a form, and is not said of a row either.)
    assert_eq!(
        terms_bits(&every).unwrap(),
        terms::OFFERABLE & !terms::LINKS
    );
    assert_eq!(terms_of(terms::OFFERABLE), every);

    // Setting an escrow up: the trustee's own kinds only, and nothing
    // that would leave no row.
    let (addr, bits) = escrow_to_set_up("alice", "carol", 20, 0x4d, &all_or_nothing, true).unwrap();
    assert_eq!(
        (addr, bits),
        (for_carol, terms::TRUSTEE_WITHDRAWS | terms::ALL_OR_NOTHING)
    );
    assert!(escrow_to_set_up("alice", "carol", 1, 0, &all_or_nothing, true).is_err());
    assert!(escrow_to_set_up("alice", "carol", 20, 0, &all_or_nothing, false).is_err());
    assert!(escrow_to_set_up(
        "alice",
        "carol",
        20,
        0,
        &TermsData {
            kept_at_zero: true,
            ..all_or_nothing
        },
        false
    )
    .is_ok());
    assert!(escrow_to_set_up("alice", "Not A Name", 20, 0, &all_or_nothing, true).is_err());

    // A page that did not reach a list's end says where it goes on.
    let part = snapshot_first(&l, n("alice"), 5, &BTreeSet::new(), 1);
    let page = address_page(&part, 5, 2, &Memos::new());
    assert_eq!(page.rows.len(), 2);
    assert!(page.next_mine.is_some() && page.next_held.is_some());

    // One address's history is read as the user's history of the token
    // (the view keeps the address's rows of the page), and never without
    // a token.
    let query = address_history_query("bob", t, 10, "").unwrap();
    assert!(
        query.contains(&format!(r#"history(user: "bob", last: 10, tokenId: {t})"#)),
        "{query}"
    );
    assert_eq!(query, history_query("bob", t, 10, "").unwrap());
    assert!(address_history_query("bob", 0, 10, "").is_err());
}

/// What the query service answers [`acceptance_query`] for `me` and a
/// token, from this ledger.
fn acceptance_json(l: &MemLedger, me: &str, token: u32) -> String {
    use tokens_core::ledger::Ledger;
    let own = l
        .row(token, &Addr::own(n(me)))
        .map(|row| serde_json::json!({ "amount": row.amount.to_string(), "terms": row.terms }));
    serde_json::json!({ "data": {
        "address": own,
        // (`HolderState`'s text.)
        "holder": match l.holder(token, n(me)) {
            None => "none",
            Some(tokens_core::Holder::Approved) => "approved",
            Some(tokens_core::Holder::Rejected) => "rejected",
        },
        "token": token_json(l, token),
    }})
    .to_string()
}

#[test]
fn an_account_that_has_not_accepted_a_token_is_told_so_and_what_its_issuer_recorded() {
    let query = acceptance_query("bob", 7).unwrap();
    for part in [
        r#"address(tokenId: 7, trustee: "bob", beneficiary: "bob", kind: 0, tag: "0")"#,
        r#"holder(tokenId: 7, account: "bob")"#,
        "token(tokenId: 7) { id precision flags proxies mayProxy cancelled issuer",
    ] {
        assert!(query.contains(part), "{part} in {query}");
    }
    assert!(acceptance_query("Not A Name", 7).is_err());

    let (mut l, _) = world();
    // A token whose issuer kept its say over who holds it: the `accept`
    // group among what it may proxy (which needs the issuer to see all).
    let t = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: tokens_core::proxy::ACCEPT,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        n("alice"),
        &Action::Mint {
            token: t,
            amount: 100_000,
            memo: String::new(),
        },
    )
    .unwrap();
    // What is sent to bob waits: he has not accepted the token, and has
    // no balance of it.
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let bob = acceptance_from_json(&acceptance_json(&l, "bob", t)).unwrap();
    assert_eq!(
        (bob.token_id, bob.accepted, bob.standing, bob.refused()),
        (t, false, Standing::None, false)
    );
    assert_eq!(account_name(bob.info.issuer), "alice");
    // His wallet says the same of the line it has for the token.
    let shown = wallet(&snapshot(&l, n("bob"), 1, &BTreeSet::new()), &Memos::new());
    assert_eq!(shown.balances.len(), 1);
    assert!(!shown.balances[0].accepted && shown.pending.len() == 1);

    // The issuer rejects carol in advance: she is told, and no acceptance
    // is offered. Approving bob shows too.
    l.push(
        n("alice"),
        &Action::SetHolder {
            token: t,
            account: n("carol"),
            holder: Some(tokens_core::Holder::Rejected),
        },
    )
    .unwrap();
    l.push(
        n("alice"),
        &Action::SetHolder {
            token: t,
            account: n("bob"),
            holder: Some(tokens_core::Holder::Approved),
        },
    )
    .unwrap();
    let carol = acceptance_from_json(&acceptance_json(&l, "carol", t)).unwrap();
    assert_eq!(
        (carol.accepted, carol.standing, carol.refused()),
        (false, Standing::Rejected, true)
    );
    assert_eq!(
        l.push(n("carol"), &Action::Accept { token: t }),
        Err(tokens_core::Error::HolderRejected)
    );
    let bob = acceptance_from_json(&acceptance_json(&l, "bob", t)).unwrap();
    assert_eq!(
        (bob.accepted, bob.standing, bob.refused()),
        (false, Standing::Approved, false)
    );

    // Bob accepts: a balance of nothing is an accepted token.
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    let bob = acceptance_from_json(&acceptance_json(&l, "bob", t)).unwrap();
    assert!(bob.accepted && !bob.refused());
    let shown = wallet(&snapshot(&l, n("bob"), 2, &BTreeSet::new()), &Memos::new());
    assert!(shown.balances[0].accepted);
    assert_eq!(shown.balances[0].amount, "0.00");

    // A rejection does nothing to an account that already holds the
    // token, and stops binding once the token is open to all.
    l.push(
        n("alice"),
        &Action::SetHolder {
            token: t,
            account: n("bob"),
            holder: Some(tokens_core::Holder::Rejected),
        },
    )
    .unwrap();
    let bob = acceptance_from_json(&acceptance_json(&l, "bob", t)).unwrap();
    assert_eq!(
        (bob.accepted, bob.standing, bob.refused()),
        (true, Standing::Rejected, false)
    );
    l.push(
        n("alice"),
        &Action::GiveUpProxy {
            token: t,
            bits: tokens_core::proxy::ACCEPT,
        },
    )
    .unwrap();
    let carol = acceptance_from_json(&acceptance_json(&l, "carol", t)).unwrap();
    assert!(
        !carol.refused(),
        "an open token binds nobody by what was recorded"
    );
    l.push(n("carol"), &Action::Accept { token: t }).unwrap();

    assert!(acceptance_from_json(&acceptance_json(&l, "bob", 999)).is_err());
    assert!(acceptance_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}

#[test]
fn another_app_is_told_one_of_three_things_about_the_user_and_a_token() {
    let (mut l, _) = world();
    let t = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: tokens_core::proxy::ACCEPT,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    let told = |l: &MemLedger, who: &str| {
        let found = acceptance_from_json(&acceptance_json(l, who, t)).unwrap();
        (found.answer(), found.answer().name())
    };
    // NONE: bob has not accepted the token. So has carol, whom the issuer
    // rejected in advance: what an issuer recorded is not what an app is told.
    l.push(
        n("alice"),
        &Action::SetHolder {
            token: t,
            account: n("carol"),
            holder: Some(tokens_core::Holder::Rejected),
        },
    )
    .unwrap();
    assert_eq!(told(&l, "bob"), (Accepted::None, "none"));
    assert_eq!(told(&l, "carol"), (Accepted::None, "none"));
    // ACCEPTED: he accepts it; and whether payments then wait or land.
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    assert_eq!(told(&l, "bob"), (Accepted::Accepted, "accepted"));
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    assert_eq!(told(&l, "bob"), (Accepted::Accepted, "accepted"));
    // REJECTED: he refuses the token from now on; and takes it again.
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    assert_eq!(told(&l, "bob"), (Accepted::Rejected, "rejected"));
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    assert_eq!(told(&l, "bob"), (Accepted::Accepted, "accepted"));
    // A row read through its issuer's contract may carry no terms: accepted.
    let bare = r#"{"data":{"address":{"amount":"5"},"holder":"none","token":TOKEN}}"#
        .replace("TOKEN", &token_json(&l, t).to_string());
    assert_eq!(
        acceptance_from_json(&bare).unwrap().answer(),
        Accepted::Accepted
    );
}

#[test]
fn a_tokens_settings_read_as_what_its_issuer_may_do() {
    let details = |flags: u8, proxies: u8, may_proxy: u8| {
        token_details(
            1,
            &TokenInfo {
                precision: 2,
                flags,
                proxies,
                may_proxy,
                cancelled: 0,
                issuer: n("alice"),
                issued: 0,
                retired: 0,
                max_issued: 100,
                icon: None,
                name: None,
            },
        )
    };
    use tokens_core::proxy;
    // A plain token: nothing given up, nothing proxied, and nothing that
    // can come to be: so it is open to all, for good.
    let plain = details(0, 0, 0);
    assert_eq!(plain.issuer, "alice");
    assert!(
        !plain.unrecallable && !plain.unfreezable && !plain.uncancellable && !plain.issuer_sees_all
    );
    assert!(
        !plain.approves_holders && plain.open_to_all && plain.proxies == 0 && plain.may_proxy == 0
    );
    // The issuer chooses its holders: `accept` is proxied now.
    let chooses = details(token_flag::ISSUER_SEES_ALL, proxy::ACCEPT, proxy::ACCEPT);
    assert!(chooses.approves_holders && !chooses.open_to_all && chooses.issuer_sees_all);
    // It may come to, and does not now.
    let may = details(
        token_flag::ISSUER_SEES_ALL,
        0,
        proxy::ACCEPT | proxy::TRANSFER,
    );
    assert!(!may.approves_holders && !may.open_to_all && may.may_proxy == 3);
    assert!(details(token_flag::UNCANCELLABLE, 0, 0).uncancellable);
    // What `setTokenConf` is sent to turn a setting on is the setting's
    // own bit; the setting fixed at creation is refused in the service's
    // words; and none of the three is turned off: nothing is sent.
    for bit in [
        token_flag::UNRECALLABLE,
        token_flag::UNFREEZABLE,
        token_flag::UNCANCELLABLE,
    ] {
        assert_eq!(setting_to_turn_on(bit, true).unwrap(), bit);
        assert_eq!(
            setting_to_turn_on(bit, false).unwrap_err().to_string(),
            query_error(CANNOT_TURN_OFF).to_string()
        );
    }
    assert_eq!(
        (
            token_flag::UNRECALLABLE,
            token_flag::UNFREEZABLE,
            token_flag::UNCANCELLABLE
        ),
        (1, 2, 4)
    );
    for enabled in [true, false] {
        let refused = setting_to_turn_on(token_flag::ISSUER_SEES_ALL, enabled)
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("fixed when the token is created"),
            "{refused}"
        );
    }
    // What an issuer records, as an answer says it: a word, never a
    // number (the number is the stored row's and the event's byte only).
    for (word, standing) in [
        ("none", Standing::None),
        ("approved", Standing::Approved),
        ("rejected", Standing::Rejected),
    ] {
        assert_eq!(
            holder_from_json(&format!(r#"{{"data":{{"holder":"{word}"}}}}"#)).unwrap(),
            standing
        );
    }
    for not_a_word in [r#""2""#, "2", r#""Rejected""#] {
        assert!(
            holder_from_json(&format!(r#"{{"data":{{"holder":{not_a_word}}}}}"#)).is_err(),
            "{not_a_word}"
        );
    }
    assert!(holder_query(3, "bob")
        .unwrap()
        .contains(r#"holder(tokenId: 3, account: "bob")"#));
}

#[test]
fn an_issuer_that_sees_all_reads_its_tokens_holders_and_whole_history() {
    let query = holders_query("alice", 3, 20, "").unwrap();
    assert!(
        query.contains(r#"holders(user: "alice", tokenId: 3, first: 20)"#),
        "{query}"
    );
    let next = holders_query("alice", 3, 20, "bob").unwrap();
    assert!(next.contains(r#"first: 20, after: "bob")"#), "{next}");
    assert!(holders_query("alice", 3, 20, "bob\") { x").is_err());

    let mut l = MemLedger::default();
    for name in ["alice", "bob", "carol"] {
        l.accounts.insert(n(name));
    }
    l.accounts.insert(SERVICE);
    let t = l
        .push(
            n("alice"),
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        n("alice"),
        &Action::Mint {
            token: t,
            amount: 100_000,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(n("bob"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("bob"),
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    l.push(n("carol"), &Action::Accept { token: t }).unwrap();
    l.push(
        n("alice"),
        &Action::Freeze {
            token: t,
            addr: Addr::own(n("carol")),
            frozen: true,
        },
    )
    .unwrap();
    let answer = |limit: usize, after: Option<&str>| {
        use tokens_core::ledger::{Ledger, LedgerRead, Slice};
        let slice = match after {
            Some(after) => Slice::after(n(after), limit),
            None => Slice::first(limit),
        };
        let rows = l.holders_of(t, &slice);
        let edges: Vec<serde_json::Value> = rows
            .rows
            .iter()
            .map(|(account, ())| {
                let row = l.row(t, &Addr::own(*account)).unwrap();
                serde_json::json!({ "node": {
                    "trustee": account_name(*account), "amount": row.amount.to_string(), "orders": row.orders,
                }})
            })
            .collect();
        serde_json::json!({ "data": {
            "holders": { "edges": edges, "pageInfo": { "hasNextPage": rows.more } },
            "token": { "precision": 2 },
        }})
        .to_string()
    };
    let all = holders_from_json(&answer(10, None)).unwrap();
    assert_eq!(all.next, "");
    let mut read: Vec<(&str, &str, bool)> = all
        .holders
        .iter()
        .map(|h| (h.account.as_str(), h.amount.as_str(), h.frozen))
        .collect();
    read.sort();
    assert_eq!(
        read,
        [
            ("alice", "974.50", false),
            ("bob", "25.50", false),
            ("carol", "0.00", true)
        ]
    );
    // A page at a time: each page ends with the cursor of the next, and
    // the pages together are the list, each holder once.
    let first = holders_from_json(&answer(2, None)).unwrap();
    assert_eq!(first.holders.len(), 2);
    assert_eq!(first.next, first.holders[1].account);
    let rest = holders_from_json(&answer(2, Some(&first.next))).unwrap();
    assert_eq!(rest.next, "");
    let paged: Vec<&HolderLine> = first.holders.iter().chain(&rest.holders).collect();
    assert_eq!(paged, all.holders.iter().collect::<Vec<_>>());
    assert!(holders_from_json(
        r#"{"errors":[{"message":"permission denied: a token's holders"}]}"#
    )
    .is_err());

    // The whole history is asked for a page back from the newest, as an
    // account's own, and its answer is read by the same reader.
    let query = token_history_query("alice", t, 20, "").unwrap();
    assert!(
        query.contains(&format!(
            r#"tokenHistory(user: "alice", tokenId: {t}, last: 20)"#
        )),
        "{query}"
    );
    assert!(
        query.contains("headBlock") && query.contains("hasPreviousPage"),
        "{query}"
    );
    let older = token_history_query("alice", t, 20, "41").unwrap();
    assert!(older.contains(r#"last: 20, before: "41")"#), "{older}");
    assert!(token_history_query("alice", t, 20, "x").is_err());
    assert!(token_history_query("alice", 0, 20, "").is_err());
    // (With the token's own entries beside its movements: a change of
    // it is an entry of its history and no line of a wallet's activity.)
    let answer = serde_json::json!({ "data": { "headBlock": 9, "tokenHistory": {
        "pageInfo": { "hasPreviousPage": false, "endCursor": "4" },
        "edges": [
            { "cursor": "5", "node": { "seq": "5", "transfer": {
                "time": "2026-12-05T00:00:00Z", "tokenId": t,
                "from": { "trustee": "bob", "beneficiary": "bob", "kind": 0, "tag": "0" },
                "to": { "trustee": "carol", "beneficiary": "carol", "kind": 0, "tag": "0" },
                "amount": "150", "flags": 0, "memo": "between holders", "by": "bob", "waited": null,
            }}},
            { "cursor": "4", "node": { "seq": "4", "transfer": null }},
        ],
    }}})
    .to_string();
    let page = history_from_json(&answer)
        .unwrap()
        .page("alice", &BTreeMap::from([(t, 2)]))
        .unwrap();
    assert_eq!(page.block, 9);
    assert_eq!(page.items.len(), 1);
    // (Nothing older: the last cursor is not a page to ask for.)
    assert_eq!(page.next, "");
    let line = &page.items[0];
    assert_eq!(line.time, "2026-12-05T00:00:00Z");
    // A movement between two holders, neither of them the issuer who reads it.
    assert_eq!(
        (line.kind.as_str(), line.effect, line.amount.as_str()),
        ("transferred", "neither", "1.50")
    );
    assert_eq!(
        (
            line.from_holder.as_str(),
            line.to_holder.as_str(),
            line.by.as_str()
        ),
        ("bob", "carol", "bob")
    );
}

/// SETTING FUNDS ASIDE: the escrow is the user's own, `{me, beneficiary,
/// kind, tag}`, and the transfer's terms byte is what the caller states:
/// nothing (0), or the named settings as the service's bits.
#[test]
fn funds_are_set_aside_in_an_escrow_of_the_users_own_on_the_terms_stated() {
    let ticket: u64 = 0x4d;
    // Nothing stated.
    let (addr, bits) = escrow_to_set_aside("alice", "escrow", 17, ticket, None).unwrap();
    assert_eq!((addr.kind, addr.tag, bits), (17, 0x4d, 0));
    assert_eq!(
        addr.trustee,
        psibase::AccountNumber::from_exact("alice").unwrap().value
    );
    assert_eq!(
        addr.beneficiary,
        psibase::AccountNumber::from_exact("escrow").unwrap().value
    );
    // Only the trustee (the user) takes from it.
    let only_me = TermsData {
        trustee_withdraws: true,
        beneficiary_withdraws: false,
        strangers_deposit: false,
        kept_at_zero: false,
        all_or_nothing: false,
    };
    let (_, bits) = escrow_to_set_aside("alice", "escrow", 17, 0, Some(&only_me)).unwrap();
    assert_eq!(bits, tokens_core::terms::TRUSTEE_WITHDRAWS);
    // All of it or nothing, either party.
    let whole = TermsData {
        trustee_withdraws: true,
        beneficiary_withdraws: true,
        strangers_deposit: false,
        kept_at_zero: false,
        all_or_nothing: true,
    };
    let (_, bits) = escrow_to_set_aside("alice", "escrow", 17, ticket, Some(&whole)).unwrap();
    assert_eq!(
        bits,
        tokens_core::terms::DEFAULT | tokens_core::terms::ALL_OR_NOTHING
    );
    // Refused in words: a kind below 16, terms
    // under which nobody takes the funds out, an account that is not one.
    assert!(escrow_to_set_aside("alice", "escrow", 1, 0, None).is_err());
    assert!(escrow_to_set_aside("alice", "escrow", 0, 0, None).is_err());
    let nobody = TermsData {
        trustee_withdraws: false,
        beneficiary_withdraws: false,
        strangers_deposit: true,
        kept_at_zero: false,
        all_or_nothing: false,
    };
    assert!(escrow_to_set_aside("alice", "escrow", 17, 0, Some(&nobody)).is_err());
    assert!(escrow_to_set_aside("alice", "Not An Account", 17, 0, None).is_err());
}

/// TAKING BACK names the same escrow of the user's own that setting aside
/// funded, `{me, beneficiary, kind, tag}`: what one call put there the
/// other takes out of exactly there.
#[test]
fn what_was_set_aside_is_taken_back_from_the_same_address() {
    let ticket: u64 = 0x4d;
    let (set_aside, _) = escrow_to_set_aside("alice", "escrow", 17, ticket, None).unwrap();
    let (take_back, stated) = escrow_to_set_aside("alice", "escrow", 17, ticket, None).unwrap();
    assert_eq!(set_aside, take_back);
    assert_eq!(stated, 0, "taking back states no terms");
    assert_eq!(
        take_back.trustee,
        psibase::AccountNumber::from_exact("alice").unwrap().value,
        "the user is the trustee"
    );
    // Another ticket, another kind, another beneficiary: another address.
    assert_ne!(
        set_aside,
        escrow_to_set_aside("alice", "escrow", 17, 0, None)
            .unwrap()
            .0
    );
    assert_ne!(
        set_aside,
        escrow_to_set_aside("alice", "escrow", 18, ticket, None)
            .unwrap()
            .0
    );
    assert_ne!(
        set_aside,
        escrow_to_set_aside("alice", "bob", 17, ticket, None)
            .unwrap()
            .0
    );
}

/// A page of history as the service answers it: these transfers, newest
/// first, each (number, from, to, amount, memo) with an address as
/// (trustee, beneficiary, kind, tag).
///
/// The network it is a page of names the base's billing service as
/// billing ([`BILLS`]): the answer says so beside the page, as the
/// service does. [`page_json_on`]: a page of another network.
fn page_json(
    transfers: &[(u64, (&str, &str, u8, u64), (&str, &str, u8, u64), u64, &str)],
    more: bool,
) -> String {
    page_json_on(Some(Some(BILLS)), transfers, more)
}

/// The same, of a network whose answer says `bills` of who bills: an
/// account (`Some(Some(..))`), nobody (`Some(None)`: the field is null),
/// or nothing (`None`: an answer without the field).
fn page_json_on(
    bills: Option<Option<&str>>,
    transfers: &[(u64, (&str, &str, u8, u64), (&str, &str, u8, u64), u64, &str)],
    more: bool,
) -> String {
    let place = |a: &(&str, &str, u8, u64)| serde_json::json!({ "trustee": a.0, "beneficiary": a.1, "kind": a.2, "tag": a.3.to_string() });
    let edges: Vec<serde_json::Value> = transfers
        .iter()
        .map(|(seq, from, to, amount, memo)| {
            serde_json::json!({ "cursor": seq.to_string(), "node": { "seq": seq.to_string(), "transfer": {
                "time": "2026-12-05T00:00:00Z", "tokenId": 1, "from": place(from), "to": place(to),
                "amount": amount.to_string(), "flags": 0, "memo": memo, "by": from.0, "waited": null,
            }}})
        })
        .collect();
    let end = transfers.last().map(|t| t.0.to_string());
    let mut answer = serde_json::json!({ "data": {
        "history": { "edges": edges, "pageInfo": { "hasPreviousPage": more, "endCursor": end } },
        "headBlock": 9,
    }});
    if let Some(bills) = bills {
        answer["data"]["billingService"] = serde_json::json!(bills);
    }
    answer.to_string()
}

/// A VIEW KEEPS OF A PAGE WHAT IT SHOWS: the service takes no filter, so
/// one address's Details keeps the movements in and out of that address,
/// and the Activity leaves out what the billing service did by itself
/// with the user's fuel. The page may then show fewer rows, and it still
/// goes on from the last entry the service read.
#[test]
fn a_view_keeps_of_a_page_what_it_shows() {
    let fuel = ("vserver", "bob", FUEL_KIND, 0);
    let (bob, alice, vserver) = (
        ("bob", "bob", 0, 0),
        ("alice", "alice", 0, 0),
        ("vserver", "vserver", 0, 0),
    );
    let pocket = ("bob", "bob", 16, 7);
    let page = page_json(
        &[
            (20, bob, pocket, 5, "into the pocket"),
            (19, fuel, vserver, 1, "a price taken"),
            (18, vserver, fuel, 1, "part given back"),
            (17, fuel, bob, 9, "bob takes fuel out"),
            (16, bob, fuel, 50, "bob buys fuel"),
            (15, alice, bob, 100, "from alice"),
            (14, pocket, bob, 2, "out of the pocket"),
        ],
        true,
    );
    let precisions = BTreeMap::from([(1, 0)]);
    let memos = |page: &ActivityPageData| -> Vec<String> {
        page.items.iter().map(|line| line.memo.clone()).collect()
    };
    // Everything, as answered.
    let all = history_from_json(&page)
        .unwrap()
        .page("bob", &precisions)
        .unwrap();
    assert_eq!(all.items.len(), 7);
    // THE ACTIVITY: without the two movements the billing service made by
    // itself; what bob paid in and took out himself stays.
    let quiet = history_from_json(&page)
        .unwrap()
        .without_fuel_use("bob")
        .page("bob", &precisions)
        .unwrap();
    assert_eq!(
        memos(&quiet),
        [
            "into the pocket",
            "bob takes fuel out",
            "bob buys fuel",
            "from alice",
            "out of the pocket"
        ]
    );
    // Another account's fuel is not this user's to leave out.
    let others = history_from_json(&page)
        .unwrap()
        .without_fuel_use("carol")
        .page("bob", &precisions)
        .unwrap();
    assert_eq!(others.items.len(), 7);
    // ONE ADDRESS'S DETAILS: the movements in and out of it, and no
    // other address's (not the same kind under another tag either).
    let at = Addr::tagged(n("bob"), n("bob"), 16, 7);
    let details = history_from_json(&page)
        .unwrap()
        .of_address(&at)
        .page("bob", &precisions)
        .unwrap();
    assert_eq!(memos(&details), ["into the pocket", "out of the pocket"]);
    let other_tag = Addr::tagged(n("bob"), n("bob"), 16, 8);
    let none = history_from_json(&page)
        .unwrap()
        .of_address(&other_tag)
        .page("bob", &precisions)
        .unwrap();
    assert!(none.items.is_empty());
    // A page that shows fewer rows, or none, still goes on from the last
    // entry the service READ.
    for shown in [&quiet, &details, &none] {
        assert_eq!(shown.next, "14");
    }
}

/// WHOSE MOVEMENTS ARE THE FUEL'S, A PAGE'S OWN ANSWER SAYS: the account
/// it names as billing, beside the page. On a network that names `fuel`,
/// what `fuel` did by itself with bob's fuel is left out of his activity
/// and its movements are called the fuel's; what the base's billing
/// service did there with an escrow of the same kind is a movement as
/// any other, and stays. Where the answer names nobody, or does not say,
/// nothing is fuel and nothing is left out. The fault this catches: an
/// account written into the wallet again (which would leave out the
/// wrong two entries here, and call the wrong ones fuel), and "does not
/// say" taken for an account.
#[test]
fn a_pages_fuel_is_what_the_account_its_own_answer_names_holds() {
    let its = (OTHER_BILLS, "bob", FUEL_KIND, 0);
    let bases = ("vserver", "bob", FUEL_KIND, 0);
    let (bob, fuel, vserver) = (
        ("bob", "bob", 0, 0),
        (OTHER_BILLS, OTHER_BILLS, 0, 0),
        ("vserver", "vserver", 0, 0),
    );
    let transfers = [
        (19, its, fuel, 1, "a price taken"),
        (18, fuel, its, 1, "part given back"),
        (17, bob, its, 50, "bob buys fuel"),
        (16, bases, vserver, 1, "the base's service takes"),
        (15, vserver, bases, 1, "the base's service gives"),
        (14, bob, bases, 50, "bob pays the base's service"),
    ];
    let precisions = BTreeMap::from([(1, 0)]);
    let read = |bills: Option<Option<&str>>| {
        let page = page_json_on(bills, &transfers, false);
        let said = |page: ActivityPageData| -> Vec<(String, String)> {
            page.items
                .into_iter()
                .map(|line| (line.memo, line.kind))
                .collect()
        };
        (
            history_from_json(&page).unwrap().bills().to_string(),
            said(
                history_from_json(&page)
                    .unwrap()
                    .page("bob", &precisions)
                    .unwrap(),
            ),
            said(
                history_from_json(&page)
                    .unwrap()
                    .without_fuel_use("bob")
                    .page("bob", &precisions)
                    .unwrap(),
            ),
        )
    };
    let line = |memo: &str, kind: &str| (memo.to_string(), kind.to_string());

    // The network names `fuel`.
    let (bills, all, quiet) = read(Some(Some(OTHER_BILLS)));
    assert_eq!(bills, OTHER_BILLS);
    assert_eq!(
        all,
        [
            line("a price taken", "fuel-used"),
            line("part given back", "fuel-returned"),
            line("bob buys fuel", "fueled"),
            line("the base's service takes", "released"),
            line("the base's service gives", "held"),
            line("bob pays the base's service", "held"),
        ]
    );
    assert_eq!(
        quiet.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        [
            "bob buys fuel",
            "the base's service takes",
            "the base's service gives",
            "bob pays the base's service"
        ]
    );

    // The same entries on a network that names the base's own service:
    // the other three are the fuel's.
    let (bills, all, quiet) = read(Some(Some("vserver")));
    assert_eq!(bills, "vserver");
    assert_eq!(
        all.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
        [
            "released",
            "held",
            "held",
            "fuel-used",
            "fuel-returned",
            "fueled"
        ]
    );
    assert_eq!(
        quiet.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        [
            "a price taken",
            "part given back",
            "bob buys fuel",
            "bob pays the base's service"
        ]
    );

    // Nobody bills (the field is null), and an answer that does not say
    // (no field): no account, nothing is fuel, nothing is left out.
    for bills in [Some(None), None] {
        let (account, all, quiet) = read(bills);
        assert_eq!(account, "", "{bills:?}");
        assert_eq!(
            all.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
            ["released", "held", "held", "released", "held", "held"],
            "{bills:?}"
        );
        assert_eq!(quiet, all, "{bills:?}");
    }
}

/// WHO BILLS, AS AN ANSWER SAYS IT, IS ONE OF THREE THINGS, AND THE THIRD
/// IS NEVER TAKEN FOR THE SECOND: an account; nobody (the field is
/// null); and NOT SAID (the answer has no such field), which is no word
/// that nobody bills. A refusal is an error. The question names no
/// account, and every query that brings rows to be worded asks it beside
/// them.
#[test]
fn who_bills_is_an_account_or_nobody_or_not_said() {
    assert_eq!(who_bills_query(), "query { billingService }");
    assert_eq!(
        who_bills_from_json(r#"{"data":{"billingService":"fuel"}}"#).unwrap(),
        WhoBills::Service("fuel".to_string())
    );
    assert_eq!(
        who_bills_from_json(r#"{"data":{"billingService":"vserver"}}"#).unwrap(),
        WhoBills::Service("vserver".to_string())
    );
    assert_eq!(
        who_bills_from_json(r#"{"data":{"billingService":null}}"#).unwrap(),
        WhoBills::Nobody
    );
    assert_eq!(
        who_bills_from_json(r#"{"data":{}}"#).unwrap(),
        WhoBills::NotSaid
    );
    assert_ne!(WhoBills::NotSaid, WhoBills::Nobody);
    assert_eq!(WhoBills::default(), WhoBills::NotSaid);
    assert!(who_bills_from_json(r#"{"errors":[{"message":"no field billingService"}]}"#).is_err());
    assert!(who_bills_from_json("<html>502</html>").is_err());
    // For wording: the account, and no account for either of the others.
    assert_eq!(WhoBills::Service("fuel".to_string()).account(), "fuel");
    assert_eq!(
        (WhoBills::Nobody.account(), WhoBills::NotSaid.account()),
        ("", "")
    );
    // An account is the account by its number: an answer writes one as
    // the text of its number, a row may hold its spelling; and no account
    // at all is nobody's.
    assert!(is_fuel("fuel", FUEL_KIND, "fuel"));
    assert!(!is_fuel("vserver", FUEL_KIND, "fuel"));
    assert!(!is_fuel("fuel", FUEL_KIND + 1, "fuel"));
    assert!(!is_fuel("fuel", FUEL_KIND, "") && !is_fuel("", FUEL_KIND, ""));

    // THE WALLET'S OWN ANSWER SAYS IT WITH THE VIEW, of the same block.
    let wallet = |bills: &str| {
        format!(
            r#"{{"data":{{"mine":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]{bills}}}}}"#
        )
    };
    for (field, said) in [
        (
            r#","billingService":"fuel""#,
            WhoBills::Service("fuel".to_string()),
        ),
        (r#","billingService":null"#, WhoBills::Nobody),
        ("", WhoBills::NotSaid),
    ] {
        let (view, bills) = wallet_from_snapshot(&wallet(field), n("alice"), 40, &[]).unwrap();
        assert_eq!((view.block, bills), (40, said), "{field}");
        // (The view alone, for a reader that words nothing.)
        assert_eq!(
            view_from_snapshot(&wallet(field), n("alice"), 40, &[]).unwrap(),
            view
        );
    }
    // And a page of one token's rows, with its block.
    let page = |bills: &str| {
        format!(
            r#"{{"data":{{"mine":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}}{bills},"headBlock":77}}}}"#
        )
    };
    let (_, block, bills) =
        addresses_from_json(&page(r#","billingService":"fuel""#), n("alice")).unwrap();
    assert_eq!((block, bills), (77, WhoBills::Service("fuel".to_string())));
    assert_eq!(
        addresses_from_json(&page(r#","billingService":null"#), n("alice"))
            .unwrap()
            .2,
        WhoBills::Nobody
    );
    assert_eq!(
        addresses_from_json(&page(""), n("alice")).unwrap().2,
        WhoBills::NotSaid
    );

    // EVERY QUERY THAT BRINGS ROWS TO BE WORDED ASKS IT, AND NAMES NO
    // ACCOUNT: the wallet's own (signed in or not), a token's rows, a
    // page of history, a token's whole history.
    for query in [
        snapshot_query(Some("alice"), &[1]).unwrap(),
        snapshot_query(None, &[1]).unwrap(),
        addresses_query("alice", 7, 20, Some(""), Some("")).unwrap(),
        history_query("alice", 0, 10, "").unwrap(),
        token_history_query("alice", 7, 10, "").unwrap(),
    ] {
        assert!(
            query.contains(" billingService ") && !query.contains("vserver"),
            "{query}"
        );
    }
}

/// THE FUEL LEFT OUT OF THE ACTIVITY IS THE USER'S BY NUMBER: the service
/// answers an account as the text of its number, which for an account
/// whose name is hashed is `#...`, and the user is known by its spelling.
#[test]
fn a_hashed_accounts_fuel_use_is_left_out_of_its_activity() {
    let hashed = psibase::AccountNumber::from_exact("tkbznonku").unwrap();
    assert!(hashed.is_hashed());
    let text = hashed.to_string();
    let fuel = ("vserver", text.as_str(), FUEL_KIND, 0);
    let (me, vserver) = (
        (text.as_str(), text.as_str(), 0, 0),
        ("vserver", "vserver", 0, 0),
    );
    let page = page_json(
        &[
            (19, fuel, vserver, 1, "a price taken"),
            (18, vserver, fuel, 1, "part given back"),
            (17, fuel, me, 9, "takes fuel out"),
            (16, me, fuel, 50, "buys fuel"),
        ],
        false,
    );
    let quiet = history_from_json(&page)
        .unwrap()
        .without_fuel_use("tkbznonku")
        .page("tkbznonku", &BTreeMap::from([(1, 0)]))
        .unwrap();
    let memos: Vec<String> = quiet.items.iter().map(|line| line.memo.clone()).collect();
    assert_eq!(memos, ["takes fuel out", "buys fuel"]);
}

/// THE FIRST FUEL an account was given is the oldest movement INTO its
/// fuel address: the account's history of the billing token is asked
/// oldest first, one page, and the first entry of it that is into the
/// address the billing service holds the fuel at is taken.
#[test]
fn the_first_fuel_is_the_oldest_movement_into_the_accounts_fuel() {
    let query = first_fuel_query("bob", 1).unwrap();
    assert!(
        query.contains(r#"history(user: "bob", tokenId: 1, first: 100)"#),
        "{query}"
    );
    assert!(
        !query.contains("last:") && !query.contains("address"),
        "{query}"
    );
    assert!(first_fuel_query("bob", 0).is_err());
    assert!(first_fuel_query("Not An Account", 1).is_err());
    // The page is oldest first: other movements of the token come before
    // the first fuel, and a later purchase after it. The FIRST into the
    // fuel address is taken, not the first entry and not the last.
    let fuel = ("vserver", "bob", FUEL_KIND, 0);
    let oldest_first = page_json(
        &[
            (
                3,
                ("alice", "alice", 0, 0),
                ("bob", "bob", 0, 0),
                5,
                "a payment before any fuel",
            ),
            (
                4,
                ("invite", "alice", 16, 0),
                fuel,
                1_000_000,
                "the first fuel",
            ),
            (5, ("bob", "bob", 0, 0), fuel, 77, "a later purchase"),
        ],
        false,
    );
    assert_eq!(
        first_fuel_from_json(&oldest_first, "vserver", "bob", 1).unwrap(),
        Some(1_000_000)
    );
    let row = |c: &str, d: &str, to_kind: u8, token: u32| {
        format!(
            r#"{{"data":{{"history":{{"edges":[{{"cursor":"7","node":{{"seq":"7","transfer":{{"time":"2026-12-05T00:00:00Z","tokenId":{token},"from":{{"trustee":"invite","beneficiary":"alice","kind":16,"tag":"0"}},"to":{{"trustee":"{c}","beneficiary":"{d}","kind":{to_kind},"tag":"0"}},"amount":"1000000","flags":0,"memo":"","by":"invite","waited":null}}}}}}],"pageInfo":{{"hasPreviousPage":false,"endCursor":"7"}}}},"headBlock":9}}}}"#
        )
    };
    assert_eq!(
        first_fuel_from_json(&row("vserver", "bob", FUEL_KIND, 1), "vserver", "bob", 1).unwrap(),
        Some(1_000_000)
    );
    // Not into the fuel, not this account's, not this token: nothing.
    assert_eq!(
        first_fuel_from_json(&row("vserver", "bob", 0, 1), "vserver", "bob", 1).unwrap(),
        None
    );
    assert_eq!(
        first_fuel_from_json(&row("vserver", "carol", FUEL_KIND, 1), "vserver", "bob", 1).unwrap(),
        None
    );
    assert_eq!(
        first_fuel_from_json(&row("exchange", "bob", FUEL_KIND, 1), "vserver", "bob", 1).unwrap(),
        None
    );
    assert_eq!(
        first_fuel_from_json(&row("vserver", "bob", FUEL_KIND, 3), "vserver", "bob", 1).unwrap(),
        None
    );
    // The address is the ASKER's own: a row another trustee holds is not
    // told to it.
    assert_eq!(
        first_fuel_from_json(&row("vserver", "bob", FUEL_KIND, 1), "exchange", "bob", 1).unwrap(),
        None
    );
    // An entry that is no movement of funds (a sweep) is no fuel:
    // nothing.
    let swept = r#"{"data":{"history":{"edges":[{"cursor":"7","node":{"seq":"7","transfer":null}}],"pageInfo":{"hasPreviousPage":false,"endCursor":"7"}},"headBlock":9}}"#;
    assert_eq!(
        first_fuel_from_json(swept, "vserver", "bob", 1).unwrap(),
        None
    );
    // No movement kept: nothing, and no error.
    let none =
        r#"{"data":{"history":{"edges":[],"pageInfo":{"hasPreviousPage":false}},"headBlock":9}}"#;
    assert_eq!(
        first_fuel_from_json(none, "vserver", "bob", 1).unwrap(),
        None
    );
    // A refusal is a refusal.
    assert!(first_fuel_from_json(
        r#"{"errors":[{"message":"the index is being built"}]}"#,
        "vserver",
        "bob",
        1
    )
    .is_err());
}

#[test]
fn a_tokens_totals_are_written_from_their_digits_with_the_tokens_places() {
    assert!(
        token_stats_query(7).contains("tokenStats(tokenId: 7)")
            && token_stats_query(7).contains("token(tokenId: 7) { precision }")
    );
    // A volume that outgrows 64 bits is written whole.
    let json = r#"{"data":{"tokenStats":{"transfers":"12","volume":"340282366920938463463374607431768211455","custodyMoves":"3","custodyVolume":"400","holders":5,"issued":"10000000","retired":"0","day":20002},"token":{"precision":4}}}"#;
    let s = token_stats_from_json(json).unwrap().unwrap();
    assert_eq!(s.transfers, "12");
    assert_eq!(s.volume, "34028236692093846346337460743176821.1455");
    assert_eq!(
        (s.custody_moves.as_str(), s.custody_volume.as_str()),
        ("3", "0.0400")
    );
    assert_eq!(
        (s.holders, s.issued.as_str(), s.retired.as_str(), s.day),
        (5, "1000.0000", "0.0000", 20002)
    );
    assert_eq!(
        token_stats_from_json(r#"{"data":{"tokenStats":null,"token":null}}"#).unwrap(),
        None
    );
    assert_eq!(
        (
            units_text("0", 2),
            units_text("5", 0),
            units_text("007", 2),
            units_text("x", 2),
            units_text("", 2)
        ),
        (
            Some("0.00".into()),
            Some("5".into()),
            Some("0.07".into()),
            None,
            None
        )
    );
}

/// A REFUSED FIELD IS SAID IN THE SERVICE'S WORDS, NOT AS A FAILURE TO
/// READ THE ANSWER: the service answers a field it refuses with null and
/// the refusal beside it. (The answer's null was read first, and the
/// issuer's page said "invalid type: null, expected struct HistoryJson".)
#[test]
fn a_refused_history_is_said_in_the_services_words() {
    let refused = r#"{"data":{"tokenHistory":null,"headBlock":7},"errors":[{"message":"this token keeps no history for its issuer: its issuer turns that on with setHistory","path":["tokenHistory"]}]}"#;
    let said = match history_from_json(refused) {
        Ok(_) => panic!("a refused history was read"),
        Err(error) => error.to_string(),
    };
    assert!(
        said.contains("this token keeps no history for its issuer"),
        "{said}"
    );
    assert!(!said.contains("invalid type"), "{said}");
    // TO THE ISSUER'S READ THAT REFUSAL IS A STATE: the token keeps no
    // record of its transfers yet.
    assert!(matches!(
        token_history_from_json(refused),
        Ok(TokenHistory::NotKept)
    ));
    // Any other refusal of it is an error, in the service's words.
    let other = r#"{"data":{"tokenHistory":null,"headBlock":7},"errors":[{"message":"permission denied: a token's holders and its whole history are read by its issuer"}]}"#;
    match token_history_from_json(other) {
        Err(error) => assert!(error.to_string().contains("read by its issuer"), "{error}"),
        Ok(_) => panic!("a refusal was read as an answer"),
    }
    // And a record that is kept is its page.
    let kept = r#"{"data":{"tokenHistory":{"edges":[],"pageInfo":{"hasPreviousPage":false,"endCursor":null}},"headBlock":7}}"#;
    assert!(matches!(
        token_history_from_json(kept),
        Ok(TokenHistory::Kept(_))
    ));
}

/// Whether a token keeps a record of its transfers for its issuer is
/// read from its settings: 8, which means something only with 16.
#[test]
fn a_tokens_details_say_whether_it_keeps_a_record_of_its_transfers() {
    let token = |flags: u8| {
        let json = format!(
            r#"{{"data":{{"tokens":[{{"id":7,"precision":2,"flags":{flags},"proxies":0,"mayProxy":0,"cancelled":null,"issuer":"alice","issued":"0","retired":"0","maxIssued":"100","icon":null,"name":null}}]}}}}"#
        );
        let (id, info) = tokens_from_json(&json).unwrap().remove(0);
        token_details(id, &info)
    };
    assert!(token(16).issuer_sees_all && !token(16).keeps_history);
    assert!(token(24).issuer_sees_all && token(24).keeps_history);
    assert!(!token(0).keeps_history);
}
