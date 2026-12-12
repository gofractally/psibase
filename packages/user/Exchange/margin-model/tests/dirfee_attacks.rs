//! Attacks on the directional fee, each with the attacker's and the
//! victim's numbers under the flat fee, setting A and setting B.
//! Written to findings/dfee-attacks.txt. Order splitting is the named test
//! in tests/dirfee.rs; push-and-trade-back with the fee on is in
//! tests/additions.rs (findings/additions.txt, part 2b).
//!
//! Pool 10^9 a side, base fee 0.1%, the fee's defaults. Everything is
//! valued at 1 quote per base (the opening price, taken as the outside
//! price): a gain is base plus quote against the start.
use exchange_margin_model::check::invariants;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::sim::arbitrage;
use std::fmt::Write;
use std::sync::Mutex;

const LP: Acct = 0;
const MALLORY: Acct = 1;
const VIC: Acct = 2;
const CAROL: Acct = 3;
const POOL: u64 = 1_000_000_000;
const START: u64 = 1 << 39;
static OUT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn say(order: u32, text: String) {
    println!("{text}");
    let mut o = OUT.lock().unwrap();
    o.push((order, text));
    o.sort();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dfee-attacks.txt"), o.iter().map(|(_, t)| format!("{t}\n")).collect::<String>()).unwrap();
}
fn modes() -> [(&'static str, Params); 3] {
    let d = |mode| Params { dir: DirFee { mode, ..DirFee::default() }, ..Params::default() };
    [("flat", Params::default()), ("A", d(FeeMode::A)), ("B", d(FeeMode::B))]
}
fn market(p: Params) -> Market {
    Market::genesis(p, &["lp", "mallory", "vic", "carol"], &[[START; 2]; 4], LP, POOL, POOL)
}
fn worth(m: &Market, a: Acct) -> i64 {
    let mut w = m.wallet[a][0] as i64 + m.wallet[a][1] as i64 - 2 * START as i64;
    for h in 0..2 {
        for t in m.book[h].keys() {
            w += m.order_size(a, h, *t).unwrap_or(0) as i64;
        }
    }
    w
}
/// The relay's fee income so far, both tokens, at 1:1: (all fees, of which surcharge).
fn income(m: &Market) -> (i64, i64) {
    let s = ((m.surcharge[0] + m.surcharge[1]) >> FP) as i64;
    (((m.fees[0] + m.fees[1]) >> FP) as i64 + s, s)
}
fn block(m: &mut Market, dt: u64) {
    m.apply(&Action::NewBlock { dt }).unwrap();
    m.apply(&Action::Poke { acct: LP }).unwrap();
}
fn trade(m: &mut Market, acct: Acct, sell: usize, amount: u64) -> u64 {
    let w = m.wallet[acct][1 - sell];
    m.apply(&Action::Trade { acct, sell, amount, min_out: 0 }).unwrap_or_else(|e| panic!("trade refused: {}", e.0));
    invariants(m).unwrap();
    m.wallet[acct][1 - sell] - w
}
fn price(m: &Market) -> f64 {
    m.res[1] as f64 / m.res[0] as f64
}

/// DRAGGING THE AVERAGE. Mallory wants 50,000,000 quote's worth of base
/// (5% of the pool). Plain: she buys. Drag: she buys, waits two slow
/// windows for the average to follow, sells back, and buys again while
/// the average is still above the price (the free side under A). Nobody
/// else trades (no arbitrageur: the kindest case for her).
#[test]
fn dragging_the_average() {
    let mut text = String::new();
    for (name, p) in modes() {
        let buy = 50_000_000;
        let mut plain = market(p.clone());
        block(&mut plain, 1);
        let got = trade(&mut plain, MALLORY, QUOTE, buy);
        let (fee_plain, _) = income(&plain);
        let mut m = market(p.clone());
        block(&mut m, 1);
        let b1 = trade(&mut m, MALLORY, QUOTE, buy);
        let wait = 2 * m.p.dir.slow_window;
        block(&mut m, wait);
        // a bystander buys 1,000,000 while the average is dragged up
        let mut by = m.clone();
        let vic_got = trade(&mut by, VIC, QUOTE, 1_000_000);
        let mut calm = market(p.clone());
        block(&mut calm, 1);
        let vic_calm = trade(&mut calm, VIC, QUOTE, 1_000_000);
        let q_back = trade(&mut m, MALLORY, BASE, b1);
        block(&mut m, 1);
        let b2 = trade(&mut m, MALLORY, QUOTE, q_back);
        let (fee_drag, sur) = income(&m);
        writeln!(text, "  {name}: plain: 50,000,000 quote buys {got} base, fees {fee_plain}, her worth {:+}. Drag (buy, wait two windows, sell back, buy again on the free side): ends with {b2} base for the same quote, fees {fee_drag} (surcharge {sur}), her worth {:+}; against plain {:+}. A bystander's 1,000,000 buy at the average gets {vic_calm} base; at the dragged average's price level (5% up, price {:.3}) {vic_got}.", worth(&plain, MALLORY), worth(&m, MALLORY), worth(&m, MALLORY) - worth(&plain, MALLORY), price(&by)).unwrap();
    }
    say(10, format!("DRAGGING THE AVERAGE. Mallory wants 5% of the pool's base. The only way to have the average above the price is to have held the price up and come back down, and the way down is itself away from the average:\n{text}"));
}

/// A market where the price stands `up` percent above a slow average that has not followed yet.
fn displaced(p: Params, up_quote: u64) -> Market {
    let mut m = market(p);
    block(&mut m, 1);
    if up_quote > 0 {
        trade(&mut m, CAROL, QUOTE, up_quote);
        block(&mut m, 200);
    }
    m
}

/// SANDWICH. Vic buys (or sells) 10,000,000 with a limit 3% below what
/// the order would get untouched. Mallory trades the same way before him
/// and the other way after him, all in one block; her size is the best of
/// a grid.
#[test]
fn a_sandwich_with_the_free_leg() {
    let mut text = String::new();
    for (state, up) in [("the price at the slow average", 0u64), ("the price 2% above the slow average (it rose 200 s ago)", 10_000_000)] {
        for vic_sell in [QUOTE, BASE] {
            writeln!(text, "  {state}; vic {} 10,000,000:", if vic_sell == QUOTE { "buys base with" } else { "sells base," }).unwrap();
            for (name, p) in modes() {
                let m0 = displaced(p, up);
                let size = 10_000_000u64;
                let mut alone = m0.clone();
                let clean = trade(&mut alone, VIC, vic_sell, size);
                let vic_fee_alone = income(&alone).0 - income(&m0).0;
                let min_out = clean - clean * 3 / 100;
                let mut best: Option<(i64, u64, u64, i64, i64)> = None;
                for k in 1..=60u64 {
                    let front = k * 2_000_000;
                    let mut m = m0.clone();
                    let w0 = worth(&m, MALLORY);
                    let f0 = income(&m);
                    let got = trade(&mut m, MALLORY, vic_sell, front);
                    let before = m.wallet[VIC][1 - vic_sell];
                    if m.apply(&Action::Trade { acct: VIC, sell: vic_sell, amount: size, min_out }).is_err() {
                        break;
                    }
                    let vic_got = m.wallet[VIC][1 - vic_sell] - before;
                    trade(&mut m, MALLORY, 1 - vic_sell, got);
                    let gain = worth(&m, MALLORY) - w0;
                    let f1 = income(&m);
                    if best.map_or(true, |b| gain > b.0) {
                        best = Some((gain, front, vic_got, f1.0 - f0.0, f1.1 - f0.1));
                    }
                }
                let (gain, front, vic_got, fees, sur) = best.unwrap();
                writeln!(text, "    {name}: untouched vic gets {clean} (the relay's fees {vic_fee_alone}). Best sandwich: mallory first trades {front}; vic gets {vic_got} ({:+}); mallory {gain:+}{}; the relay's fees on the three trades {fees} (surcharge {sur})", vic_got as i64 - clean as i64, if gain > 0 { "  <-- PAYS" } else { "" }).unwrap();
            }
        }
    }
    say(20, format!("SANDWICH. One block: mallory, vic, mallory back.\n{text}"));
}

/// ROUTING ROUND THE SURCHARGE. A buyer of 50,000,000 quote's worth of
/// base, the price at the slow average. With no resting orders the whole
/// order is the relay's and pays the fee band by band. With asks resting
/// just above the price, part of it fills there at the base fee.
#[test]
fn routing_round_the_surcharge_through_the_book() {
    let mut text = String::new();
    for (name, p) in modes() {
        for aware in [false, true] {
            if aware && name == "flat" {
                continue;
            }
            let mut p = p.clone();
            p.dir.route_fee_aware = aware;
            let run = |asks: bool, own: bool| -> (u64, i64, i64, i64, u64) {
                let mut m = market(p.clone());
                block(&mut m, 1);
                let t = m.spot_tick();
                if asks {
                    for off in [1, 2, 3, 5] {
                        m.apply(&Action::Post { acct: if own { MALLORY } else { CAROL }, hold: BASE, tick: t + off, amount: 10_000_000 }).unwrap();
                    }
                }
                let w0 = worth(&m, MALLORY);
                let b0 = m.wallet[MALLORY][BASE];
                m.apply(&Action::Trade { acct: MALLORY, sell: QUOTE, amount: 50_000_000, min_out: 0 }).unwrap();
                invariants(&m).unwrap();
                let book_out = m.events.iter().find_map(|e| if let Event::Trade { book_out, .. } = e { Some(*book_out) } else { None }).unwrap();
                let (f, s) = income(&m);
                // base she ends with beyond her own resting asks that did not fill
                let mut have = m.wallet[MALLORY][BASE] as i64 - b0 as i64;
                for tk in m.book[BASE].keys() {
                    have += m.order_size(MALLORY, BASE, *tk).unwrap_or(0) as i64;
                }
                (book_out, f, s, worth(&m, MALLORY) - w0, have as u64)
            };
            let none = run(false, false);
            let book = run(true, false);
            let own = run(true, true);
            writeln!(text, "  {name}{}: no resting orders: fees {} (surcharge {}), her worth {:+}. Carol's asks of 10,000,000 base at 1, 2, 3 and 5 ticks above the price: {} base comes from them; fees {} (surcharge {}), her worth {:+}; the surcharge not collected: {}. Her OWN asks at the same ticks, filled by her own order: she pays {} in fees on what is her own base coming back.", if aware { ", router compares after fees" } else { ", router compares before fees (as today)" }, none.1, none.2, none.3, book.0, book.1, book.2, book.3, none.2 - book.2, own.1).unwrap();
        }
    }
    say(30, format!("ROUTING ROUND THE SURCHARGE THROUGH LIMIT ORDERS. Mallory buys base with 50,000,000 quote (5% of the pool), the price at the slow average:\n{text}"));
}

/// WASH TRADES. (1) A round trip of 10,000,000 across the average. (2)
/// Inflating the volatility measure: a 1% push across every 300-second
/// sample boundary for an hour, alternating, then the real trade (a buy of
/// 80,000,000, 8% of the pool), against the real trade alone.
#[test]
fn wash_trades_across_the_average() {
    let mut text = String::new();
    for (name, p) in modes() {
        let mut m = market(p.clone());
        block(&mut m, 1);
        let w0 = worth(&m, MALLORY);
        let got = trade(&mut m, MALLORY, QUOTE, 10_000_000);
        trade(&mut m, MALLORY, BASE, got);
        let (f, s) = income(&m);
        writeln!(text, "  {name}: (1) a round trip of 10,000,000 in one block costs mallory {} (the relay's fees {f}, surcharge {s}).", w0 - worth(&m, MALLORY)).unwrap();
        // (2)
        let mut plain = market(p.clone());
        block(&mut plain, 1);
        let wp = worth(&plain, MALLORY);
        let b_plain = trade(&mut plain, MALLORY, QUOTE, 80_000_000);
        let (fp_, sp) = income(&plain);
        writeln!(text, "      (2) the real buy alone: {b_plain} base, fees {fp_} (surcharge {sp}), worth {:+}.", worth(&plain, MALLORY) - wp).unwrap();
        for arb in [false, true] {
            let mut m = market(p.clone());
            block(&mut m, 1);
            let w0 = worth(&m, MALLORY);
            let s300 = m.p.dir.vol_sample;
            for i in 0..12u64 {
                // one second before the boundary she pushes, last in the block;
                // the sample at the boundary sees the price before that block's trades
                let to = (i + 1) * s300 - 1;
                let dt = to - m.now;
                m.apply(&Action::NewBlock { dt }).unwrap();
                if arb {
                    arbitrage(&mut m, CAROL, 1 << 32, 0);
                }
                let side = if i % 2 == 0 { QUOTE } else { BASE };
                let got = trade(&mut m, MALLORY, side, 5_000_000);
                m.apply(&Action::NewBlock { dt: 2 }).unwrap();
                if arb {
                    // the arbitrageur takes the push back; she keeps what she bought
                    arbitrage(&mut m, CAROL, 1 << 32, 0);
                } else {
                    trade(&mut m, MALLORY, 1 - side, got);
                }
            }
            let wash_cost = w0 - worth(&m, MALLORY);
            let sigma = m.sigma_q32() as f64 / 61_655_541.0;
            block(&mut m, 2);
            if arb {
                arbitrage(&mut m, CAROL, 1 << 32, 0);
            }
            let w1 = worth(&m, MALLORY);
            let f1 = income(&m);
            let b_wash = trade(&mut m, MALLORY, QUOTE, 80_000_000);
            let f2 = income(&m);
            writeln!(text, "          after an hour of washes (twelve 1% pushes, each made one second before a 300 s sample boundary{}; they cost her {wash_cost}; one deviation now reads {sigma:.2}%): the same buy gets {b_wash} base, fees {} (surcharge {}), worth {:+}. All in: {:+} against the plain buy{}.", if arb { ", an arbitrageur at the outside price of 1 taking each push back two seconds later" } else { " and traded back by herself two seconds later, nobody else trading" }, f2.0 - f1.0, f2.1 - f1.1, worth(&m, MALLORY) - w1, (worth(&m, MALLORY) - w0) - (worth(&plain, MALLORY) - wp), if (worth(&m, MALLORY) - w0) - (worth(&plain, MALLORY) - wp) > 0 { "  <-- PAYS" } else { "" }).unwrap();
        }
    }
    say(40, format!("WASH TRADES ACROSS THE AVERAGE, and washes that inflate the volatility measure so that a real trade counts as fewer deviations.\n{text}"));
}
