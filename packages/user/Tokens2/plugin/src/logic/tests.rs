use super::*;
use std::collections::BTreeSet;
use tokens2_core::actions::Action;
use tokens2_core::model::fuzz::TRADING;
use tokens2_core::model::{MemLedger, SERVICE};
use tokens2_core::view::{snapshot, snapshot_first};

fn n(name: &str) -> u64 {
    account_value(name).unwrap()
}

/// A ledger with alice's token (1000 minted), an exchange offering
/// deposits and a resource service offering fuel.
fn world() -> (MemLedger, u32) {
    let mut l = MemLedger::default();
    for name in ["alice", "bob", "carol", "exchange", "vserver"] {
        l.accounts.insert(n(name));
    }
    l.accounts.insert(SERVICE);
    let t = l.push(n("alice"), &Action::Create { precision: 2, max_issued: 1_000_000 }).unwrap().unwrap();
    l.push(n("alice"), &Action::Mint { token: t, amount: 100_000, memo: String::new() }).unwrap();
    l.push(n("exchange"), &Action::SetOffer { token: t, kind: TRADING, settings: Some(setting::EXCHANGE) }).unwrap();
    l.push(n("vserver"), &Action::SetOffer { token: t, kind: kind::FUEL, settings: Some(setting::FUEL) }).unwrap();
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
            require_ack: false,
        },
    )
    .unwrap();
}

/// What the query service answers [`snapshot_query`] for `me` (0: for
/// nobody) from this ledger, with pages of `limit` rows: each list read
/// as the service reads it, each row with its token.
fn snapshot_json(l: &MemLedger, me: u64, watch: &[u32], limit: usize) -> String {
    use serde_json::{json, Value};
    use tokens2_core::ledger::{LedgerRead, Row, Slice};
    let token = |id: u32| match tokens2_core::view::read_token(l, id) {
        Some(t) => json!({
            "id": id, "precision": t.precision, "flags": t.flags, "nft": t.nft,
            "issued": t.issued.to_string(), "burned": t.burned.to_string(),
            "maxIssued": t.max_issued.to_string(),
            "iconHash": t.icon.as_ref().map(|h| to_hex(h)), "symbol": account_name(t.symbol),
        }),
        None => Value::Null,
    };
    let escrow = |t: u32, a: Addr, row: &Row| {
        json!({
            "tokenId": t, "trustee": account_name(a.trustee), "beneficiary": account_name(a.beneficiary),
            "kind": a.kind, "tag": tag_text(a.tag), "amount": row.amount.to_string(),
            "settings": row.settings, "memo": row.memo, "data": to_hex(&row.data), "token": token(t),
        })
    };
    let list = |nodes: Vec<Value>, more: bool| {
        let edges: Vec<Value> = nodes.into_iter().map(|node| json!({ "node": node })).collect();
        json!({ "edges": edges, "pageInfo": { "hasNextPage": more } })
    };
    let mut data = serde_json::Map::new();
    data.insert("tokens".into(), watch.iter().map(|id| token(*id)).collect());
    if me != 0 {
        let records = l.records_of(me, &Slice::first(limit));
        let nodes = records
            .rows
            .iter()
            .map(|(t, r)| {
                let claimable: Vec<Value> = r
                    .claimable
                    .iter()
                    .map(|e| json!({
                        "trustee": account_name(e.trustee), "kind": e.kind,
                        "amount": e.amount.to_string(), "settings": e.settings,
                    }))
                    .collect();
                json!({
                    "tokenId": t, "own": r.own.to_string(), "heldForOthers": r.held_for_others.to_string(),
                    "heldForMe": r.held_for_me.to_string(), "state": r.state as u8,
                    "claimable": claimable, "token": token(*t),
                })
            })
            .collect();
        data.insert("holdings".into(), list(nodes, records.more));
        let held = l.held_for(me, &Slice::first(limit));
        let nodes = held.rows.iter().map(|((t, trustee, kind, tag), row)| escrow(*t, Addr::tagged(*trustee, me, *kind, *tag), row));
        data.insert("heldForMe".into(), list(nodes.collect(), held.more));
        let to_me = l.waiting_for(me, &Slice::first(limit));
        let nodes = to_me.rows.iter().map(|((t, from, tag), row)| escrow(*t, Addr::tagged(*from, me, kind::PENDING, *tag), row));
        data.insert("waitingForMe".into(), list(nodes.collect(), to_me.more));
        let from_me = l.waiting_from(me, &Slice::first(limit));
        let nodes = from_me.rows.iter().map(|((t, to, tag), row)| escrow(*t, Addr::tagged(me, *to, kind::PENDING, *tag), row));
        data.insert("waitingFromMe".into(), list(nodes.collect(), from_me.more));
    }
    json!({ "data": data }).to_string()
}

#[test]
fn a_view_survives_the_query_and_its_answer() {
    let (mut l, t) = world();
    // A second token, so that a page of one row leaves something out.
    let t2 = l.push(n("alice"), &Action::Create { precision: 0, max_issued: 1_000 }).unwrap().unwrap();
    l.push(n("alice"), &Action::Mint { token: t2, amount: 500, memo: String::new() }).unwrap();
    l.push(n("vserver"), &Action::SetOffer { token: t2, kind: kind::FUEL, settings: Some(setting::FUEL) }).unwrap();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    send(&mut l, "alice", Addr::own(n("bob")), t2, 5, "more rent");
    send(&mut l, "alice", Addr::own(n("carol")), t, 10, "one");
    send(&mut l, "alice", Addr::own(n("carol")), t2, 1, "two");
    send(&mut l, "alice", Addr::escrow(n("exchange"), n("alice"), TRADING), t, 500, "");
    send(&mut l, "alice", Addr::escrow(n("vserver"), n("bob"), kind::FUEL), t, 30, "");
    send(&mut l, "alice", Addr::escrow(n("vserver"), n("bob"), kind::FUEL), t2, 3, "");
    for name in ["alice", "bob", "carol"] {
        // A page that holds everything, and pages that do not: the view
        // read from the answer is the view the ledger gives, with the
        // same lists held as far.
        for limit in [100, 1, 2] {
            let view = snapshot_first(&l, n(name), 7, &BTreeSet::new(), limit);
            let read = view_from_snapshot(&snapshot_json(&l, n(name), &[], limit), n(name), 7, &[]).unwrap();
            assert_eq!(read, view, "{name}, pages of {limit}");
        }
    }
    // Bob has two transfers waiting, two fuel escrows and no balance yet:
    // a page of one row holds the first of each and says there are more.
    let bob = snapshot_first(&l, n("bob"), 7, &BTreeSet::new(), 1);
    assert_eq!(bob.escrows.len(), 2);
    assert!(bob.reach.held.is_some() && bob.reach.waiting_for_me.is_some());
    let shown = wallet(&bob);
    assert!(shown.more_pending && shown.more_held);
    let all = wallet(&snapshot(&l, n("bob"), 7, &BTreeSet::new()));
    assert!(!all.more_pending && !all.more_held && !all.more_balances);
    assert_eq!((all.pending.len(), all.held_for_me.len()), (2, 2));
    let public = snapshot(&l, 0, 7, &BTreeSet::from([t]));
    assert_eq!(view_from_snapshot(&snapshot_json(&l, 0, &[t], 100), 0, 7, &[t]).unwrap(), public);
    assert!(view_from_snapshot(r#"{"errors":[{"message":"permission denied"}]}"#, 1, 1, &[]).is_err());
}

#[test]
fn the_wallet_shows_balances_totals_waiting_transfers_and_what_is_held() {
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    send(&mut l, "alice", Addr::escrow(n("exchange"), n("alice"), TRADING), t, 500, "");
    send(&mut l, "alice", Addr::escrow(n("vserver"), n("bob"), kind::FUEL), t, 30, "");
    l.push(n("bob"), &Action::SetState { token: t, state: State::Reject }).unwrap();

    let alice = wallet(&snapshot(&l, n("alice"), 3, &BTreeSet::new()));
    assert_eq!(alice.user, "alice");
    assert_eq!(
        alice.balances,
        vec![BalanceLine {
            token_id: t,
            amount: "969.20".into(),
            held_for_me: "5.00".into(),
            held_for_others: "25.50".into(),
            state: State::Ask,
        }]
    );
    // What she sent and still waits: hers to take back.
    assert_eq!(alice.pending.len(), 1);
    let sent = &alice.pending[0];
    assert_eq!((sent.creditor.as_str(), sent.debitor.as_str(), sent.amount.as_str(), sent.memo.as_str()), ("alice", "bob", "25.50", "rent"));
    assert_eq!(sent.tag.len(), 32);
    // Her deposit at the exchange: she may take it out, in part.
    assert_eq!(
        alice.held_for_me,
        vec![HeldLine {
            custodian: "exchange".into(),
            account: "alice".into(),
            token_id: t,
            amount: "5.00".into(),
            kind: TRADING,
            tag: String::new(),
            withdrawable: true,
            whole_only: false,
        }]
    );

    let bob = wallet(&snapshot(&l, n("bob"), 3, &BTreeSet::new()));
    assert_eq!(bob.balances[0].held_for_me, "25.50");
    assert_eq!(bob.balances[0].state, State::Reject);
    assert_eq!(bob.pending, alice.pending);
    // His fuel: held for him, and not his to take.
    assert_eq!((bob.held_for_me[0].custodian.as_str(), bob.held_for_me[0].withdrawable), ("vserver", false));
    // Nobody signed in sees no balances.
    assert!(wallet(&snapshot(&l, 0, 3, &BTreeSet::from([t]))).balances.is_empty());

    // One of several escrows between the same two accounts is told apart
    // by its tag, which is what a withdrawal has to name.
    send(&mut l, "alice", Addr::tagged(n("exchange"), n("alice"), TRADING, 0x4d), t, 100, "");
    let both = wallet(&snapshot(&l, n("alice"), 4, &BTreeSet::new()));
    let held: Vec<(&str, &str)> = both.held_for_me.iter().map(|h| (h.tag.as_str(), h.amount.as_str())).collect();
    assert_eq!(held, vec![("", "5.00"), ("0000000000000000000000000000004d", "1.00")]);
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
    // Bob accepts: he moves the waiting transfer to his own balance.
    l.push(
        n("bob"),
        &Action::Transfer {
            token: t,
            from: waiting,
            to: Addr::own(n("bob")),
            amount: 2550,
            memo: String::new(),
            data: Vec::new(),
            require_ack: false,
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
            body[2..10].copy_from_slice(&tokens2::SERVICE.value.to_le_bytes());
            body
        })
        .collect();
    assert_eq!(bodies.len(), 2);
    assert!(apply_bodies(&mut bob, 2, &bodies));
    // The token was not in the view: it is missing until supplied.
    assert_eq!(bob.missing_tokens(), vec![t]);
    bob.supply_token(t, tokens2_core::view::read_token(&l, t).unwrap());
    assert_eq!(bob, View { since: bob.since, moves: bob.moves, ..snapshot(&l, n("bob"), 2, &BTreeSet::new()) });
    assert_eq!(wallet(&bob).balances[0].amount, "25.50");
    // A block before the one the view has come to changes nothing, and
    // neither does the block a view was read at.
    assert!(apply_bodies(&mut bob, 1, &bodies));
    assert_eq!(wallet(&bob).balances[0].amount, "25.50");
    let mut read_at_two = snapshot(&l, n("bob"), 2, &BTreeSet::new());
    assert!(apply_bodies(&mut read_at_two, 2, &bodies));
    assert_eq!(wallet(&read_at_two).balances[0].amount, "25.50");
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
        notices(n("bob"), &places, &events),
        vec![Notice { title: "alice sent you 25.50 CFE".into(), text: "rent".into(), link: "/".into() }]
    );
    assert!(notices(n("alice"), &places, &events).is_empty());
    assert!(notices(0, &places, &events).is_empty());

    l.push(
        n("bob"),
        &Action::Transfer { token: t, from: waiting, to: Addr::own(n("bob")), amount: 2550, memo: String::new(), data: Vec::new(), require_ack: false },
    )
    .unwrap();
    let events: Vec<Event> = l.take_events().into_iter().map(|(_, e)| e).collect();
    assert_eq!(notices(n("alice"), &places, &events)[0].title, "bob accepted 25.50 CFE");
    assert!(notices(n("bob"), &places, &events).is_empty());

    // A direct transfer, fuel given by somebody else, a recall.
    l.push(n("bob"), &Action::SetState { token: t, state: State::Accept }).unwrap();
    send(&mut l, "alice", Addr::own(n("bob")), t, 100, "");
    send(&mut l, "alice", Addr::escrow(n("vserver"), n("bob"), kind::FUEL), t, 30, "");
    l.push(n("alice"), &Action::Recall { token: t, from: Addr::own(n("bob")), amount: 50, memo: "oops".into() }).unwrap();
    let events: Vec<Event> = l.take_events().into_iter().map(|(_, e)| e).collect();
    let told: Vec<String> = notices(n("bob"), &places, &events).into_iter().map(|n| n.title).collect();
    assert_eq!(
        told,
        vec![
            "You received 1.00 CFE from alice",
            "vserver now holds 0.30 CFE more for you",
            "The issuer recalled 0.50 CFE from you",
        ]
    );
    // A token the reader's view has not got yet is written whole.
    assert_eq!(notices(n("bob"), &BTreeMap::new(), &events)[0].title, "You received 100 of token #1 from alice");
}

#[test]
fn another_app_is_given_what_the_user_can_spend_and_nothing_else() {
    let (mut l, t) = world();
    // Alice sends bob some, which waits; bob has chosen to accept nothing
    // yet, so he holds none of it.
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let mut alice = snapshot(&l, n("alice"), 1, &BTreeSet::new());
    alice.tokens.get_mut(&t).unwrap().symbol = account_value("cfe").unwrap();
    let lines = user_balances(&wallet(&alice));
    assert_eq!(
        lines,
        vec![UserBalanceLine {
            token_id: t,
            balance: "974.50".into(),
            symbol: "cfe".into(),
            precision: 2,
            icon_hash: String::new(),
        }]
    );
    // What only waits for somebody is not a balance of theirs.
    let bob = snapshot(&l, n("bob"), 1, &BTreeSet::new());
    assert!(wallet(&bob).pending.len() == 1);
    assert_eq!(user_balances(&wallet(&bob)), vec![]);
}

#[test]
fn the_card_lists_balances_by_symbol_and_counts_what_waits() {
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    let mut alice = snapshot(&l, n("alice"), 1, &BTreeSet::new());
    assert_eq!(card(&alice).lines, vec![("Token #1".to_string(), "974.50".to_string())]);
    alice.tokens.get_mut(&t).unwrap().symbol = account_value("cfe").unwrap();
    assert_eq!(card(&alice).lines[0].0, "CFE");
    let bob = snapshot(&l, n("bob"), 1, &BTreeSet::new());
    assert_eq!(card(&bob).lines, vec![("Waiting for you".to_string(), "1".to_string())]);
    assert_eq!(grouped("1204567.50"), "1,204,567.50");
}

#[test]
fn a_token_is_named_by_number_or_by_symbol() {
    assert_eq!(token_name("3").unwrap(), TokenName::Number(3));
    assert_eq!(token_name(" #12 ").unwrap(), TokenName::Number(12));
    assert_eq!(token_name("CFE").unwrap(), TokenName::Symbol("cfe".into()));
    assert_eq!(token_name("btc").unwrap(), TokenName::Symbol("btc".into()));
    assert!(token_name("0").is_err());
    assert!(token_name("").is_err());
    assert!(token_name("#").is_err());
    assert!(token_name("not a name!").is_err());
    assert!(token_by_symbol_query("cfe").contains(r#"tokenBySymbol(symbol: "cfe")"#));
    let found = token_by_symbol_from_json(
        r#"{"data":{"tokenBySymbol":{"id":3,"precision":2,"flags":1,"nft":12,"issued":"5","burned":"1",
            "maxIssued":"9","iconHash":null,"symbol":"cfe"}}}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!((found.0, found.1.symbol), (3, account_value("cfe").unwrap()));
    assert_eq!(token_details(found.0, &found.1).symbol, "cfe");
    assert!(token_details(found.0, &found.1).unrecallable);
    assert!(token_by_symbol_from_json(r#"{"data":{"tokenBySymbol":null}}"#).unwrap().is_none());
}

#[test]
fn history_names_each_movement_by_where_it_went() {
    let own = |a: &'static str| (a, a, kind::NONE);
    let waiting = ("alice", "bob", kind::PENDING);
    let at_exchange = ("exchange", "alice", TRADING);
    let none = ("", "", 0);
    let carol_waits = ("exchange", "carol", kind::PENDING);
    assert_eq!(describe(2, none, own("alice")), Some("minted"));
    assert_eq!(describe(3, own("alice"), none), Some("burned"));
    assert_eq!(describe(4, own("bob"), none), Some("recalled"));
    assert_eq!(describe(4, waiting, none), Some("recalled"));
    assert_eq!(describe(5, own("alice"), own("bob")), Some("transferred"));
    // Into a transfer that waits, from a balance or from an escrow.
    assert_eq!(describe(5, own("alice"), waiting), Some("credited"));
    assert_eq!(describe(5, at_exchange, carol_waits), Some("credited"));
    // Out of one: to its receiver, back to its sender, or on to another.
    assert_eq!(describe(5, waiting, own("bob")), Some("debited"));
    assert_eq!(describe(5, waiting, own("alice")), Some("returned"));
    assert_eq!(describe(5, waiting, own("carol")), Some("released"));
    // Into an escrow, whoever paid, and out of one, whoever received.
    for payer in ["alice", "exchange", "carol"] {
        assert_eq!(describe(5, own(payer), at_exchange), Some("held"));
        assert_eq!(describe(5, at_exchange, own(payer)), Some("released"));
    }
    // Between two, of one trustee or of two.
    assert_eq!(describe(5, at_exchange, ("exchange", "bob", TRADING)), Some("moved"));
    assert_eq!(describe(5, waiting, ("exchange", "bob", TRADING)), Some("moved"));
    assert_eq!(describe(9, own("alice"), own("bob")), None);
    // Fuel: what a resource service holds for an account to pay for the
    // account's transactions. Into it, from a balance (bought, or given
    // by somebody else) or from another escrow; out of it to the service
    // itself or to what it holds for whoever is paid the fees is fuel
    // used; back to the account's own balance is an ordinary release.
    let fuel = ("vserver", "alice", kind::FUEL);
    assert_eq!(describe(5, own("alice"), fuel), Some("fueled"));
    assert_eq!(describe(5, own("genesis"), fuel), Some("fueled"));
    assert_eq!(describe(5, at_exchange, fuel), Some("fueled"));
    assert_eq!(describe(5, fuel, own("vserver")), Some("fuel-used"));
    assert_eq!(describe(5, fuel, ("vserver", "prod", 33)), Some("fuel-used"));
    assert_eq!(describe(5, fuel, own("alice")), Some("released"));
    // The service gives part of a price back (for what a transaction freed).
    assert_eq!(describe(5, own("vserver"), fuel), Some("fuel-returned"));
    assert_eq!(effect_on("alice", own("vserver"), fuel), "neither");
    // Using fuel moves nobody's balance but the service's.
    assert_eq!(effect_on("alice", fuel, own("vserver")), "neither");
    assert_eq!(effect_on("alice", own("alice"), fuel), "outgoing");

    // What each did to one person's own balance: only what arrives in
    // it or leaves it counts.
    assert_eq!(effect_on("alice", none, own("alice")), "incoming");
    assert_eq!(effect_on("alice", own("alice"), none), "outgoing");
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
    assert_eq!(effect_on("alice", at_exchange, ("exchange", "bob", TRADING)), "neither");

    let json = r#"{"data":{"history":{"edges":[
        {"cursor":"7","node":{"block":{"blockTime":"2026-11-30T01:00:00Z"},"tokenId":1,"kind":5,
          "a":"alice","b":"alice","c":"alice","d":"bob","fromKind":0,"toKind":1,"fromTag":"","toTag":"ab","amount":"2550","memo":"rent"}},
        {"cursor":9,"node":{"block":null,"tokenId":1,"kind":5,
          "a":"alice","b":"bob","c":"bob","d":"bob","fromKind":1,"toKind":0,"fromTag":"ab","toTag":"","amount":"2550","memo":""}}
      ],"pageInfo":{"hasPreviousPage":true}},"headBlock":412}}"#;
    let raw = history_from_json(json).unwrap();
    assert_eq!(raw.token_ids(), vec![1]);
    let page = raw.page("bob", &BTreeMap::from([(1, 2)])).unwrap();
    // Newest first, and more to come after the oldest shown.
    assert_eq!(page.items.iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(), vec!["debited", "credited"]);
    // As bob reads it: it arrived when he accepted it, not when it was sent.
    assert_eq!(page.items.iter().map(|i| i.effect).collect::<Vec<_>>(), vec!["incoming", "neither"]);
    // An entry carries both places as they were stored: alice held it for
    // bob, and it went to bob's own balance.
    let accepted = &page.items[0];
    assert_eq!(
        (accepted.from_holder.as_str(), accepted.from_owner.as_str(), accepted.to_holder.as_str(), accepted.to_owner.as_str()),
        ("alice", "bob", "bob", "bob")
    );
    assert_eq!((page.items[1].amount.as_str(), page.items[1].memo.as_str(), page.next.as_str()), ("25.50", "rent", "7"));
    assert_eq!(page.items[1].time, "2026-11-30T01:00:00Z");
    // The block the page was read at, which the query asks for beside it:
    // a reader told of a movement in a later block reads again.
    assert_eq!(page.block, 412);
    assert!(history_query("alice", 0, 0, "").unwrap().ends_with("headBlock }"));
    // An answer without it is not a page: nothing could be said of how
    // far it goes.
    assert!(history_from_json(r#"{"data":{"history":{"edges":[],"pageInfo":{"hasPreviousPage":false}}}}"#).is_err());

    assert!(history_query("alice", 0, 0, "").unwrap().contains("last: 50"));
    assert!(history_query("alice", 3, 500, "42").unwrap().contains(r#"last: 100, tokenId: 3, before: "42""#));
    assert!(history_query("alice", 0, 0, "4\"2").is_err());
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
    assert_eq!(pending_tag("0000000000000000000000000000004d").unwrap().len(), 32);
    assert!(pending_tag("").is_err());
    assert!(pending_tag("4d").is_err());
    // One query: the first page of each of the four lists and the
    // watched tokens. Nobody signed in: the watched tokens only.
    let query = snapshot_query(Some("alice"), &[1, 2]).unwrap();
    for part in [
        r#"holdings(user: "alice", first: 100)"#,
        r#"heldForMe(user: "alice", first: 100)"#,
        r#"waitingForMe(user: "alice", first: 100)"#,
        r#"waitingFromMe(user: "alice", first: 100)"#,
        "tokens(ids: [1,2])",
        "pageInfo { hasNextPage }",
    ] {
        assert!(query.contains(part), "{part} in {query}");
    }
    let public = snapshot_query(None, &[]).unwrap();
    assert!(public.contains("tokens(ids: [])") && !public.contains("user:"), "{public}");
    assert_eq!(watch_list(&[3, 0, 3, 1]).unwrap(), vec![1, 3]);
}

#[test]
fn the_tokens_an_account_owns_are_asked_for_and_read_a_page_at_a_time() {
    let first = owned_tokens_query("alice").unwrap();
    assert!(first.contains(r#"ownedTokens(user: "alice", first: 100)"#), "{first}");
    assert!(first.contains("pageInfo { hasNextPage }") && first.contains("ownershipPending"), "{first}");
    // The next page starts after a token's number, and nothing else is a cursor.
    let next = owned_tokens_page_query("alice", 20, "7").unwrap();
    assert!(next.contains(r#"ownedTokens(user: "alice", first: 20, after: "7")"#), "{next}");
    assert!(owned_tokens_page_query("alice", 20, "7\") { x").is_err());
    assert!(owned_tokens_page_query("alice", 20, "seven").is_err());

    let token = |id: u32| {
        serde_json::json!({
            "id": id, "precision": 2, "flags": 0, "nft": id + 10, "issued": "500", "burned": "0",
            "maxIssued": "1000", "iconHash": null, "symbol": "",
        })
    };
    let answer = serde_json::json!({ "data": { "ownedTokens": {
        "edges": [
            { "node": { "token": token(3), "ownershipPending": false } },
            { "node": { "token": token(9), "ownershipPending": true } },
        ],
        "pageInfo": { "hasNextPage": true },
    }}})
    .to_string();
    let page = owned_page_from_json(&answer).unwrap();
    assert!(page.more);
    let read: Vec<(u32, u32, bool)> = page.tokens.iter().map(|t| (t.id, t.info.nft, t.ownership_pending)).collect();
    assert_eq!(read, [(3, 13, false), (9, 19, true)]);
    assert_eq!(owned_from_json(&answer).unwrap().len(), 2);
}

#[test]
fn one_tokens_balance_is_asked_for_by_its_key_and_reads_as_its_line_in_the_list() {
    assert!(holding_query("alice", 7).unwrap().contains(r#"holding(user: "alice", tokenId: 7)"#));
    let (mut l, t) = world();
    send(&mut l, "alice", Addr::own(n("bob")), t, 2550, "rent");
    // What the service answers for an account's record of a token.
    let answer = |me: &str, token: u32| {
        use tokens2_core::ledger::Ledger;
        let info = tokens2_core::view::read_token(&l, token);
        let holding = l.record(n(me), token).zip(info).map(|(record, t)| {
            serde_json::json!({ "own": record.own.to_string(), "token": {
                "id": token, "precision": t.precision, "flags": t.flags, "nft": t.nft,
                "issued": t.issued.to_string(), "burned": t.burned.to_string(),
                "maxIssued": t.max_issued.to_string(),
                "iconHash": t.icon.as_ref().map(|h| to_hex(h)), "symbol": account_name(t.symbol),
            }})
        });
        serde_json::json!({ "data": { "holding": holding } }).to_string()
    };
    // Alice has 974.50 left: the same line as in the list of her balances.
    let one = user_balance_from_json(&answer("alice", t)).unwrap().unwrap();
    let listed = user_balances(&wallet(&snapshot(&l, n("alice"), 1, &BTreeSet::new())));
    assert_eq!(listed.len(), 1);
    assert_eq!(one, listed[0]);
    assert_eq!((one.token_id, one.balance.as_str(), one.precision), (t, "974.50", 2));
    // Bob has a record (the transfer waits for him) and nothing to spend;
    // carol has no record: neither has a balance of it.
    assert_eq!(user_balance_from_json(&answer("bob", t)).unwrap(), None);
    assert_eq!(user_balance_from_json(&answer("carol", t)).unwrap(), None);
    assert_eq!(user_balance_from_json(&answer("alice", 999)).unwrap(), None);
    assert!(user_balance_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}

/// What the service answers [`list_page_query`] for the transfers that
/// wait for `me`: `limit` of them after the key `after`, read at `block`.
fn waiting_page_json(l: &MemLedger, me: u64, after: (u32, u64, u128), limit: usize, block: u32) -> String {
    use serde_json::json;
    use tokens2_core::ledger::{LedgerRead, Slice};
    let rows = l.waiting_for(me, &Slice::after(after, limit));
    let edges: Vec<serde_json::Value> = rows
        .rows
        .iter()
        .map(|((t, from, tag), row)| {
            let token = tokens2_core::view::read_token(l, *t).unwrap();
            json!({ "node": {
                "tokenId": t, "trustee": account_name(*from), "beneficiary": account_name(me),
                "kind": kind::PENDING, "tag": tag_text(*tag), "amount": row.amount.to_string(),
                "settings": row.settings, "memo": row.memo, "data": to_hex(&row.data),
                "token": {
                    "id": t, "precision": token.precision, "flags": token.flags, "nft": token.nft,
                    "issued": token.issued.to_string(), "burned": token.burned.to_string(),
                    "maxIssued": token.max_issued.to_string(),
                    "iconHash": token.icon.as_ref().map(|h| to_hex(h)), "symbol": account_name(token.symbol),
                },
            }})
        })
        .collect();
    json!({ "data": { "waitingForMe": { "edges": edges, "pageInfo": { "hasNextPage": rows.more } }, "headBlock": block } }).to_string()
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
    let waiting = |l: &MemLedger| -> Vec<Addr> {
        l.state.rows.keys().filter(|key| key.1.is_pending() && key.1.beneficiary == carol).map(|key| key.1).collect()
    };
    let all = waiting(&l);
    assert_eq!(all.len(), 5);
    let mut view = snapshot_first(&l, carol, 1, &BTreeSet::new(), 2);
    assert_eq!(view.escrows.len(), 2);
    // The cursor is the key as the service writes it: token, sender, tag.
    let through = view.reach.waiting_for_me.unwrap();
    assert_eq!(held_through(&view, List::WaitingForMe), Some(format!("{t}/alice/{}", tag_text(through.2))));
    // The lists it holds whole do not go on. (Her records: one, whole.)
    assert_eq!(held_through(&view, List::HeldForMe), None);
    assert_eq!(held_through(&view, List::WaitingFromMe), None);
    assert_eq!(held_through(&view, List::Holdings), None);
    assert_eq!(held_through(&snapshot(&l, carol, 1, &BTreeSet::new()), List::WaitingForMe), None);

    // She takes the first of the two the view holds. The view, kept
    // current, holds one; it still holds the list through the same key.
    // (The service's first page of two, asked again now, is the second
    // and the THIRD: going on after that page would skip the third, which
    // the view never held.)
    let first = *view.escrows.keys().next().unwrap();
    l.push(carol, &Action::Transfer {
        token: t,
        from: first.1,
        to: Addr::own(carol),
        amount: l.state.rows[&first].amount,
        memo: String::new(),
        data: Vec::new(),
        require_ack: false,
    })
    .unwrap();
    let events: Vec<Event> =
        l.take_events().into_iter().filter(|(audience, _)| audience.includes(Some(carol))).map(|(_, e)| e).collect();
    assert!(view.apply_block(2, &events));
    assert_eq!(view.escrows.len(), 1);
    assert_eq!(view.reach.waiting_for_me, Some(through));

    // On from what the view holds, two at a time, to the end.
    let mut seen: BTreeSet<Addr> = view.escrows.keys().map(|key| key.1).collect();
    let mut after = view.reach.waiting_for_me;
    let mut cursor = held_through(&view, List::WaitingForMe);
    let mut pages = 0;
    while let (Some(key), Some(text)) = (after, cursor.clone()) {
        let query = list_page_query("carol", List::WaitingForMe, 2, &text).unwrap();
        assert!(query.contains(&format!(r#"waitingForMe(user: "carol", first: 2, after: "{text}")"#)), "{query}");
        assert!(query.contains("headBlock") && query.contains("token {"), "{query}");
        let (page, block) = list_page_from_json(&waiting_page_json(&l, carol, key, 2, 9), carol).unwrap();
        assert_eq!(block, 9);
        assert!(!page.escrows.is_empty());
        for key in page.escrows.keys() {
            assert!(seen.insert(key.1), "a transfer came twice");
        }
        // Each row has its token, and the page says nothing of her figures.
        assert!(page.tokens.contains_key(&t) && page.holdings.is_empty());
        after = page.reach.waiting_for_me;
        cursor = held_through(&page, List::WaitingForMe);
        pages += 1;
    }
    assert_eq!(pages, 2);
    // Every transfer that still waits was shown, once.
    assert_eq!(seen, waiting(&l).into_iter().collect::<BTreeSet<Addr>>());
    assert_eq!(seen.len(), 4);

    // What is not a cursor is not put in a query; and an answer that
    // names no block is not a page.
    for bad in ["", "7/alice/\" } evil", "7/Alice/", &"7".repeat(81)] {
        assert!(list_page_query("carol", List::WaitingForMe, 2, bad).is_err(), "{bad}");
    }
    assert!(list_page_from_json(r#"{"data":{"waitingForMe":{"edges":[],"pageInfo":{"hasNextPage":false}}}}"#, carol).is_err());
}

/// One trustee's escrows within one token (an account's own pockets are
/// those it holds for itself): the same fields and the same answer as a
/// page of everything held for the account, asked with the token and the
/// trustee, and from the start when there is no cursor.
#[test]
fn what_one_trustee_holds_for_the_account_in_one_token_is_asked_as_a_page_of_the_same_list() {
    let whole = list_page_query("carol", List::HeldForMe, 5, "7/alice/16/000000000000000000000000000000a7").unwrap();
    let within = held_for_me_within_query("carol", 7, "carol", 5, "").unwrap();
    assert!(within.contains(r#"heldForMe(user: "carol", tokenId: 7, trustee: "carol", first: 5)"#), "{within}");
    // The same fields after the arguments, and the block it was read at.
    let fields = |query: &str| query[query.find(") {").unwrap()..].to_string();
    assert_eq!(fields(&within), fields(&whole));
    let on = held_for_me_within_query("carol", 7, "carol", 5, "7/carol/16/000000000000000000000000000000a7").unwrap();
    assert!(on.contains(r#"first: 5, after: "7/carol/16/000000000000000000000000000000a7")"#), "{on}");
    // What is not an account or a cursor is not put in a query.
    assert!(held_for_me_within_query("carol", 7, "Carol\"", 5, "").is_err());
    assert!(held_for_me_within_query("car ol", 7, "carol", 5, "").is_err());
    for bad in ["7/carol/\" } evil", "7/Carol/", &"7".repeat(81)] {
        assert!(held_for_me_within_query("carol", 7, "carol", 5, bad).is_err(), "{bad}");
    }
}

#[test]
fn what_a_custodian_would_take_and_holds_is_one_query_and_the_escrows_own_terms_come_first() {
    let query = custody_query("carol", 7, "exchange", 16).unwrap();
    assert!(query.contains(r#"offer(tokenId: 7, account: "exchange", kind: 16)"#), "{query}");
    assert!(
        query.contains(r#"escrow(tokenId: 7, trustee: "exchange", beneficiary: "carol", kind: 16, tag: "") { amount settings }"#),
        "{query}"
    );
    assert!(query.contains("token(tokenId: 7) { precision }"), "{query}");
    // Only a custodian's own types, never an account for itself, and
    // nothing that is not an account goes into a query.
    for kind in [0, 1, 2, 15] {
        assert!(custody_query("carol", 7, "exchange", kind).is_err(), "{kind}");
    }
    assert!(custody_query("carol", 7, "carol", 16).is_err());
    assert!(custody_query("carol", 7, "exchange\" } evil", 16).is_err());
    assert!(custody_query("Car ol", 7, "exchange", 16).is_err());

    let read = |answer: &str| custody_from_json(&format!(r#"{{"data":{answer}}}"#)).unwrap();
    let exchange = setting::EXCHANGE;
    // No escrow yet: the offer's terms. An exchange's: taken, the user's
    // to take back, in part.
    assert_eq!(
        read(&format!(r#"{{"offer":{exchange},"escrow":null,"token":{{"precision":2}}}}"#)),
        Custody { takes_deposits: true, withdrawable: true, whole_only: false, opened: false, held: "0.00".into() }
    );
    // Neither an offer nor an escrow: nothing is taken, nothing is held.
    assert_eq!(
        read(r#"{"offer":null,"escrow":null,"token":{"precision":2}}"#),
        Custody { takes_deposits: false, withdrawable: false, whole_only: false, opened: false, held: "0.00".into() }
    );
    // An offer that takes no deposits (the trustee alone fills it).
    assert!(!read(&format!(r#"{{"offer":{},"escrow":null,"token":{{"precision":0}}}}"#, setting::PARTIAL)).takes_deposits);
    // An escrow that exists goes by its own settings, whatever is offered
    // now: here one-way and whole-only under an offer that is neither, and
    // one that still takes deposits after the offer was withdrawn.
    let one_way = setting::ONE_WAY | setting::AUTO_DEPOSIT;
    assert_eq!(
        read(&format!(r#"{{"offer":{exchange},"escrow":{{"amount":"1250","settings":{one_way}}},"token":{{"precision":2}}}}"#)),
        Custody { takes_deposits: true, withdrawable: false, whole_only: true, opened: true, held: "12.50".into() }
    );
    assert_eq!(
        read(&format!(r#"{{"offer":null,"escrow":{{"amount":"0","settings":{exchange}}},"token":{{"precision":2}}}}"#)),
        Custody { takes_deposits: true, withdrawable: true, whole_only: false, opened: true, held: "0.00".into() }
    );
    // The trustee opened it with no offer: settings 0. Nothing is
    // deposited there; what is held is the user's to take, all at once.
    assert_eq!(
        read(r#"{"offer":null,"escrow":{"amount":"5","settings":0},"token":{"precision":0}}"#),
        Custody { takes_deposits: false, withdrawable: true, whole_only: true, opened: true, held: "5".into() }
    );
    // No such token, or the service's refusal: an error, not a guess.
    assert!(custody_from_json(r#"{"data":{"offer":null,"escrow":null,"token":null}}"#).is_err());
    assert!(custody_from_json(r#"{"errors":[{"message":"permission denied"}]}"#).is_err());
}
