//! THE UPGRADE from stage 1: a chain that runs STAGE 1's package, with
//! markets, resting orders, a filled order not yet claimed and pool
//! members, is given this build's code and schemas as an upgrade gives
//! them (per service: `setCode`, its flags, `Packages::setSchema`, which
//! refuses a removed table, a row that does not evolve and any change of
//! an index).
//!
//! Stage 1's package is NOT of this tree: it is the file `Ex.psi` (with
//! its `index.json`) built from THE STAGE 1 THIS TREE HOLDS, at this
//! tree's psio pin (`tests/upgrade.sh` says which commit that is and how
//! it is built), in the folder the environment variable [`STAGE1`] names.
//! `tests/upgrade.sh` sets it and fails when this test says it did not
//! run; `tests/run.sh` sets it whenever the folder is there.
//!
//! What is shown:
//! - the upgrade's transactions are accepted (no declared table shape
//!   changed), and every row of stage 1 reads as it did;
//! - every action of stage 1, PACKED BY STAGE 1's SCHEMA (not by this
//!   build's wrapper), is accepted by the new code and does its work:
//!   `exitPool` with its three arguments among them;
//! - a market made before the upgrade has no parameters and no clock
//!   until the first action that names it: that action gives it the
//!   defaults AS THEY STAND THEN (event 16) and starts its clock at the
//!   pool's price and the block's time (event 8); a market not named
//!   stays as it was;
//! - stage 2's actions then work on the upgraded market, and once QUEUE
//!   is open `exitPool` as stage 1 packs it joins the exit queue.

use super::bench::*;
use crate::params::part;
use crate::rules::{margin_row, paid_row, TERMS_MARGIN};
use crate::tables::ClockRow;
use crate::MarginParams;
use psibase::*;
use serde_json::{json, Value};

/// The folder that holds stage 1's `Ex.psi` and its `index.json`.
pub const STAGE1: &str = "EX_STAGE1_PACKAGES";

/// A registry's answer is ready when asked (a folder is read at once).
fn ready<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    match f
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("a package folder made the test wait"),
    }
}

fn package_of<R: PackageRegistry>(registry: &R, name: &str) -> PackagedService<R::R> {
    let info = registry
        .index()
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no package {name}"));
    ready(registry.get_by_info(&info)).unwrap()
}

fn pushed(chain: &Chain, actions: Vec<Action>) -> TransactionTrace {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    chain.start_block();
    trace
}

/// An action of `ex` with its arguments PACKED BY `schemas`: stage 1's.
fn as_stage1(schemas: &SchemaMap, sender: AccountNumber, method: &str, data: Value) -> Action {
    let action: PrettyAction = serde_json::from_value(json!({ "sender": sender.to_string(), "service": EX.to_string(), "method": method, "data": data })).unwrap();
    action
        .into_action(schemas)
        .unwrap_or_else(|e| panic!("stage 1's schema does not pack {method}: {e}"))
}

/// `ex`'s events of the blocks finished since the last call: (number, event).
fn said(chain: &Chain) -> Vec<(u8, Value)> {
    super::events::taken2(chain)
        .into_iter()
        .map(|(_, index, e)| (index, e))
        .collect()
}

#[psibase::test_case()]
fn a_stage_1_chain_upgrades_and_its_markets_start_at_their_first_clock_step() -> Result<(), Error> {
    let Ok(folder) = std::env::var(STAGE1) else {
        println!("upgrade: NOT RUN, {STAGE1} names no folder with stage 1's package");
        return Ok(());
    };
    // A CHAIN OF STAGE 1: `Ex` from the folder, everything else from the tools.
    let mut stage1 = JointRegistry::new();
    stage1.push(DirectoryRegistry::new(folder.into()))?;
    stage1.push(Chain::default_registry())?;
    let chain = Chain::test_chain();
    chain.install(
        &stage1,
        &[
            "TestDefault".to_string(),
            "Tokens".to_string(),
            "Ex".to_string(),
        ],
    )?;
    let old = package_of(&stage1, "Ex");
    let mut schemas = SchemaMap::new();
    old.get_all_schemas(&mut schemas);
    assert!(
        schemas[&EX].actions.contains_key("exitPool")
            && !schemas[&EX].actions.contains_key("setOpen"),
        "the folder's package is not stage 1's"
    );

    let mut b = Bench::new(chain);
    let (alice, bob) = (b.account("alice"), b.account("bob"));
    let (base, quote, other) = (b.token(4, true), b.token(4, true), b.token(4, true));
    for (who, token, amount) in [
        (alice, base, 2_000_000_000),
        (alice, quote, 300_000_000_000),
        (alice, other, 2_000_000_000),
        (bob, base, 1_000_000_000),
        (bob, quote, 100_000_000_000),
    ] {
        b.fund(who, token, amount);
    }
    let m1 = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let m2 = b
        .create_market(alice, other, quote, 1_000_000_000, 100_000_000_000, 3000)
        .id() as u32;
    // A pool member beside the market's maker; resting orders; one of them filled and not yet claimed.
    let shares = b
        .enter_pool(bob, m1, 50_000_000, 5_000_000_000, 0)
        .u64("shares");
    let ask = b.post(bob, m1, 1, 300_000, ratio(801, 8)).u64("order");
    let bid = b.post(bob, m1, 0, 300_000, ratio(799, 8)).u64("order");
    let resting = b.post(alice, m2, 1, 400_000, ratio(802, 8)).u64("order");
    b.take(alice, m1, 0, 0, 2_000_000, ratio(802, 8), 0).ok();
    let due = b.at(quote, paid_row(EX, m1));
    assert!(
        due > 0 && shares > 0 && b.spot(bob, b.market(m1).share_token) == shares,
        "the fixture: bob's ask was not filled, or bob is no pool member"
    );
    b.sound();
    // Stage 1's service has none of stage 2's actions.
    assert!(
        crate::Wrapper::push_from(&b.chain, EX)
            .setOpen(0)
            .trace
            .error
            .is_some(),
        "the chain already runs stage 2's code"
    );
    let before = b.picture();
    said(&b.chain);

    // THE UPGRADE: what the old package has and the new has not is removed; then, per service, its code,
    // its flags and its schema (`psibase::package_actions`, the part of an upgrade the chain's rows meet).
    let mut new = package_of(&Chain::test_registry(), "Ex");
    let mut removed: Vec<Action> = Vec::new();
    old.manifest().upgrade(new.manifest(), "Ex", &mut removed)?;
    let mut groups: Vec<Vec<Action>> = removed.into_iter().map(|a| vec![a]).collect();
    new.install_accounts(&mut groups, None, psibase::services::producers::ROOT)?;
    assert!(groups.len() >= 3, "the upgrade names the three services");
    for group in groups {
        let trace = pushed(&b.chain, group);
        assert!(
            trace.error.is_none(),
            "the upgrade was refused: {}",
            trace.error.unwrap_or_default()
        );
    }

    // Every row of stage 1 reads as it did, and stage 2 has written nothing.
    assert_eq!(b.picture(), before, "the upgrade changed a row of stage 1");
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    assert_eq!(
        (b.config2().open, b.config2().defaults),
        (0, MarginParams::DEFAULTS)
    );
    for m in [m1, m2] {
        assert_eq!(
            (b.params(m), b.clock(m)),
            (None, None),
            "market {m} has stage 2 rows before any action named it"
        );
    }
    assert_eq!(
        said(&b.chain),
        Vec::new(),
        "the upgrade itself said an event"
    );

    // THE DEFAULTS AS THEY STAND at a market's first clock step, not as they were when it was made.
    let stand = MarginParams {
        speedPpm: 20_000,
        slowWindow: 1234,
        ..MarginParams::DEFAULTS
    };
    let set = crate::Wrapper::push_from(&b.chain, EX)
        .setParams(0, stand)
        .trace;
    assert!(
        set.error.is_none(),
        "setParams(0): {}",
        set.error.unwrap_or_default()
    );
    assert!(crate::Wrapper::push_from(&b.chain, EX)
        .setOpen(part::MARGIN | part::BAND)
        .trace
        .error
        .is_none());
    said(&b.chain);

    // RULE 4b's READ on a market from before the upgrade: answered from the pool's row as it stands. The
    // read is no clock step: the market still has no row of stage 2 after it, and it said nothing.
    let p = b.pool(m1);
    let answer = crate::Wrapper::push_from(&b.chain, bob)
        .inProportion(m1, base, 1_000)
        .get()?;
    assert_eq!(
        answer as u128,
        (1_000 * (p.y as u128 + p.fy as u128)).div_ceil(p.x as u128 + p.fx as u128),
        "the read's answer on market {m1}"
    );
    assert_eq!(
        (b.params(m1), b.clock(m1), said(&b.chain)),
        (None, None, Vec::new()),
        "the read gave market {m1} a row of stage 2 or said an event"
    );

    // `exitPool` AS STAGE 1 DECLARED IT (market, shares, atLeast), by a member from before the upgrade:
    // accepted, and it pays. It is market 1's first action: 16 and 8 come first.
    let (had_base, had_quote, pool) = (b.spot(bob, base), b.spot(bob, quote), b.pool(m1));
    let time = b.now();
    // (`atLeast.quote` is set to what the exit pays of the quote at the least, far more than it pays of
    // the base: read in another place than stage 1 packs it, it refuses the exit.)
    let least = (pool.y as u128 * shares as u128 / pool.t as u128) as u64;
    assert!(
        least > pool.x,
        "the fixture: the quote paid is not far over the base paid"
    );
    let exit = as_stage1(
        &schemas,
        bob,
        "exitPool",
        json!({ "market": m1, "shares": shares, "atLeast": { "base": 0, "quote": least } }),
    );
    let trace = pushed(&b.chain, vec![exit]);
    assert!(
        trace.error.is_none(),
        "exitPool as stage 1 packs it: {}",
        trace.error.unwrap_or_default()
    );
    assert!(
        b.spot(bob, base) > had_base && b.spot(bob, quote) > had_quote,
        "exitPool paid nothing"
    );
    assert_eq!(
        b.spot(bob, b.market(m1).share_token),
        0,
        "the shares were not taken"
    );
    let slow = crate::math::slow_at(pool.x, pool.y);
    assert_eq!(
        b.params(m1),
        Some(stand),
        "market 1's parameters are not the defaults as they stood at its first clock step"
    );
    assert_eq!(
        b.clock(m1),
        Some(ClockRow {
            market: m1,
            time,
            slow,
            cover_turn: 1
        }),
        "market 1's clock did not start at the pool's price and the block's time"
    );
    let events = said(&b.chain);
    let first: Vec<Value> = events.iter().take(2).map(|(_, e)| e.clone()).collect();
    let expected = vec![
        json!({ "name": "paramsChanged", "fields": [m1, serde_json::to_value(stand).unwrap()] }),
        json!({ "name": "clockChanged", "fields": [m1, slow.to_string(), time, 1] }),
    ];
    assert_eq!(
        first, expected,
        "market 1's first action after the upgrade: {events:#?}"
    );
    assert!(
        events
            .iter()
            .any(|(index, _)| *index == crate::ui::POOL_CHANGED),
        "exitPool said no poolChanged"
    );
    // The market nobody named stays as it was.
    assert_eq!(
        (b.params(m2), b.clock(m2)),
        (None, None),
        "market 2 was not named"
    );
    b.sound();

    // The rest of stage 1's actions as stage 1 packs them, on rows from before the upgrade.
    let stage1 = |b: &Bench, sender: AccountNumber, method: &str, data: Value| {
        let trace = pushed(&b.chain, vec![as_stage1(&schemas, sender, method, data)]);
        assert!(
            trace.error.is_none(),
            "{method} as stage 1 packs it: {}",
            trace.error.unwrap_or_default()
        );
    };
    let had = b.spot(bob, quote);
    stage1(&b, bob, "claim", json!({ "order": ask }));
    assert_eq!(
        (b.spot(bob, quote), b.at(quote, paid_row(EX, m1))),
        (had + due, 0),
        "the claim of an order filled before the upgrade"
    );
    let had = b.spot(bob, quote);
    stage1(&b, bob, "cancel", json!({ "order": bid }));
    assert!(
        b.spot(bob, quote) > had && b.order(bid).is_none(),
        "the cancel of an order that rested before the upgrade"
    );
    stage1(&b, bob, "open", json!({ "token": other }));
    stage1(
        &b,
        bob,
        "enterPool",
        json!({ "market": m1, "base": 1_000_000, "quote": 100_000_000, "atLeast": 0 }),
    );
    stage1(
        &b,
        bob,
        "placeLimit",
        json!({ "order": { "market": m1, "mode": 0, "side": 0, "amount": 300_000, "limit": { "quote": 799, "base": 8 }, "kind": 1 } }),
    );
    stage1(&b, bob, "cancelAll", json!({ "market": m1 }));
    stage1(&b, EX, "setMaxLevels", json!({ "n": 16 }));
    stage1(
        &b,
        alice,
        "createMarket",
        json!({ "base": base, "quote": other, "baseAmount": 100_000_000, "quoteAmount": 100_000_000, "feePpm": 3000 }),
    );
    b.tokens.push(b.market(m2 + 1).share_token);
    said(&b.chain);
    // A take, market 2's first action: it lifts alice's order that rested before the upgrade.
    let pool = b.pool(m2);
    let had = b.spot(bob, other);
    // (A read of the token service is a transaction of a block of its own: the time is read after it.)
    let time = b.now();
    stage1(
        &b,
        bob,
        "take",
        json!({ "market": m2, "mode": 0, "side": 0, "amount": 3_000_000, "worstPrice": { "quote": 803, "base": 8 }, "atLeast": 0 }),
    );
    assert!(b.spot(bob, other) > had, "the take bought nothing");
    assert!(
        b.at(quote, paid_row(EX, m2)) > 0 && b.order(resting).is_some(),
        "the order that rested in market 2 before the upgrade was not filled"
    );
    assert_eq!(
        (b.params(m2), b.clock(m2)),
        (
            Some(stand),
            Some(ClockRow {
                market: m2,
                time,
                slow: crate::math::slow_at(pool.x, pool.y),
                cover_turn: 1
            })
        )
    );
    let numbers: Vec<u8> = said(&b.chain).iter().map(|(index, _)| *index).collect();
    assert_eq!(
        numbers[..2],
        [crate::ui::PARAMS_CHANGED, crate::ui::CLOCK_CHANGED],
        "market 2's first action after the upgrade: {numbers:?}"
    );
    b.sound();

    // Stage 2 on the upgraded market: a margin row on 0x25, counted.
    let w = crate::Wrapper::push_from(&b.chain, bob);
    assert!(w.openMargin(m1, quote).trace.error.is_none());
    let moved = w.toMargin(m1, quote, 1_000_000).trace;
    assert!(
        moved.error.is_none(),
        "toMargin on the upgraded market: {}",
        moved.error.unwrap_or_default()
    );
    assert_eq!(
        (
            b.at(quote, margin_row(EX, bob, m1)),
            b.terms(quote, margin_row(EX, bob, m1))
        ),
        (1_000_000, TERMS_MARGIN)
    );
    assert_eq!(
        b.position(bob, m1).map(|p| (p.held_base, p.held_quote)),
        Some((0, 1_000_000))
    );
    // Rule 24 on the upgraded market: the rows stage 2 wrote there (what is owed of its two tokens, at its
    // first clock step; bob's position) hold nothing due from the pool, and the new action is the code's.
    assert_eq!(
        (
            b.debts(m1).map(|d| d.due),
            b.position(bob, m1).map(|p| (p.due_base, p.due_quote))
        ),
        ([0, 0], Some((0, 0)))
    );
    assert_eq!(
        refusal(&w.claimDue(m1).trace).as_deref(),
        Some("nothing to claim"),
        "claimDue on the upgraded market"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());

    // 2f on the upgraded chain. Once QUEUE is open, `exitPool` AS STAGE 1
    // PACKS IT joins the market's exit queue: the shares wait in QUEUE(M),
    // nothing is paid, and `atLeast` is not read (more than any pool pays
    // for the shares is accepted).
    assert!(crate::Wrapper::push_from(&b.chain, EX)
        .setOpen(part::MARGIN | part::BAND | part::QUEUE)
        .trace
        .error
        .is_none());
    let share = b.market(m1).share_token;
    let (shares, had) = (b.spot(bob, share), (b.spot(bob, base), b.spot(bob, quote)));
    assert!(shares > 1_000, "bob is a pool member: {shares}");
    stage1(
        &b,
        bob,
        "exitPool",
        json!({ "market": m1, "shares": 1_000, "atLeast": { "base": 1_000_000_000_000_000u64, "quote": 1_000_000_000_000_000u64 } }),
    );
    assert_eq!(
        (
            b.spot(bob, share),
            b.at(share, crate::rules::queue_row(EX, m1))
        ),
        (shares - 1_000, 1_000),
        "the shares wait in QUEUE(M)"
    );
    assert_eq!(
        (b.spot(bob, base), b.spot(bob, quote)),
        had,
        "rule 18 pays nothing at the request"
    );
    assert_eq!(
        b.exit(bob, m1).map(|e| (e.g, e.shares_in)),
        Some((1, 1_000))
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    println!(
        "upgrade: RUN from stage 1's package in the folder {}",
        std::env::var(STAGE1).unwrap()
    );
    Ok(())
}
