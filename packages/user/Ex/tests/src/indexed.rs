//! The queries answered from the index service `ex+2`: the tape, the
//! candles, the pool's points, and a market's last trade, previous close
//! and day. Every figure is held to what the actions themselves answered.

use super::bench::*;
use super::direct::world;
use super::queries::ask;
use psibase::*;
use serde_json::{json, Value};

const DAY: u32 = 86400;

/// The next block at `time`; what was indexed before is then read.
fn at(b: &Bench, time: u32) {
    b.chain.start_block_at(BlockTime::from_ticks(time));
}

fn public(b: &Bench, body: &str) -> Value {
    // The index is read one block late: a block after the last action.
    b.chain.start_block();
    ask(&b.chain, None, &format!("{{ public {{ {body} }} }}")).unwrap()["public"].clone()
}

const TRADE: &str = "seq side base quote fee poolBase levels time";
const CANDLE: &str = "start open { m x } high { m x } low { m x } close { m x } base quote trades";
const POINT: &str = "start base quote shares feeBase feeQuote";

/// The price a trade's event says it reached.
fn px(t: &Done) -> Value {
    t.ok().events.iter().find(|e| e["name"] == "traded").expect("a trade")["fields"][7].clone()
}

/// Whether the price `a` is over `b` (list 14: by x, then m).
fn over(a: &Value, b: &Value) -> bool {
    (a["x"].as_i64(), a["m"].as_u64()) > (b["x"].as_i64(), b["m"].as_u64())
}

/// Three trades in two minutes of one day and three the day after:
/// the tape, the candles of a minute and of a day, the pool's points with
/// the fees of each token, `last`, `prevClose`, `day`, `indexBlock`.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_tape_the_candles_and_the_points_are_what_was_traded(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let d = (b.now() / DAY + 2) * DAY;
    at(&b, d - 100);
    let market = b.create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000).id() as u32;

    // No trade yet: nothing on the tape, and the pool's first point.
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start }} }} trades(market: {market}) {{ seq }} candles(market: {market}, interval: M1) {{ start }} poolPoints(market: {market}, interval: M1) {{ {POINT} }}"));
    assert_eq!(p["market"], json!({ "last": null, "prevClose": null, "day": null }));
    assert_eq!((&p["trades"], &p["candles"]), (&json!([]), &json!([])));
    assert_eq!(p["poolPoints"], json!([{ "start": d - 120, "base": 1_000_000_000u64, "quote": 100_000_000_000u64, "shares": b.pool(market).t, "feeBase": 0, "feeQuote": 0 }]));

    at(&b, d + 10);
    let t1 = b.take(bob, market, 0, 0, 1_000_000, ratio(801, 8), 0); // a buy
    at(&b, d + 20);
    let t2 = b.take(bob, market, 0, 1, 2_000_000, ratio(799, 8), 0); // a sell
    let block2 = b.block() - 1;
    at(&b, d + 70);
    let t3 = b.take(bob, market, 0, 0, 500_000, ratio(801, 8), 0); // a buy
    let block3 = b.block() - 1;
    let pool3 = b.pool(market);
    for t in [&t1, &t2, &t3] {
        assert!(t.u64("base") > 0 && t.u64("fee") > 0);
    }

    let p = public(&b, &format!("indexBlock market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ {CANDLE} }} }} trades(market: {market}) {{ {TRADE} }} m1: candles(market: {market}, interval: M1) {{ {CANDLE} }} closed: candles(market: {market}, interval: M1, before: {}) {{ start trades }} d1: candles(market: {market}, interval: D1) {{ {CANDLE} }} poolPoints(market: {market}, interval: M1, last: 2) {{ {POINT} }} before: poolPoints(market: {market}, interval: M1, before: {}) {{ start }}", d + 60, d + 60));
    assert_eq!(p["indexBlock"], block3);
    let tape = p["trades"].as_array().unwrap();
    let seq = |i: usize| tape[i]["seq"].as_u64().unwrap();
    assert_eq!(tape.len(), 3);
    // Newest first; a seq is the trade's block and its number in the block.
    assert_eq!((seq(0), seq(1)), ((block3 as u64) << 32, (block2 as u64) << 32));
    for (row, (t, side, time)) in tape.iter().zip([(&t3, "BUY", d + 70), (&t2, "SELL", d + 20), (&t1, "BUY", d + 10)]) {
        assert_eq!((&row["base"], &row["quote"], &row["fee"], &row["levels"], &row["side"], &row["time"]), (&json!(t.u64("base")), &json!(t.u64("quote")), &json!(t.u64("fee")), &json!(t.u64("levels")), &json!(side), &json!(time)));
    }
    assert_eq!((&tape[0]["poolBase"], &tape[1]["poolBase"]), (&json!(t3.u64("base")), &json!(t2.u64("base"))));

    // The first minute: opened by the buy, closed by the sell; the buy paid more per atom.
    let minute = json!({ "start": d, "open": px(&t1), "high": px(&t1), "low": px(&t2), "close": px(&t2), "base": t1.u64("base") + t2.u64("base"), "quote": t1.u64("quote") + t2.u64("quote"), "trades": 2 });
    let next = json!({ "start": d + 60, "open": px(&t3), "high": px(&t3), "low": px(&t3), "close": px(&t3), "base": t3.u64("base"), "quote": t3.u64("quote"), "trades": 1 });
    assert_eq!(p["m1"], json!([next, minute]));
    assert_eq!(p["closed"], json!([{ "start": d, "trades": 2 }]));
    // Each price is the pool's after its trade: the buy raised it, the
    // sell took it under where it began, the small buy part of the way back.
    let p3 = crate::math::px_of_pool(pool3.x, pool3.y);
    assert_eq!(px(&t3), json!({ "m": p3.m, "x": p3.x }));
    assert!(over(&px(&t1), &px(&t3)) && over(&px(&t3), &px(&t2)));
    let day = json!({ "start": d, "open": px(&t1), "high": px(&t1), "low": px(&t2), "close": px(&t3), "base": t1.u64("base") + t2.u64("base") + t3.u64("base"), "quote": t1.u64("quote") + t2.u64("quote") + t3.u64("quote"), "trades": 3 });
    assert_eq!(p["d1"], json!([day]));
    assert_eq!(p["market"], json!({ "last": px(&t3), "prevClose": null, "day": day }));

    // The points: the pool with its pots as each minute left it, and the
    // fees of the minute in the token they were taken in.
    assert_eq!(p["poolPoints"][0], json!({ "start": d + 60, "base": pool3.x + pool3.fx, "quote": pool3.y + pool3.fy, "shares": pool3.t, "feeBase": 0, "feeQuote": t3.u64("fee") }));
    assert_eq!((&p["poolPoints"][1]["start"], &p["poolPoints"][1]["feeBase"], &p["poolPoints"][1]["feeQuote"]), (&json!(d), &json!(t2.u64("fee")), &json!(t1.u64("fee"))));

    assert_eq!(p["before"], json!([{ "start": d }, { "start": d - 120 }]));

    // What an asker who holds a seq is given: the rows after it, oldest first.
    let p = public(&b, &format!("held: tradesAfter(market: {market}, after: {}) {{ known more rows {{ seq }} }} gap: tradesAfter(market: {market}, after: {}) {{ known rows {{ seq }} }} older: trades(market: {market}, last: 1, before: {}) {{ seq }} other: trades(market: {}) {{ seq }}", seq(2), seq(2) + 1, seq(0), market + 1));
    assert_eq!(p["held"], json!({ "known": true, "more": false, "rows": [{ "seq": seq(1) }, { "seq": seq(0) }] }));
    assert_eq!(p["gap"], json!({ "known": false, "rows": [{ "seq": seq(1) }, { "seq": seq(0) }] }));
    assert_eq!((&p["older"], &p["other"]), (&json!([{ "seq": seq(1) }]), &json!([])));

    // A pool change without a trade moves the point and no fee.
    b.exit_pool(alice, market, 1_000_000, crate::Pair { base: 0, quote: 0 }).ok();
    let pool = b.pool(market);
    let p = public(&b, &format!("poolPoints(market: {market}, interval: M1, last: 1) {{ {POINT} }} trades(market: {market}) {{ seq }}"));
    assert_eq!(p["trades"].as_array().unwrap().len(), 3);
    assert_ne!(pool.t, pool3.t);
    assert_eq!(p["poolPoints"][0], json!({ "start": d + 60, "base": pool.x + pool.fx, "quote": pool.y + pool.fy, "shares": pool.t, "feeBase": 0, "feeQuote": t3.u64("fee") }));

    // Four records so far handed over and indexed (the creation, three trades), and the exit.
    assert_eq!(public(&b, &format!("indexed(market: {market}) {{ handed done }}"))["indexed"], json!({ "handed": 5, "done": 5 }));
    // The day after, before a trade: yesterday's last trade is the close, and no candle of today.
    at(&b, d + DAY + 5);
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start }} }}"));
    assert_eq!(p["market"], json!({ "last": px(&t3), "prevClose": px(&t3), "day": null }));
    let t4 = b.take(bob, market, 0, 1, 700_000, ratio(799, 8), 0);
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start trades open {{ m x }} }} }}"));
    assert_eq!(p["market"], json!({ "last": px(&t4), "prevClose": px(&t3), "day": { "start": d + DAY, "trades": 1, "open": px(&t4) } }));
    // A buy after the day's opening sell is the day's high, and the sell stays its low.
    let t5 = b.take(bob, market, 0, 0, 800_000, ratio(801, 8), 0);
    let p = public(&b, &format!("market(id: {market}) {{ day {{ trades open {{ m x }} high {{ m x }} low {{ m x }} close {{ m x }} }} }}"));
    assert_eq!(p["market"]["day"], json!({ "trades": 2, "open": px(&t4), "high": px(&t5), "low": px(&t4), "close": px(&t5) }));
    // A take of one atom says the price the pool reached, like any other
    // (list 13): no rounding of its own amounts is in it.
    let t6 = b.take(bob, market, 0, 0, 1, ratio(900, 8), 0);
    assert_eq!(t6.u64("base"), 1);
    let pool6 = b.pool(market);
    let p6 = crate::math::px_of_pool(pool6.x, pool6.y);
    assert_eq!(px(&t6), json!({ "m": p6.m, "x": p6.x }));
    assert!(over(&px(&t6), &px(&t5)) && p6.x == px(&t5)["x"] && (p6.m as u64) < px(&t5)["m"].as_u64().unwrap() + 100);
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} day {{ trades base high {{ m x }} low {{ m x }} close {{ m x }} }} }} trades(market: {market}, last: 1) {{ base quote px {{ m x }} }}"));
    assert_eq!(p["trades"], json!([{ "base": 1, "quote": t6.u64("quote"), "px": px(&t6) }]));
    assert_eq!(p["market"], json!({ "last": px(&t6), "day": { "trades": 3, "base": t4.u64("base") + t5.u64("base") + 1, "high": px(&t6), "low": px(&t4), "close": px(&t6) } }));
    b.sound();
    Ok(())
}

/// The lists are bounded, and the worst record is indexed within its gas:
/// of 1,445 trades a day apart (each starts a new candle and a new point
/// of every interval, and from the 1,441st each removes the oldest of all
/// twelve lists and of the tape) the newest 500 are on the tape and the
/// newest 1,440 of each interval have a candle and a point.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn only_the_newest_trades_candles_and_points_are_kept(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let start = (b.now() / DAY + 2) * DAY;
    at(&b, start);
    let market = b.create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000).id() as u32;
    const TRADES: u32 = 1445;
    for i in 1..=TRADES {
        at(&b, start + DAY * i);
        let side = (i % 2) as u8;
        let worst = if side == 0 { ratio(900, 8) } else { ratio(700, 8) };
        b.take(bob, market, 0, side, 10_000, worst, 0).ok();
    }
    let all = |list: &str| -> Vec<Value> {
        // Pages of 500, newest first, until a short page.
        let mut rows: Vec<Value> = Vec::new();
        let mut before = String::new();
        loop {
            let page = public(&b, &format!("{list}{before}) {{ start }}"))[list.split('(').next().unwrap()].as_array().unwrap().clone();
            let n = page.len();
            if let Some(last) = page.last() {
                before = format!(", before: {}", last["start"]);
            }
            rows.extend(page);
            if n < 500 {
                return rows;
            }
        }
    };
    // Every record handed over was indexed: the market's creation and each trade.
    assert_eq!(public(&b, &format!("indexed(market: {market}) {{ handed done }}"))["indexed"], json!({ "handed": TRADES + 1, "done": TRADES + 1 }), "records were lost");
    let tape = public(&b, &format!("tradesAfter(market: {market}, after: 0) {{ known more rows {{ seq time }} }}"))["tradesAfter"].clone();
    let rows = tape["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &tape["known"], &tape["more"]), (500, &json!(false), &json!(false)));
    assert_eq!((&rows[0]["time"], &rows[499]["time"]), (&json!(start + DAY * (TRADES - 499)), &json!(start + DAY * TRADES)));
    for list in ["candles", "poolPoints"] {
        for interval in ["M1", "M5", "M15", "H1", "H4", "D1"] {
            let kept = all(&format!("{list}(market: {market}, interval: {interval}, last: 500"));
            assert_eq!(kept.len(), 1440, "{list} {interval}");
            assert_eq!((&kept[0]["start"], &kept[1439]["start"]), (&json!(start + DAY * TRADES), &json!(start + DAY * (TRADES - 1439))), "{list} {interval}");
        }
    }
    Ok(())
}
