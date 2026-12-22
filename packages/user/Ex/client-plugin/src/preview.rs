//! PREVIEWS, worked out from the picture with the SERVICE'S ARITHMETIC: the
//! model crate (`ex-model`) is compiled in and runs the very action on a
//! copy of what is pictured. Nothing is asked of the node (live.md 5: "the
//! plugin does not call them"), and no arithmetic is written twice.
//!
//! What a preview knows is what the picture holds: the pool, the best
//! [`crate::picture::book_kept`] levels a side with each open generation's
//! figures, and the level limit. An order cannot cross more levels than
//! the limit, and the picture holds at least that many, so a preview walks
//! exactly the levels the action would.

use crate::picture::{MarketP, Open, Side};
use ex_client_api::live::{
    CurvePoint, Depth, Pair, ParsedPrice, PoolEntry, Price as LivePrice, Quote, Ratio as LiveRatio,
    BUY, SELL,
};
use ex_model::ledger::{flags, terms, Row, Token};
use ex_model::math::{self, ASK, BID};
use ex_model::model::{Action, Answer, Event, Gen, Level, Market, OrderInput};
use ex_model::{Address, Faults, Ledger, Model, Price, Ratio};

/// The account the dry run is made as.
const ME: &str = "me";
/// Funds apart: the dry run's spot row holds this of each token.
const AMPLE: u64 = u64::MAX / 4;

pub fn live_price(p: Price) -> LivePrice {
    LivePrice {
        m: p.m as u32,
        x: p.x as i32,
    }
}

fn pair(p: ex_model::Pair) -> Pair {
    Pair {
        base: p.base,
        quote: p.quote,
    }
}

/// The pictured market as a model: the pool, the levels held (each its
/// open generation), and the person's spot rows (`funds`; none: ample).
pub fn model(open: &Open, funds: Option<(u64, u64)>) -> Model {
    let m = &open.market;
    let mut ledger = Ledger::default();
    for (id, precision) in [(m.base, m.bp), (m.quote, 0), (m.share_token, m.bp)] {
        ledger.tokens.insert(
            id,
            Token {
                precision,
                flags: flags::LISTABLE,
                may_proxy: 0,
                issuer: "issuer".into(),
                supply: 0,
                denies_ex: false,
            },
        );
        ledger.accepted.insert(id);
    }
    let mut put = |a: Address, token: u32, amount: u64, terms: u8| {
        ledger.rows.insert(
            (a, token),
            Row {
                amount,
                terms,
                frozen: false,
            },
        );
    };
    put(
        Address::pool(m.id),
        m.base,
        m.x.saturating_add(m.fx),
        terms::POOL,
    );
    put(
        Address::pool(m.id),
        m.quote,
        m.y.saturating_add(m.fy),
        terms::POOL,
    );
    let (base, quote) = funds.unwrap_or((AMPLE, AMPLE));
    put(Address::spot(ME), m.base, base, terms::SPOT);
    put(Address::spot(ME), m.quote, quote, terms::SPOT);
    let mut model = Model::new(Ledger::default());
    for side in [BID, ASK] {
        let offered = if side == BID { m.quote } else { m.base };
        for (rank, gen) in &open.sides[side as usize].levels {
            put(
                Address::level(m.id, side, *rank),
                offered,
                gen.r,
                terms::LEVEL,
            );
            let held = Gen {
                r: gen.r,
                s: gen.s,
                acc: gen.acc,
                due: 0,
                open: true,
                n: 1,
                final_r: 0,
                final_s: 0,
            };
            model.levels.insert(
                (m.id, side, *rank),
                Level {
                    next_g: gen.generation + 1,
                    gens: [(gen.generation, held)].into_iter().collect(),
                },
            );
        }
    }
    // (List 13: a market's next generation has a number none of its generations has.)
    let next_g = open
        .sides
        .iter()
        .flat_map(|s| s.levels.values())
        .map(|g| g.generation + 1)
        .max()
        .unwrap_or(0);
    model.ledger = ledger;
    model.max_levels = open.max_levels;
    model.min_take = open.min_take;
    model.next_market = m.id + 1;
    model.markets.insert(
        m.id,
        Market {
            base: m.base,
            quote: m.quote,
            bp: m.bp,
            qp: open.qp,
            fee_ppm: m.fee_ppm,
            share_token: m.share_token,
            x: m.x,
            y: m.y,
            fx: m.fx,
            fy: m.fy,
            sx: 0,
            sy: 0,
            t: m.t,
            k: m.k,
            unclaimed: [0, 0],
            last: None,
            next_g,
            // Point (e): the plugin's picture has no short names yet.
            base_name: String::new(),
            quote_name: String::new(),
        },
    );
    model
}

fn side_number(side: &str) -> Option<u8> {
    match side {
        BUY => Some(math::BUY),
        SELL => Some(math::SELL),
        _ => None,
    }
}

pub fn kind_number(kind: &str) -> u8 {
    match kind {
        "STANDARD" => 0,
        "POST_ONLY" => 1,
        "LEND" => 2,
        _ => 255,
    }
}

pub fn mode_number(mode: &str) -> u8 {
    match mode {
        "SPOT" => 0,
        _ => 1,
    }
}

/// How far one order can reach now on the side taken: the price of the
/// `max_levels`-th occupied level; none: fewer hold orders.
pub fn reach(open: &Open, taker_side: u8) -> Option<Price> {
    let book = if taker_side == math::BUY { ASK } else { BID };
    let n = open.max_levels as usize;
    let side: &Side = &open.sides[book as usize];
    (n > 0)
        .then(|| {
            side.best_first(book)
                .nth(n - 1)
                .map(|(rank, _)| Price::from_rank(*rank))
        })
        .flatten()
}

/// What an order would do now. `at_least` none: a limit order
/// (`placeLimit`); some: a market order (`take`). `funds`: the person's
/// spot balance of (base, quote) if pictured: the refusal then says
/// `insufficient funds` where the action would.
#[allow(clippy::too_many_arguments)]
pub fn quote(
    open: &Open,
    side: &str,
    amount: u64,
    limit: (u64, u64),
    kind: &str,
    mode: &str,
    at_least: Option<u64>,
    funds: Option<(u64, u64)>,
) -> Quote {
    let refused = |text: &str| Quote {
        refused: Some(text.to_string()),
        ..Quote::default()
    };
    let Some(side) = side_number(side) else {
        return refused("bad side");
    };
    let (bp, id) = (open.market.bp, open.market.id);
    let limit = Ratio {
        quote: limit.0,
        base: limit.1,
    };
    let back = if limit.valid() {
        math::back(side, limit, Faults::NONE)
    } else {
        None
    };
    let mut out = Quote {
        reach: reach(open, side).map(live_price),
        minimum: back.map_or(0, |g| math::min_base(g, bp).min(u64::MAX as u128) as u64),
        // (What a take hands over is of the token it pays with: a buy the quote token, a sell the base.)
        least_take: math::least_take(
            open.min_take,
            if side == math::BUY { open.qp } else { bp },
            Faults::NONE,
        ),
        ..Quote::default()
    };
    let action = match at_least {
        Some(at_least) => Action::Take {
            market: id,
            mode: mode_number(mode),
            side,
            amount,
            worst_price: limit,
            at_least,
        },
        None => Action::PlaceLimit(OrderInput {
            market: id,
            mode: mode_number(mode),
            side,
            amount,
            limit,
            kind: kind_number(kind),
        }),
    };
    // Funds apart first: what the order would do.
    let done = match model(open, None).step(0, ME, &action) {
        Ok((_, done)) => done,
        Err(text) => {
            out.refused = Some(text);
            return out;
        }
    };
    out.levels = done
        .events
        .iter()
        .find_map(|e| {
            if let Event::Traded { levels, .. } = e {
                Some(*levels)
            } else {
                None
            }
        })
        .unwrap_or(0);
    let (rested, rests_at) = match done.result {
        Answer::Take(t) => {
            (out.base, out.quote, out.fee, out.returned) =
                (t.base, t.quote, t.fee, amount - t.base);
            (0, None)
        }
        Answer::Place(p) => {
            (out.base, out.quote, out.fee, out.returned, out.rests) =
                (p.base, p.quote, p.fee, p.returned, p.rested);
            out.rests_at = p.rests_at.map(live_price);
            if let Some(g) = p.rests_at {
                out.minimum = math::min_base(g, bp).min(u64::MAX as u128) as u64;
            }
            (p.rested, p.rests_at)
        }
        _ => (0, None),
    };
    // What the order takes from the spot row: the trade and what rests.
    out.at_most = if side == math::BUY {
        let resting = rests_at.map_or(0, |g| math::quote_ceil(rested, g).unwrap_or(u64::MAX));
        out.quote.saturating_add(out.fee).saturating_add(resting)
    } else {
        out.base.saturating_add(out.fee).saturating_add(rested)
    };
    // Then with the person's funds: the refusal the action would give now.
    if funds.is_some() {
        if let Err(text) = model(open, funds).step(0, ME, &action) {
            out.refused = Some(text);
        }
    }
    out
}

/// What `enterPool(market, base, quote, 0)` would do now, by the service's
/// integer procedure (the conversion through the pool and the levels, then
/// the largest number of shares both amounts pay for).
pub fn pool_entry(open: &Open, base: u64, quote: u64, funds: Option<(u64, u64)>) -> PoolEntry {
    let m = &open.market;
    let before = LiveRatio {
        quote: m.y,
        base: m.x,
    };
    let refused = |text: String| PoolEntry {
        price_before: before.clone(),
        price_after: before.clone(),
        refused: Some(text),
        ..PoolEntry::default()
    };
    let action = Action::EnterPool {
        market: m.id,
        base,
        quote,
        at_least: 0,
    };
    let ample = (base.max(1), quote.max(1));
    let (after, done) = match model(open, Some(ample)).step(0, ME, &action) {
        Ok(done) => done,
        Err(text) => return refused(text),
    };
    let Answer::Enter(e) = done.result else {
        return refused("nothing done".into());
    };
    // WHOLE: nothing stopped the conversion. What came back is then too
    // little to make a share of: entering again with it is refused.
    let whole = (e.returned.base == 0 && e.returned.quote == 0) || {
        let again = Action::EnterPool {
            market: m.id,
            base: e.returned.base,
            quote: e.returned.quote,
            at_least: 0,
        };
        after.step(0, ME, &again).is_err()
    };
    let now = &after.markets[&m.id];
    let mut out = PoolEntry {
        shares: e.shares,
        sold: pair(e.sold),
        bought: pair(e.bought),
        fee: e.fee,
        paid_in: pair(e.paid_in),
        returned: pair(e.returned),
        price_before: before,
        price_after: LiveRatio {
            quote: now.y,
            base: now.x,
        },
        levels: e.levels,
        whole,
        refused: None,
    };
    if let Some((has_base, has_quote)) = funds {
        if has_base < base || has_quote < quote {
            out.refused = Some("insufficient funds".into());
        }
    }
    out
}

/// A typed decimal price ("64062.5": quote units per base unit) as the
/// exact fraction of atoms, and where it would rest. None: not a price.
pub fn parse_price(
    m: &MarketP,
    quote_precision: u8,
    side: &str,
    text: &str,
) -> Option<ParsedPrice> {
    let side = side_number(side)?;
    let text = text.trim().replace([',', '_'], "");
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    if (whole.is_empty() && part.is_empty())
        || !whole
            .bytes()
            .chain(part.bytes())
            .all(|c| c.is_ascii_digit())
        || part.len() > 18
    {
        return None;
    }
    // price = digits / 10^places quote units per base unit
    //       = digits * 10^qp / (10^places * 10^bp) quote atoms per base atom.
    let digits: u128 = format!("{whole}{part}").parse().ok()?;
    let mut num = digits.checked_mul(10u128.checked_pow(quote_precision as u32)?)?;
    let mut den = 10u128
        .checked_pow(part.len() as u32)?
        .checked_mul(10u128.checked_pow(m.bp as u32)?)?;
    let g = gcd(num, den);
    if g > 1 {
        num /= g;
        den /= g;
    }
    let limit = Ratio {
        quote: u64::try_from(num).ok()?,
        base: u64::try_from(den).ok()?,
    };
    if !limit.valid() {
        return None;
    }
    let rests = math::back(side, limit, Faults::NONE)?;
    Some(ParsedPrice {
        limit: LiveRatio {
            quote: limit.quote,
            base: limit.base,
        },
        rests_at: live_price(rests),
        shown: shown(rests, m.bp, quote_precision),
    })
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A grid price as decimal text in quote units per base unit, to the quote
/// token's places (rounded down), with no trailing zeros.
pub fn shown(p: Price, base_precision: u8, quote_precision: u8) -> String {
    use ex_model::wide::w;
    // m * 2^x atoms/atom * 10^bp / 10^qp units/unit, times 10^places for the digits.
    let places = (quote_precision as u32).max(8);
    let scaled = p
        .scaled()
        .mul(w(10u128.pow(base_precision as u32)))
        .mul(w(10u128.pow(places)))
        .div_floor(w(10u128.pow(quote_precision as u32)));
    // `scaled` carries 64 fraction bits.
    let Some(digits) = scaled.shr(64).to_u128() else {
        return String::new();
    };
    let unit = 10u128.pow(places);
    let (whole, part) = (digits / unit, digits % unit);
    let text = format!("{whole}.{part:0width$}", width = places as usize);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A PRINTED price (lists 13, 14) as decimal text in quote units per base
/// unit, ROUNDED to 9 significant digits (never cut: a pool's price is taken
/// down to its `Px`, and a decimal that is no binary fraction lies a hair
/// under itself, so 100.25 and 1.05 would otherwise read 100.2499… and
/// 1.0499…), with no trailing zeros. The ONE place a printed price is made
/// text; a view rounds this text to the places it shows.
pub fn px_text(p: (u32, i8), base_precision: u8, quote_precision: u8) -> String {
    use ex_model::wide::{w, W};
    const DIGITS: i32 = 9;
    if p.0 == 0 {
        return "0".into();
    }
    fn pow10(e: u32) -> W {
        (0..e / 19).fold(w(10u128.pow(e % 19)), |acc, _| acc.mul(w(10u128.pow(19))))
    }
    // value = m * 2^x * 10^(bp - qp); `k`: the decimal places that leave 9 digits.
    let ten = base_precision as i32 - quote_precision as i32;
    let rounded = |k: i32| -> Option<u128> {
        let e = k + ten;
        let (mut num, mut den) = (
            w(p.0 as u128).mul(pow10(e.max(0) as u32)),
            pow10((-e).max(0) as u32),
        );
        if p.1 >= 0 {
            num = num.shl(p.1 as u32)
        } else {
            den = den.shl(-(p.1 as i32) as u32)
        }
        // Half up.
        num.shl(1).add(den).div_floor(den.shl(1)).to_u128()
    };
    // log10(value) is about (31 + x) * 0.30103 + ten; one step either way settles it.
    let mut k = DIGITS - 1 - (((31 + p.1 as i32) * 30_103).div_euclid(100_000) + ten);
    let mut digits = 0u128;
    for _ in 0..4 {
        match rounded(k) {
            Some(d) if d >= 10u128.pow(DIGITS as u32) => k -= 1,
            Some(d) if d < 10u128.pow(DIGITS as u32 - 1) => k += 1,
            Some(d) => {
                digits = d;
                break;
            }
            None => k -= 1,
        }
    }
    if digits == 0 {
        // (The rounding itself carried to ten digits: one place fewer is exact.)
        k -= 1;
        digits = rounded(k).unwrap_or(0);
    }
    if k <= 0 {
        return format!("{digits}{}", "0".repeat((-k) as usize));
    }
    let text = format!("{digits:0>width$}", width = k as usize + 1);
    let (whole, part) = text.split_at(text.len() - k as usize);
    format!("{whole}.{part}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// The depth chart's steps: the levels held, best first, with the running
/// total, in base atoms (a bid's quote at its price, rounded down).
pub fn depth(open: &Open) -> Vec<Depth> {
    let mut out = Vec::new();
    for side in [BID, ASK] {
        let mut total = 0u64;
        for (rank, gen) in open.sides[side as usize].best_first(side) {
            let price = Price::from_rank(*rank);
            let base = if side == BID {
                math::max_base(gen.r, price)
            } else {
                gen.r
            };
            total = total.saturating_add(base);
            out.push(Depth {
                side: if side == BID { BUY } else { SELL }.to_string(),
                price: live_price(price),
                base,
                total,
            });
        }
    }
    out
}

/// Points of the pool's curve around where it stands: the reserves after
/// the pool sold (first half) or bought (second half) a growing part of
/// its base, by the curve alone (no fee, no level).
pub fn curve(m: &MarketP, points: u32) -> Vec<CurvePoint> {
    let n = points.clamp(2, 200) as u64;
    let (x, y) = (m.x as u128, m.y as u128);
    if x == 0 || y == 0 {
        return Vec::new();
    }
    let k = x * y;
    // From half the base to twice the base.
    (0..=n)
        .map(|i| {
            let base = x / 2 + (x * 3 / 2) * (i as u128) / (n as u128);
            let base = base.max(1);
            CurvePoint {
                base: base.min(u64::MAX as u128) as u64,
                quote: (k.div_ceil(base)).min(u64::MAX as u128) as u64,
            }
        })
        .collect()
}
