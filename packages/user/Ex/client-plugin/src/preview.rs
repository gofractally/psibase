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
//!
//! STAGE 2: the parts that are open, the market's clock, parameters,
//! surcharge pots and debts are in the dry run as the picture has them,
//! and the person's margin account and what they owe ([`Me`]). A dry run
//! is made AT THE CHAIN'S TIME the picture is of ([`as_of`]): no clock of
//! the device. What the picture does not hold: the exit queue (events 12
//! and 14), and other people's loans (CONTRACT-NOTES 18).

use crate::picture::{MarketP, Open, Owed as OwedP, Side};
use ex_client_api::live::{
    CurvePoint, Depth, MarginMarket, MarginQuote, MarginSide, MoveQuote, OrderMost, Owes,
    OwesDetails, Pair, ParsedPrice, PoolEntry, Price as LivePrice, Profit, Quote,
    Ratio as LiveRatio, Refusal, BUY, SELL,
};
use ex_client_api::refusal as said;
use ex_model::cover::{forced_cover, ForcedCover};
use ex_model::ledger::{flags, terms, Row, Token};
use ex_model::margin::{self, Position};
use ex_model::math::{self, ASK, BID};
use ex_model::model::{Action, Answer, Event, Gen, Level, Market, OrderInput, Outcome};
use ex_model::params::bit;
use ex_model::wide::w;
use ex_model::wide::W;
use ex_model::{Address, Faults, Ledger, Model, Price, Ratio};

/// The person's own, for a dry run in one market.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Me {
    /// The exchange balance of (base, quote); none: ample (funds apart).
    pub spot: Option<(u64, u64)>,
    /// The margin account of the market: (base, quote), as the wallet says,
    /// less what a forced cover took of it and the account has yet to hand
    /// over (`picture::Behind`): what is the person's.
    pub margin: (u64, u64),
    /// What is owed in the market, as it truly is now.
    pub owes: Option<OwedP>,
    /// The collateral a unit a forced cover in part wrote on the group the
    /// loan stands in; zero: none, the ladder's figure of its step stands.
    pub ratio: W,
    /// What of the account's row of the collateral the loan's group counts,
    /// where the exchange's read said it (`picture::Behind::keeps`); none:
    /// the figure a filing of the loan now would count ([`model`]).
    pub keeps: Option<u64>,
}

/// The chain's time a dry run is made at: the newest the picture heard of
/// in the market. (The market's clock made its step at that time: a dry
/// run makes none, and charges no interest the chain has not charged.)
pub fn as_of(open: &Open) -> u32 {
    open.chain_time.max(open.two.clock.map_or(0, |c| c.time))
}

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
/// open generation), stage 2's rows of the market, and the person's own
/// rows (`me`).
pub fn model(open: &Open, me: &Me) -> Model {
    let m = &open.market;
    let two = &open.two;
    // Stage 2 with the market's own row alone (its clock and parameters): a market
    // that has none is run as stage 1 runs it.
    let staged = two.clock.zip(two.params);
    let mut book = margin::Book::default();
    if staged.is_some() {
        for (token, debt) in &two.debts {
            book.debts.insert((m.id, *token), debt.clone());
        }
        // The no-chase rows: a trade back after a forced cover pays what the service charges.
        for (token, chase) in &two.chases {
            book.chases.insert((m.id, *token), *chase);
        }
        // What the person owes, in a group of its own, to date with every cover: who else stands in its
        // group is not pictured, and what the group's record says of them is in what the picture holds.
        if let Some((p, debt)) = me
            .owes
            .as_ref()
            .and_then(|p| Some((p, book.debts.get(&(m.id, p.token))?)))
        {
            // (The group's collateral a unit: what a cover in part wrote, else the ladder's.)
            let ratio = if me.ratio.is_zero() {
                margin::rung(p.step, Faults::NONE)
            } else {
                me.ratio
            };
            // THE ROUNDING ALLOWANCE a loan is filed with (`margin_end`): the units of
            // `roundingDebt` atoms of debt, which its collateral is counted for besides its own,
            // and `roundingAtoms` of its collateral that no test counts. As a filing now would
            // set them: the ones the loan was last filed with are in no event and no read.
            let cover = two.params.map(|params| params.cover).unwrap_or_default();
            let allow = cover.rounding_atoms as u64;
            let extra = if cover.rounding_debt == 0 || debt.sd == 0 {
                Some(0)
            } else {
                w(margin::fp(cover.rounding_debt as u64))
                    .mul(w(debt.shares))
                    .div_ceil(w(debt.sd))
                    .to_u128()
            };
            // WHAT OF THE ACCOUNT'S ROW THE GROUP COUNTS: the exchange's figure where its read
            // said one; else what that filing would count, and never more than the row holds.
            let row = if p.token == m.base {
                me.margin.1
            } else {
                me.margin.0
            };
            let held = margin::rung_raw(p.step, Faults::NONE)
                .and(extra)
                .and_then(|extra| p.units.checked_add(extra))
                .and_then(|units| margin::counted(units, ratio))
                .and_then(|counted| counted.checked_add(allow))
                .map(|counted| me.keeps.unwrap_or(counted).min(row));
            if let (Some(held), Some(extra)) = (held, extra) {
                let allow = allow.min(held);
                let step = margin::Step {
                    units: p.units,
                    locked: held,
                    held,
                    members: 1,
                    ratio: me.ratio,
                    extra,
                    allow,
                    ..margin::Step::made(0)
                };
                book.positions.insert(
                    (ME.to_string(), m.id),
                    Position {
                        token: p.token,
                        step: p.step,
                        units: p.units,
                        principal: p.principal,
                        cost: p.cost,
                        round: step.round,
                        kept: step.kept,
                        held,
                        seen: step.covers,
                        bought: step.bought,
                        charged: step.charged,
                        extra,
                        allow,
                    },
                );
                book.filed
                    .insert((m.id, p.token, p.step, step.round, step.covers, ME.into()));
                book.steps.insert((m.id, p.token, p.step), step);
            }
        }
    }
    // The pool's row: the reserve, the fee pot and the surcharge pot, less what is lent
    // (`Book::lent`: the model's own figure).
    let pool_row = |reserve: u64, fees: u64, pot: u64, token: u32| -> u64 {
        (reserve as i128 + fees as i128 + pot as i128 - book.lent(m.id, token))
            .clamp(0, u64::MAX as i128) as u64
    };
    let pool = (
        pool_row(m.x, m.fx, two.pot[0], m.base),
        pool_row(m.y, m.fy, two.pot[1], m.quote),
    );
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
    put(Address::pool(m.id), m.base, pool.0, terms::POOL);
    put(Address::pool(m.id), m.quote, pool.1, terms::POOL);
    let (base, quote) = me.spot.unwrap_or((AMPLE, AMPLE));
    put(Address::spot(ME), m.base, base, terms::SPOT);
    put(Address::spot(ME), m.quote, quote, terms::SPOT);
    for (token, amount) in [(m.base, me.margin.0), (m.quote, me.margin.1)] {
        if amount > 0 {
            put(Address::margin(ME, m.id), token, amount, terms::MARGIN);
        }
    }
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
            sx: two.pot[0],
            sy: two.pot[1],
            t: m.t,
            k: m.k,
            unclaimed: [0, 0],
            last: None,
            next_g,
            base_name: m.base_name.clone(),
            quote_name: m.quote_name.clone(),
        },
    );
    if let Some((c, params)) = staged {
        model.s2.open = two.open;
        model.s2.markets.insert(
            m.id,
            ex_model::stage2::Market2 {
                params,
                time: c.time,
                slow: c.slow,
                dev: ex_model::clock::Deviation {
                    variance: c.variance,
                    sample: c.sample,
                    sum: c.sum,
                },
                // (The exit queue is not pictured.)
                exit_due: [0, 0],
                queue: Default::default(),
            },
        );
        model.s2.margin = book;
    }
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
        _ => 255,
    }
}

pub fn mode_number(mode: &str) -> u8 {
    match mode {
        "SPOT" => 0,
        "MARGIN" => 1,
        _ => 255,
    }
}

/// The text the service refuses a price off the grid with.
const OFF_GRID: &str = "not on the grid at this distance from the average";
const INSUFFICIENT: &str = "insufficient funds";
/// The text the service refuses an order under the smallest of its kind with (a limit order under the
/// minimum at its price, a market order that would hand over less than the least).
const TOO_SMALL: &str = "order too small";
/// The text the service refuses an action that would do nothing with.
const NOTHING_DONE: &str = "nothing done";
/// The text the service refuses a market's short name with.
pub const BAD_NAME: &str = "bad name";

/// The kind of a refusal ([`ex_client_api::refusal`]) from the service's
/// own text (alone, or at the end of what the host says it with). None:
/// another refusal.
pub fn kind_of(text: &str) -> Option<&'static str> {
    use margin::text as t;
    [
        (t::NOT_OPEN, said::NOT_OPEN),
        (t::NOT_THIS_MARKET, said::NOT_THIS_MARKET),
        (INSUFFICIENT, said::INSUFFICIENT),
        (t::OWES_OTHER, said::OWES_OTHER),
        (t::BORROW_SMALL, said::BORROW_TOO_SMALL),
        (t::UNDER_OPENING, said::UNDER_OPENING),
        (t::IN_USE, said::COLLATERAL_IN_USE),
        (t::DEBT_LIMIT, said::DEBT_LIMIT),
        (t::STEP_FULL, said::RISK_GROUP_FULL),
        (t::PAST_LINE, said::UNDER_MAINTENANCE),
        (t::LENT_OUT, said::POOL_LENT_OUT),
        (OFF_GRID, said::OFF_GRID),
        (BAD_NAME, said::BAD_NAME),
    ]
    .into_iter()
    .find_map(|(words, kind)| text.ends_with(words).then_some(kind))
    .or_else(|| needs_more(text).map(|_| said::RISK_GROUPS_IN_USE))
}

/// THE FIGURE OF THE REFUSAL `needs more collateral: N` (the service's own
/// text, alone or at the end of what the host says it with): the atoms of
/// collateral more with which the loan joins the lowest group in use. None:
/// another refusal.
pub fn needs_more(text: &str) -> Option<u64> {
    let (_, figure) = text.rsplit_once(margin::text::NEEDS_MORE)?;
    figure.trim().parse().ok()
}

/// The refusals an action is given for being too large: a smaller one may pass.
fn too_much(text: &str) -> bool {
    matches!(
        kind_of(text),
        Some(
            said::UNDER_OPENING
                | said::COLLATERAL_IN_USE
                | said::DEBT_LIMIT
                | said::RISK_GROUP_FULL
                | said::UNDER_MAINTENANCE
                | said::POOL_LENT_OUT
        )
    )
}

fn refusal(kind: &str) -> Refusal {
    Refusal {
        kind: kind.to_string(),
        ..Refusal::default()
    }
}

/// The nearest prices below and above `g` at which an order may rest now:
/// each on the grid at its OWN distance from the average (the model's
/// `grid_bits` and `on_grid`). A price of the coarsest grid is at most 64
/// places away.
fn grid_neighbours(slow: i64, g: Price) -> (Option<Price>, Option<Price>) {
    let on = |index: u32| {
        let p = Price::at(index);
        (p.valid() && ex_model::clock::on_grid(p, ex_model::clock::grid_bits(p, slow))).then_some(p)
    };
    let at = g.index();
    (
        (1..=64u32).filter_map(|d| at.checked_sub(d)).find_map(on),
        (1..=64u32)
            .map(|d| at + d)
            .filter(|i| *i < math::PRICES)
            .find_map(on),
    )
}

/// The rate a year, in millionths, whose stored figure is `rate`: the
/// largest the model's own `per_year` does not put above it.
pub fn rate_ppm(rate: u128) -> u32 {
    math::largest(u32::MAX as u64, |ppm| margin::per_year(ppm as u32) <= rate) as u32
}

/// What `ME` owes in a model's market, by the model's own figures.
struct Owed {
    token: u32,
    amount: u64,
    collateral_token: u32,
    collateral: u64,
    interest_day: u64,
    holds: bool,
    level: u32,
    counted: u64,
}

/// `pool`: the pool the service's test is made against, (base, quote, product).
fn owed_in(model: &Model, id: u32, pool: (u64, u64, u128)) -> Option<Owed> {
    let p = model.s2.margin.positions.get(&(ME.to_string(), id))?;
    let d = model.s2.margin.debts.get(&(id, p.token))?;
    let m = model.markets.get(&id)?;
    let pp = model.s2.markets.get(&id)?.params.pos;
    let base_owed = p.token == m.base;
    let collateral_token = if base_owed { m.quote } else { m.base };
    // WHAT IS OWED: the position's part of the token's debt, the interest charged so far in it.
    let amount = margin::owed(p.units, d.sd, d.shares);
    let ratio = model.s2.margin.ratio(id, p.token, p.step, Faults::NONE);
    let pool = if base_owed {
        margin::Pool {
            xd: pool.0,
            xc: pool.1,
            k: pool.2,
        }
    } else {
        margin::Pool {
            xd: pool.1,
            xc: pool.0,
            k: pool.2,
        }
    };
    // THE SERVICE'S OPENING TEST, on the position as it is filed, with `figure` in the 1.25's place.
    let test = |figure: u32| {
        let pos = margin::PositionParams {
            open_margin_ppm: figure,
            ..pp
        };
        margin::opening_ok(d.shares, d.sd, ratio, pool, m.fee_ppm, &pos, Faults::NONE)
    };
    Some(Owed {
        token: p.token,
        amount,
        collateral_token,
        collateral: model
            .ledger
            .balance(&Address::margin(ME, id), collateral_token),
        interest_day: (margin::interest(margin::fp(amount), d.rate, 86_400, Faults::NONE)
            >> margin::FP) as u64,
        // THE 1.25: that test with the market's own figure.
        holds: test(pp.open_margin_ppm),
        // THE LEVEL: the largest figure with which that test still holds. The test is one comparison, the
        // collateral as the service counts it against what the loan needs TIMES THE FIGURE, so this is the
        // first over the second in millionths, rounded down; and `holds` is the level being at or over the
        // market's figure. Nothing is worked out here: the model's own test is asked (as `rate_ppm` asks
        // `per_year`), up to 34 times. The figure is a u32 in that test: a level over 4,294.967295 is said
        // as that.
        level: math::largest(u32::MAX as u64, |figure| test(figure as u32)) as u32,
        counted: margin::counted(p.units, ratio).unwrap_or(u64::MAX),
    })
}

/// THE FORCED-COVER PRICE of what `ME` owes in a model's market, at chain
/// time `time`: the model's ONE function (`cover::forced_cover`) on what
/// the model itself gathers of its rows for it (`Model::line_of`: the
/// group's collateral a unit, the token's whole debt row, the market's
/// kept product, fee and parameters, the slow average). Nothing is worked
/// out here. None: nothing is owed, or no price brings a cover.
fn cover_line(model: &Model, id: u32, time: u32) -> Option<ForcedCover> {
    let (_, of) = model.line_of(ME, id)?;
    forced_cover(&of, time, Faults::NONE)
}

fn held_in(model: &Model, m: &MarketP) -> Pair {
    let row = Address::margin(ME, m.id);
    Pair {
        base: model.ledger.balance(&row, m.base),
        quote: model.ledger.balance(&row, m.quote),
    }
}

/// NEAR WHERE A COVER IS FORCED: the margin level is in the lowest of this
/// many equal parts of the way from 1.00 times (the cover's own test is the
/// level's with 1.00 in the 1.25's place) up to the market's figure. The
/// mock-up's rule (the page's `lib/margin.ts`, `standing`: a third), on the
/// service's own two figures.
pub const NEAR_PART: u64 = 3;

/// Whether a margin `level` is near where a cover is forced, in a market
/// whose loans need `needed` (both in millionths). With 1.25: under 1.0833.
pub fn near(level: u32, needed: u32) -> bool {
    const ONE: u64 = 1_000_000;
    (level as u64) < ONE + (needed as u64).saturating_sub(ONE) / NEAR_PART
}

/// WHAT A LOAN HAS WON OR LOST at the pool's price (`Profit`'s own words).
/// `p`: the loan's record as it truly is now, the service's own (what was
/// borrowed and is not paid back, and what that was traded for: the part
/// of it that rests in an order counted at the order's price). `amount`:
/// what is owed, the interest in it. `pool`: (base, quote). `waits`: what
/// the person's waiting margin orders hold of the token owed, and what
/// that will fetch of the other token at each order's own price (as the
/// service counted it into the loan's cost when it lent to an order that
/// rests): so much of the loan has not traded, and has won or lost
/// nothing. Rounded against the person. None: nothing of the loan has
/// traded (the orders hold as much as was borrowed, or more: the loan is
/// taken to wait first), or there is no price.
pub fn profit(
    p: &OwedP,
    base_owed: bool,
    amount: u64,
    pool: (u64, u64),
    waits: (u64, u64),
) -> Option<Profit> {
    let (x, y) = (pool.0 as u128, pool.1 as u128);
    let (principal, cost) = (p.principal as u128, p.cost as u128);
    let (held, fetches) = (waits.0 as u128, waits.1 as u128);
    if x == 0 || y == 0 || held >= principal {
        return None;
    }
    // What traded of the loan, what that was traded for (of the other token), and what of the debt is that
    // part's: the interest so far with it.
    let traded = principal - held;
    let fetched = cost.saturating_sub(fetches);
    let owed = (amount as u128).saturating_sub(held);
    // In quote atoms: what the loan has, what ending it takes, and what the two are measured against.
    let (has, needs, of) = if base_owed {
        // Sold for `fetched`; buying back what is owed costs this at the price now, rounded up.
        (fetched, (owed * y + x - 1) / x, fetched)
    } else {
        // Bought `fetched` of the base, worth this at the price now; what is owed is quote.
        (fetched * y / x, owed, traded)
    };
    if of == 0 {
        return None;
    }
    let (won, loss) = if has >= needs {
        (has - needs, false)
    } else {
        (needs - has, true)
    };
    Some(Profit {
        amount: won.min(u64::MAX as u128) as u64,
        loss,
        ppm: (won.saturating_mul(1_000_000) / of).min(u32::MAX as u128) as u32,
        interest: (amount as u128).saturating_sub(principal) as u64,
    })
}

/// WHAT THE PERSON OWES in the open market now. None: nothing. It fails
/// where the picture has a loan and not the market's rows it is read by.
/// `waits`: what the person's waiting margin orders of the market hold and
/// what that will fetch at their prices (`picture::Mine::margin_waits`),
/// the bids' and the asks'.
pub fn owes(open: &Open, me: &Me, waits: [(u64, u64); 2]) -> Result<Option<Owes>, String> {
    let Some(p) = &me.owes else {
        return Ok(None);
    };
    let m = &open.market;
    let stands = model(open, me);
    let (Some(d), Some(o)) = (
        open.two.debts.get(&p.token),
        owed_in(&stands, m.id, (m.x, m.y, m.k)),
    ) else {
        return Err("the exchange's answer has no debt of the token owed".into());
    };
    let line = cover_line(&stands, m.id, as_of(open));
    let base_owed = p.token == m.base;
    let (quote, base) = if base_owed {
        (p.cost, p.principal)
    } else {
        (p.principal, p.cost)
    };
    let needed = open.two.params.map_or(0, |all| all.pos.open_margin_ppm);
    // (The orders that pay with the token owed: one who owes the base sells it, one who owes the quote bids.)
    let waits = waits[if base_owed { ASK } else { BID } as usize];
    Ok(Some(Owes {
        token: o.token,
        amount: o.amount,
        collateral_token: o.collateral_token,
        collateral: o.collateral,
        rate_ppm: rate_ppm(d.rate),
        interest_day: o.interest_day,
        at: line.map(|l| pair(l.at)),
        in_a_day: line.map(|l| pair(l.in_a_day)),
        due_at: line.and_then(|l| l.due_at),
        holds: o.holds,
        borrowed: p.principal,
        cost: p.cost,
        entry: (quote > 0 && base > 0).then_some(LiveRatio { quote, base }),
        as_of: d.time,
        details: OwesDetails {
            step: p.step,
            units: p.units.to_string(),
            counted: o.counted,
        },
        level: o.level,
        near: near(o.level, needed),
        profit: profit(p, base_owed, o.amount, (m.x, m.y), waits),
    }))
}

/// What of the person's loan would be paid back now if `brings` more atoms
/// of the token owed came into the margin account (an order's cancel or
/// claim): the model's own `payment`. None: nothing is owed.
pub fn repays(open: &Open, me: &Me, brings: u64) -> Option<u64> {
    let p = me.owes.as_ref()?;
    let d = open.two.debts.get(&p.token)?;
    let held = if p.token == open.market.base {
        me.margin.0
    } else {
        me.margin.1
    };
    Some(
        margin::payment(
            p.units,
            d.sd,
            d.shares,
            held.saturating_add(brings),
            Faults::NONE,
        )
        .map_or(0, |(_, _, pay)| pay),
    )
}

/// Margin in the open market, as borrowers see it.
pub fn margin_market(open: &Open) -> MarginMarket {
    let m = &open.market;
    let two = &open.two;
    let pos = two.clock.and(two.params).map(|p| p.pos);
    let side = |token: u32| {
        let (d, pos) = (two.debts.get(&token)?, pos?);
        Some(MarginSide {
            token,
            borrowed: margin::ceil_atoms(d.sd),
            rate_ppm: rate_ppm(d.rate),
            min_borrow: pos.min_borrow as u64,
        })
    };
    MarginMarket {
        market: m.id,
        open: pos.is_some() && two.open & bit::MARGIN == bit::MARGIN,
        open_margin_ppm: pos.map_or(0, |p| p.open_margin_ppm),
        base: side(m.base),
        quote: side(m.quote),
        as_of: as_of(open),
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

/// The service's action of an order of `amount`: with `at_least`, a market
/// order whose worst price is `limit`; else a limit order at `limit`.
fn order_action(
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    limit: Ratio,
    kind: &str,
    at_least: Option<u64>,
) -> Action {
    match at_least {
        Some(at_least) => Action::Take {
            market,
            mode,
            side,
            amount,
            worst_price: limit,
            at_least,
        },
        None => Action::PlaceLimit(OrderInput {
            market,
            mode,
            side,
            amount,
            limit,
            kind: kind_number(kind),
        }),
    }
}

/// What an order would do now. `at_least` none: a limit order
/// (`placeLimit`); some: a market order (`take`). `me`: the person's funds,
/// margin account and loan in the market if pictured: the refusal is then
/// the one the action would be given now, and a margin order's figures are
/// said.
#[allow(clippy::too_many_arguments)]
pub fn quote(
    open: &Open,
    side: &str,
    amount: u64,
    limit: (u64, u64),
    kind: &str,
    mode: &str,
    at_least: Option<u64>,
    me: Option<&Me>,
) -> Quote {
    let refused = |text: &str| Quote {
        refused: Some(text.to_string()),
        ..Quote::default()
    };
    let Some(side) = side_number(side) else {
        return refused("bad side");
    };
    let m = &open.market;
    let (bp, id) = (m.bp, m.id);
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
    let asked = amount;
    let action = |mode: u8, amount: u64| {
        // (A smaller amount tried: all or nothing stays all or nothing of it.)
        let at_least = at_least.map(|least| {
            if amount != asked {
                least.min(amount)
            } else {
                least
            }
        });
        order_action(id, mode, side, amount, limit, kind, at_least)
    };
    let now = as_of(open);
    let run = |mode: u8, amount: u64, me: &Me| model(open, me).step(now, ME, &action(mode, amount));
    // (A buy pays with the quote token, a sell with the base.)
    let (pays, pot) = if side == math::BUY {
        (m.quote, open.two.pot[1])
    } else {
        (m.base, open.two.pot[0])
    };
    let mode = mode_number(mode);
    // Funds apart first: what the order would do.
    let trade = run(0, amount, &Me::default());
    if let Ok((after, done)) = &trade {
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
        match &done.result {
            Answer::Take(t) => {
                (out.base, out.quote, out.fee, out.returned) =
                    (t.base, t.quote, t.fee, amount - t.base);
            }
            Answer::Place(p) => {
                (out.base, out.quote, out.fee, out.returned, out.rests) =
                    (p.base, p.quote, p.fee, p.returned, p.rested);
                out.rests_at = p.rests_at.map(live_price);
                if let Some(g) = p.rests_at {
                    out.minimum = math::min_base(g, bp).min(u64::MAX as u128) as u64;
                }
            }
            _ => {}
        }
        // What the order takes from the row it pays from: the trade, the fee, the
        // surcharge and what rests, as the model's own transfers left that row.
        out.at_most = AMPLE.saturating_sub(after.ledger.balance(&Address::spot(ME), pays));
        // The surcharge: what the action added to the market's pot of the token handed over.
        let after_pot =
            after
                .markets
                .get(&id)
                .map_or(pot, |k| if side == math::BUY { k.sy } else { k.sx });
        out.surcharge = after_pot.saturating_sub(pot);
    }
    let off_grid = |r: &mut Refusal| {
        if let (Some(g), Some(c)) = (back, open.two.clock) {
            let (below, above) = grid_neighbours(c.slow, g);
            (r.below, r.above) = (below.map(live_price), above.map(live_price));
        }
    };
    if mode == 0 {
        // A spot order: the refusal funds apart; then the one the person's funds give.
        let text = match (trade, me) {
            (Err(text), _) => Some(text),
            (Ok(_), Some(me)) => run(0, amount, me).err(),
            (Ok(_), None) => None,
        };
        if let Some(text) = text {
            out.refusal = kind_of(&text).map(|kind| {
                let mut r = refusal(kind);
                if kind == said::OFF_GRID {
                    off_grid(&mut r);
                }
                r
            });
            out.refused = Some(text);
        }
        return out;
    }
    // A MARGIN order: the action itself, run as the person. (Nobody's margin account
    // pictured: with ample funds in it, which leaves the refusals that are nobody's own.)
    let nobody = Me {
        margin: (AMPLE, AMPLE),
        ..Me::default()
    };
    let person = me.unwrap_or(&nobody);
    match run(mode, amount, person) {
        Ok((after, done)) => {
            if me.is_some() {
                let lent = done.more.lent.unwrap_or_default();
                let owed = owed_in(&after, id, (m.x, m.y, m.k));
                let line = cover_line(&after, id, now);
                out.margin = Some(MarginQuote {
                    uses: out.at_most.saturating_sub(lent.borrowed),
                    // THE LOAN IS MADE AT THE POSTING, for what trades and for what rests.
                    borrows: lent.borrowed,
                    borrows_now: lent.borrowed > 0 && out.rests > 0,
                    repays: lent.repaid,
                    held_after: held_in(&after, m),
                    owes_token: owed.as_ref().map(|o| o.token),
                    owes_after: owed.as_ref().map_or(0, |o| o.amount),
                    collateral_after: owed.as_ref().map_or(0, |o| o.collateral),
                    interest_day_after: owed.as_ref().map_or(0, |o| o.interest_day),
                    holds_after: owed.as_ref().is_none_or(|o| o.holds),
                    at_after: line.map(|l| pair(l.at)),
                    in_a_day_after: line.map(|l| pair(l.in_a_day)),
                    level_after: owed.as_ref().map(|o| o.level),
                });
            }
        }
        Err(text) => {
            let mut r = kind_of(&text).map(refusal);
            if let (Some(r), Some(me)) = (&mut r, me) {
                let other = if pays == m.base { m.quote } else { m.base };
                match r.kind.as_str() {
                    said::OWES_OTHER => r.token = me.owes.as_ref().map(|p| p.token),
                    said::BORROW_TOO_SMALL => {
                        r.token = Some(pays);
                        r.least = open.two.params.map(|p| p.pos.min_borrow as u64);
                    }
                    // NO GROUP IS FREE FOR THIS LOAN AND IT REACHES NONE IN USE: the service's
                    // refusal says how much collateral more joins the lowest of them. The
                    // groups in use are other people's loans, which nobody is told and the
                    // picture does not hold: the dry run finds none to join, and its figure
                    // is then no figure (`more` none). The service's own, after a press, is
                    // in its text (`needs_more`).
                    said::RISK_GROUPS_IN_USE => {
                        r.token = Some(other);
                        r.more = needs_more(&text).filter(|more| *more < AMPLE);
                    }
                    _ if too_much(&text) => {
                        // The largest amount that is not refused for being too large; said
                        // if the order of that amount is accepted.
                        let most = math::largest(amount, |a| {
                            a == 0 || !run(mode, a, me).is_err_and(|why| too_much(&why))
                        });
                        match (most > 0).then(|| run(mode, most, me)) {
                            Some(Ok((_, done))) => {
                                r.most = Some(most);
                                r.most_borrow = Some(done.more.lent.unwrap_or_default().borrowed);
                            }
                            // NONE PASSES, and the order of that amount is refused for
                            // something else than its size (its loan under the least loan):
                            // nothing more is said.
                            Some(Err(why)) if !why.ends_with(TOO_SMALL) => {}
                            // NONE PASSES, FOR THE SMALLEST ORDER IS TOO LARGE. The service
                            // tests an order's size before anything that says too much, so
                            // every amount under the smallest order of this kind at this price
                            // (a limit order's minimum; a market order's least, measured on
                            // what it hands over and so, of a buy, in the quote token) counts
                            // above as not too large. The largest of them is refused as too
                            // small an order, or there is none: one atom more is refused as
                            // too large, so the size test let it through, and IT is the
                            // smallest order, in the amount's own unit.
                            _ => r.least_order = Some(most + 1),
                        }
                        if r.kind == said::UNDER_OPENING {
                            // The least collateral more that makes this same order pass.
                            r.token = Some(other);
                            let with = |extra: u64| {
                                let mut richer = me.clone();
                                let row = if other == m.base {
                                    &mut richer.margin.0
                                } else {
                                    &mut richer.margin.1
                                };
                                *row = row.saturating_add(extra);
                                run(mode, amount, &richer)
                            };
                            let short = math::largest(AMPLE, |extra| {
                                with(extra)
                                    .is_err_and(|why| kind_of(&why) == Some(said::UNDER_OPENING))
                            });
                            if short < AMPLE && with(short + 1).is_ok() {
                                r.more = Some(short + 1);
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(r) = &mut r {
                if r.kind == said::OFF_GRID {
                    off_grid(r);
                }
            }
            out.refusal = r;
            out.refused = Some(text);
        }
    }
    out
}

/// THE MOST A MARGIN ORDER OF THIS SIDE CAN BE NOW at this price, in base
/// atoms, said before anything is typed: the largest amount whose order
/// the service takes as the person's account stands. `taking`: a market
/// order, `limit` its worst price; else a limit order at `limit`. 0: none
/// is taken, and `refused` then says why in the service's own text: what
/// the smallest order that is not too small a thing is refused with.
///
/// The order is run on the pictured market, an amount at a time, as
/// [`quote`] runs the one that is typed. An order can be refused for being
/// TOO SMALL A THING (under the smallest order; with a loan under the
/// least loan), which a larger one may not be, and for everything else
/// (its collateral, the pool's funds, a loan of the other token than the
/// one owed, a figure that does not fit), which no larger one escapes: the
/// largest amount that is refused for nothing of the second sort is found
/// by halving. Where the order of that amount would need a loan under the
/// least loan, no order on a loan passes, and the most is the largest
/// that needs none. What is answered is an amount whose order is TAKEN in
/// the run, or 0.
///
/// A MARKET ORDER is lent what its trade lacks, not what was asked, and
/// gives back what the market does not take up to its worst price: its
/// most is what the order of that amount would trade.
pub fn order_most(open: &Open, side: &str, limit: (u64, u64), taking: bool, me: &Me) -> OrderMost {
    let none = |why: String| OrderMost {
        most: 0,
        refused: Some(why),
    };
    let Some(side) = side_number(side) else {
        return none("bad side".into());
    };
    let limit = Ratio {
        quote: limit.0,
        base: limit.1,
    };
    let (id, now) = (open.market.id, as_of(open));
    let run = |amount: u64| {
        let order = order_action(id, 1, side, amount, limit, "STANDARD", taking.then_some(0));
        model(open, me).step(now, ME, &order)
    };
    let small_order = |why: &String| why.ends_with(TOO_SMALL);
    let small_loan = |why: &String| why.ends_with(margin::text::BORROW_SMALL);
    let first = math::largest(AMPLE, |a| {
        a == 0 || !run(a).is_err_and(|why| !small_order(&why) && !small_loan(&why))
    });
    let top = if run(first).is_err_and(|why| small_loan(&why)) {
        math::largest(first, |a| {
            a == 0 || !run(a).is_err_and(|why| !small_order(&why))
        })
    } else {
        first
    };
    let most = match run(top) {
        Ok((_, done)) => match done.result {
            Answer::Take(t) => t.base,
            _ => top,
        },
        Err(_) => 0,
    };
    if most > 0 {
        return OrderMost {
            most,
            refused: None,
        };
    }
    // WHY NONE: the first amount that is refused for more than being too small a thing is one atom over the
    // largest that is not, and what it is refused with is why no order can be had. (No such amount: every
    // order is too small a thing, or the market gives nothing for it.)
    let why = run(first.saturating_add(1))
        .err()
        .or_else(|| run(top.max(1)).err());
    none(why.unwrap_or_else(|| NOTHING_DONE.into()))
}

/// What moving `amount` of `token` between two of the person's places
/// would do now, one of them the margin account of the market: `from` and
/// `to`, each WALLET (the person's own balance), SPOT (the exchange
/// balance) or MARGIN (the margin account of the market). The action
/// itself, run on what is pictured.
/// FROM THE WALLET the amount is taken to arrive (funds apart): what the
/// wallet holds is the wallet's to say, at its own question, and `most` is
/// then not known. Any other pair of places: refused, `bad target`.
pub fn margin_move(
    open: &Open,
    token: u32,
    amount: u64,
    from: &str,
    to: &str,
    me: &Me,
) -> MoveQuote {
    let m = &open.market;
    let id = m.id;
    let action = |amount: u64| match (from, to) {
        ("WALLET" | "SPOT", "MARGIN") => Some(Action::ToMargin {
            market: id,
            token,
            amount,
        }),
        // (To the wallet: the exchange's part of it is the same move; the rest is the person's own
        // transfer out of the exchange balance, which the wallet makes.)
        ("MARGIN", "SPOT" | "WALLET") => Some(Action::ToSpot {
            market: id,
            token,
            amount,
        }),
        _ => None,
    };
    // (From the wallet: the exchange balance of the dry run is ample.)
    let arrives = Me {
        spot: None,
        ..me.clone()
    };
    let me = if from == "WALLET" { &arrives } else { me };
    let now = as_of(open);
    let run = |amount: u64| match action(amount) {
        Some(action) => model(open, me).step(now, ME, &action),
        None => Err("bad target".to_string()),
    };
    let stands = model(open, me);
    let figures = |model: &Model, out: &mut MoveQuote| {
        let owed = owed_in(model, id, (m.x, m.y, m.k));
        out.held_after = held_in(model, m);
        out.owes_after = owed.as_ref().map_or(0, |o| o.amount);
        out.holds_after = owed.as_ref().is_none_or(|o| o.holds);
        out.level_after = owed.as_ref().map(|o| o.level);
    };
    let mut out = MoveQuote::default();
    // The most this move can move now: of what the account it leaves holds, the largest
    // amount the action is not refused.
    let has = match (from, token == m.base, token == m.quote) {
        ("SPOT", true, _) => me.spot.map(|s| s.0),
        ("SPOT", _, true) => me.spot.map(|s| s.1),
        ("MARGIN", true, _) => Some(me.margin.0),
        ("MARGIN", _, true) => Some(me.margin.1),
        _ => None,
    };
    out.most = has.map(|has| math::largest(has, |a| a == 0 || run(a).is_ok()));
    match run(amount) {
        Ok((after, done)) => {
            out.repays = repaid(&done);
            figures(&after, &mut out);
        }
        Err(text) => {
            figures(&stands, &mut out);
            out.refusal = kind_of(&text).map(|kind| Refusal {
                token: Some(token),
                most: out.most,
                ..refusal(kind)
            });
            out.refused = Some(text);
        }
    }
    out
}

/// What an action paid back of a loan: its own `repay` transfers.
fn repaid(done: &Outcome) -> u64 {
    done.transfers
        .iter()
        .filter(|t| t.data.w == margin::transfer::REPAY.0)
        .map(|t| t.amount)
        .sum()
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
    let ample = Me {
        spot: Some((base.max(1), quote.max(1))),
        ..Me::default()
    };
    let now = as_of(open);
    let (after, done) = match model(open, &ample).step(now, ME, &action) {
        Ok(done) => done,
        Err(text) => return refused(text),
    };
    // (An accepted entry's answer is an entry: the model answers `EnterPool` with nothing else.)
    let Answer::Enter(e) = done.result else {
        unreachable!("a pool entry's answer");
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
        after.step(now, ME, &again).is_err()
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
