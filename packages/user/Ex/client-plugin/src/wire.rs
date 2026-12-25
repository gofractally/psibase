//! What the plugin says to the service `ex` and what it hears from it:
//! the texts of its queries (`service.schema`), their answers read into the
//! picture's parts, and the UI events' records (`actions.md` section 5).
//! Nothing else in the plugin knows the service's shapes.

use crate::history::{Line, Stand};
use crate::picture::{
    Base, Behind, Candle, Clock, Cover, Ev, Gen, MarketP, Mine, MyOrder, Open, Owed, Point, Rank,
    Side, Trade, Two,
};
use ex_model::cover::Chase;
use ex_model::margin::Debt;
use ex_model::params::MarginParams;
use ex_model::wide::W;
use ex_model::Price;
use psibase::AccountNumber;
use psio::{PsszPack, PsszUnpack};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

// ------------------------------------------- arguments of the actions

/// `Ratio`, `Pair` and `placeLimit`'s `OrderInput` as the service packs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Ratio {
    pub quote: u64,
    pub base: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Pair {
    pub base: u64,
    pub quote: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OrderIn {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: Ratio,
    pub kind: u8,
}

// --------------------------------------------- answers of the actions

/// WHAT A SERVED ACTION ANSWERS, as the service packs it (its
/// `Outcome<T>`): what was asked was DONE, with the action's own answer of
/// it; or, at the most one action may collect from covered borrowers, the
/// action was accepted AS A COLLECTION ONLY and did nothing else: for how
/// many it handed over, at least one. Every action but `claim` that names
/// a market answers so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub enum Outcome<T> {
    Done(T),
    Collected(u32),
}

/// What can be read from the bytes a service packed (pssz).
pub trait Packed:
    psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>
{
}
impl<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>> Packed
    for T
{
}

/// A grid price as the service packs it in an answer (`Price`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PriceW {
    pub m: u16,
    pub x: i8,
}

/// What `take`, `placeLimit`, `cancelAll`, `enterPool` and
/// `enterInProportion` answer of an action that was done, as the service
/// packs them (`TakeResult`, `PlaceResult`, `CancelAllResult`,
/// `EnterResult`). The others answer nothing: `()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Taken {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub levels: u32,
    pub stopped: u8,
    pub surcharge: u64,
    pub borrowed: u64,
    pub repaid: u64,
    pub covers: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Placed {
    pub order: u64,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub rests_at: Option<PriceW>,
    pub rested: u64,
    pub returned: u64,
    pub borrowed: u64,
    pub repaid: u64,
    pub covers: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct CancelledAll {
    pub cancelled: u32,
    pub more: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Entered {
    pub shares: u64,
    pub sold: Pair,
    pub bought: Pair,
    pub fee: u64,
    pub paid_in: Pair,
    pub returned: Pair,
    pub levels: u32,
}

/// THE ONE PLACE A RECEIPT LEARNS WHAT BECAME OF ITS ACTION (the owner's
/// rule of the most one action may collect, 25 Dec). `applied`: the receipt
/// of a transaction that is in a block. `answer`: what the host hands of
/// the plugin's own action the rule serves, as its library's
/// `Applied::answer::<Outcome<T>>(k)` gives it:
///
/// - `Ok(Some(Done))`: the action did what was asked: [`api::outcome::DONE`].
/// - `Ok(Some(Collected(n)))`: COLLECTED, NOT DONE. The receipt's state is
///   [`api::state::COLLECTED`] with the count: no reader of `state` takes
///   it for applied.
/// - `Ok(None)`: the host handed no answer. The receipt stays what it was,
///   "applied", which says nothing of done.
/// - `Err`: an answer was handed that is not what the action answers. The
///   receipt says applied and [`api::outcome::UNREAD`]: nothing is said of
///   the outcome, neither done nor collected.
pub fn receipt<T, E>(
    applied: crate::api::Receipt,
    answer: Result<Option<Outcome<T>>, E>,
) -> crate::api::Receipt {
    use crate::api::{outcome, state, Receipt};
    match answer {
        Ok(None) => applied,
        Ok(Some(Outcome::Done(_))) => Receipt {
            outcome: Some(outcome::DONE.into()),
            ..applied
        },
        Ok(Some(Outcome::Collected(count))) => Receipt {
            state: state::COLLECTED.into(),
            collected: Some(count),
            ..applied
        },
        Err(_) => Receipt {
            outcome: Some(outcome::UNREAD.into()),
            ..applied
        },
    }
}

// ----------------------------------------------------------- UI events

pub mod index {
    pub const MARKET_CREATED: u8 = 0;
    pub const POOL_CHANGED: u8 = 1;
    pub const LEVEL_CHANGED: u8 = 2;
    pub const TRADED: u8 = 3;
    pub const ORDER_CHANGED: u8 = 4;
    // (5 was `balanceChanged`: the service has no such event, and the number is not used again.)
    pub const CONFIG_CHANGED: u8 = 6;
    // Stage 2 (12 and 14, the exit queue's, are not folded).
    pub const CHASE_CHANGED: u8 = 7;
    pub const CLOCK_CHANGED: u8 = 8;
    pub const SURCHARGE_CHANGED: u8 = 9;
    pub const POSITION_CHANGED: u8 = 10;
    pub const DEBT_CHANGED: u8 = 11;
    pub const COVER_MADE: u8 = 13;
    pub const COVERED: u8 = 15;
    pub const PARAMS_CHANGED: u8 = 16;
    pub const OPEN_CHANGED: u8 = 17;
    pub const ORDER_UNPAID: u8 = 18;
}

// The records, fields in the order of actions.md section 5 (pssz).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct MarketCreated {
    pub market: u32,
    pub base: u32,
    pub quote: u32,
    pub fee_ppm: u32,
    pub share_token: u32,
    pub base_precision: u8,
    pub side_pool_of: u32,
    pub quote_precision: u8,
    /// The two short names, as the service declares them: appended,
    /// optional in the packing, bounded to 8 bytes. (An event of before
    /// them reads as none.)
    pub base_name: Option<ex_client_api::ShortName>,
    pub quote_name: Option<ex_client_api::ShortName>,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PoolChanged {
    pub market: u32,
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
    /// The block's time, seconds (contract list 11).
    pub time: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct LevelChanged {
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub remaining: u64,
    pub shares: u128,
    pub acc: u128,
    pub open: bool,
    /// What the generation is still due and how many orders it has.
    pub due: u64,
    pub n: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Traded {
    pub market: u32,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub pool_base: u64,
    pub levels: u32,
    pub px: PxW,
    pub time: u32,
    pub seq: u64,
}
/// List 14: a printed price, 5 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PxW {
    pub m: u32,
    pub x: i8,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OrderChanged {
    pub account: AccountNumber,
    pub order: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub s: u128,
    pub acc0: u128,
    pub kind: u8,
    pub open: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ConfigChanged {
    pub max_levels: u32,
    pub min_take: u64,
}

// Stage 2's records (assumed of the service: CONTRACT-NOTES 18).
/// 8: the market's clock after its step.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ClockChanged {
    pub market: u32,
    pub slow: i64,
    pub time: u32,
    pub variance: u128,
    pub sample: i64,
    pub sum: i128,
}
/// 9: the market's two surcharge pots.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct SurchargeChanged {
    pub market: u32,
    pub base: u64,
    pub quote: u64,
}
/// 10, to its account alone: the margin account's two balances and what it owes.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PositionChanged {
    pub account: AccountNumber,
    pub market: u32,
    pub held: [u64; 2],
    pub token: u32,
    pub units: u128,
    pub step: i32,
    pub principal: u64,
    pub cost: u64,
    /// Part 3's one trailing field: the collateral a unit of the group the
    /// position stands in, where a forced cover in part wrote it (256
    /// bits, over 2^112); 0: the ladder's own figure of `step`.
    pub ratio: psio::pssz::Uint256,
}
/// 7: a market's no-chase row of one token, whole (margin part 3): the
/// token a forced cover bought from the pool, the pool's price before and
/// after it (the clock's logs) and the chain time of the cover.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ChaseChanged {
    pub market: u32,
    pub token: u32,
    pub top: i64,
    pub low: i64,
    pub since: u32,
}
/// 13, to everybody (margin part 3): one purchase a forced cover made, the
/// model's `coverMade` whole. `token`: the token owed, which was BOUGHT;
/// `bought`, `sold`: atoms of it and of the market's other token, the fee
/// in `sold` and the charge not; `time`: the cover's own second; `seq`: its
/// number on the tape, in the sequence trades and covers share (event 3's
/// `seq`). The tape's row is made from `token`, `time`, `bought`, `sold`
/// and `seq`; nothing else of it is read.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct CoverMade {
    pub market: u32,
    pub token: u32,
    pub cause: u8,
    pub time: u32,
    pub bought: u64,
    pub sold: u64,
    pub fee: u64,
    pub charge: u64,
    pub from_pool: u64,
    pub crossed: u64,
    pub part_ppm: u32,
    pub accounts: u32,
    pub seq: u64,
}
/// 15, sent to its account alone (margin part 3): THE HAND-OVER. The action
/// that brings the account's loan in `market` to date (its own next action
/// there, or anybody's that collects it) says ONE for all the forced covers
/// of its group since it was last brought to date. `sold`: atoms of the
/// other token that leave its margin account in that action, the charge in
/// it; `repaid`: atoms of `token` (the token owed) it owes less; `charge`:
/// atoms of the token sold; `covers`: how many covers the event says;
/// `time`, `seq`: the last of them, its own second and its number on the
/// tape (event 13's), not the action's.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Covered {
    pub account: AccountNumber,
    pub market: u32,
    pub token: u32,
    pub sold: u64,
    pub repaid: u64,
    pub charge: u64,
    pub covers: u32,
    pub time: u32,
    pub seq: u64,
}
/// 18, sent to its account alone: what a claim left unpaid on an order,
/// whenever it changes; the absolute value. After the order's event 4.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OrderUnpaid {
    pub account: AccountNumber,
    pub order: u64,
    pub market: u32,
    pub unpaid: u64,
}
/// 11: a token's debt row in a market, whole.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct DebtChanged {
    pub market: u32,
    pub token: u32,
    pub sd: u128,
    pub shares: u128,
    pub rate: u128,
    pub rate_time: u32,
    pub time: u32,
    pub earned: u128,
    pub residual: u128,
    pub steps: u32,
}
/// A market's parameters: 29 numbers, in the order of `MarginParams::fields`.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ParamsW {
    pub speed_ppm: u32,
    pub slow_window: u32,
    pub exit_rate_ppm: u32,
    pub exit_day: u32,
    pub exit_gap_cap: u32,
    pub exit_generations_max: u32,
    pub surcharge_cap_ppm: u32,
    pub deviation_floor_ppm: u32,
    pub open_margin_ppm: u32,
    pub maint_margin_ppm: u32,
    pub penalty_ppm: u32,
    pub debt_limit_ppm: u32,
    pub step_cap_ppm: u32,
    pub steps_max: u32,
    pub min_borrow: u32,
    pub rate_period: u32,
    pub rate_gain_ppm: u32,
    pub rate_max_step_ppm: u32,
    pub rate_target_ppm: u32,
    pub rate_floor_ppm: u32,
    pub rate_ceiling_ppm: u32,
    pub rate_initial_ppm: u32,
    pub rate_catchup_max: u32,
    pub cover_min: u32,
    pub chase_window: u32,
    pub sweep: u32,
    pub rounding_atoms: u32,
    pub rounding_debt: u32,
    pub collect_most: u32,
}
impl ParamsW {
    fn params(&self) -> MarginParams {
        let mut p = MarginParams::default();
        (
            p.speed_ppm,
            p.slow_window,
            p.exit_rate_ppm,
            p.exit_day,
            p.exit_gap_cap,
            p.exit_generations_max,
            p.surcharge_cap_ppm,
            p.deviation_floor_ppm,
        ) = (
            self.speed_ppm,
            self.slow_window,
            self.exit_rate_ppm,
            self.exit_day,
            self.exit_gap_cap,
            self.exit_generations_max,
            self.surcharge_cap_ppm,
            self.deviation_floor_ppm,
        );
        let q = &mut p.pos;
        (
            q.open_margin_ppm,
            q.maint_margin_ppm,
            q.penalty_ppm,
            q.debt_limit_ppm,
            q.step_cap_ppm,
            q.steps_max,
            q.min_borrow,
            q.rate_period,
        ) = (
            self.open_margin_ppm,
            self.maint_margin_ppm,
            self.penalty_ppm,
            self.debt_limit_ppm,
            self.step_cap_ppm,
            self.steps_max,
            self.min_borrow,
            self.rate_period,
        );
        (
            q.rate_gain_ppm,
            q.rate_max_step_ppm,
            q.rate_target_ppm,
            q.rate_floor_ppm,
            q.rate_ceiling_ppm,
            q.rate_initial_ppm,
            q.rate_catchup_max,
        ) = (
            self.rate_gain_ppm,
            self.rate_max_step_ppm,
            self.rate_target_ppm,
            self.rate_floor_ppm,
            self.rate_ceiling_ppm,
            self.rate_initial_ppm,
            self.rate_catchup_max,
        );
        let c = &mut p.cover;
        (c.cover_min, c.chase_window, c.sweep) = (self.cover_min, self.chase_window, self.sweep);
        (c.rounding_atoms, c.rounding_debt, c.collect_most) =
            (self.rounding_atoms, self.rounding_debt, self.collect_most);
        p
    }
}
/// 16: a market's parameters, whole.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ParamsChanged {
    pub market: u32,
    pub params: ParamsW,
}
/// 17: the parts that are open and the parts the build has.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OpenChanged {
    pub open: u32,
    pub built: u32,
}

/// An event's body as a subscriber is sent it: what it says, if it is one
/// of `service`'s that the picture folds.
pub fn event(body: &[u8], service: u64) -> Option<Ev> {
    let (emitter, number, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    Some(match number {
        index::MARKET_CREATED => {
            let e = psio::from_pssz::<MarketCreated>(data).ok()?;
            Ev::MarketCreated {
                market: e.market,
                base: e.base,
                quote: e.quote,
                fee_ppm: e.fee_ppm,
                share_token: e.share_token,
                base_precision: e.base_precision,
                side_pool_of: e.side_pool_of,
                base_name: e.base_name.map(|n| n.into_inner()).unwrap_or_default(),
                quote_name: e.quote_name.map(|n| n.into_inner()).unwrap_or_default(),
            }
        }
        index::POOL_CHANGED => {
            let e = psio::from_pssz::<PoolChanged>(data).ok()?;
            Ev::PoolChanged {
                market: e.market,
                x: e.base,
                y: e.quote,
                t: e.shares,
                fx: e.fee_base,
                fy: e.fee_quote,
                time: e.time,
            }
        }
        index::LEVEL_CHANGED => {
            let e = psio::from_pssz::<LevelChanged>(data).ok()?;
            Ev::LevelChanged {
                market: e.market,
                side: e.side,
                m: e.m,
                x: e.x,
                generation: e.generation,
                r: e.remaining,
                s: e.shares,
                acc: e.acc,
                open: e.open,
                due: e.due,
                n: e.n,
            }
        }
        index::TRADED => {
            let e = psio::from_pssz::<Traded>(data).ok()?;
            Ev::Traded {
                market: e.market,
                side: e.side,
                base: e.base,
                quote: e.quote,
                fee: e.fee,
                pool_base: e.pool_base,
                levels: e.levels,
                px: (e.px.m, e.px.x),
                time: e.time,
                seq: e.seq,
            }
        }
        index::ORDER_CHANGED => {
            let e = psio::from_pssz::<OrderChanged>(data).ok()?;
            Ev::OrderChanged {
                account: e.account.value,
                order: e.order,
                market: e.market,
                side: e.side,
                m: e.m,
                x: e.x,
                generation: e.generation,
                s: e.s,
                acc0: e.acc0,
                kind: e.kind,
                open: e.open,
            }
        }
        index::CONFIG_CHANGED => {
            let e = psio::from_pssz::<ConfigChanged>(data).ok()?;
            Ev::ConfigChanged {
                max_levels: e.max_levels,
                min_take: e.min_take,
            }
        }
        index::CHASE_CHANGED => {
            let e = psio::from_pssz::<ChaseChanged>(data).ok()?;
            Ev::ChaseChanged {
                market: e.market,
                token: e.token,
                chase: Chase {
                    top: e.top,
                    low: e.low,
                    since: e.since,
                },
            }
        }
        index::CLOCK_CHANGED => {
            let e = psio::from_pssz::<ClockChanged>(data).ok()?;
            Ev::ClockChanged {
                market: e.market,
                clock: Clock {
                    slow: e.slow,
                    time: e.time,
                    variance: e.variance,
                    sample: e.sample,
                    sum: e.sum,
                },
            }
        }
        index::SURCHARGE_CHANGED => {
            let e = psio::from_pssz::<SurchargeChanged>(data).ok()?;
            Ev::SurchargeChanged {
                market: e.market,
                base: e.base,
                quote: e.quote,
            }
        }
        index::POSITION_CHANGED => {
            let e = psio::from_pssz::<PositionChanged>(data).ok()?;
            Ev::PositionChanged {
                account: e.account.value,
                market: e.market,
                held: e.held,
                // (Units 0: nothing is owed.)
                owes: (e.units != 0).then_some(Owed {
                    token: e.token,
                    step: e.step,
                    units: e.units,
                    principal: e.principal,
                    cost: e.cost,
                }),
                ratio: wide(e.ratio),
            }
        }
        index::COVER_MADE => {
            let e = psio::from_pssz::<CoverMade>(data).ok()?;
            Ev::CoverMade {
                market: e.market,
                token: e.token,
                time: e.time,
                bought: e.bought,
                sold: e.sold,
                seq: e.seq,
            }
        }
        index::COVERED => {
            let e = psio::from_pssz::<Covered>(data).ok()?;
            Ev::Covered {
                account: e.account.value,
                market: e.market,
                cover: Cover {
                    token: e.token,
                    sold: e.sold,
                    repaid: e.repaid,
                    charge: e.charge,
                    covers: e.covers,
                    time: e.time,
                    seq: e.seq,
                },
            }
        }
        index::ORDER_UNPAID => {
            let e = psio::from_pssz::<OrderUnpaid>(data).ok()?;
            Ev::OrderUnpaid {
                account: e.account.value,
                order: e.order,
                unpaid: e.unpaid,
            }
        }
        index::DEBT_CHANGED => {
            let e = psio::from_pssz::<DebtChanged>(data).ok()?;
            Ev::DebtChanged {
                market: e.market,
                token: e.token,
                debt: Debt {
                    sd: e.sd,
                    shares: e.shares,
                    rate: e.rate,
                    rate_time: e.rate_time,
                    time: e.time,
                    earned: e.earned,
                    residual: e.residual,
                    steps: e.steps,
                },
            }
        }
        index::PARAMS_CHANGED => {
            let e = psio::from_pssz::<ParamsChanged>(data).ok()?;
            Ev::ParamsChanged {
                market: e.market,
                params: e.params.params(),
            }
        }
        index::OPEN_CHANGED => {
            let e = psio::from_pssz::<OpenChanged>(data).ok()?;
            Ev::OpenChanged { open: e.open }
        }
        _ => return None,
    })
}

// --------------------------------------------------------- the queries
//
// HOW AN ARGUMENT IS WRITTEN, as the real query service reads it (found by
// the join on a chain, tests/src/join): a number, a u64 too, is a plain
// literal (`after: 12884901888`); in quotes it is refused ("expected type
// Int"). A connection's cursor is a string (`after: "7"`).

const MARKET: &str = "id base quote basePrecision feePpm shareToken sidePoolOf baseName quoteName pool { base quote feeBase feeQuote shares product } last { m x } prevClose { m x } day { start open { m x } high { m x } low { m x } close { m x } base quote } bestBid { m x } bestAsk { m x }";
const LEVEL: &str =
    "edges { node { price { m x } generation remaining shares acc } } pageInfo { hasNextPage }";
const TRADE: &str = "seq side base quote px { m x } time cover";
const ORDER: &str =
    "id market side kind mode price { m x } generation shares acc0 remaining claimable unpaid open";
/// What the person owes in a market (`me.margin`): the loan as it truly is
/// now, and the forced covers its margin account has not handed over for.
const OWED: &str =
    "edges { node { market token units step principal cost ratio keeps owes covers seq time repaid charge } } pageInfo { hasNextPage endCursor }";

/// What stage 2 adds to an open market's row: its surcharge pots (by the
/// name the model's vector asks them, `surchargePot`), its clock, its
/// parameters (every name of `MarginParams::fields`) and its tokens' debt
/// rows.
fn market_two() -> String {
    let params: Vec<&str> = MarginParams::default()
        .fields()
        .iter()
        .map(|(name, _)| *name)
        .collect();
    format!("surchargePot {{ base quote }} clock {{ slow time variance sample sum }} params {{ {} }} debts {{ token sd shares rate rateTime time earned residual steps }} chase {{ token top low since }}", params.join(" "))
}

/// The list's subscription: the configuration and the first page of markets.
pub fn base_query() -> String {
    format!("query {{ public {{ config {{ maxLevels }} markets(first: 100) {{ edges {{ node {{ {MARKET} }} }} pageInfo {{ hasNextPage }} }} }} }}")
}

/// THE ONE SUBSCRIPTION'S TEXT (list (17)(ii)): every part in use under a
/// name of its own, in one query. A part's text is its own query's
/// ([`base_query`], [`open_query`], [`mine_query`]) under that name, so the
/// service answers each part as it answers that query alone.
pub fn union_query(parts: &[(String, String)]) -> String {
    let named: Vec<String> = parts
        .iter()
        .map(|(name, text)| {
            format!(
                "{name}: {}",
                text.strip_prefix("query { ")
                    .and_then(|t| t.strip_suffix(" }"))
                    .expect("a part's own query")
            )
        })
        .collect();
    format!("query {{ {} }}", named.join(" "))
}

/// The one subscription's answer, by the parts' names.
pub struct Parts(serde_json::Map<String, serde_json::Value>);

/// Reads the one subscription's answer. A refusal of the query is every part's.
pub fn parts(answer: &[u8]) -> Result<Parts, String> {
    let mut said: serde_json::Value =
        serde_json::from_slice(answer).map_err(|e| format!("the exchange's answer: {e}"))?;
    match (
        said.get_mut("data").map(serde_json::Value::take),
        said.get("errors"),
    ) {
        (Some(serde_json::Value::Object(data)), None) => Ok(Parts(data)),
        (_, errors) => Err(format!(
            "the exchange refused the query: {}",
            errors.cloned().unwrap_or_default()
        )),
    }
}

impl Parts {
    /// One part's answer, as the body its own query is answered with (`root`: `public` or `me`).
    pub fn body(&mut self, name: &str, root: &str) -> Result<Vec<u8>, String> {
        let part = self.0.remove(name).ok_or_else(|| missing(name))?;
        Ok(serde_json::json!({ "data": { root: part } })
            .to_string()
            .into_bytes())
    }
}

/// A further page of the list (a navigation): the markets after `after`.
pub fn markets_query(after: u32) -> String {
    format!("query {{ public {{ markets(first: 100, after: \"{after}\") {{ edges {{ node {{ {MARKET} }} }} pageInfo {{ hasNextPage }} }} }} }}")
}

/// One open market's subscription: its row, the best levels of both sides, the tape.
pub fn open_query(market: u32, levels: usize) -> String {
    format!(
        "query {{ public {{ config {{ maxLevels minTake open }} market(id: {market}) {{ {MARKET} quotePrecision {} }} bids: book(market: {market}, side: BUY, first: {levels}) {{ {LEVEL} }} asks: book(market: {market}, side: SELL, first: {levels}) {{ {LEVEL} }} trades(market: {market}, last: 100) {{ {TRADE} }} }} }}",
        market_two()
    )
}

/// One deeper page of a side (caused by events that removed levels).
pub fn book_query(market: u32, side: u8, after: Rank, levels: usize) -> String {
    let side = if side == 0 { "BUY" } else { "SELL" };
    format!("query {{ public {{ book(market: {market}, side: {side}, first: {levels}, after: \"{after}\") {{ {LEVEL} }} }} }}")
}

/// An older page of the tape: closed trades, never changing.
pub fn trades_query(market: u32, before: u64) -> String {
    format!("query {{ public {{ trades(market: {market}, last: 100, before: {before}) {{ {TRADE} }} }} }}")
}

pub fn interval_name(seconds: u32) -> Option<&'static str> {
    Some(match seconds {
        60 => "M1",
        300 => "M5",
        900 => "M15",
        3600 => "H1",
        14_400 => "H4",
        86_400 => "D1",
        _ => return None,
    })
}

pub fn candles_query(market: u32, interval: u32, before: Option<u32>) -> String {
    let before = before.map(|t| format!(", before: {t}")).unwrap_or_default();
    format!(
        "query {{ public {{ candles(market: {market}, interval: {}, last: 500{before}) {{ start open {{ m x }} high {{ m x }} low {{ m x }} close {{ m x }} base quote }} }} }}",
        interval_name(interval).unwrap_or("M1")
    )
}

pub fn points_query(market: u32, interval: u32, before: Option<u32>) -> String {
    let before = before.map(|t| format!(", before: {t}")).unwrap_or_default();
    format!("query {{ public {{ poolPoints(market: {market}, interval: {}, last: 500{before}) {{ start base quote shares feeBase feeQuote }} }} }}", interval_name(interval).unwrap_or("M1"))
}

/// The person's subscription: their orders, and what they owe (one row a
/// market in which they owe, at most 100). (Their balances, a margin
/// account's too, are the wallet's to say: `seam_held`.) `user`: the
/// person's NUMBER, asked for by its text ([`crate::names::text`]), here
/// and below.
pub fn mine_query(user: u64) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(first: 100) {{ edges {{ node {{ {ORDER} }} }} pageInfo {{ hasNextPage endCursor }} }} margin(first: 100) {{ {OWED} }} }} }}")
}

/// What the person owes, alone: read again when a forced cover of a token
/// they owe was heard of (`picture::Mine::stale`).
pub fn owed_query(user: u64) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ margin(first: 100) {{ {OWED} }} }} }}")
}

/// A further page of the person's orders.
pub fn orders_query(user: u64, after: &str) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(first: 100, after: \"{after}\") {{ edges {{ node {{ {ORDER} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}")
}

/// Whether the person has an order in `market`: ONE row of theirs there,
/// asked of the service's index (owner, market, order id).
pub fn order_left_query(user: u64, market: u32) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(market: {market}, first: 1) {{ edges {{ node {{ id }} }} }} }} }}")
}

/// One page of the person's transfers with `ex`, newest first.
pub fn transfers_query(user: u64, before: Option<u64>) -> String {
    let user = crate::names::text(user);
    let before = before
        .map(|seq| format!("before: {seq}, "))
        .unwrap_or_default();
    format!("query {{ me(user: \"{user}\") {{ transfers({before}limit: 100) {{ rows {{ seq time tokenId from {{ trustee beneficiary kind tag }} to {{ trustee beneficiary kind tag }} amount memo data }} upTo more }} }} }}")
}

/// The person's own lines (`me.history`), newest first: at most `last`,
/// under `before` (a line's number). `market`: with them, how the index
/// stands in that market ([`crate::history::Stand`]).
pub fn lines_query(user: u64, last: usize, before: Option<u64>, market: Option<u32>) -> String {
    let user = crate::names::text(user);
    let before = before.map(|n| format!(", before: {n}")).unwrap_or_default();
    let stand = market
        .map(|m| format!(" public {{ indexed(market: {m}) {{ handed done }} }}"))
        .unwrap_or_default();
    format!("query {{ me(user: \"{user}\") {{ history(last: {last}{before}) {{ n kind time market baseToken quoteToken side base quote fee order mode borrowed repaid interest loanToken to }} }}{stand} }}")
}

// ------------------------------------------------------- the answers

/// A u64 as the SDK writes it: a number or a decimal string.
fn u64_any<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        N(u64),
        S(String),
    }
    match Any::deserialize(d)? {
        Any::N(n) => Ok(n),
        Any::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

/// The same for a figure only some queries ask for (not asked: `None`, by the field's default).
fn u64_asked<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    u64_any(d).map(Some)
}

/// The same where the answer may say null.
fn u64_maybe<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    struct Said(#[serde(deserialize_with = "u64_any")] u64);
    Ok(Option::<Said>::deserialize(d)?.map(|said| said.0))
}

fn u128_text<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        N(u64),
        S(String),
    }
    match Any::deserialize(d)? {
        Any::N(n) => Ok(n as u128),
        Any::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

fn side<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match String::deserialize(d)?.as_str() {
        "BUY" => Ok(0),
        "SELL" => Ok(1),
        other => Err(serde::de::Error::custom(format!("{other} is no side"))),
    }
}

fn kind<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match String::deserialize(d)?.as_str() {
        "STANDARD" => Ok(0),
        "POST_ONLY" => Ok(1),
        other => Err(serde::de::Error::custom(format!(
            "{other} is no kind of order"
        ))),
    }
}

#[derive(Deserialize, Clone, Copy)]
struct JPrice {
    m: u16,
    x: i8,
}
impl JPrice {
    fn price(self) -> Price {
        Price {
            m: self.m,
            x: self.x,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JPool {
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_base: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_quote: u64,
    #[serde(deserialize_with = "u64_any")]
    shares: u64,
    #[serde(deserialize_with = "u128_text")]
    product: u128,
}

/// A printed price: two JSON numbers.
#[derive(Deserialize, Clone, Copy)]
struct JPx {
    m: u32,
    x: i8,
}
impl JPx {
    fn pair(self) -> (u32, i8) {
        (self.m, self.x)
    }
}

#[derive(Deserialize)]
struct JCandle {
    start: u32,
    open: JPx,
    high: JPx,
    low: JPx,
    close: JPx,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
}
impl JCandle {
    fn candle(&self) -> Candle {
        Candle {
            start: self.start,
            open: self.open.pair(),
            high: self.high.pair(),
            low: self.low.pair(),
            close: self.close.pair(),
            base: self.base,
            quote: self.quote,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JMarket {
    id: u32,
    base: u32,
    quote: u32,
    base_precision: u8,
    /// Asked with an open market only, as the configuration's least take is.
    #[serde(default)]
    quote_precision: Option<u8>,
    fee_ppm: u32,
    share_token: u32,
    side_pool_of: Option<u32>,
    /// The two short names: "" or null where none was given; held to the
    /// bound they are packed with.
    #[serde(deserialize_with = "short_name")]
    base_name: String,
    #[serde(deserialize_with = "short_name")]
    quote_name: String,
    pool: JPool,
    last: Option<JPx>,
    prev_close: Option<JPx>,
    day: Option<JCandle>,
    best_bid: Option<JPrice>,
    best_ask: Option<JPrice>,
    /// Stage 2's, asked with an open market only.
    #[serde(default)]
    surcharge_pot: Option<JPots>,
    #[serde(default)]
    clock: Option<JClock>,
    #[serde(default)]
    params: Option<BTreeMap<String, u32>>,
    #[serde(default)]
    debts: Option<Vec<JDebt>>,
    #[serde(default)]
    chase: Option<Vec<JChase>>,
}
impl JMarket {
    /// What stage 2 adds, of an open market's row. `open`: the parts that are open.
    fn two(&self, open: u32) -> Result<Two, String> {
        Ok(Two {
            open,
            clock: self.clock.as_ref().map(|c| Clock {
                slow: c.slow,
                time: c.time,
                variance: c.variance,
                sample: c.sample,
                sum: c.sum,
            }),
            params: self.params.as_ref().map(params).transpose()?,
            pot: self
                .surcharge_pot
                .as_ref()
                .map_or([0, 0], |s| [s.base, s.quote]),
            debts: self
                .debts
                .iter()
                .flatten()
                .map(|d| {
                    (
                        d.token,
                        Debt {
                            sd: d.sd,
                            shares: d.shares,
                            rate: d.rate,
                            rate_time: d.rate_time,
                            time: d.time,
                            earned: d.earned,
                            residual: d.residual,
                            steps: d.steps,
                        },
                    )
                })
                .collect(),
            // (A row whose window has ended is answered too, and kept: the dry run reads its age.)
            chases: self
                .chase
                .iter()
                .flatten()
                .map(|c| {
                    (
                        c.token,
                        Chase {
                            top: c.top,
                            low: c.low,
                            since: c.since,
                        },
                    )
                })
                .collect(),
        })
    }

    fn market(&self) -> MarketP {
        MarketP {
            id: self.id,
            base: self.base,
            quote: self.quote,
            bp: self.base_precision,
            fee_ppm: self.fee_ppm,
            share_token: self.share_token,
            side_pool_of: self.side_pool_of.unwrap_or(0),
            x: self.pool.base,
            y: self.pool.quote,
            t: self.pool.shares,
            fx: self.pool.fee_base,
            fy: self.pool.fee_quote,
            k: self.pool.product,
            last: self.last.map(JPx::pair),
            prev_close: self.prev_close.map(JPx::pair),
            day: self.day.as_ref().map(JCandle::candle),
            best_bid: self.best_bid.map(JPrice::price),
            best_ask: self.best_ask.map(JPrice::price),
            base_name: self.base_name.clone(),
            quote_name: self.quote_name.clone(),
        }
    }
}

/// A market's short name as the query answers it: a text within the bound
/// it is packed with ([`ex_client_api::ShortName`]), or null (none).
fn short_name<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let text = Option::<String>::deserialize(d)?.unwrap_or_default();
    ex_client_api::ShortName::try_from_string(text)
        .map(|name| name.into_inner())
        .map_err(|_| serde::de::Error::custom("a short name over its bound"))
}

/// A figure written as decimal text (a wide or a signed one), or as a number.
fn text_number<'de, D: Deserializer<'de>, T: std::str::FromStr>(d: D) -> Result<T, D::Error>
where
    T::Err: std::fmt::Display,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        N(i64),
        S(String),
    }
    match Any::deserialize(d)? {
        Any::N(n) => n.to_string().parse().map_err(serde::de::Error::custom),
        Any::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Deserialize)]
struct JPots {
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
}

#[derive(Deserialize)]
struct JClock {
    #[serde(deserialize_with = "text_number")]
    slow: i64,
    time: u32,
    #[serde(deserialize_with = "text_number")]
    variance: u128,
    #[serde(deserialize_with = "text_number")]
    sample: i64,
    #[serde(deserialize_with = "text_number")]
    sum: i128,
}

/// A no-chase row of the market: its two prices as decimal text.
#[derive(Deserialize)]
struct JChase {
    token: u32,
    #[serde(deserialize_with = "text_number")]
    top: i64,
    #[serde(deserialize_with = "text_number")]
    low: i64,
    since: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JDebt {
    token: u32,
    #[serde(deserialize_with = "text_number")]
    sd: u128,
    #[serde(deserialize_with = "text_number")]
    shares: u128,
    #[serde(deserialize_with = "text_number")]
    rate: u128,
    rate_time: u32,
    time: u32,
    #[serde(deserialize_with = "text_number")]
    earned: u128,
    #[serde(deserialize_with = "text_number")]
    residual: u128,
    steps: u32,
}

/// What the person owes in one market.
#[derive(Deserialize)]
struct JOwed {
    market: u32,
    token: u32,
    #[serde(deserialize_with = "text_number")]
    units: u128,
    step: i32,
    #[serde(deserialize_with = "u64_any")]
    principal: u64,
    #[serde(deserialize_with = "u64_any")]
    cost: u64,
    /// The collateral a unit written on the group the loan stands in (256
    /// bits, as decimal text); "0": none is written.
    #[serde(deserialize_with = "text_wide")]
    ratio: W,
    /// What of the margin account's row stays counted for the loan, and
    /// what of it that row has yet to hand the pool.
    #[serde(deserialize_with = "u64_any")]
    keeps: u64,
    #[serde(deserialize_with = "u64_any")]
    owes: u64,
    /// The forced covers of the loan's group since its row was last
    /// written (0: none, and the four after it are 0): the number on the
    /// tape and the second of the last of them, and the person's part of
    /// what they paid back and of their charge.
    covers: u32,
    #[serde(deserialize_with = "u64_any")]
    seq: u64,
    time: u32,
    #[serde(deserialize_with = "u64_any")]
    repaid: u64,
    #[serde(deserialize_with = "u64_any")]
    charge: u64,
}

/// One market's row of what the person owes, as the picture keeps it: the
/// loan (none: its group was covered whole, nothing is owed), the
/// collateral a unit a cover wrote on its group (zero: none), and the
/// covers its margin account has not handed over for (none: it has).
pub type OwedRow = (u32, Option<Owed>, W, Option<Behind>);

impl JOwed {
    fn row(&self) -> OwedRow {
        let owed = (self.units != 0).then_some(Owed {
            token: self.token,
            step: self.step,
            units: self.units,
            principal: self.principal,
            cost: self.cost,
        });
        let behind = (self.covers != 0).then_some(Behind {
            cover: Cover {
                token: self.token,
                sold: self.owes,
                repaid: self.repaid,
                charge: self.charge,
                covers: self.covers,
                time: self.time,
                seq: self.seq,
            },
            keeps: self.keeps,
        });
        (self.market, owed, self.ratio, behind)
    }
}

/// A packed 256-bit figure as the model's wide number (limb 0 the least).
fn wide(v: psio::pssz::Uint256) -> W {
    let mut limbs = [0u64; 8];
    limbs[..4].copy_from_slice(&v.limb);
    W(limbs)
}

/// A 256-bit figure said as decimal text.
fn text_wide<'de, D: Deserializer<'de>>(d: D) -> Result<W, D::Error> {
    let text = String::deserialize(d)?;
    let digits = text
        .bytes()
        .map(|b| b.is_ascii_digit().then(|| (b - b'0') as u64));
    let ten = W::from(10u64);
    let mut v = W::ZERO;
    for digit in digits {
        let digit = digit.ok_or_else(|| serde::de::Error::custom("a number as decimal text"))?;
        v = v.mul(ten).add(W::from(digit));
    }
    if text.is_empty() || v.0[4..].iter().any(|limb| *limb != 0) {
        return Err(serde::de::Error::custom("a 256-bit number as decimal text"));
    }
    Ok(v)
}

/// A market's parameters, by the names of `MarginParams::fields`: every one, and no other.
fn params(said: &BTreeMap<String, u32>) -> Result<MarginParams, String> {
    let mut p = MarginParams::default();
    for (name, _) in p.fields() {
        let v = said
            .get(name)
            .ok_or_else(|| missing(&format!("market.params.{name}")))?;
        if !p.set(name, *v as u64) {
            return Err(format!("the exchange's answer: a parameter {name}"));
        }
    }
    Ok(p)
}

#[derive(Deserialize)]
struct Edge<T> {
    node: T,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    #[serde(default)]
    end_cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connection<T> {
    edges: Vec<Edge<T>>,
    page_info: PageInfo,
}

#[derive(Deserialize)]
struct JLevel {
    price: JPrice,
    generation: u32,
    #[serde(deserialize_with = "u64_any")]
    remaining: u64,
    #[serde(deserialize_with = "u128_text")]
    shares: u128,
    #[serde(deserialize_with = "u128_text")]
    acc: u128,
}

#[derive(Deserialize)]
struct JTrade {
    #[serde(deserialize_with = "u64_any")]
    seq: u64,
    #[serde(deserialize_with = "side")]
    side: u8,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    px: JPx,
    time: u32,
    /// The mark: true, a forced cover's row. REQUIRED: a row without it is
    /// no answer the plugin takes.
    cover: bool,
}
impl JTrade {
    fn trade(&self) -> Trade {
        Trade {
            seq: self.seq,
            side: self.side,
            base: self.base,
            quote: self.quote,
            px: self.px.pair(),
            time: self.time,
            cover: self.cover,
        }
    }
}

#[derive(Deserialize)]
struct JOrder {
    #[serde(deserialize_with = "u64_any")]
    id: u64,
    market: u32,
    #[serde(deserialize_with = "side")]
    side: u8,
    #[serde(deserialize_with = "kind")]
    kind: u8,
    /// SPOT, or MARGIN: an order of the person's margin account of its market.
    mode: String,
    price: JPrice,
    generation: u32,
    #[serde(deserialize_with = "u128_text")]
    shares: u128,
    #[serde(deserialize_with = "u128_text")]
    acc0: u128,
    #[serde(deserialize_with = "u64_any")]
    remaining: u64,
    #[serde(deserialize_with = "u64_any")]
    claimable: u64,
    /// What a claim left unpaid on the order. REQUIRED: `claimable` has it
    /// in it, and the picture keeps the two apart.
    #[serde(deserialize_with = "u64_any")]
    unpaid: u64,
    open: bool,
}
impl JOrder {
    /// (The read says the kind as placed and the mode apart, as the
    /// picture keeps them.)
    fn order(&self) -> Result<MyOrder, String> {
        let margin = match self.mode.as_str() {
            "SPOT" => false,
            "MARGIN" => true,
            other => return Err(format!("the exchange's answer: an order of mode {other}")),
        };
        Ok(MyOrder {
            id: self.id,
            market: self.market,
            side: self.side,
            m: self.price.m,
            x: self.price.x,
            generation: self.generation,
            s: self.shares,
            acc0: self.acc0,
            kind: self.kind,
            margin,
            remaining: self.remaining,
            earned: self.claimable,
            unpaid: self.unpaid,
            open: self.open,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JConfig {
    max_levels: u32,
    /// Asked with an open market (what a take is previewed by); the list's query does not ask it.
    #[serde(default, deserialize_with = "u64_asked")]
    min_take: Option<u64>,
    /// The parts that are open (rule 20's bits): asked with an open market.
    #[serde(default)]
    open: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JPoint {
    start: u32,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    shares: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_base: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_quote: u64,
}

/// An account as an answer writes it (the text of its number), read as
/// its NUMBER; 0 for text that is no account's.
fn account<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(crate::names::number(&String::deserialize(d)?))
}

/// An address of the token service: its two accounts as their NUMBERS.
#[derive(Deserialize)]
pub struct JAddress {
    #[serde(deserialize_with = "account")]
    pub trustee: u64,
    #[serde(deserialize_with = "account")]
    pub beneficiary: u64,
    pub kind: u8,
    #[serde(deserialize_with = "u64_any")]
    pub tag: u64,
}

/// A Tokens transfer between the person and `ex`, as `me.transfers` gives it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JTransfer {
    #[serde(deserialize_with = "u64_any")]
    pub seq: u64,
    pub time: u32,
    pub token_id: u32,
    pub from: JAddress,
    pub to: JAddress,
    #[serde(deserialize_with = "u64_any")]
    pub amount: u64,
    pub memo: String,
    /// The record's data as pjson TEXT.
    pub data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferPage {
    pub rows: Vec<JTransfer>,
    #[serde(deserialize_with = "u64_any")]
    pub up_to: u64,
    pub more: bool,
}

/// One line of `me.history`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JLine {
    #[serde(deserialize_with = "u64_any")]
    n: u64,
    kind: String,
    time: u32,
    market: u32,
    base_token: u32,
    quote_token: u32,
    side: String,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    fee: u64,
    #[serde(default, deserialize_with = "u64_maybe")]
    order: Option<u64>,
    /// SPOT or MARGIN; what the action borrowed, paid back, and the interest in that; where a move went.
    mode: String,
    #[serde(deserialize_with = "u64_any")]
    borrowed: u64,
    #[serde(deserialize_with = "u64_any")]
    repaid: u64,
    #[serde(deserialize_with = "u64_any")]
    interest: u64,
    /// The token of the loan the action borrowed or paid back; null: neither.
    loan_token: Option<u32>,
    to: Option<String>,
}

/// A market's records: handed over by `ex`, taken by the index.
#[derive(Deserialize)]
struct JIndexed {
    #[serde(deserialize_with = "u64_any")]
    handed: u64,
    #[serde(deserialize_with = "u64_any")]
    done: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct JPublic {
    config: Option<JConfig>,
    indexed: Option<JIndexed>,
    market: Option<JMarket>,
    markets: Option<Connection<JMarket>>,
    bids: Option<Connection<JLevel>>,
    asks: Option<Connection<JLevel>>,
    book: Option<Connection<JLevel>>,
    trades: Option<Vec<JTrade>>,
    candles: Option<Vec<JCandle>>,
    pool_points: Option<Vec<JPoint>>,
}

#[derive(Deserialize, Default)]
struct JMe {
    orders: Option<Connection<JOrder>>,
    margin: Option<Connection<JOwed>>,
    transfers: Option<TransferPage>,
    history: Option<Vec<JLine>>,
}

#[derive(Deserialize)]
struct Data {
    public: Option<JPublic>,
    me: Option<JMe>,
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

fn data(body: &[u8]) -> Result<Data, String> {
    let answer: Answer =
        serde_json::from_slice(body).map_err(|e| format!("the exchange's answer: {e}"))?;
    match (answer.data, answer.errors) {
        (Some(data), None) => Ok(data),
        (_, errors) => Err(format!(
            "the exchange refused the query: {}",
            errors.unwrap_or_default()
        )),
    }
}

fn public(body: &[u8]) -> Result<JPublic, String> {
    data(body)?
        .public
        .ok_or_else(|| "the exchange's answer has no public part".to_string())
}

fn me(body: &[u8]) -> Result<JMe, String> {
    data(body)?
        .me
        .ok_or_else(|| "the exchange's answer has no personal part".to_string())
}

fn missing(what: &str) -> String {
    format!("the exchange's answer has no {what}")
}

/// The answer of [`base_query`], read at `block`.
pub fn base(body: &[u8], block: u32) -> Result<Base, String> {
    let p = public(body)?;
    let markets = p.markets.ok_or_else(|| missing("markets"))?;
    Ok(Base {
        block,
        chain_time: markets
            .edges
            .iter()
            .filter_map(|e| e.node.day.as_ref().map(|d| d.start))
            .max()
            .unwrap_or(0),
        followed: true,
        max_levels: p.config.ok_or_else(|| missing("config"))?.max_levels,
        more: markets.page_info.has_next_page,
        markets: markets
            .edges
            .iter()
            .map(|e| (e.node.id, e.node.market()))
            .collect(),
    })
}

/// The answer of [`markets_query`]: the rows, and whether more exist.
pub fn markets(body: &[u8]) -> Result<(Vec<MarketP>, bool), String> {
    let p = public(body)?;
    let markets = p.markets.ok_or_else(|| missing("markets"))?;
    Ok((
        markets.edges.iter().map(|e| e.node.market()).collect(),
        markets.page_info.has_next_page,
    ))
}

fn levels(page: &Connection<JLevel>) -> Vec<(Rank, Gen)> {
    page.edges
        .iter()
        .map(|e| {
            (
                e.node.price.price().rank(),
                Gen {
                    generation: e.node.generation,
                    r: e.node.remaining,
                    s: e.node.shares,
                    acc: e.node.acc,
                },
            )
        })
        .collect()
}

/// The answer of [`open_query`], read at `block`; none: no such market.
pub fn open(body: &[u8], block: u32) -> Result<Option<Open>, String> {
    let p = public(body)?;
    let Some(market) = p.market else {
        return Ok(None);
    };
    let side = |page: Option<Connection<JLevel>>| -> Result<Side, String> {
        let page = page.ok_or_else(|| missing("book"))?;
        Ok(Side {
            levels: levels(&page).into_iter().collect(),
            more: page.page_info.has_next_page,
        })
    };
    let tape: BTreeMap<u64, Trade> = p
        .trades
        .ok_or_else(|| missing("trades"))?
        .iter()
        .map(|t| (t.seq, t.trade()))
        .collect();
    let config = p.config.ok_or_else(|| missing("config"))?;
    let two = market.two(config.open.ok_or_else(|| missing("config.open"))?)?;
    Ok(Some(Open {
        block,
        // (The clock's time is the time of the last action that named the market.)
        chain_time: tape
            .values()
            .map(|t| t.time)
            .chain(two.clock.map(|c| c.time))
            .max()
            .unwrap_or(0),
        pool_time: 0,
        followed: true,
        market: market.market(),
        max_levels: config.max_levels,
        min_take: config.min_take.ok_or_else(|| missing("config.minTake"))?,
        qp: market
            .quote_precision
            .ok_or_else(|| missing("market.quotePrecision"))?,
        sides: [side(p.bids)?, side(p.asks)?],
        tape,
        two,
        ..Open::default()
    }))
}

pub fn book_page(body: &[u8]) -> Result<(Vec<(Rank, Gen)>, bool), String> {
    let page = public(body)?.book.ok_or_else(|| missing("book"))?;
    Ok((levels(&page), page.page_info.has_next_page))
}

pub fn trades(body: &[u8]) -> Result<Vec<Trade>, String> {
    Ok(public(body)?
        .trades
        .ok_or_else(|| missing("trades"))?
        .iter()
        .map(JTrade::trade)
        .collect())
}

pub fn candles(body: &[u8]) -> Result<Vec<Candle>, String> {
    Ok(public(body)?
        .candles
        .ok_or_else(|| missing("candles"))?
        .iter()
        .map(JCandle::candle)
        .collect())
}

pub fn points(body: &[u8]) -> Result<Vec<Point>, String> {
    Ok(public(body)?
        .pool_points
        .ok_or_else(|| missing("poolPoints"))?
        .iter()
        .map(|r| Point {
            start: r.start,
            base: r.base,
            quote: r.quote,
            shares: r.shares,
            fee_base: r.fee_base,
            fee_quote: r.fee_quote,
        })
        .collect())
}

/// The answer of [`mine_query`], read at `block`: the part, and the cursor
/// of a further page of orders if there is one.
pub fn mine(body: &[u8], block: u32, user: u64) -> Result<(Mine, Option<String>), String> {
    let me = me(body)?;
    let orders = me.orders.ok_or_else(|| missing("orders"))?;
    let next = orders
        .page_info
        .has_next_page
        .then(|| orders.page_info.end_cursor.clone())
        .flatten();
    let margin = me.margin.ok_or_else(|| missing("margin"))?;
    let mut mine = Mine {
        block,
        followed: true,
        user,
        ..Mine::default()
    };
    for e in &margin.edges {
        mine.owed(e.node.row());
    }
    for e in &orders.edges {
        mine.put(e.node.order()?);
    }
    Ok((mine, next))
}

/// The answer of [`owed_query`]: one row a market in which the person owes
/// or has yet to hand over for a cover.
pub fn owed(body: &[u8]) -> Result<Vec<OwedRow>, String> {
    let margin = me(body)?.margin.ok_or_else(|| missing("margin"))?;
    Ok(margin.edges.iter().map(|e| e.node.row()).collect())
}

pub fn orders_page(body: &[u8]) -> Result<(Vec<MyOrder>, Option<String>), String> {
    let orders = me(body)?.orders.ok_or_else(|| missing("orders"))?;
    let next = orders
        .page_info
        .has_next_page
        .then(|| orders.page_info.end_cursor.clone())
        .flatten();
    let rows: Result<Vec<MyOrder>, String> = orders.edges.iter().map(|e| e.node.order()).collect();
    Ok((rows?, next))
}

/// The answer of [`order_left_query`]: whether a row came.
pub fn order_left(body: &[u8]) -> Result<bool, String> {
    let answer: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("the exchange's answer: {e}"))?;
    if !answer["errors"].is_null() {
        return Err(format!(
            "the exchange refused the query: {}",
            answer["errors"]
        ));
    }
    answer["data"]["me"]["orders"]["edges"]
        .as_array()
        .map(|rows| !rows.is_empty())
        .ok_or_else(|| missing("orders"))
}

pub fn transfers(body: &[u8]) -> Result<TransferPage, String> {
    me(body)?.transfers.ok_or_else(|| missing("transfers"))
}

/// The answer of [`lines_query`]: the lines, newest first; and how the
/// index stands, where a market was asked of.
pub fn lines(body: &[u8]) -> Result<(Vec<Line>, Option<Stand>), String> {
    let data = data(body)?;
    let rows = data
        .me
        .ok_or_else(|| "the exchange's answer has no personal part".to_string())?
        .history
        .ok_or_else(|| missing("history"))?;
    let stand = data.public.and_then(|p| {
        let indexed = p.indexed?;
        Some(Stand {
            handed: indexed.handed,
            done: indexed.done,
        })
    });
    let lines = rows
        .into_iter()
        .map(|l| {
            let kind = match l.kind.as_str() {
                "TOOK" => crate::history::Kind::Took,
                "PAID" => crate::history::Kind::Paid,
                "ENTERED" => crate::history::Kind::Entered,
                "EXITED" => crate::history::Kind::Exited,
                "BORROWED" => crate::history::Kind::Borrowed,
                "MOVED" => crate::history::Kind::Moved,
                other => return Err(format!("the exchange's answer: a line of kind {other}")),
            };
            // (A loan's line is of a token: the exchange says which.)
            if kind == crate::history::Kind::Borrowed && l.loan_token.is_none() {
                return Err(missing("history.loanToken"));
            }
            Ok(Line {
                n: l.n,
                kind,
                time: l.time,
                market: l.market,
                base_token: l.base_token,
                quote_token: l.quote_token,
                side: l.side,
                base: l.base,
                quote: l.quote,
                fee: l.fee,
                order: l.order,
                margin: match l.mode.as_str() {
                    "SPOT" => false,
                    "MARGIN" => true,
                    other => return Err(format!("the exchange's answer: a line of mode {other}")),
                },
                borrowed: l.borrowed,
                repaid: l.repaid,
                interest: l.interest,
                loan_token: l.loan_token,
                to: l.to,
            })
        })
        .collect::<Result<Vec<Line>, String>>()?;
    Ok((lines, stand))
}
