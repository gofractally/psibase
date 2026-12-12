//! Worked examples from the note and the two reviews, as first test cases.
//! Numbers are the reviews' times 1000 (relay 1,000,000 / 1,000,000).
use exchange_margin_model::check::{apply_checked, invariants, Depth};
use exchange_margin_model::model::*;
use exchange_margin_model::params::Params;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const DAVE: Acct = 3;

fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "alice", "bob", "dave"], &[[100_000_000; 2]; 4], LP, 1_000_000, 1_000_000)
}
fn free() -> Params {
    Params { taker_fee_ppm: 0, min_order: 1, min_borrow: 1, ..Params::default() }
}
fn ok(m: &mut Market, a: Action) {
    let f = apply_checked(m, &a, Depth::Plain);
    assert!(f.refused.is_none() && f.hard.is_none(), "{a}: {:?}", f);
}
fn lowest(m: &Market, acct: Acct, debt: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(debt).unwrap();
    while m.clone().apply(&Action::Borrow { acct, debt, amount, level }).is_err() {
        level += m.p.ratio_stride;
    }
    level
}
fn batches(m: &Market) -> Vec<Batch> {
    m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect()
}

/// The tick grid: tick 0 is 1, each tick is 1% above the one below, and a
/// tick's price is one integer whoever computes it.
#[test]
fn the_grid_is_geometric_and_exact() {
    let m = market(free());
    assert_eq!(m.price(0), PRICE_ONE);
    assert_eq!(m.price(1), PRICE_ONE + PRICE_ONE / 100);
    for t in -699..=700 {
        let (a, b) = (m.price(t - 1), m.price(t));
        // b / a is 1.01 to within one part in 2^38 anywhere on the grid
        let ratio = (b as f64) / (a as f64);
        assert!((ratio - 1.01).abs() < 1e-11, "tick {t}: {ratio}");
    }
    assert_eq!(tick_table(1, 100, 700), tick_table(1, 100, 700));
}

/// Review r3 B2: the squared test must not pass when the reserve is short
/// of the debt. 5,000,000 of far bids are lendable; 3,000,000 borrowed
/// against 750,000 base is refused, at any level the collateral could buy.
#[test]
fn b2_the_sign_condition_comes_first() {
    let mut m = market(free());
    ok(&mut m, Action::Post { acct: LP, hold: QUOTE, tick: -300, amount: 5_000_000 });
    for level in [-140, 0, 100, 400] {
        let r = m.clone().apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 3_000_000, level });
        assert!(r.is_err(), "level {level}");
    }
    // Debt is capped by the relay's depth however much order cash is lendable.
    assert!(m.clone().apply(&Action::Borrow { acct: ALICE, debt: QUOTE, amount: 1_000_000, level: 600 }).is_err());
}

/// The note's section 5a as first written (displacement off for trades,
/// now a negative setting): the batch is priced before the trade that
/// causes it. Alice owes 100,000; a taker sells base until the relay's
/// quote is about half. Covered before the trade she pays 111,112 base;
/// after it she would have paid several times that.
#[test]
fn the_batch_is_priced_before_the_trade() {
    let mut m = market(Params { displacer_pays_trades: false, ..free() });
    let level = lowest(&m, ALICE, QUOTE, 100_000);
    ok(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level });
    ok(&mut m, Action::Trade { acct: BOB, sell: BASE, amount: 1_000_000, min_out: 0 });
    let b = &batches(&m)[0];
    assert_eq!((b.bought, b.sold, b.from_relay), (100_000, 111_112, 100_000));
    invariants(&m).unwrap();
}

/// Review r3 B3 and the owner's ruling: a cancel that would put a position
/// below maintenance comes after the cover it causes, and that cover may
/// fill the cancelling order at its own price.
#[test]
fn b3_a_cancel_comes_after_the_cover_it_causes() {
    let mut m = market(Params::default());
    let level = lowest(&m, ALICE, QUOTE, 80_000);
    ok(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 80_000, level });
    let tick = m.spot_tick() - 1;
    ok(&mut m, Action::Post { acct: DAVE, hold: QUOTE, tick, amount: 200_000 });
    let high = lowest(&m, BOB, QUOTE, 90_000) + 28;
    ok(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 90_000, level: high });
    assert!(batches(&m).is_empty(), "dave's bid keeps alice alive through bob's borrow");
    assert!(!m.creation_ok(QUOTE, level) && m.maintenance_ok());
    let (base0, quote0) = (m.wallet[DAVE][BASE], m.wallet[DAVE][QUOTE]);
    ok(&mut m, Action::Cancel { acct: DAVE, hold: QUOTE, tick });
    let b = &batches(&m)[0];
    assert!(b.cause == "cancel" && b.from_orders > 0 && b.levels.len() == 1);
    // Dave leaves partly in base: what the cover took from his bid, at his price.
    let refund = m.wallet[DAVE][QUOTE] - quote0;
    assert_eq!(refund, 200_000 - b.from_orders);
    let base_in = m.wallet[DAVE][BASE] + b.displacer_paid - base0;
    assert_eq!(base_in, m.lvl_in(QUOTE, tick, b.from_orders));
    assert!(m.debt[QUOTE].pos[ALICE].is_none() && m.book[QUOTE].is_empty());
}

/// Review r3 C2 and the owner's ruling: when both debt sides have levels
/// below the bound in one step, the two covers are crossed at the step's
/// opening spot and only the excess of one side goes to the market.
#[test]
fn c2_both_sides_are_crossed() {
    // Half the relay leaving in one step is the older 24-hour form of redemption (note section 16 limits a day to 5%).
    let mut m = market(Params { redeem_rule: exchange_margin_model::params::RedeemRule::Notice24h, ..free() });
    let l = lowest(&m, ALICE, QUOTE, 100_000);
    ok(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: l });
    let s = lowest(&m, BOB, BASE, 60_000);
    ok(&mut m, Action::Borrow { acct: BOB, debt: BASE, amount: 60_000, level: s });
    // Half the relay leaves: both are below the smaller relay's bound.
    let half = m.eq[LP] / 2;
    ok(&mut m, Action::RequestRedeem { acct: LP, shares: half });
    ok(&mut m, Action::NewBlock { dt: 90_000 });
    ok(&mut m, Action::Poke { acct: DAVE });
    let b = batches(&m);
    assert_eq!(b.len(), 2, "{:?}", m.events);
    let (longs, shorts) = (b.iter().find(|x| x.side == QUOTE).unwrap(), b.iter().find(|x| x.side == BASE).unwrap());
    // The shorts' 60,000 base (and a little interest) is all crossed; the
    // longs buy only the rest of their quote from the market.
    assert!(shorts.crossed == shorts.bought && shorts.from_relay == 0);
    assert!(longs.crossed > 59_000 && longs.from_relay + longs.crossed == longs.bought);
    assert!(m.events.iter().any(|e| matches!(e, Event::Redeemed { .. })));
    invariants(&m).unwrap();
}

/// S3 against the displacement switch for cancels: an order whose cancel
/// displaces a position cannot leave while its maker cannot pay what the
/// cover costs above spot. Dave holds no base; the relay alone supplies
/// the cover, so his bid is not filled and brings him none.
#[test]
fn s3_a_cancel_is_refused_when_the_canceller_cannot_pay_for_the_displacement() {
    for pays in [true, false] {
        let p = Params { displacer_pays: pays, ..free() };
        let mut m = Market::genesis(p, &["lp", "alice", "bob", "dave"], &[[100_000_000; 2], [100_000_000; 2], [100_000_000; 2], [0, 100_000_000]], LP, 1_000_000, 1_000_000);
        ok(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 26 });
        ok(&mut m, Action::Post { acct: DAVE, hold: QUOTE, tick: -25, amount: 100_000 });
        ok(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: 100_000, level: 60 });
        assert!(batches(&m).is_empty());
        let r = m.apply(&Action::Cancel { acct: DAVE, hold: QUOTE, tick: -25 });
        if pays {
            assert_eq!(r, Err(Refusal("displacer cannot pay for the covers its action causes")));
        } else {
            assert!(r.is_ok());
            assert_eq!(batches(&m)[0].charged, 111_112);
            assert_eq!(m.wallet[DAVE], [0, 100_000_000]);
        }
    }
}
