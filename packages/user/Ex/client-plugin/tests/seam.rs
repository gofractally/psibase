//! THE TWO BALANCE SEAMS AGAINST ONE PICTURE. The wired one (stage 1):
//! `ex`'s own `balanceChanged` and `report`. The one for after it: the
//! wallet plugin's live `heldBy`, through `seam_held` (not wired). Over the
//! same stream of actions both must leave the person's exchange balances
//! exactly as the ledger has them, block for block.

mod common;
use common::*;
use ex_client_plugin::picture::Mine;
use ex_client_plugin::seam_held;

// (The tokens of the markets the plugin holds: what it would ask `heldBy` for.)
const TOKENS: [u32; 2] = [BASE, QUOTE];

/// What the wallet's plugin answers `heldBy(TOKENS)` with for `ex` and alice now.
fn held_by(host: &Host, known_since: u64) -> seam_held::HeldBy {
    let json = host.chain.tokens.held_by(&host.chain.model.ledger, "ex", Some("alice"), &TOKENS, known_since).unwrap();
    seam_held::read(json.to_string().as_bytes()).unwrap()
}

#[test]
fn the_held_by_seam_and_the_stage_one_seam_keep_the_same_balances() {
    let mut host = Host::with_market();
    let query = host.open("{ balances { token { id } spot } }");
    host.latest(&query);
    // The second picture of the person: balances by `heldBy` answers ONLY.
    let mut by_wallet = Mine { user: "alice".into(), ..ex_client_plugin::held().mine.unwrap() };
    let ledger = |host: &Host| TOKENS.map(|t| host.chain.model.ledger.balance(&Address::spot("alice"), t));
    let wired = || TOKENS.map(|t| ex_client_plugin::held().mine.unwrap().spot.get(&t).copied().unwrap_or(0));
    let mut seen = vec![ledger(&host)];
    let steps: Vec<Box<dyn Fn(&mut Host)>> = vec![
        Box::new(|h| { h.intent("deposit", psio::to_pssz(&(BASE, 12_3456u64, "SPOT".to_string(), None::<u32>, false))); }),
        Box::new(|h| { h.act("alice", limit(1, 1, 40_000, 205, 100)).unwrap(); }),
        Box::new(|h| { h.act("bob", take(1, 0, 400_000, 1_000, 1)).unwrap(); }),
        Box::new(|h| { let order = *h.chain.model.orders.iter().find(|(_, o)| o.owner == "alice").unwrap().0; h.act("alice", Action::Claim { order }).unwrap(); }),
        Box::new(|h| { h.act("alice", take(1, 1, 7_000, 1, 1_000)).unwrap(); }),
        Box::new(|h| { h.intent("withdraw", psio::to_pssz(&(QUOTE, 5_00u64))); }),
        // Rows of another kind or tag for the same person and token (an escrow with no type; stage 2's margin): not the exchange balance.
        Box::new(|h| {
            h.chain.model.ledger.fund(&Address { trustee: "ex".into(), beneficiary: "alice".into(), kind: 0, tag: 0 }, BASE, 999, terms::SPOT);
            h.chain.model.ledger.fund(&Address { trustee: "ex".into(), beneficiary: "alice".into(), kind: 17, tag: 1 }, BASE, 555, terms::SPOT);
        }),
        Box::new(|h| { h.act("alice", Action::EnterPool { market: 1, base: 30_000, quote: 0, at_least: 0 }).unwrap(); }),
    ];
    for (n, step) in steps.iter().enumerate() {
        step(&mut host);
        host.block();
        for e in seam_held::events("alice", &TOKENS, &held_by(&host, 0)) {
            by_wallet.apply(host.chain.head(), &e);
        }
        let want = ledger(&host);
        assert_eq!(wired(), want, "step {n}: the stage 1 seam");
        assert_eq!(TOKENS.map(|t| by_wallet.spot.get(&t).copied().unwrap_or(0)), want, "step {n}: the heldBy seam");
        seen.push(want);
    }
    seen.dedup();
    assert!(seen.len() >= 7, "the stream moves the balances: {seen:?}");
    // A row that was removed is gone from the answer: the balance is nothing, not what it was.
    host.chain.model.ledger.rows.remove(&(Address::spot("alice"), QUOTE));
    for e in seam_held::events("alice", &TOKENS, &held_by(&host, 0)) {
        by_wallet.apply(host.chain.head(), &e);
    }
    assert_eq!(by_wallet.spot.get(&QUOTE).copied().unwrap_or(0), 0);
    assert!(by_wallet.spot[&BASE] > 0);
}

#[test]
fn where_the_history_walk_starts_is_the_rows_last_transfer_only_where_the_wallet_knows_it() {
    let mut host = Host::with_market();
    host.chain.transfer("alice", BASE, &Address::wallet("alice"), &Address::spot("alice"), 77, "deposit").unwrap();
    host.block();
    let newest = host.chain.tokens.log.last().unwrap().seq;
    let base = |answer: &seam_held::HeldBy| answer.rows.iter().find(|r| r.token_id == BASE && r.kind == seam_held::SPOT_KIND).cloned().unwrap();
    assert_eq!(seam_held::walk_from(&base(&held_by(&host, 0))), Some(newest));
    // The wallet's plugin started after that transfer: it does not know, and says null. Cold: from the head.
    assert_eq!(seam_held::walk_from(&base(&held_by(&host, newest))), None);
    // Amounts are the token's decimal text, read digit for digit.
    assert_eq!(base(&held_by(&host, 0)).amount, "100000.0077");
    assert_eq!([seam_held::atoms("100000.0077"), seam_held::atoms("0"), seam_held::atoms("1.2.3"), seam_held::atoms("")], [Some(1_000_000_077), Some(0), None, None]);
}

#[test]
fn the_mock_wallet_answers_balances_only_with_the_read_grant_and_tokens_to_anybody() {
    let host = Host::with_market();
    let (tokens, ledger) = (&host.chain.tokens, &host.chain.model.ledger);
    assert_eq!(tokens.user_balances(ledger, Some("alice"), false, &[BASE]), Err("not-granted".to_string()));
    assert_eq!(tokens.user_balances(ledger, None, true, &[BASE]), Err("not-signed-in".to_string()));
    assert_eq!(tokens.user_balances(ledger, Some("alice"), true, &[BASE, 99]).unwrap(), serde_json::json!([{ "units": 500_000_000u64, "text": "50000.0000" }, null]));
    assert_eq!(tokens.tokens(ledger, &[99, QUOTE]).unwrap().iter().map(|t| t.as_ref().map(|t| t.precision)).collect::<Vec<_>>(), [None, Some(2)]);
    assert!(tokens.tokens(ledger, &[1; 101]).is_err() && tokens.held_by(ledger, "ex", Some("alice"), &[1; 101], 0).is_err());
    assert_eq!(tokens.held_by(ledger, "ex", None, &[BASE], 0), Err("not-signed-in".to_string()));
}
