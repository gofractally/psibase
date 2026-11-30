use super::*;
use tokens2_core::events::{pack, unpack, Audience, Source};

fn n(name: &str) -> u64 {
    AccountNumber::from_exact(name).unwrap().value
}

fn info(precision: u8) -> TokenInfo {
    TokenInfo {
        precision,
        flags: 0,
        nft: 7,
        issued: 1_000_000,
        burned: 0,
        max_issued: u64::MAX,
        policy: 0,
        hooks: 0,
        icon: None,
    }
}

/// A view with something in every part of it.
fn sample() -> View {
    let mut view = View { me: n("alice"), block: 41, sys_token: 1, user_flags: 1, ..View::default() };
    view.watched.insert(9);
    view.tokens.insert(1, info(4));
    view.tokens.insert(
        2,
        TokenInfo {
            flags: token_flag::UNRECALLABLE | token_flag::POLICY_LOCKED,
            policy: n("gatekeeper"),
            hooks: hook::CREDIT | hook::OVERRIDE,
            icon: Some([0xab; 32]),
            ..info(0)
        },
    );
    view.tokens.insert(9, info(18));
    view.balances.insert(1, 12_345);
    view.balances.insert(2, u64::MAX);
    view.pending.insert((n("alice"), n("bob"), 1), 500);
    view.pending.insert((n("carol"), n("alice"), 2), 3);
    view.bal_flags.insert(2, 2);
    // An exchange holds some for alice; alice holds some for bob.
    view.held.insert((n("exchange"), n("alice"), 1), 5);
    view.held.insert((n("alice"), n("bob"), 2), 9);
    view
}

/// The answer the query service gives for a view: the fields of its
/// `WalletSnapshot`, under the name of the query.
fn snapshot_json(view: &View, field: &str) -> String {
    let tokens: Vec<_> = view
        .tokens
        .iter()
        .map(|(id, t)| {
            serde_json::json!({
                "id": id, "precision": t.precision, "flags": t.flags, "nft": t.nft,
                "issued": t.issued.to_string(), "burned": t.burned.to_string(),
                "maxIssued": t.max_issued.to_string(),
                "policy": AccountNumber::new(t.policy).to_string(),
                "hooks": t.hooks, "iconHash": t.icon.as_ref().map(|h| to_hex(h)),
            })
        })
        .collect();
    let balances: Vec<_> = view
        .balances
        .iter()
        .map(|(t, a)| serde_json::json!({"tokenId": t, "amount": a.to_string()}))
        .collect();
    let pending: Vec<_> = view
        .pending
        .iter()
        .map(|((c, d, t), a)| {
            serde_json::json!({
                "creditor": AccountNumber::new(*c).to_string(),
                "debitor": AccountNumber::new(*d).to_string(),
                "tokenId": t, "amount": a.to_string(),
            })
        })
        .collect();
    let bal_flags: Vec<_> =
        view.bal_flags.iter().map(|(t, f)| serde_json::json!({"tokenId": t, "flags": f})).collect();
    let held: Vec<_> = view
        .held
        .iter()
        .map(|((c, a, t), amount)| {
            serde_json::json!({
                "custodian": AccountNumber::new(*c).to_string(),
                "account": AccountNumber::new(*a).to_string(),
                "tokenId": t, "amount": amount.to_string(),
            })
        })
        .collect();
    serde_json::json!({"data": {field: {
        "sysToken": view.sys_token, "userFlags": view.user_flags,
        "tokens": tokens, "balances": balances, "pending": pending, "balFlags": bal_flags,
        "agreed": view.agreed.iter().collect::<Vec<_>>(), "held": held,
    }}})
    .to_string()
}

/// An event's body as a subscriber is sent it: the node writes the
/// emitting service into it. The record is extensible, so the service
/// comes after the two bytes that give the size of its fixed part.
fn body(service: &str, event: &Event) -> Vec<u8> {
    let packed = pack(&Audience::Public, event);
    let mut body = unpack(&packed).unwrap().1.to_vec();
    body[2..10].copy_from_slice(&n(service).to_le_bytes());
    body
}

#[test]
fn the_service_name_is_an_account() {
    assert_eq!(tokens2::SERVICE.to_string(), SERVICE);
    assert_eq!(n(SERVICE), tokens2::SERVICE.value);
    // The query service's account, which the node derives from it.
    assert!(AccountNumber::from_exact("tokens2+1").is_ok());
}

#[test]
fn a_snapshot_reads_back_as_the_view_it_was_made_from() {
    let view = sample();
    let read = view_from_snapshot(&snapshot_json(&view, "wallet"), view.me, view.block, &[9]).unwrap();
    assert_eq!(read, view);
    // And survives being handed to the page and back.
    assert_eq!(View::from_bytes(&read.to_bytes()), Some(view));
}

#[test]
fn a_public_snapshot_has_no_account() {
    let mut view = View { block: 3, sys_token: 1, ..View::default() };
    view.watched.insert(2);
    view.tokens.insert(1, info(4));
    view.tokens.insert(2, info(2));
    let read = view_from_snapshot(&snapshot_json(&view, "publicView"), 0, 3, &[2, 0]).unwrap();
    assert_eq!(read, view);
    assert_eq!(wallet(&read).user, "");
}

#[test]
fn a_literal_snapshot_reads() {
    let json = r#"{"data":{"wallet":{"sysToken":0,"userFlags":2,
        "tokens":[{"id":3,"precision":2,"flags":1,"nft":12,"issued":"18446744073709551615",
                   "burned":"1","maxIssued":"18446744073709551615","policy":"","hooks":2147483649,
                   "iconHash":null}],
        "balances":[{"tokenId":3,"amount":"18446744073709551615"}],
        "pending":[],"balFlags":[],"agreed":[3],"held":[]}}}"#;
    // The block is the one the answer came with, not something in it.
    let view = view_from_snapshot(json, n("alice"), 10, &[]).unwrap();
    assert_eq!(view.block, 10);
    assert_eq!(view.balances[&3], u64::MAX);
    assert_eq!(view.tokens[&3].hooks, hook::OVERRIDE | hook::MINT);
    assert_eq!(view.tokens[&3].policy, 0);
    let wallet = wallet(&view);
    assert_eq!(wallet.balances[0].amount, "184467440737095516.15");
    assert!(wallet.keep_zero);
    assert_eq!(wallet.agreed, vec![3]);
    assert!(wallet.tokens[0].untransferable && wallet.tokens[0].policy_overrides);
}

#[test]
fn query_errors_are_reported() {
    let denied = r#"{"data":null,"errors":[{"message":"permission denied"}]}"#;
    assert_eq!(
        view_from_snapshot(denied, 1, 5, &[]),
        Err(ErrorType::Query("permission denied".into()))
    );
    assert!(matches!(view_from_snapshot("not json", 1, 5, &[]), Err(ErrorType::Query(_))));
    assert!(matches!(view_from_snapshot(r#"{"data":{}}"#, 1, 5, &[]), Err(ErrorType::Query(_))));
    let bad_amount = snapshot_json(&sample(), "wallet").replace("\"12345\"", "\"1.5\"");
    assert!(matches!(view_from_snapshot(&bad_amount, 1, 5, &[]), Err(ErrorType::Query(_))));
}

#[test]
fn the_wallet_shows_the_view() {
    let wallet = wallet(&sample());
    assert_eq!(wallet.user, "alice");
    assert_eq!(wallet.block, 41);
    assert_eq!(wallet.sys_token, 1);
    assert!(!wallet.keep_zero);
    assert_eq!(
        wallet.balances,
        vec![
            BalanceLine { token_id: 1, amount: "1.2345".into() },
            BalanceLine { token_id: 2, amount: u64::MAX.to_string() },
        ]
    );
    assert_eq!(
        wallet.pending,
        vec![
            PendingLine {
                token_id: 1,
                creditor: "alice".into(),
                debitor: "bob".into(),
                amount: "0.0500".into()
            },
            PendingLine {
                token_id: 2,
                creditor: "carol".into(),
                debitor: "alice".into(),
                amount: "3".into()
            },
        ]
    );
    assert_eq!(
        wallet.token_settings,
        vec![TokenSettingLine { token_id: 2, auto_accept: false, keep_zero: true }]
    );
    // Each row is on the side the user is on, and on no other.
    assert_eq!(
        wallet.held_for_me,
        vec![HeldLine {
            custodian: "exchange".into(),
            account: "alice".into(),
            token_id: 1,
            amount: "0.0005".into()
        }]
    );
    assert_eq!(
        wallet.holding,
        vec![HeldLine {
            custodian: "alice".into(),
            account: "bob".into(),
            token_id: 2,
            amount: "9".into()
        }]
    );
    let two = &wallet.tokens[1];
    assert_eq!(two.id, 2);
    assert!(!two.untransferable && two.unrecallable && two.policy_locked);
    assert_eq!(two.policy, "gatekeeper");
    assert!(two.policy_overrides);
    assert_eq!(two.icon_hash, "ab".repeat(32));
    assert_eq!(two.max_issued, u64::MAX.to_string());
    let one = &wallet.tokens[0];
    assert_eq!((one.policy.as_str(), one.icon_hash.as_str()), ("", ""));
    assert!(!one.policy_overrides);
    assert_eq!(one.issued, "100.0000");
}

#[test]
fn events_keep_the_view_current() {
    let mut view = sample();
    let (alice, bob) = (n("alice"), n("bob"));
    let bodies = vec![
        body(SERVICE, &Event::Transferred { token: 1, from: bob, to: alice, amount: 55, memo: "hi".into() }),
        body(SERVICE, &Event::Debited { token: 1, creditor: alice, debitor: bob, amount: 500, memo: String::new() }),
        body(SERVICE, &Event::UserConfSet { account: alice, flags: 2 }),
        body(SERVICE, &Event::Supply { token: 1, issued: 2_000_000, burned: 10 }),
        // Somebody else's event of the same shape, and bytes that are no event.
        body("tokens", &Event::Transferred { token: 1, from: bob, to: alice, amount: 9_999, memo: String::new() }),
        vec![1, 2, 3],
        Vec::new(),
    ];
    assert!(apply_bodies(&mut view, 42, &bodies));
    assert_eq!(view.block, 42);
    assert_eq!(view.balances[&1], 12_345 + 55);
    assert!(!view.pending.contains_key(&(alice, bob, 1)));
    assert_eq!(view.user_flags, 2);
    assert_eq!((view.tokens[&1].issued, view.tokens[&1].burned), (2_000_000, 10));
    assert!(view.missing_tokens().is_empty());
}

#[test]
fn a_block_already_covered_changes_nothing() {
    let mut view = sample();
    let before = view.clone();
    let mint = body(SERVICE, &Event::Minted { token: 1, to: n("alice"), amount: 1, memo: String::new() });
    assert!(apply_bodies(&mut view, 41, &[mint.clone()]));
    assert!(apply_bodies(&mut view, 7, &[mint]));
    assert_eq!(view, before);
}

#[test]
fn an_event_that_does_not_fit_asks_for_a_restart() {
    let mut view = sample();
    let burn = Event::Burned { token: 1, account: n("alice"), amount: 99_999_999, memo: String::new() };
    assert!(!apply_bodies(&mut view, 42, &[body(SERVICE, &burn)]));
    assert_eq!(view.block, 42);
}

#[test]
fn a_token_first_seen_in_an_event_is_missing_until_supplied() {
    let mut view = sample();
    let mint = Event::Minted { token: 5, to: n("alice"), amount: 250, memo: String::new() };
    assert!(apply_bodies(&mut view, 42, &[body(SERVICE, &mint)]));
    assert_eq!(view.missing_tokens(), vec![5]);
    // Shown whole until its decimal places are known.
    assert_eq!(wallet(&view).balances[2], BalanceLine { token_id: 5, amount: "250".into() });

    let json = r#"{"data":{"tokens":[{"id":5,"precision":2,"flags":0,"nft":3,"issued":"250",
        "burned":"0","maxIssued":"1000","policy":"","hooks":0,"iconHash":null}, null]}}"#;
    for (id, info) in tokens_from_json(json).unwrap() {
        view.supply_token(id, info);
    }
    assert!(view.missing_tokens().is_empty());
    assert_eq!(wallet(&view).balances[2].amount, "2.50");
}

#[test]
fn a_recall_of_held_tokens_is_applied() {
    // Seen by the depositor.
    let mut view = sample();
    let recall = Event::Recalled {
        token: 1,
        from: n("exchange"),
        source: Source::Held(n("alice")),
        amount: 5,
        memo: String::new(),
    };
    assert!(apply_bodies(&mut view, 42, &[body(SERVICE, &recall)]));
    assert!(wallet(&view).held_for_me.is_empty());
    assert_eq!(view.balances[&1], 12_345);
    // Seen by the custodian.
    let recall = Event::Recalled {
        token: 2,
        from: n("alice"),
        source: Source::Held(n("bob")),
        amount: 4,
        memo: String::new(),
    };
    assert!(apply_bodies(&mut view, 43, &[body(SERVICE, &recall)]));
    assert_eq!(wallet(&view).holding[0].amount, "5");
    assert_eq!(view.balances[&2], u64::MAX);
}

#[test]
fn held_and_released_are_applied_from_each_side() {
    let (alice, bob, exchange) = (n("alice"), n("bob"), n("exchange"));
    // The depositor's balance does not move; what is held for them does.
    let mut view = sample();
    let held = Event::Held { token: 1, custodian: exchange, account: alice, amount: 10 };
    let released = Event::Released { token: 1, custodian: exchange, account: alice, amount: 15 };
    assert!(apply_bodies(&mut view, 42, &[body(SERVICE, &held)]));
    assert_eq!(wallet(&view).held_for_me[0].amount, "0.0015");
    assert_eq!(view.balances[&1], 12_345);
    assert!(apply_bodies(&mut view, 43, &[body(SERVICE, &released)]));
    assert!(wallet(&view).held_for_me.is_empty());
    assert_eq!(view.balances[&1], 12_345);
    // The custodian's balance does.
    let held = Event::Held { token: 1, custodian: alice, account: bob, amount: 345 };
    let released = Event::Released { token: 1, custodian: alice, account: bob, amount: 45 };
    assert!(apply_bodies(&mut view, 44, &[body(SERVICE, &held)]));
    assert_eq!(view.balances[&1], 12_000);
    assert!(apply_bodies(&mut view, 45, &[body(SERVICE, &released)]));
    assert_eq!(view.balances[&1], 12_045);
    let holding = wallet(&view).holding;
    assert_eq!((holding[0].account.as_str(), holding[0].amount.as_str()), ("bob", "0.0300"));
    // Releasing more than is held means the view missed something.
    let released = Event::Released { token: 1, custodian: alice, account: bob, amount: 301 };
    assert!(!apply_bodies(&mut view, 46, &[body(SERVICE, &released)]));
}

#[test]
fn token_answers() {
    assert_eq!(token_from_json(r#"{"data":{"token":null}}"#), Ok(None));
    let json = r#"{"data":{"token":{"id":4,"precision":3,"flags":6,"nft":8,"issued":"5000",
        "burned":"1000","maxIssued":"9000","policy":"gatekeeper","hooks":8,
        "iconHash":"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"}}}"#;
    let (id, info) = token_from_json(json).unwrap().unwrap();
    assert_eq!(id, 4);
    assert_eq!(info.policy, n("gatekeeper"));
    assert_eq!(info.icon.unwrap()[..4], [0x00, 0x11, 0x22, 0x33]);
    let details = token_details(id, &info);
    assert_eq!((details.issued.as_str(), details.burned.as_str()), ("5.000", "1.000"));
    assert!(details.unrecallable && details.policy_locked && !details.untransferable);
    assert!(!details.policy_overrides);
    assert!(matches!(
        token_from_json(&json.replace("0011223344", "zz11223344")),
        Err(ErrorType::Query(_))
    ));
    assert_eq!(tokens_from_json(r#"{"data":{"tokens":[]}}"#), Ok(vec![]));

    // The issuer's list: tokens owned, and tokens whose ownership waits
    // to be accepted.
    let one = json.strip_prefix(r#"{"data":{"token":"#).unwrap().strip_suffix("}}").unwrap();
    let with = |id: u32, pending: bool| {
        one.replacen(r#""id":4"#, &format!(r#""ownershipPending":{pending},"id":{id}"#), 1)
    };
    let list = format!(r#"{{"data":{{"ownedTokens":[{},{}]}}}}"#, with(2, true), with(4, false));
    let owned = owned_from_json(&list).unwrap();
    let seen: Vec<(u32, bool)> = owned.iter().map(|t| (t.id, t.ownership_pending)).collect();
    assert_eq!(seen, [(2, true), (4, false)]);
    assert_eq!(owned[1].info.policy, n("gatekeeper"));
    assert!(owned_from_json(r#"{"data":{"ownedTokens":[]}}"#).unwrap().is_empty());
    // Without the flag there is no telling which it is.
    assert!(owned_from_json(&format!(r#"{{"data":{{"ownedTokens":[{one}]}}}}"#)).is_err());
}

#[test]
fn amounts() {
    assert_eq!(parse_amount("1.25", 4), Ok(12_500));
    assert_eq!(parse_amount("0", 4), Ok(0));
    assert_eq!(parse_nonzero("0.0000", 4), Err(ErrorType::AmountIsZero));
    assert_eq!(parse_nonzero("0.0001", 4), Ok(1));
    for bad in ["", "-1", "1.23456", "1e3", "abc", "1,5"] {
        assert_eq!(parse_nonzero(bad, 4), Err(ErrorType::InvalidAmount(bad.into())), "{bad:?}");
    }
    assert!(parse_amount("18446744073709551616", 0).is_err());
}

#[test]
fn accounts() {
    assert_eq!(account("alice").unwrap().to_string(), "alice");
    assert_eq!(account(" bob ").unwrap().to_string(), "bob");
    for bad in ["", "Alice", "al ice", "\" } evil { \""] {
        assert_eq!(account(bad), Err(ErrorType::InvalidAccount(bad.into())), "{bad:?}");
    }
    assert_eq!(account_value(""), Ok(0));
    assert_eq!(account_name(0), "");
    assert_eq!(account_name(n("alice")), "alice");
}

#[test]
fn limits() {
    assert_eq!(check_memo(&"m".repeat(80)), Ok(()));
    assert_eq!(check_memo(&"m".repeat(81)), Err(ErrorType::MemoTooLong));
    assert_eq!(check_precision(18), Ok(()));
    assert_eq!(check_precision(19), Err(ErrorType::BadPrecision));
    assert_eq!(watch_list(&[3, 0, 1, 3]), Ok(vec![1, 3]));
    assert_eq!(watch_list(&[1; 101]), Err(ErrorType::TooManyWatched));
}

#[test]
fn icons() {
    assert_eq!(check_icon(&[1, 2, 3], "image/png"), Ok(0));
    assert_eq!(check_icon(&[1], "image/jpeg"), Ok(1));
    assert_eq!(check_icon(&[1], "Image/WebP"), Ok(2));
    assert_eq!(check_icon(&[1], "image/gif"), Err(ErrorType::IconType("image/gif".into())));
    assert_eq!(check_icon(&[], "image/png"), Err(ErrorType::IconEmpty));
    assert_eq!(check_icon(&vec![0; 32 * 1024], "image/png"), Ok(0));
    assert_eq!(check_icon(&vec![0; 32 * 1024 + 1], "image/png"), Err(ErrorType::IconTooLarge));
    let hash = psibase::sha256(b"abc");
    assert_eq!(
        temp_icon_path(&hash),
        "/tmp-icon/ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn query_text() {
    let wallet = snapshot_query(Some("alice"), &[1, 2]).unwrap();
    assert!(wallet.starts_with("query { wallet(user: \"alice\", watch: [1,2]) { sysToken userFlags"));
    assert!(!wallet.contains("block"));
    assert!(snapshot_query(None, &[]).unwrap().starts_with("query { publicView(watch: []) {"));
    assert!(snapshot_query(Some("no\"pe"), &[]).is_err());
    assert!(token_query(7).starts_with("query { token(tokenId: 7) { id precision"));
    assert!(tokens_query(&[7, 8]).starts_with("query { tokens(ids: [7,8]) {"));
    assert!(owned_tokens_query("alice").unwrap().contains("ownedTokens(user: \"alice\")"));
    assert!(owned_tokens_query("alice").unwrap().ends_with("hooks iconHash ownershipPending } }"));

    let newest = history_query("alice", 0, 0, "").unwrap();
    assert!(newest.starts_with("query { history(user: \"alice\", last: 50) {"));
    let older = history_query("alice", 3, 500, "1234").unwrap();
    assert!(older.contains("history(user: \"alice\", last: 100, tokenId: 3, before: \"1234\")"));
    for bad in ["12a", "\") { x }", "-1", "123456789012345678901"] {
        assert_eq!(history_query("alice", 0, 10, bad), Err(ErrorType::BadCursor(bad.into())));
    }
}

#[test]
fn history_is_shown_newest_first() {
    let json = r#"{"data":{"history":{"edges":[
        {"cursor":"11","node":{"block":{"blockTime":"2026-11-29T10:00:00Z"},"tokenId":1,"kind":3,
            "a":"alice","b":"","amount":"10000","memo":"first"}},
        {"cursor":"15","node":{"block":{"blockTime":null},"tokenId":1,"kind":11,
            "a":"exchange","b":"alice","amount":"5","memo":""}},
        {"cursor":20,"node":{"block":null,"tokenId":2,"kind":6,
            "a":"alice","b":"bob","amount":"7","memo":"lunch"}}
    ],"pageInfo":{"hasPreviousPage":true}}}}"#;
    let raw = history_from_json(json).unwrap();
    assert_eq!(raw.token_ids(), vec![1, 2]);
    let page = raw.page(&BTreeMap::from([(1, 4)])).unwrap();
    assert_eq!(page.next, "11");
    assert_eq!(
        page.items[0],
        ActivityLine {
            cursor: "20".into(),
            kind: "transferred".into(),
            token_id: 2,
            account: "alice".into(),
            counterparty: "bob".into(),
            amount: "7".into(),
            memo: "lunch".into(),
            time: String::new(),
        }
    );
    // Held: the custodian, then the account the tokens are held for.
    let held = &page.items[1];
    assert_eq!(
        (held.kind.as_str(), held.account.as_str(), held.counterparty.as_str()),
        ("held", "exchange", "alice")
    );
    assert_eq!(page.items[1].amount, "0.0005");
    assert_eq!(page.items[2].kind, "minted");
    assert_eq!(page.items[2].time, "2026-11-29T10:00:00Z");
    assert_eq!(page.items[2].amount, "1.0000");

    let last = json.replace("\"hasPreviousPage\":true", "\"hasPreviousPage\":false");
    assert_eq!(history_from_json(&last).unwrap().page(&BTreeMap::new()).unwrap().next, "");
    let empty = r#"{"data":{"history":{"edges":[],"pageInfo":{"hasPreviousPage":false}}}}"#;
    let page = history_from_json(empty).unwrap().page(&BTreeMap::new()).unwrap();
    assert!(page.items.is_empty() && page.next.is_empty());
}

#[test]
fn every_stored_event_has_a_name() {
    let names: Vec<_> = (0..=13).map(kind_name).collect();
    assert!(names[..3].iter().all(Option::is_none) && names[13].is_none());
    assert_eq!(names[3], Some("minted"));
    assert_eq!(names[12], Some("released"));
    // The numbers are the events' own.
    let a = n("alice");
    let m = String::new;
    let events = [
        (Event::Minted { token: 1, to: a, amount: 1, memo: m() }, "minted"),
        (Event::Burned { token: 1, account: a, amount: 1, memo: m() }, "burned"),
        (Event::Recalled { token: 1, from: a, source: Source::Balance, amount: 1, memo: m() }, "recalled"),
        (Event::Transferred { token: 1, from: a, to: a, amount: 1, memo: m() }, "transferred"),
        (Event::Credited { token: 1, creditor: a, debitor: a, amount: 1, memo: m() }, "credited"),
        (Event::Debited { token: 1, creditor: a, debitor: a, amount: 1, memo: m() }, "debited"),
        (Event::Uncredited { token: 1, creditor: a, debitor: a, amount: 1, memo: m() }, "uncredited"),
        (Event::Rejected { token: 1, creditor: a, debitor: a, amount: 1, memo: m() }, "rejected"),
        (Event::Held { token: 1, custodian: a, account: a, amount: 1 }, "held"),
        (Event::Released { token: 1, custodian: a, account: a, amount: 1 }, "released"),
    ];
    for (event, name) in events {
        assert_eq!(kind_name(event.index()), Some(name));
    }
}

// ---------------------------------------------------------------------
// For a home page

fn places() -> BTreeMap<u32, u8> {
    BTreeMap::from([(3, 4), (2, 0)])
}

/// The one notice `alice` is given for an event, as (title, text).
fn told(event: Event) -> Option<(String, String)> {
    let mut all = notices(n("alice"), &places(), &[event]);
    assert!(all.len() <= 1);
    all.pop().map(|notice| {
        assert_eq!(notice.link, "/");
        (notice.title, notice.text)
    })
}

fn says(event: Event, title: &str, text: &str) {
    assert_eq!(told(event), Some((title.to_string(), text.to_string())));
}

#[test]
fn a_transfer_that_waits_for_the_user_is_a_notice() {
    let (alice, bob) = (n("alice"), n("bob"));
    says(
        Event::Credited { token: 3, creditor: bob, debitor: alice, amount: 255_000, memo: "lunch".into() },
        "bob sent you 25.5000 of token #3",
        "lunch",
    );
    // No memo: no text.
    says(
        Event::Credited { token: 2, creditor: bob, debitor: alice, amount: 7, memo: String::new() },
        "bob sent you 7 of token #2",
        "",
    );
}

#[test]
fn a_transfer_that_arrived_directly_is_a_notice() {
    let (alice, bob) = (n("alice"), n("bob"));
    says(
        Event::Transferred { token: 3, from: bob, to: alice, amount: 10_000, memo: "rent".into() },
        "You received 1.0000 of token #3 from bob",
        "rent",
    );
}

#[test]
fn what_the_user_sent_being_accepted_or_declined_is_a_notice() {
    let (alice, bob) = (n("alice"), n("bob"));
    says(
        Event::Debited { token: 3, creditor: alice, debitor: bob, amount: 5_000, memo: "thanks".into() },
        "bob accepted 0.5000 of token #3",
        "thanks",
    );
    says(
        Event::Rejected { token: 3, creditor: alice, debitor: bob, amount: 5_000, memo: "no".into() },
        "bob declined 0.5000 of token #3",
        "no",
    );
}

#[test]
fn what_waited_for_the_user_being_taken_back_is_a_notice() {
    let (alice, bob) = (n("alice"), n("bob"));
    says(
        Event::Uncredited { token: 3, creditor: bob, debitor: alice, amount: 5_000, memo: "oops".into() },
        "bob took back 0.5000 of token #3",
        "oops",
    );
}

#[test]
fn a_recall_by_the_issuer_is_a_notice() {
    let (alice, bob, exchange) = (n("alice"), n("bob"), n("exchange"));
    let recalled = |from, source| Event::Recalled { token: 3, from, source, amount: 20_000, memo: "court order".into() };
    says(recalled(alice, Source::Balance), "The issuer recalled 2.0000 of token #3 from you", "court order");
    says(
        recalled(alice, Source::Pending(bob)),
        "The issuer recalled 2.0000 of token #3 that you sent to bob",
        "court order",
    );
    says(
        recalled(bob, Source::Pending(alice)),
        "The issuer recalled 2.0000 of token #3 that bob sent you",
        "court order",
    );
    says(
        recalled(exchange, Source::Held(alice)),
        "The issuer recalled 2.0000 of token #3 that exchange held for you",
        "court order",
    );
    says(
        recalled(alice, Source::Held(bob)),
        "The issuer recalled 2.0000 of token #3 that you held for bob",
        "court order",
    );
    // Somebody else's balance.
    assert_eq!(told(recalled(bob, Source::Balance)), None);
}

#[test]
fn a_custodian_holding_or_releasing_for_the_user_is_a_notice() {
    let (alice, exchange) = (n("alice"), n("exchange"));
    says(
        Event::Held { token: 3, custodian: exchange, account: alice, amount: 30_000 },
        "exchange now holds 3.0000 of token #3 for you",
        "",
    );
    says(
        Event::Released { token: 3, custodian: exchange, account: alice, amount: 30_000 },
        "exchange released 3.0000 of token #3 it held for you",
        "",
    );
}

#[test]
fn the_users_own_actions_and_other_peoples_events_are_not_notices() {
    let (alice, bob, carol) = (n("alice"), n("bob"), n("carol"));
    let m = String::new;
    let quiet = vec![
        // Alice sent, accepted, declined, took back, sent directly.
        Event::Credited { token: 3, creditor: alice, debitor: bob, amount: 1, memo: m() },
        Event::Debited { token: 3, creditor: bob, debitor: alice, amount: 1, memo: m() },
        Event::Rejected { token: 3, creditor: bob, debitor: alice, amount: 1, memo: m() },
        Event::Uncredited { token: 3, creditor: alice, debitor: bob, amount: 1, memo: m() },
        Event::Transferred { token: 3, from: alice, to: bob, amount: 1, memo: m() },
        // To herself.
        Event::Credited { token: 3, creditor: alice, debitor: alice, amount: 1, memo: m() },
        Event::Transferred { token: 3, from: alice, to: alice, amount: 1, memo: m() },
        // Alice minted, burned, and as a custodian held and released.
        Event::Minted { token: 3, to: alice, amount: 1, memo: m() },
        Event::Burned { token: 3, account: alice, amount: 1, memo: m() },
        Event::Held { token: 3, custodian: alice, account: bob, amount: 1 },
        Event::Released { token: 3, custodian: alice, account: bob, amount: 1 },
        // Between others, and what is public or a setting.
        Event::Credited { token: 3, creditor: bob, debitor: carol, amount: 1, memo: m() },
        Event::Transferred { token: 3, from: bob, to: carol, amount: 1, memo: m() },
        Event::Supply { token: 3, issued: 5, burned: 1 },
        Event::UserConfSet { account: alice, flags: 1 },
        Event::BalConfSet { account: alice, token: 3, flags: 1 },
    ];
    for event in quiet {
        assert_eq!(told(event.clone()), None, "{event:?}");
    }
}

#[test]
fn notices_keep_the_order_of_the_events_and_nobody_signed_in_gets_none() {
    let (alice, bob) = (n("alice"), n("bob"));
    let events = vec![
        Event::Credited { token: 3, creditor: bob, debitor: alice, amount: 10_000, memo: "a".into() },
        Event::Supply { token: 3, issued: 5, burned: 1 },
        Event::Uncredited { token: 3, creditor: bob, debitor: alice, amount: 10_000, memo: "b".into() },
    ];
    let titles: Vec<String> = notices(alice, &places(), &events).into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["bob sent you 1.0000 of token #3", "bob took back 1.0000 of token #3"]);
    assert!(notices(0, &places(), &events).is_empty());
    // A token whose decimal places are not known is written whole.
    let unknown = Event::Credited { token: 77, creditor: bob, debitor: alice, amount: 12, memo: String::new() };
    assert_eq!(notices(alice, &places(), &[unknown])[0].title, "bob sent you 12 of token #77");
}

#[test]
fn a_notice_about_a_token_the_view_forgets_has_its_decimal_places() {
    // Bob sends alice a token she has nothing of, then takes it back: the
    // view no longer mentions the token after the second block.
    let (alice, bob) = (n("alice"), n("bob"));
    let mut view = View { me: alice, block: 1, ..View::default() };
    let credit = Event::Credited { token: 3, creditor: bob, debitor: alice, amount: 255_000, memo: String::new() };
    assert!(apply_bodies(&mut view, 2, &[body(SERVICE, &credit)]));
    view.supply_token(3, info(4));

    let before = precisions(&view);
    let back = Event::Uncredited { token: 3, creditor: bob, debitor: alice, amount: 255_000, memo: String::new() };
    let events = block_events(&view, 3, &[body(SERVICE, &back)]).unwrap();
    assert!(view.apply_block(3, &events));
    assert!(!view.tokens.contains_key(&3));
    let mut places = before;
    places.extend(precisions(&view));
    assert_eq!(notices(alice, &places, &events)[0].title, "bob took back 25.5000 of token #3");
    // The block is covered now: nothing to apply, nothing to tell.
    assert_eq!(block_events(&view, 3, &[body(SERVICE, &back)]), None);
}

#[test]
fn amounts_are_grouped_on_the_card() {
    assert_eq!(grouped("1204.5000"), "1,204.5000");
    assert_eq!(grouped("999"), "999");
    assert_eq!(grouped("1000"), "1,000");
    assert_eq!(grouped("0.01"), "0.01");
    assert_eq!(grouped("18446744073709551615"), "18,446,744,073,709,551,615");
    assert_eq!(grouped("1234567.000000000000000001"), "1,234,567.000000000000000001");
}

#[test]
fn the_card_lists_balances_and_what_waits() {
    let view = sample();
    let line = |label: &str, value: &str| (label.to_string(), value.to_string());
    assert_eq!(
        card(&view),
        Card {
            title: "Tokens".into(),
            lines: vec![
                line("Token #1", "1.2345"),
                line("Token #2", "18,446,744,073,709,551,615"),
                // carol's 3 of token 2; what alice sent bob is not waiting for her
                line("Waiting for you", "1"),
            ],
            link: "/".into(),
        }
    );

    // At most five balances, none of them empty; no line when nothing waits.
    let mut many = View { me: n("alice"), ..View::default() };
    many.balances.insert(1, 0);
    for token in 2..10 {
        many.tokens.insert(token, info(2));
        many.balances.insert(token, 120_450);
    }
    let shown = card(&many);
    assert_eq!(shown.lines.len(), CARD_BALANCES);
    assert_eq!(shown.lines[0], line("Token #2", "1,204.50"));
    assert_eq!(shown.lines[4], line("Token #6", "1,204.50"));

    assert_eq!(card(&View::default()).lines, vec![]);
}
