//! The service `ex`, its query service (`ex+1`) and its index (`ex+2`) for
//! tests on the host: the rules are the MODEL's (`ex-model`), the queries
//! are answered in the shapes of `service.schema`, the events are packed as
//! a subscriber is sent them (`actions.md` section 5), and the index is
//! read one block late (`live.md` 2).

use crate::gql::{self, Arg, Field};
use crate::tokens::MockTokens;
use event_wire::Audience;
use ex_model::cover::CoverEvent;
use ex_model::fault::Faults;
use ex_model::margin::{placed_kind, MarginEvent};
use ex_model::math::{min_base, Px, ASK, BID};
use ex_model::params::{bit, MarginParams};
use ex_model::stage2::{event_place, Event2};
use ex_model::tape::Row;
use ex_model::{Action, Address, Event, Ledger, Model, Outcome, Price};
use psibase::AccountNumber;
use psio::PsszPack;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

pub const SERVICE: &str = "ex";
/// The rows of a market's tape the index keeps (trades and forced covers):
/// its ring, one row of at most 8,192 bytes (`ex_index::tape::TAPE`;
/// actions.md list (16)); the model's own figure.
pub const TAPE_KEPT: usize = ex_model::tape::TAPE;
/// Candles and pool points kept per interval.
pub const SERIES_KEPT: usize = 1440;
/// The lines of one account the index keeps (`ex_index::person::LINES`).
pub const LINES_KEPT: usize = 148;
/// `ex::index::LINE_TOOK`, `LINE_PAID`, `LINE_ENTERED`, `LINE_EXITED`.
pub const LINE_TOOK: u8 = 1;
pub const LINE_PAID: u8 = 2;
pub const LINE_ENTERED: u8 = 3;
pub const LINE_EXITED: u8 = 4;
/// MARGIN, PART 2 (assumed of the index: the service's builder has the list in the plugin's notes, section
/// 18). A margin order that borrowed at its posting and did not trade; funds moved into or out of a margin
/// row.
pub const LINE_BORROWED: u8 = 5;
pub const LINE_MOVED: u8 = 6;
/// MARGIN, PART 3 (assumed of the index): a forced cover touched the person's loan. One line for each
/// event 15, of ITS account (the covered one, whoever sent the action).
pub const LINE_COVERED: u8 = 7;
/// Where a move's funds went (`LineRow::to`).
pub const TO_MARGIN: u8 = 1;
pub const TO_SPOT: u8 = 2;
pub const TO_WALLET: u8 = 3;
pub const INTERVALS: [(&str, u32); 6] = [
    ("M1", 60),
    ("M5", 300),
    ("M15", 900),
    ("H1", 3600),
    ("H4", 14_400),
    ("D1", 86_400),
];
const DAY: u32 = 86_400;

// The UI events' records, fields in the order of actions.md section 5.
#[derive(PsszPack)]
struct MarketCreated {
    market: u32,
    base: u32,
    quote: u32,
    fee_ppm: u32,
    share_token: u32,
    base_precision: u8,
    side_pool_of: u32,
    quote_precision: u8,
    /// The two short names as the service declares them where they are packed: optional, bounded to 8
    /// bytes. NO NAME IS NONE, as the service says it (it keeps none for no name and for the empty text
    /// alike: [`short`]), never an empty text.
    base_name: Option<psio::pssz::BoundedString<8>>,
    quote_name: Option<psio::pssz::BoundedString<8>>,
}

/// A market's short name as event 0 carries it: none where the market was given none. (The packing
/// leaves out a last field that is none, so the event of a market without names ends at
/// `quote_precision`, as the event of before the names did.)
fn short(name: &str) -> Option<psio::pssz::BoundedString<8>> {
    (!name.is_empty()).then(|| psio::pssz::BoundedString(name.to_string()))
}
#[derive(PsszPack)]
struct PoolChanged {
    market: u32,
    x: u64,
    y: u64,
    t: u64,
    fx: u64,
    fy: u64,
    /// The block's time (contract list 11).
    time: u32,
}
#[derive(PsszPack)]
struct LevelChanged {
    market: u32,
    side: u8,
    m: u16,
    x: i8,
    generation: u32,
    r: u64,
    s: u128,
    acc: u128,
    open: bool,
    due: u64,
    n: u32,
}
#[derive(PsszPack)]
struct Traded {
    market: u32,
    side: u8,
    base: u64,
    quote: u64,
    fee: u64,
    pool_base: u64,
    levels: u32,
    px: PxW,
    time: u32,
    seq: u64,
}
/// List 14: a printed price, 5 bytes.
#[derive(PsszPack)]
struct PxW {
    m: u32,
    x: i8,
}
#[derive(PsszPack)]
struct OrderChanged {
    account: AccountNumber,
    order: u64,
    market: u32,
    side: u8,
    m: u16,
    x: i8,
    generation: u32,
    s: u128,
    acc0: u128,
    kind: u8,
    open: bool,
}
#[derive(PsszPack)]
struct ConfigChanged {
    max_levels: u32,
    min_take: u64,
}

// STAGE 2'S RECORDS, fields in the order the model declares them (its notes: C for 8, G for 9, "Events" of
// margin part 2 for 10 and 11, `MarginParams` for 16). The service sends none of them on this tree: the
// packing here is the mock's reading of the declared shapes, listed for the service's builder.
#[derive(PsszPack)]
struct ClockChanged {
    market: u32,
    slow: i64,
    time: u32,
    variance: u128,
    sample: i64,
    sum: i128,
}
#[derive(PsszPack)]
struct SurchargeChanged {
    market: u32,
    base: u64,
    quote: u64,
}
#[derive(PsszPack)]
struct PositionChanged {
    account: AccountNumber,
    market: u32,
    /// The margin rows after the action: base, quote.
    held: [u64; 2],
    token: u32,
    units: u128,
    step: i32,
    principal: u64,
    cost: u64,
    /// Part 3: the collateral a unit a cover in part wrote on the group the position stands in (256 bits,
    /// packed as the service packs its 256-bit figures); 0: the ladder's own figure of `step`.
    ratio: psio::pssz::Uint256,
}
#[derive(PsszPack)]
struct DebtChanged {
    market: u32,
    token: u32,
    sd: u128,
    shares: u128,
    rate: u128,
    rate_time: u32,
    time: u32,
    earned: u128,
    residual: u128,
    steps: u32,
}
/// `MarginParams`: one record of 25 numbers, in the order of `MarginParams::fields`.
#[derive(PsszPack)]
struct ParamsW {
    speed_ppm: u32,
    slow_window: u32,
    exit_rate_ppm: u32,
    exit_day: u32,
    exit_gap_cap: u32,
    exit_generations_max: u32,
    surcharge_cap_ppm: u32,
    deviation_floor_ppm: u32,
    open_margin_ppm: u32,
    maint_margin_ppm: u32,
    penalty_ppm: u32,
    debt_limit_ppm: u32,
    step_cap_ppm: u32,
    steps_max: u32,
    min_borrow: u32,
    rate_period: u32,
    rate_gain_ppm: u32,
    rate_max_step_ppm: u32,
    rate_target_ppm: u32,
    rate_floor_ppm: u32,
    rate_ceiling_ppm: u32,
    rate_initial_ppm: u32,
    rate_catchup_max: u32,
    cover_min: u32,
    chase_window: u32,
}
#[derive(PsszPack)]
struct ParamsChanged {
    market: u32,
    params: ParamsW,
}
#[derive(PsszPack)]
struct OpenChanged {
    open: u32,
    built: u32,
}
// MARGIN, PART 3 (`ex_model::cover::CoverEvent`, fields in its order).
/// 7, to everybody: the no chase row a cover wrote, whole.
#[derive(PsszPack)]
struct ChaseChanged {
    market: u32,
    token: u32,
    top: i64,
    low: i64,
    since: u32,
}
/// 13, to everybody: one purchase a cover made.
#[derive(PsszPack)]
struct CoverMade {
    market: u32,
    token: u32,
    cause: u8,
    time: u32,
    bought: u64,
    sold: u64,
    fee: u64,
    charge: u64,
    from_pool: u64,
    crossed: u64,
    part_ppm: u32,
    accounts: u32,
    /// Its number on the tape, in the sequence trades and covers share.
    seq: u64,
}
/// 15, to the account alone: what a cover took of its position.
#[derive(PsszPack)]
struct Covered {
    account: AccountNumber,
    market: u32,
    token: u32,
    sold: u64,
    repaid: u64,
    charge: u64,
}

/// A 256-bit figure of the model as it is packed (limb 0 the least).
fn wide(v: &ex_model::wide::W) -> psio::pssz::Uint256 {
    psio::pssz::Uint256 {
        limb: [v.0[0], v.0[1], v.0[2], v.0[3]],
    }
}

fn params_w(p: &MarginParams) -> ParamsW {
    ParamsW {
        speed_ppm: p.speed_ppm,
        slow_window: p.slow_window,
        exit_rate_ppm: p.exit_rate_ppm,
        exit_day: p.exit_day,
        exit_gap_cap: p.exit_gap_cap,
        exit_generations_max: p.exit_generations_max,
        surcharge_cap_ppm: p.surcharge_cap_ppm,
        deviation_floor_ppm: p.deviation_floor_ppm,
        open_margin_ppm: p.pos.open_margin_ppm,
        maint_margin_ppm: p.pos.maint_margin_ppm,
        penalty_ppm: p.pos.penalty_ppm,
        debt_limit_ppm: p.pos.debt_limit_ppm,
        step_cap_ppm: p.pos.step_cap_ppm,
        steps_max: p.pos.steps_max,
        min_borrow: p.pos.min_borrow,
        rate_period: p.pos.rate_period,
        rate_gain_ppm: p.pos.rate_gain_ppm,
        rate_max_step_ppm: p.pos.rate_max_step_ppm,
        rate_target_ppm: p.pos.rate_target_ppm,
        rate_floor_ppm: p.pos.rate_floor_ppm,
        rate_ceiling_ppm: p.pos.rate_ceiling_ppm,
        rate_initial_ppm: p.pos.rate_initial_ppm,
        rate_catchup_max: p.pos.rate_catchup_max,
        cover_min: p.cover.cover_min,
        chase_window: p.cover.chase_window,
    }
}

/// WHAT A BLOCK SENDS: stage 1's events (0 to 6) and stage 2's, the events of each action in the FIXED
/// order of one action (`ex_model::stage2::event_place`: 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 3, 15, 10, 14, 5, 6,
/// 17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    One(Event),
    Two(Event2),
}

/// A stage 2 event's number, who is sent it (none: everybody), and its data. NONE: an event of the exit
/// queue (12 `queueChanged`, 14 `exitChanged`): their 256-bit figures have no packed shape declared yet,
/// and the mock sends neither.
fn record2(e: &Event2) -> Option<(u8, Option<String>, Vec<u8>)> {
    Some(match e {
        Event2::ClockChanged {
            market,
            slow,
            time,
            variance,
            sample,
            sum,
        } => (
            8,
            None,
            psio::to_pssz(&ClockChanged {
                market: *market,
                slow: *slow,
                time: *time,
                variance: *variance,
                sample: *sample,
                sum: *sum,
            }),
        ),
        Event2::SurchargeChanged {
            market,
            base,
            quote,
        } => (
            9,
            None,
            psio::to_pssz(&SurchargeChanged {
                market: *market,
                base: *base,
                quote: *quote,
            }),
        ),
        Event2::Margin(MarginEvent::PositionChanged {
            account: of,
            market,
            held,
            token,
            units,
            step,
            principal,
            cost,
            ratio,
        }) => (
            10,
            Some(of.clone()),
            psio::to_pssz(&PositionChanged {
                account: account(of),
                market: *market,
                held: *held,
                token: *token,
                units: *units,
                step: *step,
                principal: *principal,
                cost: *cost,
                ratio: wide(ratio),
            }),
        ),
        Event2::Margin(MarginEvent::DebtChanged {
            market,
            token,
            sd,
            shares,
            rate,
            rate_time,
            time,
            earned,
            residual,
            steps,
        }) => (
            11,
            None,
            psio::to_pssz(&DebtChanged {
                market: *market,
                token: *token,
                sd: *sd,
                shares: *shares,
                rate: *rate,
                rate_time: *rate_time,
                time: *time,
                earned: *earned,
                residual: *residual,
                steps: *steps,
            }),
        ),
        Event2::ParamsChanged { market, params } => (
            16,
            None,
            psio::to_pssz(&ParamsChanged {
                market: *market,
                params: params_w(params),
            }),
        ),
        Event2::OpenChanged { open, built } => (
            17,
            None,
            psio::to_pssz(&OpenChanged {
                open: *open,
                built: *built,
            }),
        ),
        Event2::Cover(CoverEvent::ChaseChanged {
            market,
            token,
            top,
            low,
            since,
        }) => (
            7,
            None,
            psio::to_pssz(&ChaseChanged {
                market: *market,
                token: *token,
                top: *top,
                low: *low,
                since: *since,
            }),
        ),
        Event2::Cover(CoverEvent::CoverMade {
            market,
            token,
            cause,
            time,
            bought,
            sold,
            fee,
            charge,
            from_pool,
            crossed,
            part_ppm,
            accounts,
            seq,
        }) => (
            13,
            None,
            psio::to_pssz(&CoverMade {
                market: *market,
                token: *token,
                cause: *cause,
                time: *time,
                bought: *bought,
                sold: *sold,
                fee: *fee,
                charge: *charge,
                from_pool: *from_pool,
                crossed: *crossed,
                part_ppm: *part_ppm,
                accounts: *accounts,
                seq: *seq,
            }),
        ),
        Event2::Cover(CoverEvent::Covered {
            account: of,
            market,
            token,
            sold,
            repaid,
            charge,
        }) => (
            15,
            Some(of.clone()),
            psio::to_pssz(&Covered {
                account: account(of),
                market: *market,
                token: *token,
                sold: *sold,
                repaid: *repaid,
                charge: *charge,
            }),
        ),
        Event2::QueueChanged { .. } | Event2::ExitChanged { .. } => return None,
    })
}

/// Number, audience and data of anything a block sends; none: not sent by the mock (`record2`).
fn record_of(s: &Sent) -> Option<(u8, Option<String>, Vec<u8>)> {
    match s {
        Sent::One(e) => Some(record(e)),
        Sent::Two(e) => record2(e),
    }
}

/// The events of one action in the fixed order: those of one number keep the order they were made in.
pub fn in_order(out: &Outcome) -> Vec<Sent> {
    let mut all: Vec<(usize, Sent)> = out
        .events
        .iter()
        .map(|e| (event_place(record(e).0), Sent::One(e.clone())))
        .collect();
    all.extend(
        out.more
            .events
            .iter()
            .map(|e| (e.place(), Sent::Two(e.clone()))),
    );
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, s)| s).collect()
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap_or_else(|_| panic!("{name} is no account name"))
}

/// An event's number, who is sent it (none: everybody), and its data.
fn record(e: &Event) -> (u8, Option<String>, Vec<u8>) {
    match e {
        Event::MarketCreated {
            market,
            base,
            quote,
            fee_ppm,
            share_token,
            base_precision,
            side_pool_of,
            quote_precision,
            base_name,
            quote_name,
        } => (
            0,
            None,
            psio::to_pssz(&MarketCreated {
                market: *market,
                base: *base,
                quote: *quote,
                fee_ppm: *fee_ppm,
                share_token: *share_token,
                base_precision: *base_precision,
                side_pool_of: *side_pool_of,
                quote_precision: *quote_precision,
                base_name: short(base_name),
                quote_name: short(quote_name),
            }),
        ),
        Event::PoolChanged {
            market,
            x,
            y,
            t,
            fx,
            fy,
            time,
        } => (
            1,
            None,
            psio::to_pssz(&PoolChanged {
                market: *market,
                x: *x,
                y: *y,
                t: *t,
                fx: *fx,
                fy: *fy,
                time: *time,
            }),
        ),
        Event::LevelChanged {
            market,
            side,
            m,
            x,
            generation,
            r,
            s,
            acc,
            open,
            due,
            n,
        } => (
            2,
            None,
            psio::to_pssz(&LevelChanged {
                market: *market,
                side: *side,
                m: *m,
                x: *x,
                generation: *generation,
                r: *r,
                s: *s,
                acc: *acc,
                open: *open,
                due: *due,
                n: *n,
            }),
        ),
        Event::Traded {
            market,
            side,
            base,
            quote,
            fee,
            pool_base,
            levels,
            px,
            time,
            seq,
        } => (
            3,
            None,
            psio::to_pssz(&Traded {
                market: *market,
                side: *side,
                base: *base,
                quote: *quote,
                fee: *fee,
                pool_base: *pool_base,
                levels: *levels,
                px: PxW { m: px.m, x: px.x },
                time: *time,
                seq: *seq,
            }),
        ),
        Event::OrderChanged {
            account: of,
            order,
            market,
            side,
            m,
            x,
            generation,
            s,
            acc0,
            kind,
            open,
        } => (
            4,
            Some(of.clone()),
            psio::to_pssz(&OrderChanged {
                account: account(of),
                order: *order,
                market: *market,
                side: *side,
                m: *m,
                x: *x,
                generation: *generation,
                s: *s,
                acc0: *acc0,
                kind: *kind,
                open: *open,
            }),
        ),
        // (Number 5 was `balanceChanged`: it is gone and is not used again.)
        Event::ConfigChanged {
            max_levels,
            min_take,
        } => (
            6,
            None,
            psio::to_pssz(&ConfigChanged {
                max_levels: *max_levels,
                min_take: *min_take,
            }),
        ),
    }
}

/// The kind bits the node writes into the top byte of a UI event's type
/// (`psinode-native`, `ui_events`: `UI = 1 << 56`).
const KIND_UI: u8 = 1;

fn audience(of: &Option<String>) -> Audience {
    match of {
        None => Audience::Public,
        Some(name) => Audience::of(&[account(name).value]),
    }
}

/// The whole packed event (audience and body) as the node holds it once
/// its block is the head: packed as the service packs it, with the emitting
/// service and the kind bits written into the body as the node writes
/// them. What a tester's `take_events` gives for the real service, to be
/// compared byte for byte.
pub fn packed(e: &Event) -> Vec<u8> {
    packed_record(record(e))
}

fn packed_record((index, of, data): (u8, Option<String>, Vec<u8>)) -> Vec<u8> {
    let mut packed = event_wire::pack(&audience(&of), index, &data);
    // (The body is the packing's tail: u16 18, u64 service, u64 type, ...)
    let at = packed.len() - event_wire::unpack(&packed).expect("a packed event").1.len();
    packed[at + 2..at + 10].copy_from_slice(&account(SERVICE).value.to_le_bytes());
    packed[at + 17] = KIND_UI;
    packed
}

/// The body a subscriber is sent for `e` if `reader` may read it.
pub fn body(e: &Event, reader: Option<&str>) -> Option<Vec<u8>> {
    body_of(&Sent::One(e.clone()), reader)
}

/// The same of anything a block sends; none too where the mock does not send it (`record2`).
pub fn body_of(s: &Sent, reader: Option<&str>) -> Option<Vec<u8>> {
    let record = record_of(s)?;
    if !audience(&record.1).includes(reader.map(|r| account(r).value)) {
        return None;
    }
    let packed = packed_record(record);
    let (_, body) = event_wire::unpack(&packed).expect("a packed event");
    Some(body.to_vec())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandleRow {
    pub start: u32,
    pub open: Px,
    pub high: Px,
    pub low: Px,
    pub close: Px,
    pub base: u64,
    pub quote: u64,
    pub trades: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointRow {
    pub start: u32,
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
}

/// What `ex+2` keeps of one market.
#[derive(Debug, Clone, Default)]
pub struct MarketIndex {
    /// THE TAPE: the ring, oldest first, at most [`TAPE_KEPT`]: the model's
    /// row (`ex_model::tape::Row`) of each trade (event 3) and of each
    /// forced cover that has one (event 13), in the order of their numbers.
    pub tape: VecDeque<Row>,
    pub candles: BTreeMap<u32, BTreeMap<u32, CandleRow>>,
    pub points: BTreeMap<u32, BTreeMap<u32, PointRow>>,
    /// The price the newest trade reached (list 13).
    pub last: Option<Px>,
}

impl MarketIndex {
    /// A trade (event 3), and the fee it took (the fee is in the open points' sums and in no record of
    /// the ring): the last price, the candles and the points' fees. (Its row of the ring is written with the
    /// block's rows, a forced cover's among them: `index_through`. A COVER FEEDS NOTHING HERE.)
    fn trade(&mut self, t: &Row, fee: u64) {
        self.last = Some(t.px);
        let p = t.px;
        for (_, interval) in INTERVALS {
            let start = t.time - t.time % interval;
            let series = self.candles.entry(interval).or_default();
            let c = series.entry(start).or_insert(CandleRow {
                start,
                open: p,
                high: p,
                low: p,
                close: p,
                base: 0,
                quote: 0,
                trades: 0,
            });
            c.high = c.high.max(p);
            c.low = c.low.min(p);
            c.close = p;
            c.base += t.base;
            c.quote += t.quote;
            c.trades += 1;
            while series.len() > SERIES_KEPT {
                series.pop_first();
            }
            // The fees of an interval in which the pool did not change are in no point.
            if let Some(point) = self
                .points
                .get_mut(&interval)
                .and_then(|s| s.get_mut(&start))
            {
                match t.side {
                    BID => point.fee_quote += fee,
                    _ => point.fee_base += fee,
                }
            }
        }
    }

    fn pool(&mut self, time: u32, x: u64, y: u64, t: u64, fx: u64, fy: u64) {
        for (_, interval) in INTERVALS {
            let start = time - time % interval;
            let series = self.points.entry(interval).or_default();
            let point = series.entry(start).or_insert(PointRow {
                start,
                ..PointRow::default()
            });
            (point.base, point.quote, point.shares) = (x + fx, y + fy, t);
            while series.len() > SERIES_KEPT {
                series.pop_first();
            }
        }
    }
}

/// A line's kind as `ex+1` answers it (`LineKind`).
fn kind_word(kind: u8) -> &'static str {
    match kind {
        LINE_TOOK => "TOOK",
        LINE_ENTERED => "ENTERED",
        LINE_EXITED => "EXITED",
        LINE_BORROWED => "BORROWED",
        LINE_MOVED => "MOVED",
        LINE_COVERED => "COVERED",
        _ => "PAID",
    }
}

/// A line of a person's own history as `ex+2` keeps it
/// (`ex_index::person::Line`): they traded as the taker (`LINE_TOOK`: the
/// trade's own figures; `order`: the order the placing left resting, 0:
/// none), or proceeds of their orders were paid to them (`LINE_PAID`:
/// `base`, `quote` paid; `order`: the one order, 0: a `cancelAll`'s sums),
/// or they entered or left a pool (`LINE_ENTERED`, `LINE_EXITED`: `base`,
/// `quote` paid into it for the shares, or out of it for them; nothing
/// else).
///
/// MARGIN, PART 2 (assumed of the index). A line of a margin action says the mode (`mode` 1) and what the
/// action BORROWED (atoms of the token it handed over: a sale's base, a purchase's quote) and PAID BACK
/// (`repaid`, atoms of the token owed; `interest`: the part of it that was interest, which is `repaid` less
/// what the position's `principal` fell by). `LINE_BORROWED`: a margin order that borrowed at its posting
/// and did not trade (`side`, `order`, `borrowed`). `LINE_MOVED`: funds moved into or out of a margin row
/// (`base` or `quote`: the atoms, of that token; `to`: where). A claim or a cancel of a margin order is a
/// `LINE_PAID` whose proceeds went to the margin row, written too when it only paid back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRow {
    pub kind: u8,
    pub seq: u64,
    pub time: u32,
    pub market: u32,
    pub side: u8,
    pub px: Px,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: u64,
    pub mode: u8,
    pub borrowed: u64,
    pub repaid: u64,
    pub interest: u64,
    pub to: u8,
    /// The token of the loan the action borrowed or paid back (one loan a market, of one token): what
    /// `borrowed`, `repaid` and `interest` are atoms of. 0: the action did neither.
    pub loan_token: u32,
}

impl LineRow {
    /// A line of `kind` in `market` at `time`, with nothing else said.
    fn of(kind: u8, market: u32, time: u32) -> LineRow {
        LineRow {
            kind,
            seq: 0,
            time,
            market,
            side: 0,
            px: Px { m: 0, x: 0 },
            base: 0,
            quote: 0,
            fee: 0,
            order: 0,
            mode: 0,
            borrowed: 0,
            repaid: 0,
            interest: 0,
            to: 0,
            loan_token: 0,
        }
    }
}

/// What `ex+2` keeps of one account: its newest [`LINES_KEPT`] lines,
/// oldest first, and how many were ever written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonIndex {
    pub written: u64,
    pub lines: VecDeque<LineRow>,
}

/// What ONE action hands the index (`ex::index::Record`): its market, and
/// the SENDER's own line where the action leaves one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    pub market: u32,
    pub line: Option<(String, LineRow)>,
    /// MARGIN, PART 3 (assumed of the index): the lines of the accounts whose loans the action's forced
    /// covers touched, one for each event 15 and in their order. A cover is made before the action's own
    /// effect, so these are written before the sender's own line.
    pub covered: Vec<(String, LineRow)>,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub number: u32,
    pub time: u32,
    /// Stage 1's events (0 to 6), in order: what the index reads.
    pub events: Vec<Event>,
    /// ALL IT SENDS, stage 2's events among stage 1's, each action's in the fixed order.
    pub sent: Vec<Sent>,
    /// The records its actions handed the index, in order.
    pub handed: Vec<Handed>,
    /// THE ROWS ITS ACTIONS WROTE ON THE TAPE, each with its market, in the order of their numbers: one for
    /// each event 13 that has a row and one for each event 3, as the model's own functions make them
    /// (`ex_model::tape::rows_of`).
    pub rows: Vec<(u32, Row)>,
}

/// The mock service. Blocks are opened by the test (`next_block`), actions
/// run in the block that is open, and the index holds every block before
/// the open one: every block that is finished, as a query on a node finds
/// it.
#[derive(Debug, Clone)]
pub struct MockEx {
    pub model: Model,
    pub tokens: MockTokens,
    pub block: u32,
    pub time: u32,
    pub blocks: Vec<Block>,
    pub index: BTreeMap<u32, MarketIndex>,
    /// The people's own lines, by the name they are signed in under.
    pub people: BTreeMap<String, PersonIndex>,
    /// The records of each market the index has taken (`indexed.done`).
    pub done: BTreeMap<u32, u64>,
    /// The last block the index has looked at for records.
    index_block: u32,
    /// THE INDEX STANDS STILL: it takes no record (its writer does not
    /// run), so what `ex` hands over waits. Off again: the next block
    /// takes everything that waited.
    pub index_stopped: bool,
    /// A service the query called refused it (the token service, asked
    /// for a pair's transfers): its words. On a node the whole request
    /// ends there, with no response of the query's: [`MockEx::answered`].
    aborted: Option<String>,
}

fn ratio(p: (u64, u64)) -> Value {
    json!({ "quote": p.0, "base": p.1 })
}

fn price(p: Price) -> Value {
    json!({ "m": p.m, "x": p.x })
}

fn mode_word(mode: u8) -> &'static str {
    if mode == 0 {
        "SPOT"
    } else {
        "MARGIN"
    }
}

fn side_word(side: u8) -> &'static str {
    if side == BID {
        "BUY"
    } else {
        "SELL"
    }
}

/// An account as the query service writes one: the text of its NUMBER (the
/// name where the number gives it back, `#...` where the name is hashed).
fn written(name: &str) -> String {
    account(name).to_string()
}

fn address(a: &Address) -> Value {
    json!({ "trustee": written(&a.trustee), "beneficiary": written(&a.beneficiary), "kind": a.kind, "tag": a.tag.to_string() })
}

fn page_size(field: &Field, name: &str, most: usize) -> usize {
    field.number(name).map_or(most, |n| (n as usize).min(most))
}

fn connection(rows: Vec<(String, Value)>, more: bool, after: bool) -> Value {
    json!({
        "pageInfo": { "hasPreviousPage": after, "hasNextPage": more, "startCursor": rows.first().map(|r| r.0.clone()), "endCursor": rows.last().map(|r| r.0.clone()) },
        "edges": rows.into_iter().map(|(cursor, node)| json!({ "cursor": cursor, "node": node })).collect::<Vec<_>>(),
    })
}

fn side_arg(field: &Field) -> Result<u8, String> {
    match field.args.get("side").and_then(Arg::word) {
        Some("BUY") => Ok(BID),
        Some("SELL") => Ok(ASK),
        other => Err(format!("{other:?} is no side")),
    }
}

fn interval_arg(field: &Field) -> Result<u32, String> {
    let word = field
        .args
        .get("interval")
        .and_then(Arg::word)
        .ok_or("interval is missing")?;
    INTERVALS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, seconds)| *seconds)
        .ok_or_else(|| format!("{word} is no interval"))
}

/// How the real query service types an argument: a connection's cursor
/// (`after` of `markets`, `book`, `orders`) is a string, everything else
/// that is a number is a plain literal, a u64 too. The other way round is
/// refused, in the real one's words.
fn typed(field: &Field) -> Result<(), String> {
    for (name, arg) in &field.args {
        let cursor = name == "after"
            && matches!(
                field.name.as_str(),
                "markets" | "book" | "orders" | "margin"
            );
        match arg {
            Arg::Str(_) if !cursor => {
                return Err(format!(
                    "Invalid value for argument \"{name}\", expected type \"Int\""
                ))
            }
            Arg::Int(_) if cursor => {
                return Err(format!(
                    "Invalid value for argument \"{name}\", expected type \"String\""
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

/// THE PARTS THE EXCHANGE AS BUILT HAS (rule 20's `built`): the clock's protections and margin. The
/// model has the gradual pool exit too; the exchange has not (it sends neither of its events, 12 and
/// 14, and refuses to open it: `not built`), and what is played here is the exchange.
pub const BUILT: u32 = bit::BAND | bit::MARGIN;

impl MockEx {
    pub fn new(ledger: Ledger) -> MockEx {
        let mut model = Model::new(ledger);
        model.s2.built = BUILT;
        MockEx {
            model,
            tokens: MockTokens::new(),
            block: 0,
            time: 0,
            blocks: Vec::new(),
            index: BTreeMap::new(),
            people: BTreeMap::new(),
            done: BTreeMap::new(),
            index_block: 0,
            index_stopped: false,
            aborted: None,
        }
    }

    /// The next block is open, at `time` (seconds; never earlier than the
    /// last). The index now holds every block before it.
    pub fn next_block(&mut self, time: u32) -> u32 {
        assert!(time >= self.time, "time went back");
        if !self.index_stopped {
            self.index_through(self.block);
        }
        self.block += 1;
        self.time = time;
        self.model.at_block(self.block);
        self.blocks.push(Block {
            number: self.block,
            time,
            events: Vec::new(),
            sent: Vec::new(),
            handed: Vec::new(),
            rows: Vec::new(),
        });
        self.block
    }

    fn index_through(&mut self, block: u32) {
        let from = self.index_block;
        for b in self
            .blocks
            .iter()
            .filter(|b| b.number > from && b.number <= block)
        {
            for e in &b.events {
                match *e {
                    Event::Traded {
                        market,
                        side,
                        base,
                        quote,
                        fee,
                        px,
                        time,
                        seq,
                        ..
                    } => {
                        self.index
                            .entry(market)
                            .or_default()
                            .trade(&Row::of_trade(seq, side, base, quote, px, time), fee);
                    }
                    Event::PoolChanged {
                        market,
                        x,
                        y,
                        t,
                        fx,
                        fy,
                        time,
                    } => self
                        .index
                        .entry(market)
                        .or_default()
                        .pool(time, x, y, t, fx, fy),
                    _ => {}
                }
            }
            // The tape: the block's rows, a trade's and a forced cover's, by their numbers.
            for (market, row) in &b.rows {
                let tape = &mut self.index.entry(*market).or_default().tape;
                tape.push_back(*row);
                while tape.len() > TAPE_KEPT {
                    tape.pop_front();
                }
            }
            // Each record is counted, and the sender's own line is added to
            // the sender's lines and to nobody else's.
            for h in &b.handed {
                *self.done.entry(h.market).or_default() += 1;
                // (The covered accounts' lines first, then the sender's own.)
                for (who, line) in h.covered.iter().chain(&h.line) {
                    let person = self.people.entry(who.clone()).or_default();
                    person.lines.push_back(*line);
                    person.written += 1;
                    while person.lines.len() > LINES_KEPT {
                        person.lines.pop_front();
                    }
                }
            }
        }
        self.index_block = block.max(from);
    }

    /// The block a read is as of: the open block once something happened
    /// in it, else the one before it.
    pub fn head(&self) -> u32 {
        match self.blocks.last() {
            Some(open) if open.sent.is_empty() => self.block - 1,
            _ => self.block,
        }
    }

    /// One action of `sender` in the open block: refused (nothing changed),
    /// or done: its events are the block's, its transfers are in Tokens' log.
    pub fn act(&mut self, sender: &str, action: &Action) -> Result<Outcome, String> {
        assert!(self.block > 0, "no block is open");
        // (What the sender's positions had cost before the action: a line says the interest it paid.)
        let key = |market: u32| (sender.to_string(), market);
        let principal: BTreeMap<u32, u64> = self
            .model
            .s2
            .margin
            .positions
            .range(key(0)..=key(u32::MAX))
            .map(|((_, market), p)| (*market, p.principal))
            .collect();
        let order_was = match action {
            Action::Cancel { order } | Action::Claim { order } => {
                self.model.orders.get(order).map(|o| (o.market, o.kind))
            }
            _ => None,
        };
        let out = self.model.apply(self.time, sender, action)?;
        for t in &out.transfers {
            self.tokens.record(
                self.time,
                t.token,
                &t.from,
                &t.to,
                t.amount,
                SERVICE,
                &t.memo,
                &ex_model::vector::data(&t.data).to_string(),
            );
        }
        if let Action::TokensTransfer {
            token,
            from,
            to,
            amount,
        } = action
        {
            self.tokens
                .record(self.time, *token, from, to, *amount, sender, "", "");
        }
        // (An action that covered somebody hands the index a record though it leaves the sender no line.)
        let covered = self.covered(&out);
        let handed = match self.handed(sender, action, &out, &principal, order_was) {
            Some(h) => Some(Handed { covered, ..h }),
            None => covered.first().map(|(_, l)| l.market).map(|market| Handed {
                market,
                line: None,
                covered,
            }),
        };
        let rows = ex_model::tape::rows_of(&self.model, &out, Faults::NONE);
        let open = self.blocks.last_mut().expect("an open block");
        open.events.extend(out.events.iter().cloned());
        open.sent.extend(in_order(&out));
        open.handed.extend(handed);
        open.rows.extend(rows);
        Ok(out)
    }

    /// TEST ONLY: A FORCED COVER NO PLAY OF THE MODEL MAKES, said as the exchange would say it: event 13
    /// to everybody, with the block's next number on the tape TAKEN (the trade made next in the block
    /// carries the one after), and its row handed to the index as the model's own function makes it: NONE
    /// where either amount is 0. Nothing else of the chain changes: no balance, no loan, no other event.
    /// What it is for: a cover one of whose amounts is nothing has its number and no row, and no play
    /// reaches one. Answers the number it took.
    pub fn cover_made(&mut self, market: u32, token: u32, bought: u64, sold: u64) -> u64 {
        assert!(self.block > 0, "no block is open");
        let seq = (self.model.block as u64) << 32 | self.model.trades_in_block as u64;
        self.model.trades_in_block += 1;
        let base_token = self.model.markets[&market].base;
        let row = Row::of_cover(
            base_token,
            token,
            self.time,
            bought,
            sold,
            seq,
            Faults::NONE,
        );
        let open = self.blocks.last_mut().expect("an open block");
        open.sent
            .push(Sent::Two(Event2::Cover(CoverEvent::CoverMade {
                market,
                token,
                cause: 0,
                time: self.time,
                bought,
                sold,
                fee: 0,
                charge: 0,
                from_pool: 0,
                crossed: 0,
                part_ppm: 0,
                accounts: 0,
                seq,
            })));
        open.rows.extend(row.map(|row| (market, row)));
        seq
    }

    /// What the action hands the index, as `ex` does (`ex::rules`,
    /// `Act::done`): ONE record where it traded, changed the pool's
    /// figures, or paid the sender proceeds of their orders; none else.
    /// THE SENDER'S LINE: a take, or a placing, that traded (the order it
    /// left resting with it); or the proceeds a claim, a cancel or a
    /// `cancelAll` paid from the level's proceeds row, summed by token
    /// (never what a cancel gives back unfilled); or what an entry paid
    /// into the pool for its shares (a market's creation is its pool's
    /// first entry) and what an exit was paid out of it: nothing of the
    /// trade an entry's conversion made. No fill leaves a line of its
    /// makers.
    ///
    /// MARGIN, PART 2 (assumed: `LineRow`). A margin take's or placing's
    /// line says its mode, what it borrowed and what it paid back; a margin
    /// order that borrowed at its posting and did not trade leaves a line
    /// of its own; a claim or a cancel that paid a loan back leaves its line
    /// though it paid no proceeds; each of the three moves leaves one.
    /// `principal`: what the sender's positions had cost before the action,
    /// by market.
    fn handed(
        &self,
        sender: &str,
        action: &Action,
        out: &Outcome,
        principal: &BTreeMap<u32, u64>,
        order_was: Option<(u32, u8)>,
    ) -> Option<Handed> {
        use ex_model::ledger::kind::{MARGIN, PAID, SPOT};
        use ex_model::margin::transfer::{BORROW, REPAY};
        let traded = out.events.iter().find_map(|e| match *e {
            Event::Traded {
                market,
                side,
                base,
                quote,
                fee,
                px,
                time,
                seq,
                ..
            } => Some(LineRow {
                seq,
                side,
                px,
                base,
                quote,
                fee,
                ..LineRow::of(LINE_TOOK, market, time)
            }),
            _ => None,
        });
        let pool = out.events.iter().find_map(|e| match e {
            Event::PoolChanged { market, .. } => Some(*market),
            _ => None,
        });
        // What the action borrowed and paid back: its own transfers of those two kinds. (The answer of a
        // take and of a placing says the same two figures: `borrowed`, `repaid`.)
        let moved = |w: &str| -> u64 {
            out.transfers
                .iter()
                .filter(|t| t.data.w == w)
                .map(|t| t.amount)
                .sum()
        };
        let (borrowed, repaid) = (moved(BORROW.0), moved(REPAY.0));
        // (One loan a market, of one token: the token of those transfers.)
        let loan_token = out
            .transfers
            .iter()
            .find(|t| t.data.w == BORROW.0 || t.data.w == REPAY.0)
            .map_or(0, |t| t.token);
        let line = match action {
            Action::Take { mode, .. } => traded.map(|line| LineRow {
                mode: *mode,
                ..line
            }),
            Action::PlaceLimit(o) => {
                let order = match &out.result {
                    ex_model::Answer::Place(placed) if placed.rests_at.is_some() => placed.order,
                    _ => 0,
                };
                match traded {
                    Some(line) => Some(LineRow {
                        order,
                        mode: o.mode,
                        ..line
                    }),
                    // A MARGIN ORDER BORROWS AT ITS POSTING: the loan is a line though nothing traded.
                    None if borrowed > 0 => Some(LineRow {
                        side: o.side,
                        order,
                        mode: o.mode,
                        ..LineRow::of(LINE_BORROWED, o.market, self.time)
                    }),
                    None => None,
                }
            }
            Action::Cancel { .. } | Action::Claim { .. } | Action::CancelAll { .. } => {
                let proceeds: Vec<&ex_model::Transfer> = out
                    .transfers
                    .iter()
                    .filter(|t| {
                        // (What a sweep moves from that row to the pool is nobody's proceeds. A margin
                        // order's proceeds are paid to the margin row of its market.)
                        t.from.kind == PAID
                            && (t.to.kind == SPOT || t.to.kind == MARGIN)
                            && t.to.beneficiary == sender
                            && t.amount != 0
                    })
                    .collect();
                let market = match action {
                    Action::CancelAll { market } => Some(*market),
                    _ => order_was.map(|(market, _)| market),
                };
                let margin = proceeds.iter().any(|t| t.to.kind == MARGIN) || repaid > 0;
                market
                    .filter(|_| !proceeds.is_empty() || repaid > 0)
                    .map(|market| {
                        let m = &self.model.markets[&market];
                        let of = |token: u32| -> u64 {
                            proceeds
                                .iter()
                                .filter(|t| t.token == token)
                                .map(|t| t.amount)
                                .sum()
                        };
                        LineRow {
                            base: of(m.base),
                            quote: of(m.quote),
                            order: match action {
                                Action::Cancel { order } | Action::Claim { order } => *order,
                                _ => 0,
                            },
                            mode: margin as u8,
                            ..LineRow::of(LINE_PAID, market, self.time)
                        }
                    })
            }
            Action::CreateMarket {
                base_amount,
                quote_amount,
                ..
            } => {
                pool.map(|market| self.pool_line(LINE_ENTERED, market, *base_amount, *quote_amount))
            }
            Action::EnterPool { market, .. } | Action::EnterInProportion { market, .. } => {
                match &out.result {
                    ex_model::Answer::Enter(e) => {
                        Some(self.pool_line(LINE_ENTERED, *market, e.paid_in.base, e.paid_in.quote))
                    }
                    _ => None,
                }
            }
            Action::ExitPool { market, .. } => {
                // What the pool paid the leaver, of each token.
                let m = &self.model.markets[market];
                let of = |token: u32| -> u64 {
                    out.transfers
                        .iter()
                        .filter(|t| {
                            t.token == token
                                && t.data.w == "exit"
                                && t.to.kind == SPOT
                                && t.to.beneficiary == sender
                        })
                        .map(|t| t.amount)
                        .sum()
                };
                Some(self.pool_line(LINE_EXITED, *market, of(m.base), of(m.quote)))
            }
            Action::ToMargin {
                market,
                token,
                amount,
            } => Some(self.move_line(*market, *token, *amount, TO_MARGIN)),
            Action::ToSpot {
                market,
                token,
                amount,
            } => Some(self.move_line(*market, *token, *amount, TO_SPOT)),
            Action::WithdrawMargin {
                market,
                token,
                amount,
            } => Some(self.move_line(*market, *token, *amount, TO_WALLET)),
            _ => None,
        };
        // THE INTEREST A PAYMENT PAID: the payment less what the position's cost fell by (the position
        // before and after the action; a loan of the same action is added to its cost first).
        let line = line.map(|line| {
            let key = (sender.to_string(), line.market);
            let after = self
                .model
                .s2
                .margin
                .positions
                .get(&key)
                .map_or(0, |p| p.principal);
            let before = principal.get(&line.market).copied().unwrap_or(0);
            let cost_paid = (before + borrowed).saturating_sub(after);
            LineRow {
                borrowed,
                repaid,
                interest: repaid.saturating_sub(cost_paid),
                loan_token,
                ..line
            }
        });
        let market = traded
            .map(|t| t.market)
            .or(pool)
            .or(line.map(|l| l.market))?;
        Some(Handed {
            market,
            line: line.map(|l| (sender.to_string(), l)),
            covered: vec![],
        })
    }

    /// MARGIN, PART 3 (assumed of the index): THE LINE OF A FORCED COVER, one for each event 15 of the
    /// action, of the account the event is sent to. The event's own three figures and nothing worked out:
    /// `sold` (atoms of the collateral's token that left the margin account, the charge in it), `repaid`
    /// (atoms of the token owed) and `charge` (atoms of the token sold). Where the QUOTE was owed, base
    /// was sold for it: `side` SELL, `base` what was sold, `quote` what was paid back. Where the BASE was
    /// owed, base was bought back with quote: `side` BUY, `base` what was paid back, `quote` what was
    /// sold. `fee`: the charge; `repaid` and `loanToken`: what was paid back, and of which token; `mode`
    /// MARGIN. No interest is said on it.
    fn covered(&self, out: &Outcome) -> Vec<(String, LineRow)> {
        out.more
            .events
            .iter()
            .filter_map(|e| match e {
                Event2::Cover(CoverEvent::Covered {
                    account,
                    market,
                    token,
                    sold,
                    repaid,
                    charge,
                }) => {
                    let sell = *token == self.model.markets.get(market)?.quote;
                    let (base, quote) = if sell {
                        (*sold, *repaid)
                    } else {
                        (*repaid, *sold)
                    };
                    Some((
                        account.clone(),
                        LineRow {
                            side: if sell { ASK } else { BID },
                            base,
                            quote,
                            fee: *charge,
                            mode: 1,
                            repaid: *repaid,
                            loan_token: *token,
                            ..LineRow::of(LINE_COVERED, *market, self.time)
                        },
                    ))
                }
                _ => None,
            })
            .collect()
    }

    /// The line of a pool entered or left: what was pooled, and nothing else.
    fn pool_line(&self, kind: u8, market: u32, base: u64, quote: u64) -> LineRow {
        LineRow {
            base,
            quote,
            ..LineRow::of(kind, market, self.time)
        }
    }

    /// The line of funds moved into or out of a margin row: the atoms, of the token moved.
    fn move_line(&self, market: u32, token: u32, amount: u64, to: u8) -> LineRow {
        let base = self.model.markets[&market].base == token;
        LineRow {
            base: if base { amount } else { 0 },
            quote: if base { 0 } else { amount },
            mode: 1,
            to,
            ..LineRow::of(LINE_MOVED, market, self.time)
        }
    }

    /// The person's own `tokens.transfer` with a memo (a deposit, a withdrawal).
    pub fn transfer(
        &mut self,
        sender: &str,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        memo: &str,
    ) -> Result<(), String> {
        self.model.apply(
            self.time,
            sender,
            &Action::TokensTransfer {
                token,
                from: from.clone(),
                to: to.clone(),
                amount,
            },
        )?;
        self.tokens
            .record(self.time, token, from, to, amount, sender, memo, "");
        Ok(())
    }

    /// The events of `block` as `reader` is sent them, in order.
    pub fn events(&self, block: u32, reader: Option<&str>) -> Vec<Vec<u8>> {
        self.blocks
            .iter()
            .filter(|b| b.number == block)
            .flat_map(|b| b.sent.iter().filter_map(|e| body_of(e, reader)))
            .collect()
    }

    /// `me.history`: the person's own lines as the index holds them now,
    /// newest first, each with its number and its market's tokens: those
    /// with a number under `before`, at most `last`.
    fn history(&self, user: &str, last: usize, before: u64) -> Value {
        let Some(person) = self.people.get(user) else {
            return json!([]);
        };
        let lines: Vec<Value> = person
            .lines
            .iter()
            .rev()
            .zip((0..person.written).rev())
            .filter(|(_, n)| *n < before)
            .take(last)
            .map(|(l, n)| {
                let m = &self.model.markets[&l.market];
                json!({
                    "n": n, "kind": kind_word(l.kind), "time": l.time, "market": l.market,
                    "baseToken": m.base, "quoteToken": m.quote, "side": side_word(l.side), "base": l.base, "quote": l.quote,
                    "fee": l.fee, "px": px(l.px), "order": (l.order != 0).then_some(l.order), "seq": l.seq,
                    "mode": mode_word(l.mode), "borrowed": l.borrowed, "repaid": l.repaid, "interest": l.interest,
                    "loanToken": (l.loan_token != 0).then_some(l.loan_token),
                    "to": match l.to { TO_MARGIN => json!("MARGIN"), TO_SPOT => json!("SPOT"), TO_WALLET => json!("WALLET"), _ => Value::Null },
                })
            })
            .collect();
        json!(lines)
    }

    fn market(&self, id: u32, index: &BTreeMap<u32, MarketIndex>) -> Option<Value> {
        let m = self.model.markets.get(&id)?;
        let kept = index.get(&id);
        let today = self.time - self.time % DAY;
        let days = kept.and_then(|k| k.candles.get(&DAY));
        let best = |side: u8| {
            self.model
                .best(id, side)
                .map(|(key, _)| Price::from_rank(key.2))
        };
        let minimum = |side: u8| {
            best(side).map(|p| json!(u64::try_from(min_base(p, m.bp)).unwrap_or(u64::MAX)))
        };
        let side_pool_of = [m.base, m.quote]
            .iter()
            .find_map(|t| self.model.share_of(*t));
        // STAGE 2 (assumed of the query service: figures wider than 64 bits and signed ones as decimal
        // text). The clock row and the parameters: null on a chain that has neither. The debt rows: of
        // the base, then of the quote; none until the margin bit made them.
        let m2 = self.model.s2.markets.get(&id);
        let clock = m2.map(|m2| {
            json!({
                "slow": m2.slow.to_string(), "time": m2.time, "variance": m2.dev.variance.to_string(),
                "sample": m2.dev.sample.to_string(), "sum": m2.dev.sum.to_string(),
            })
        });
        let params = m2.map(|m2| {
            Value::Object(
                m2.params
                    .fields()
                    .into_iter()
                    .map(|(name, v)| (name.to_string(), json!(v)))
                    .collect(),
            )
        });
        // (The model's read of the no chase rows, a row whose window has ended too.)
        let chase: Vec<Value> = ex_model::cover::chase_rows(&self.model, id)
            .iter()
            .map(|(token, c)| {
                json!({ "token": token, "top": c.top.to_string(), "low": c.low.to_string(), "since": c.since })
            })
            .collect();
        let debts: Vec<Value> = [m.base, m.quote]
            .iter()
            .filter_map(|token| {
                let d = self.model.s2.margin.debts.get(&(id, *token))?;
                Some(json!({
                    "token": token, "sd": d.sd.to_string(), "shares": d.shares.to_string(), "rate": d.rate.to_string(),
                    "rateTime": d.rate_time, "time": d.time, "earned": d.earned.to_string(),
                    "residual": d.residual.to_string(), "steps": d.steps,
                }))
            })
            .collect();
        Some(json!({
            "id": id,
            "base": m.base,
            "quote": m.quote,
            "basePrecision": m.bp,
            "quotePrecision": m.qp,
            "feePpm": m.fee_ppm,
            "shareToken": m.share_token,
            "sidePoolOf": side_pool_of,
            "baseName": m.base_name,
            "quoteName": m.quote_name,
            "pool": {
                "base": m.x, "quote": m.y, "feeBase": m.fx, "feeQuote": m.fy, "shares": m.t,
                "product": m.k.to_string(),
                "perShareBase": ratio((m.x + m.fx, m.t)), "perShareQuote": ratio((m.y + m.fy, m.t)),
            },
            "last": kept.and_then(|k| k.last).map(px),
            "prevClose": days.and_then(|d| d.range(..today).next_back()).map(|(_, c)| px(c.close)),
            "day": days.and_then(|d| d.get(&today)).map(candle),
            "bestBid": best(BID).map(price),
            "bestAsk": best(ASK).map(price),
            "minimumAtBid": minimum(BID),
            "minimumAtAsk": minimum(ASK),
            "surchargePot": { "base": m.sx.to_string(), "quote": m.sy.to_string() },
            "clock": clock,
            "params": params,
            "debts": debts,
            "chase": chase,
        }))
    }

    fn markets(&self, field: &Field, index: &BTreeMap<u32, MarketIndex>) -> Result<Value, String> {
        let size = page_size(field, "first", 100);
        let after = field.number("after").map(|a| a as u32);
        let mut ids: Vec<u32> = self
            .model
            .markets
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|a| *id > a))
            .take(size + 1)
            .collect();
        let more = ids.len() > size;
        ids.truncate(size);
        Ok(connection(
            ids.into_iter()
                .map(|id| (id.to_string(), self.market(id, index).expect("a market")))
                .collect(),
            more,
            after.is_some(),
        ))
    }

    /// Open generations with something left, best first; the cursor is the rank.
    fn book(&self, field: &Field) -> Result<Value, String> {
        let (market, side) = (field.need("market")? as u32, side_arg(field)?);
        let size = page_size(field, "first", 100);
        let after = field.number("after").map(|a| a as u32);
        let levels = self.model.levels.range((market, side, 0)..=(market, side, u32::MAX)).filter_map(|(key, level)| {
            let g = level.open()?;
            let gen = &level.gens[&g];
            (gen.r > 0).then(|| (key.2, json!({ "side": side_word(side), "price": price(Price::from_rank(key.2)), "generation": g, "remaining": gen.r, "shares": gen.s.to_string(), "acc": gen.acc.to_string() })))
        });
        let mut rows: Vec<(u32, Value)> = match side {
            BID => levels
                .rev()
                .filter(|(rank, _)| after.is_none_or(|a| *rank < a))
                .take(size + 1)
                .collect(),
            _ => levels
                .filter(|(rank, _)| after.is_none_or(|a| *rank > a))
                .take(size + 1)
                .collect(),
        };
        let more = rows.len() > size;
        rows.truncate(size);
        Ok(connection(
            rows.into_iter()
                .map(|(rank, level)| (rank.to_string(), level))
                .collect(),
            more,
            after.is_some(),
        ))
    }

    fn public(&self, field: &Field) -> Result<Value, String> {
        typed(field)?;
        let index = &self.index;
        let market_of = |f: &Field| f.need("market").map(|m| m as u32);
        Ok(match field.name.as_str() {
            "config" => {
                // (`open`, `built`: the bits of rule 20, assumed of the query service. `marginOpen`: its bit.)
                let (open, built) = (self.model.s2.open, self.model.s2.built);
                json!({
                    "gridBits": 10, "maxLevels": self.model.max_levels, "minTake": self.model.min_take,
                    "marginOpen": open & bit::MARGIN != 0, "open": open, "built": built,
                })
            }
            // A market's records: handed by `ex` (the chain's own count, the open block's too), and taken
            // by the index (the finished blocks').
            "indexed" => {
                let market = market_of(field)?;
                let handed = self
                    .blocks
                    .iter()
                    .flat_map(|b| &b.handed)
                    .filter(|h| h.market == market)
                    .count();
                json!({ "handed": handed, "done": self.done.get(&market).copied().unwrap_or(0) })
            }
            "market" => self
                .market(field.need("id")? as u32, index)
                .unwrap_or(Value::Null),
            "markets" => self.markets(field, index)?,
            "book" => self.book(field)?,
            "trades" => {
                // (Newest first, the rows under `before`, a page at the most: the model's read of its ring.)
                let size = page_size(field, "last", ex_model::tape::PAGE);
                let before = field.number("before");
                let market = market_of(field)?;
                let rows = index.get(&market).map(|k| {
                    k.tape
                        .iter()
                        .rev()
                        .filter(|t| before.is_none_or(|b| t.seq < b))
                        .take(size)
                        .map(|row| trade(market, row))
                        .collect::<Vec<_>>()
                });
                json!(rows.unwrap_or_default())
            }
            "candles" => {
                let (interval, size) = (interval_arg(field)?, page_size(field, "last", 500));
                let before = field.number("before").map_or(u32::MAX, |b| b as u32);
                let rows = index
                    .get(&market_of(field)?)
                    .and_then(|k| k.candles.get(&interval))
                    .map(|s| {
                        s.range(..before)
                            .rev()
                            .take(size)
                            .map(|(_, c)| candle(c))
                            .collect::<Vec<_>>()
                    });
                json!(rows.unwrap_or_default())
            }
            "poolPoints" => {
                let (interval, size) = (interval_arg(field)?, page_size(field, "last", 500));
                let before = field.number("before").map_or(u32::MAX, |b| b as u32);
                let rows = index.get(&market_of(field)?).and_then(|k| k.points.get(&interval)).map(|s| {
                    s.range(..before).rev().take(size).map(|(_, p)| json!({ "start": p.start, "base": p.base, "quote": p.quote, "shares": p.shares, "feeBase": p.fee_base, "feeQuote": p.fee_quote })).collect::<Vec<_>>()
                });
                json!(rows.unwrap_or_default())
            }
            other => return Err(format!("the mock does not answer public.{other}")),
        })
    }

    fn order(&self, id: u64) -> Value {
        let o = &self.model.orders[&id];
        let (remaining, _) = self.model.order_figures(id).expect("an order");
        // (To collect: what a claim PAYS, as the query service says it. An order alone in its generation is
        // paid all the generation is due, which the figure by its shares may be an atom under.)
        let claimable = self.model.order_pays(id);
        let gen = &self.model.levels[&(o.market, o.side, o.price.rank())].gens[&o.g];
        // (The row says the kind as placed and whether it was placed from margin in one number: the
        // model reads it back, and the read says the two apart, as the query service does.)
        let (placed, margin) = placed_kind(o.kind);
        let kind = ["STANDARD", "POST_ONLY"][placed as usize];
        let mode = mode_word(margin as u8);
        json!({
            "id": id, "market": o.market, "side": side_word(o.side), "kind": kind, "mode": mode,
            "price": price(o.price), "generation": o.g, "shares": o.s.to_string(), "acc0": o.acc0.to_string(),
            "remaining": remaining, "claimable": claimable.unwrap_or(u64::MAX), "open": gen.open,
        })
    }

    fn me(&mut self, user: &str, field: &Field) -> Result<Value, String> {
        typed(field)?;
        Ok(match field.name.as_str() {
            "orders" => {
                let size = page_size(field, "first", 100);
                let (after, market) = (
                    field.number("after"),
                    field.number("market").map(|m| m as u32),
                );
                let mut ids: Vec<u64> = self
                    .model
                    .orders
                    .iter()
                    .filter(|(id, o)| {
                        o.owner == user
                            && after.is_none_or(|a| **id > a)
                            && market.is_none_or(|m| o.market == m)
                    })
                    .map(|(id, _)| *id)
                    .take(size + 1)
                    .collect();
                let more = ids.len() > size;
                ids.truncate(size);
                connection(
                    ids.into_iter()
                        .map(|id| (id.to_string(), self.order(id)))
                        .collect(),
                    more,
                    after.is_some(),
                )
            }
            "order" => match self
                .model
                .orders
                .get(&field.need("id")?)
                .filter(|o| o.owner == user)
            {
                Some(_) => self.order(field.need("id")?),
                None => Value::Null,
            },
            "transfers" => {
                let limit = field.number("limit").unwrap_or(100) as u32;
                let said = self.tokens.transfers_in(
                    SERVICE,
                    field.number("token").map(|t| t as u32),
                    Some(user),
                    field.number("before").unwrap_or(0),
                    limit,
                );
                // (The token service's refusal ends the request: the call is `ex+1`'s into another service.)
                let page = said.inspect_err(|why| self.aborted = Some(why.clone()))?;
                let rows: Vec<Value> = page
                    .transfers
                    .iter()
                    .map(|r| json!({ "seq": r.seq, "time": r.time(), "tokenId": r.token, "from": address(&r.from), "to": address(&r.to), "amount": r.amount, "flags": r.flags, "by": written(&r.by), "memo": r.memo, "data": r.data }))
                    .collect();
                json!({ "rows": rows, "upTo": page.last, "more": page.more })
            }
            "history" => self.history(
                user,
                page_size(field, "last", 100),
                field.number("before").unwrap_or(u64::MAX),
            ),
            // WHAT THE PERSON OWES (assumed of the query service): one row for each market in which they
            // owe something, in the order of the markets; the cursor is the market. (What their margin
            // rows hold is the token service's to say: the wallet's `heldBy`.)
            "margin" => {
                let size = page_size(field, "first", 100);
                let after = field.number("after").map(|a| a as u32);
                let key = |market: u32| (user.to_string(), market);
                let from = after.map_or(0, |a| a.saturating_add(1));
                let mut rows: Vec<(String, Value)> = self
                    .model
                    .s2
                    .margin
                    .positions
                    .range(key(from)..=key(u32::MAX))
                    .filter(|((_, market), _)| after.is_none_or(|a| *market > a))
                    .take(size + 1)
                    .map(|((_, market), p)| {
                        (
                            market.to_string(),
                            json!({
                                "market": market, "token": p.token, "units": p.units.to_string(), "step": p.step,
                                "principal": p.principal, "cost": p.cost,
                                // (What a cover in part wrote on the group it stands in; "0": nothing.)
                                "ratio": self.model.s2.margin.steps.get(&(*market, p.token, p.step))
                                    .map_or(ex_model::wide::W::ZERO, |s| s.ratio).to_string(),
                            }),
                        )
                    })
                    .collect();
                let more = rows.len() > size;
                rows.truncate(size);
                connection(rows, more, after.is_some())
            }
            other => return Err(format!("the mock does not answer me.{other}")),
        })
    }

    fn resolve(&mut self, reader: Option<&str>, text: &str) -> Result<Value, String> {
        let mut data = serde_json::Map::new();
        for root in gql::parse(text)? {
            let mut out = serde_json::Map::new();
            match root.name.as_str() {
                "public" => {
                    for field in &root.fields {
                        let whole = self.public(field)?;
                        out.insert(field.key.clone(), gql::select(&whole, &field.fields)?);
                    }
                }
                "me" => {
                    // `user` is an ACCOUNT, read from a spelling or from the `#` text of a number alike.
                    let asked = root
                        .args
                        .get("user")
                        .and_then(Arg::word)
                        .ok_or("me: user is missing")?;
                    let user = AccountNumber::from_exact(asked)
                        .map_err(|_| format!("me: {asked} is no account"))?;
                    // A personal answer is given only when the request's user is `user`: the reader's
                    // NUMBER is the account's. (The model knows the person by the name the reader is
                    // signed in under.)
                    let Some(reader) = reader.filter(|reader| account(reader) == user) else {
                        return Err(format!(
                            "permission denied: this is answered to '{user}' only, signed in to ex"
                        ));
                    };
                    for field in &root.fields {
                        let whole = self.me(reader, field)?;
                        out.insert(field.key.clone(), gql::select(&whole, &field.fields)?);
                    }
                }
                other => return Err(format!("no field {other}")),
            }
            data.insert(root.key.clone(), Value::Object(out));
        }
        Ok(Value::Object(data))
    }

    /// A query of `reader` (none: nobody is signed in), AS A NODE ANSWERS
    /// IT NOW: the status and the body. 200: the GraphQL response's JSON (a
    /// refusal of the query's own is its `errors`). 500: a service the
    /// query called refused, and the node says so in its own form
    /// (doc/consensus/host-api.md, section 16): `cause`, `error` with the
    /// words' bytes, `text`. A host gives a plugin no body of such an
    /// answer: it fails the call.
    pub fn answered(&mut self, reader: Option<&str>, text: &str) -> (u16, String) {
        self.aborted = None;
        let said = self.resolve(reader, text);
        if let Some(why) = self.aborted.take() {
            let bytes: String = why.bytes().map(|b| format!("{b:02x}")).collect();
            return (500, json!({ "cause": "service", "error": { "trxId": "", "bytes": bytes }, "text": why }).to_string());
        }
        match said {
            Ok(data) => (200, json!({ "data": data }).to_string()),
            Err(why) => (
                200,
                json!({ "data": null, "errors": [{ "message": why }] }).to_string(),
            ),
        }
    }

    /// The body alone of [`MockEx::answered`].
    pub fn answer(&mut self, reader: Option<&str>, text: &str) -> String {
        self.answered(reader, text).1
    }
}

/// A row of the tape as the read answers it. `cover`: true, a forced cover's (event 13); false, a trade's.
fn trade(market: u32, t: &Row) -> Value {
    json!({ "seq": t.seq, "market": market, "side": side_word(t.side), "base": t.base, "quote": t.quote, "px": px(t.px), "time": t.time, "cover": t.cover })
}

/// A printed price: two JSON numbers.
fn px(p: Px) -> Value {
    json!({ "m": p.m, "x": p.x })
}

fn candle(c: &CandleRow) -> Value {
    json!({ "start": c.start, "open": px(c.open), "high": px(c.high), "low": px(c.low), "close": px(c.close), "base": c.base, "quote": c.quote, "trades": c.trades })
}
