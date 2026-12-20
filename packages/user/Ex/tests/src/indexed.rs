//! The queries answered from the index service `ex+2`: the tape, the
//! candles, the pool's points, and a market's last trade, previous close
//! and day. Every figure is held to what the actions themselves answered.
//!
//! The tape is one row a market, a ring (`ex_index::tape`, actions.md list
//! (16)). The ring's own arithmetic is held by the four tests without a
//! chain at the end of this file, on the service's own functions; the two
//! chain tests hold what the services do with it.

use super::bench::*;
use super::direct::world;
use super::queries::ask;
use ex_pkg::ex_index::person::LINES;
use ex_pkg::ex_index::tables::{LineRow, LineTable, PersonRow, PersonTable, TapeRow, TapeTable};
use ex_pkg::ex_index::tape::{self, TapePx, TapeTrade, ROW_BOUND, TAPE};
use psibase::*;
use serde_json::{json, Value};

const DAY: u32 = 86400;

/// A row of `ex+2` as its index thread's database holds it, once the
/// block of the last action is finished: the key's bytes and the value.
pub(super) fn stored<K: psio::key::KeyPack>(
    b: &Bench,
    table: u16,
    key: &K,
) -> Option<(usize, Vec<u8>)> {
    b.chain.start_block();
    let mut raw = psio::to_key(&(crate::index::SERVICE, table, 0u8));
    raw.extend_from_slice(&psio::to_key(key));
    b.chain
        .kv_get_bytes(DbId::events(crate::index::THREAD).unwrap(), &raw)
        .map(|value| (raw.len(), value))
}

/// The number of `ex+2`'s table of the people's heads.
pub(super) fn person_table() -> u16 {
    <PersonTable as Table<PersonRow>>::TABLE_INDEX
}

/// The number of `ex+2`'s table of the people's own lines.
pub(super) fn line_table() -> u16 {
    <LineTable as Table<LineRow>>::TABLE_INDEX
}

/// Every row `ex+2` holds of `who`, after the next block: their head (if
/// any), and their lines in the order of their slots. Each row's key and
/// value sizes are those of the index thread's database.
pub(super) struct Held {
    pub head: Option<(usize, PersonRow)>,
    pub head_bytes: usize,
    pub lines: Vec<LineRow>,
    /// A line row's key and value sizes (the same for every line).
    pub line_bytes: Vec<(usize, usize)>,
}
impl Held {
    /// The bytes of every row held, keys and values.
    pub fn bytes(&self) -> usize {
        self.head_bytes + self.line_bytes.iter().map(|(k, v)| k + v).sum::<usize>()
    }
}
pub(super) fn held(b: &Bench, who: AccountNumber) -> Held {
    b.chain.start_block();
    let db = DbId::events(crate::index::THREAD).unwrap();
    let head_key = psio::to_key(&(crate::index::SERVICE, person_table(), 0u8, who));
    let lines_under = psio::to_key(&(crate::index::SERVICE, line_table(), 0u8, who));
    let mut held = Held {
        head: None,
        head_bytes: 0,
        lines: Vec::new(),
        line_bytes: Vec::new(),
    };
    for (key, size) in b.chain.database_rows(db) {
        if key == head_key {
            let value = b.chain.kv_get_bytes(db, &key).unwrap();
            assert_eq!(value.len(), size);
            held.head_bytes = key.len() + size;
            held.head = Some((key.len(), psio::from_pssz(&value).expect("a head row")));
        } else if key.starts_with(&lines_under) {
            let value = b.chain.kv_get_bytes(db, &key).unwrap();
            held.line_bytes.push((key.len(), size));
            held.lines
                .push(psio::from_pssz(&value).expect("a line row"));
        }
    }
    held
}

/// The row `trades` and `tradesAfter` must hold for a trade: event 3's own
/// fields, but `poolBase` and `levels`.
pub(super) fn on_the_tape(t: &Done) -> Value {
    let e = &t
        .ok()
        .events
        .iter()
        .find(|e| e["name"] == "traded")
        .expect("a trade")["fields"];
    let number = |i: usize| -> u64 { e[i].as_str().unwrap().parse().unwrap() };
    json!({ "seq": number(9), "side": if e[1] == 0 { "BUY" } else { "SELL" }, "base": number(2), "quote": number(3), "fee": number(4), "px": e[7], "time": e[8] })
}

/// The next block at `time`; what was indexed before is then read.
pub(super) fn at(b: &Bench, time: u32) {
    b.chain.start_block_at(BlockTime::from_ticks(time));
}

pub(super) fn public(b: &Bench, body: &str) -> Value {
    // A query is answered as of the last finished block: the block of the last action is finished first.
    b.chain.start_block();
    ask(&b.chain, None, &format!("{{ public {{ {body} }} }}")).unwrap()["public"].clone()
}

const TRADE: &str = "seq side base quote fee px { m x } time";
const CANDLE: &str = "start open { m x } high { m x } low { m x } close { m x } base quote trades";
const POINT: &str = "start base quote shares feeBase feeQuote";

/// The price a trade's event says it reached.
fn px(t: &Done) -> Value {
    t.ok()
        .events
        .iter()
        .find(|e| e["name"] == "traded")
        .expect("a trade")["fields"][7]
        .clone()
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
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;

    // No trade yet: nothing on the tape, and the pool's first point.
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start }} }} trades(market: {market}) {{ seq }} candles(market: {market}, interval: M1) {{ start }} poolPoints(market: {market}, interval: M1) {{ {POINT} }}"));
    assert_eq!(
        p["market"],
        json!({ "last": null, "prevClose": null, "day": null })
    );
    assert_eq!((&p["trades"], &p["candles"]), (&json!([]), &json!([])));
    assert_eq!(
        p["poolPoints"],
        json!([{ "start": d - 120, "base": 1_000_000_000u64, "quote": 100_000_000_000u64, "shares": b.pool(market).t, "feeBase": 0, "feeQuote": 0 }])
    );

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
    // The tape, newest first: each record is event 3's own figures (the
    // fee is not the quote, so neither can stand for the other).
    assert_eq!(
        p["trades"],
        json!([on_the_tape(&t3), on_the_tape(&t2), on_the_tape(&t1)])
    );
    let tape = p["trades"].as_array().unwrap();
    let seq = |i: usize| tape[i]["seq"].as_u64().unwrap();
    // A seq is the trade's block and its number in the block.
    assert_eq!(
        (seq(0), seq(1)),
        ((block3 as u64) << 32, (block2 as u64) << 32)
    );
    for (row, (t, side, time)) in tape.iter().zip([
        (&t3, "BUY", d + 70),
        (&t2, "SELL", d + 20),
        (&t1, "BUY", d + 10),
    ]) {
        assert_eq!(
            (
                &row["base"],
                &row["quote"],
                &row["fee"],
                &row["side"],
                &row["time"]
            ),
            (
                &json!(t.u64("base")),
                &json!(t.u64("quote")),
                &json!(t.u64("fee")),
                &json!(side),
                &json!(time)
            )
        );
    }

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
    assert_eq!(
        p["market"],
        json!({ "last": px(&t3), "prevClose": null, "day": day })
    );

    // The points: the pool with its pots as each minute left it, and the
    // fees of the minute in the token they were taken in.
    assert_eq!(
        p["poolPoints"][0],
        json!({ "start": d + 60, "base": pool3.x + pool3.fx, "quote": pool3.y + pool3.fy, "shares": pool3.t, "feeBase": 0, "feeQuote": t3.u64("fee") })
    );
    assert_eq!(
        (
            &p["poolPoints"][1]["start"],
            &p["poolPoints"][1]["feeBase"],
            &p["poolPoints"][1]["feeQuote"]
        ),
        (&json!(d), &json!(t2.u64("fee")), &json!(t1.u64("fee")))
    );

    assert_eq!(p["before"], json!([{ "start": d }, { "start": d - 120 }]));

    // What an asker who holds a seq is given: the rows after it, oldest
    // first. Nothing has left this ring, so every trade after any seq is
    // here and `known` says so, for a seq that is no record's too.
    let p = public(&b, &format!("held: tradesAfter(market: {market}, after: {}) {{ known more rows {{ seq }} }} between: tradesAfter(market: {market}, after: {}) {{ known rows {{ seq }} }} none: tradesAfter(market: {market}, after: 0) {{ known rows {{ {TRADE} }} }} older: trades(market: {market}, last: 1, before: {}) {{ seq }} other: trades(market: {}) {{ seq }}", seq(2), seq(2) + 1, seq(0), market + 1));
    assert_eq!(
        p["held"],
        json!({ "known": true, "more": false, "rows": [{ "seq": seq(1) }, { "seq": seq(0) }] })
    );
    assert_eq!(
        p["between"],
        json!({ "known": true, "rows": [{ "seq": seq(1) }, { "seq": seq(0) }] })
    );
    assert_eq!(
        p["none"],
        json!({ "known": true, "rows": [on_the_tape(&t1), on_the_tape(&t2), on_the_tape(&t3)] })
    );
    assert_eq!(
        (&p["older"], &p["other"]),
        (&json!([{ "seq": seq(1) }]), &json!([]))
    );

    // A pool change without a trade moves the point and no fee.
    b.exit_pool(alice, market, 1_000_000, crate::Pair { base: 0, quote: 0 })
        .ok();
    let pool = b.pool(market);
    let p = public(&b, &format!("poolPoints(market: {market}, interval: M1, last: 1) {{ {POINT} }} trades(market: {market}) {{ seq }}"));
    assert_eq!(p["trades"].as_array().unwrap().len(), 3);
    assert_ne!(pool.t, pool3.t);
    assert_eq!(
        p["poolPoints"][0],
        json!({ "start": d + 60, "base": pool.x + pool.fx, "quote": pool.y + pool.fy, "shares": pool.t, "feeBase": 0, "feeQuote": t3.u64("fee") })
    );

    // Four records so far handed over and indexed (the creation, three trades), and the exit.
    assert_eq!(
        public(&b, &format!("indexed(market: {market}) {{ handed done }}"))["indexed"],
        json!({ "handed": 5, "done": 5 })
    );
    // The day after, before a trade: yesterday's last trade is the close, and no candle of today.
    at(&b, d + DAY + 5);
    let p = public(
        &b,
        &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start }} }}"),
    );
    assert_eq!(
        p["market"],
        json!({ "last": px(&t3), "prevClose": px(&t3), "day": null })
    );
    let t4 = b.take(bob, market, 0, 1, 700_000, ratio(799, 8), 0);
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} prevClose {{ m x }} day {{ start trades open {{ m x }} }} }}"));
    assert_eq!(
        p["market"],
        json!({ "last": px(&t4), "prevClose": px(&t3), "day": { "start": d + DAY, "trades": 1, "open": px(&t4) } })
    );
    // A buy after the day's opening sell is the day's high, and the sell stays its low.
    let t5 = b.take(bob, market, 0, 0, 800_000, ratio(801, 8), 0);
    let p = public(&b, &format!("market(id: {market}) {{ day {{ trades open {{ m x }} high {{ m x }} low {{ m x }} close {{ m x }} }} }}"));
    assert_eq!(
        p["market"]["day"],
        json!({ "trades": 2, "open": px(&t4), "high": px(&t5), "low": px(&t4), "close": px(&t5) })
    );
    // A take of one atom says the price the pool reached, like any other
    // (list 13): no rounding of its own amounts is in it.
    let t6 = b.take(bob, market, 0, 0, 1, ratio(900, 8), 0);
    assert_eq!(t6.u64("base"), 1);
    let pool6 = b.pool(market);
    let p6 = crate::math::px_of_pool(pool6.x, pool6.y);
    assert_eq!(px(&t6), json!({ "m": p6.m, "x": p6.x }));
    assert!(
        over(&px(&t6), &px(&t5))
            && p6.x == px(&t5)["x"]
            && (p6.m as u64) < px(&t5)["m"].as_u64().unwrap() + 100
    );
    let p = public(&b, &format!("market(id: {market}) {{ last {{ m x }} day {{ trades base high {{ m x }} low {{ m x }} close {{ m x }} }} }} trades(market: {market}, last: 1) {{ base quote px {{ m x }} }}"));
    assert_eq!(
        p["trades"],
        json!([{ "base": 1, "quote": t6.u64("quote"), "px": px(&t6) }])
    );
    assert_eq!(
        p["market"],
        json!({ "last": px(&t6), "day": { "trades": 3, "base": t4.u64("base") + t5.u64("base") + 1, "high": px(&t6), "low": px(&t4), "close": px(&t6) } })
    );
    b.sound();
    Ok(())
}

/// The lists and the ring are bounded, and the worst record is indexed
/// within its gas: of 1,445 trades a day apart (each starts a new candle
/// and a new point of every interval, and from the 1,441st each removes
/// the oldest of all twelve lists; each is written into the ring, which is
/// full from the 194th) the newest `TAPE` are on the tape, in one row of
/// at most 8,192 bytes, and the newest 1,440 of each interval have a
/// candle and a point.
///
/// THE TAKER'S OWN LINE is in the same records: bob takes every trade, so
/// each record writes his head and one line row, and from his 149th on the
/// line takes the place of his oldest. The last trade's record is the
/// worst there is (all twelve lists full and each dropping its oldest, the
/// tape's ring and the taker's lines wrapping), and it is indexed within
/// the gas.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn only_the_newest_trades_candles_and_points_are_kept(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let start = (b.now() / DAY + 2) * DAY;
    at(&b, start);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    const TRADES: u32 = 1445;
    let ring = TAPE as u32;
    let ring_table = <TapeTable as Table<TapeRow>>::TABLE_INDEX;
    // No row before the first trade.
    assert!(stored(&b, ring_table, &market).is_none());
    // The row a trade's event says is on the tape, oldest first.
    let mut traded: Vec<Value> = Vec::new();
    for i in 1..=TRADES {
        at(&b, start + DAY * i);
        let side = (i % 2) as u8;
        let worst = if side == 0 {
            ratio(900, 8)
        } else {
            ratio(700, 8)
        };
        traded.push(on_the_tape(&b.take(bob, market, 0, side, 10_000, worst, 0)));
        // The row as it is stored, one trade short of full, full, and at
        // the first trade that overwrites: within the bound, and holding
        // exactly the newest, newest first.
        if [1, ring - 1, ring, ring + 1].contains(&i) {
            let (key, row) = stored(&b, ring_table, &market).expect("the market's ring");
            println!(
                "MEASURE ex+2 ring row after {i} trades: key {key} + value {} bytes",
                row.len()
            );
            assert!(
                row.len() <= ROW_BOUND,
                "the ring row is {} bytes after {i} trades",
                row.len()
            );
            let row: TapeRow = psio::from_pssz(&row).expect("a ring row");
            let held: Vec<u64> = row.newest_first().map(|r| r.seq).collect();
            let newest: Vec<u64> = traded
                .iter()
                .rev()
                .take(TAPE)
                .map(|t| t["seq"].as_u64().unwrap())
                .collect();
            assert_eq!(held, newest, "the ring after {i} trades");
        }
    }
    let all = |list: &str| -> Vec<Value> {
        // Pages of 500, newest first, until a short page.
        let mut rows: Vec<Value> = Vec::new();
        let mut before = String::new();
        loop {
            let page = public(&b, &format!("{list}{before}) {{ start }}"))
                [list.split('(').next().unwrap()]
            .as_array()
            .unwrap()
            .clone();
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
    assert_eq!(
        public(&b, &format!("indexed(market: {market}) {{ handed done }}"))["indexed"],
        json!({ "handed": TRADES + 1, "done": TRADES + 1 }),
        "records were lost"
    );
    // The taker's lines: every one was written (the head counts them), and
    // the rows held are the newest `LINES`, each in the slot of its number.
    let his = held(&b, bob);
    println!(
        "MEASURE ex+2 person after {TRADES} lines: head {} bytes, {} line rows, {} bytes in all",
        his.head_bytes,
        his.lines.len(),
        his.bytes()
    );
    assert_eq!(his.head.as_ref().map(|h| h.1.written), Some(TRADES as u64));
    assert_eq!(his.lines.len(), LINES);
    for row in &his.lines {
        // The newest line whose number is in this slot.
        let newest = (0..TRADES as u64)
            .rev()
            .find(|k| k % LINES as u64 == row.slot as u64)
            .unwrap();
        assert_eq!(
            json!(row.line.seq),
            traded[newest as usize]["seq"],
            "slot {}",
            row.slot
        );
    }

    // The tape is exactly the newest `TAPE` trades, each as its event said it.
    let kept = &traded[traded.len() - TAPE..];
    let seq = |t: &Value| t["seq"].as_u64().unwrap();
    // An asker who holds nothing is given all of the ring, oldest first,
    // and told that trades before it are gone.
    let tail = public(
        &b,
        &format!("tradesAfter(market: {market}, after: 0) {{ known more rows {{ {TRADE} }} }}"),
    )["tradesAfter"]
        .clone();
    assert_eq!(tail, json!({ "known": false, "more": false, "rows": kept }));
    // The ring's oldest record is still known, and the rows after it are
    // the rest of the ring; the trade before it has left.
    let left = seq(&traded[traded.len() - TAPE - 1]);
    let p = public(&b, &format!("oldest: tradesAfter(market: {market}, after: {}) {{ known more rows {{ {TRADE} }} }} left: tradesAfter(market: {market}, after: {left}) {{ known }} between: tradesAfter(market: {market}, after: {}) {{ known }}", seq(&kept[0]), seq(&kept[0]) - 1));
    assert_eq!(
        p["oldest"],
        json!({ "known": true, "more": false, "rows": kept[1..] })
    );
    assert_eq!(
        (&p["left"], &p["between"]),
        (&json!({ "known": false }), &json!({ "known": false }))
    );
    // Pages of 100, newest first, back through the ring (its newest record
    // is in the middle of the row by now), and nothing older than it.
    let mut pages: Vec<Vec<Value>> = Vec::new();
    let mut before = String::new();
    // (One page more than the ring can fill: the last is empty.)
    for _ in 0..TAPE.div_ceil(100) + 1 {
        let page = public(
            &b,
            &format!("trades(market: {market}, last: 100{before}) {{ {TRADE} }}"),
        )["trades"]
            .as_array()
            .unwrap()
            .clone();
        if let Some(last) = page.last() {
            before = format!(", before: {}", last["seq"]);
        }
        pages.push(page);
    }
    let newest_first: Vec<Value> = kept.iter().rev().cloned().collect();
    let asked: Vec<&[Value]> = newest_first.chunks(100).chain([&[][..]]).collect();
    assert_eq!(pages.iter().map(Vec::as_slice).collect::<Vec<_>>(), asked);
    // A page is at most 100, whatever is asked for.
    let p = public(&b, &format!("most: trades(market: {market}, last: 500) {{ {TRADE} }} unsaid: trades(market: {market}) {{ {TRADE} }}"));
    assert_eq!(
        (
            p["most"].as_array().unwrap().as_slice(),
            p["unsaid"].as_array().unwrap().as_slice()
        ),
        (asked[0], asked[0])
    );

    for list in ["candles", "poolPoints"] {
        for interval in ["M1", "M5", "M15", "H1", "H4", "D1"] {
            let kept = all(&format!(
                "{list}(market: {market}, interval: {interval}, last: 500"
            ));
            assert_eq!(kept.len(), 1440, "{list} {interval}");
            assert_eq!(
                (&kept[0]["start"], &kept[1439]["start"]),
                (
                    &json!(start + DAY * TRADES),
                    &json!(start + DAY * (TRADES - 1439))
                ),
                "{list} {interval}"
            );
        }
    }

    // What a trade writes, as stored: the rows' own bytes (key + value).
    let newest = start + DAY * TRADES;
    let sizes =
        [
            (
                "candle",
                stored(
                    &b,
                    <ex_pkg::ex_index::tables::CandleTable as Table<
                        ex_pkg::ex_index::tables::CandleRow,
                    >>::TABLE_INDEX,
                    &(market, DAY, newest),
                ),
            ),
            (
                "point",
                stored(
                    &b,
                    <ex_pkg::ex_index::tables::PointTable as Table<
                        ex_pkg::ex_index::tables::PointRow,
                    >>::TABLE_INDEX,
                    &(market, DAY, newest),
                ),
            ),
            (
                "market",
                stored(
                    &b,
                    <ex_pkg::ex_index::tables::MarketTable as Table<
                        ex_pkg::ex_index::tables::MarketRow,
                    >>::TABLE_INDEX,
                    &market,
                ),
            ),
            (
                "head",
                stored(
                    &b,
                    <ex_pkg::ex_index::tables::HeadTable as Table<
                        ex_pkg::ex_index::tables::HeadRow,
                    >>::TABLE_INDEX,
                    &(),
                ),
            ),
        ];
    for (name, row) in sizes {
        let (key, value) = row.unwrap_or_else(|| panic!("no {name} row"));
        println!(
            "MEASURE ex+2 {name} row: key {key} + value {} bytes",
            value.len()
        );
    }
    // What a trade puts in the block for the index: the record handed over.
    let handed = crate::index::Record {
        kind: crate::index::TRADED,
        px: crate::Px { m: 1 << 31, x: 0 },
        market,
        side: 1,
        traded_base: 1,
        traded_quote: 1,
        fee: 1,
        seq: 1,
        base: 1,
        quote: 1,
        shares: 1,
        time: newest,
        sender: bob,
        line: crate::index::LINE_TOOK,
        order: 1,
    };
    println!(
        "MEASURE ex record handed over: {} bytes",
        psio::to_pssz(&handed).len()
    );
    Ok(())
}

/// The other dear record: a market's FIRST trade makes its ring row (every
/// slot packed once), and here it comes when all six lists of points are
/// full (1,445 pool changes a day apart and no trade), so it also starts a
/// point of every interval and removes the oldest of each, and starts six
/// candles. It is indexed within its gas like any other.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_markets_first_trade_makes_its_ring_when_its_points_are_full(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let start = (b.now() / DAY + 2) * DAY;
    at(&b, start);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    const CHANGES: u32 = 1445;
    for i in 1..=CHANGES {
        at(&b, start + DAY * i);
        b.exit_pool(alice, market, 1_000, crate::Pair { base: 0, quote: 0 })
            .ok();
    }
    let first = start + DAY * (CHANGES + 1);
    at(&b, first);
    let trade = on_the_tape(&b.take(bob, market, 0, 0, 10_000, ratio(900, 8), 0));
    let p = public(&b, &format!("indexed(market: {market}) {{ handed done }} trades(market: {market}) {{ {TRADE} }} poolPoints(market: {market}, interval: D1, last: 500) {{ start }} candles(market: {market}, interval: D1) {{ start }}"));
    // The creation, the pool changes and the trade.
    assert_eq!(
        p["indexed"],
        json!({ "handed": CHANGES + 2, "done": CHANGES + 2 }),
        "records were lost"
    );
    assert_eq!(p["trades"], json!([trade]));
    assert_eq!(p["candles"], json!([{ "start": first }]));
    // The lists of points were full before the trade: 500 of the 1,440 kept, the trade's day the newest.
    assert_eq!(
        (
            p["poolPoints"].as_array().unwrap().len(),
            &p["poolPoints"][0]
        ),
        (500, &json!({ "start": first }))
    );
    Ok(())
}

// ------------------------------------------------- the ring, without a chain

/// The market's `k`th trade (from 1), every field its own.
fn trade(k: u64) -> TapeTrade {
    TapeTrade {
        seq: k << 32,
        time: 1_000 + k as u32,
        side: (k % 2) as u8,
        base: 10 * k,
        quote: 1_000 * k,
        fee: k,
        px: TapePx {
            m: 0x8000_0000 + k as u32,
            x: -7,
        },
    }
}

/// A market's row after `n` trades: written by the service's own function
/// into the packed row, and read back by the coder (which checks the frame).
fn ring(n: u64) -> TapeRow {
    let mut row = psio::to_pssz(&TapeRow::empty(7));
    for k in 1..=n {
        tape::write(&mut row, &trade(k));
    }
    psio::from_pssz(&row).expect("a ring row")
}

/// Trades `from` down to `to`, newest first.
fn down(from: u64, to: u64) -> Vec<TapeTrade> {
    (to..=from).rev().map(trade).collect()
}

/// N is the most records the row can hold in 8,192 bytes: the packed row
/// is within the bound, and a record more would not be.
#[test]
fn the_ring_row_is_the_most_records_that_fit_in_8192_bytes() {
    let row = psio::to_pssz(&TapeRow::empty(7)).len();
    let record = psio::to_pssz(&trade(1)).len();
    assert_eq!(ROW_BOUND, 8192);
    assert!(row <= ROW_BOUND, "the row is {row} bytes");
    assert!(
        row + record > ROW_BOUND,
        "a row of {row} bytes has room for one more record of {record}"
    );
    // A row is the same bytes long whatever it holds.
    let mut full = psio::to_pssz(&TapeRow::empty(7));
    for k in 1..=TAPE as u64 + 1 {
        tape::write(&mut full, &trade(k));
    }
    assert_eq!(full.len(), row);
    println!(
        "MEASURE ex+2 ring: {TAPE} records of {record} bytes, row value {row} bytes of {ROW_BOUND}"
    );
}

/// One trade short of full, full, and one over: the ring holds exactly the
/// newest, newest first.
#[test]
fn the_ring_holds_exactly_the_newest_trades_in_order() {
    let n = TAPE as u64;
    for (written, oldest) in [(n - 1, 1), (n, 1), (n + 1, 2), (3 * n + 5, 2 * n + 6)] {
        let row = ring(written);
        assert_eq!(
            row.newest_first().copied().collect::<Vec<_>>(),
            down(written, oldest),
            "after {written} trades"
        );
        assert_eq!(row.oldest(), Some(&trade(oldest)), "after {written} trades");
    }
    assert_eq!(
        (ring(0).newest_first().count(), ring(0).oldest()),
        (0, None)
    );
}

/// `trades`: pages of 100 go back through the ring, newest first, across
/// the end of the row (here the newest record is in the row's middle).
#[test]
fn a_page_of_trades_goes_back_across_the_wrap() {
    let n = TAPE as u64;
    let written = n + n / 2;
    let row = ring(written);
    let first = row.page(None, 100);
    assert_eq!(first, down(written, written - 99));
    let second = row.page(Some(first[99].seq), 100);
    assert_eq!(second, down(written - 100, written - n + 1));
    // Older than the ring's oldest: nothing.
    assert_eq!(row.page(Some(second.last().unwrap().seq), 100), Vec::new());
    // `before` is a bound, not a record: one over a seq gives that trade first.
    assert_eq!(
        row.page(Some(trade(written - 3).seq + 1), 2),
        down(written - 3, written - 4)
    );
}

/// `tradesAfter`: the ring's oldest record is known and the one before it,
/// which has left, is not; while nothing has left, everything is known.
#[test]
fn trades_after_knows_the_rings_oldest_and_not_what_has_left() {
    let n = TAPE as u64;
    let up = |from: u64, to: u64| -> Vec<TapeTrade> { (from..=to).map(trade).collect() };
    let row = ring(n + 1);
    assert_eq!(row.after(trade(2).seq), (true, up(3, n + 1)));
    assert_eq!(row.after(trade(1).seq), (false, up(2, n + 1)));
    assert_eq!(row.after(trade(n + 1).seq), (true, Vec::new()));
    // Nothing has left a ring that is just full: an asker who holds nothing
    // is given every trade there ever was.
    assert_eq!(ring(n).after(0), (true, up(1, n)));
}
