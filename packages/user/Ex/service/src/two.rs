//! THE PROTECTIONS (the exchange's second stage), over a [`World`]: the
//! parts that are open (rule 20), a market's figures (rule 21) and its
//! CLOCK (C1, C2, rule 19).
//!
//! The arithmetic is not written here: the average and the deviation are
//! `ex_model::clock`'s own functions, the tested model's integer for
//! integer. This file says when a market's clock is stepped, what is kept
//! and what is said.
//!
//! THE CLOCK STEP. A market's clock row is written at most once per market
//! and block time. `createMarket` writes it; after that the first action
//! of a later block that names the market (a take, an entry, a pool exit,
//! a placing, `poke`, `setParams` of the market) moves it BEFORE anything
//! else of its own, from the pool as the action found it: the pool stood
//! there for the whole gap, since every action that could have moved it
//! would have stepped the clock. The step runs whatever is open: an
//! average that started only when a part opened would be of no past.

use crate::rules::{Event, World, NO_MARKET, OVERFLOW, R};
use crate::tables::*;
use crate::MarginParams;
use ex_model::clock::{self, Deviation};
use ex_model::params as model;

/// The parts (rule 20): bits of `open` and of `built`.
pub mod part {
    /// The clock's protections of a pool leg: the speed limit and the surcharge.
    pub const BAND: u32 = 2;
    /// Margin, part 2: positions, steps and debts (`margin`).
    pub const MARGIN: u32 = 1;
    /// The gradual pool exit.
    pub const QUEUE: u32 = 32;
    /// Never closed again once open.
    pub const KEPT: u32 = BAND | QUEUE | MARGIN;
    /// WHAT THIS BUILD CONTAINS. Any other bit is `not built`.
    pub const BUILT: u32 = BAND | MARGIN;
}

impl MarginParams {
    /// The same figures as the model names them.
    pub fn model(&self) -> model::MarginParams {
        model::MarginParams {
            speed_ppm: self.speedPpm,
            slow_window: self.slowWindow,
            exit_rate_ppm: self.exitRatePpm,
            exit_day: self.exitDay,
            exit_gap_cap: self.exitGapCap,
            exit_generations_max: self.exitGenerationsMax,
            surcharge_cap_ppm: self.surchargeCapPpm,
            deviation_floor_ppm: self.deviationFloorPpm,
            pos: ex_model::margin::PositionParams {
                open_margin_ppm: self.openMarginPpm,
                maint_margin_ppm: self.maintMarginPpm,
                penalty_ppm: self.penaltyPpm,
                debt_limit_ppm: self.debtLimitPpm,
                step_cap_ppm: self.stepCapPpm,
                steps_max: self.stepsMax,
                min_borrow: self.minBorrow,
                rate_period: self.ratePeriod,
                rate_gain_ppm: self.rateGainPpm,
                rate_max_step_ppm: self.rateMaxStepPpm,
                rate_target_ppm: self.rateTargetPpm,
                rate_floor_ppm: self.rateFloorPpm,
                rate_ceiling_ppm: self.rateCeilingPpm,
                rate_initial_ppm: self.rateInitialPpm,
                rate_catchup_max: self.rateCatchupMax,
            },
            cover: ex_model::cover::CoverParams {
                cover_min: self.coverMin,
                chase_window: self.chaseWindow,
                sweep: self.sweep,
                rounding_atoms: self.roundingAtoms,
                rounding_debt: self.roundingDebt,
                collect_most: self.collectMost,
            },
        }
    }
    pub fn of(p: &model::MarginParams) -> MarginParams {
        MarginParams {
            speedPpm: p.speed_ppm,
            slowWindow: p.slow_window,
            exitRatePpm: p.exit_rate_ppm,
            exitDay: p.exit_day,
            exitGapCap: p.exit_gap_cap,
            exitGenerationsMax: p.exit_generations_max,
            surchargeCapPpm: p.surcharge_cap_ppm,
            deviationFloorPpm: p.deviation_floor_ppm,
            openMarginPpm: p.pos.open_margin_ppm,
            maintMarginPpm: p.pos.maint_margin_ppm,
            penaltyPpm: p.pos.penalty_ppm,
            debtLimitPpm: p.pos.debt_limit_ppm,
            stepCapPpm: p.pos.step_cap_ppm,
            stepsMax: p.pos.steps_max,
            minBorrow: p.pos.min_borrow,
            ratePeriod: p.pos.rate_period,
            rateGainPpm: p.pos.rate_gain_ppm,
            rateMaxStepPpm: p.pos.rate_max_step_ppm,
            rateTargetPpm: p.pos.rate_target_ppm,
            rateFloorPpm: p.pos.rate_floor_ppm,
            rateCeilingPpm: p.pos.rate_ceiling_ppm,
            rateInitialPpm: p.pos.rate_initial_ppm,
            rateCatchupMax: p.pos.rate_catchup_max,
            coverMin: p.cover.cover_min,
            chaseWindow: p.cover.chase_window,
            sweep: p.cover.sweep,
            roundingAtoms: p.cover.rounding_atoms,
            roundingDebt: p.cover.rounding_debt,
            collectMost: p.cover.collect_most,
        }
    }
    /// The build's own defaults: the model's.
    pub fn defaults() -> MarginParams {
        MarginParams::of(&model::MarginParams::default())
    }
}

/// The protections' one row where nobody has written it.
pub fn config2_default() -> Config2Row {
    Config2Row {
        open: 0,
        defaults: MarginParams::defaults(),
    }
}

/// Whether a part is open.
pub fn is_open<W: World>(w: &mut W, part: u32) -> bool {
    w.config2().open & part != 0
}

/// A market's figures: its own row, or the defaults where it has none yet.
pub fn params_of<W: World>(w: &mut W, market: u32) -> MarginParams {
    match w.params(market) {
        Some(p) => p,
        None => w.config2().defaults,
    }
}

/// 9b, THE SPEED LIMIT of a pool of kept product `k`: `[base, quote]`,
/// the reserve of the token handed in at which the pool stops, a sell at
/// the first and a buy at the second. None: a speed of 0, no limit.
pub fn stops(k: u128, slow: i64, speed: u32) -> Option<[u64; 2]> {
    (speed != 0).then(|| clock::stops(k, slow, speed))
}

/// THE TWO LIMITS as a page is told them: `[sellLimit, buyLimit]`, the
/// pool's base reserve at which a sell's pool leg stops and its quote
/// reserve at which a buy's does; 0 and 0 while the protections are
/// closed (`open`: the parts open) or the market's speed is 0.
pub fn limits(open: u32, k: u128, c: &ClockRow, p: &MarginParams) -> [u64; 2] {
    if open & part::BAND == 0 {
        return [0, 0];
    }
    stops(k, c.slow, p.speedPpm).unwrap_or([0, 0])
}

/// A market's surcharge pots: its row, or nothing of either token.
pub fn pot_of<W: World>(w: &mut W, market: u32) -> SurchargeRow {
    w.surcharge(market).unwrap_or(SurchargeRow {
        market,
        base: 0,
        quote: 0,
    })
}

/// The deviation's three figures of a clock row.
pub fn deviation(c: &ClockRow) -> Deviation {
    Deviation {
        variance: c.variance,
        sample: c.sample,
        sum: c.sum,
    }
}

/// ONE DEVIATION of a market, in the units of `lq` (log2 of the price,
/// times 2^32): what the surcharge's bands are measured in.
pub fn one_deviation(c: &ClockRow, p: &MarginParams) -> u64 {
    deviation(c).one(p.deviationFloorPpm)
}

/// A market without its clock row: `createMarket` writes one, so no
/// market is without. Met, the action fails by this name; nothing is
/// repaired.
pub const NO_CLOCK: &str = "fault: clock";

/// Rule 3's part: the new market's figures are the defaults, its average
/// the pool's own price, no variance. Events 16 and 8.
pub fn created<W: World>(w: &mut W, p: &PoolRow, now: u32) -> R<()> {
    if p.x == 0 || p.y == 0 {
        return Err(OVERFLOW);
    }
    let params = w.config2().defaults;
    w.put_params(p.id, &params);
    let d = Deviation::at(p.x, p.y, now);
    let c = ClockRow {
        market: p.id,
        time: now,
        slow: clock::slow_at(p.x, p.y),
        variance: d.variance,
        sample: d.sample,
        sum: d.sum,
    };
    w.put_clock(&c);
    w.emit(Event::ParamsChanged(p.id, params));
    w.emit(Event::ClockChanged(c));
    Ok(())
}

/// C1, without its event: the row as the step left it, where it moved.
fn step<W: World>(w: &mut W, p: &PoolRow, now: u32) -> R<Option<ClockRow>> {
    let mut c = w.clock(p.id).ok_or(NO_CLOCK)?;
    // ONCE per market and block time.
    if now <= c.time {
        return Ok(None);
    }
    // The average is a logarithm of the two reserves: of an emptied one
    // there is none. (No rule empties a reserve: stage 1 keeps an atom.)
    if p.x == 0 || p.y == 0 {
        return Err(OVERFLOW);
    }
    let params = params_of(w, p.id);
    let dt = now - c.time;
    // C2: toward the price the last action of an earlier block left.
    c.slow = clock::slow_after(c.slow, p.x, p.y, params.slowWindow, dt);
    let d = deviation(&c).after(p.x, p.y, c.time, now);
    (c.variance, c.sample, c.sum) = (d.variance, d.sample, d.sum);
    c.time = now;
    w.put_clock(&c);
    Ok(Some(c))
}

/// C1, THE CLOCK STEP of the market whose pool is `p`, at `now`: before
/// anything else of an action that names the market. Event 8 where the
/// clock moved. It sends no transfer.
pub fn clock_step<W: World>(w: &mut W, p: &PoolRow, now: u32) -> R<bool> {
    let moved = step(w, p, now)?;
    if let Some(c) = moved {
        w.emit(Event::ClockChanged(c));
    }
    Ok(moved.is_some())
}

/// Rule 19: the clock step and nothing else.
pub fn poke<W: World>(w: &mut W, market: u32) -> R<()> {
    let p = w.pool(market).ok_or(NO_MARKET)?;
    let now = w.now();
    if clock_step(w, &p, now)? {
        // Margin, part 2: interest and the rate's periods (event 11).
        if let Some(mut debts) = crate::margin::clock_rows(w, &p, now, true)? {
            debts.write(w);
        }
    }
    crate::margin::cover_check(w, market)
}

/// Rule 20.
pub fn set_open<W: World>(w: &mut W, bits: u32) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    if bits & !part::BUILT != 0 {
        return Err("not built");
    }
    let mut c = w.config2();
    if c.open & part::KEPT & !bits != 0 {
        return Err("missing part");
    }
    // Margin needs the clock's protections.
    if bits & part::MARGIN != 0 && bits & part::BAND == 0 {
        return Err("missing part");
    }
    c.open = bits;
    w.put_config2(&c);
    w.emit(Event::OpenChanged(bits, part::BUILT));
    Ok(())
}

/// Rule 21.
pub fn set_params<W: World>(w: &mut W, market: u32, params: MarginParams) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    let pool = match market {
        0 => None,
        id => Some(w.pool(id).ok_or(NO_MARKET)?),
    };
    if !params.model().valid() {
        return Err("bad params");
    }
    let Some(pool) = pool else {
        let mut c = w.config2();
        c.defaults = params;
        w.put_config2(&c);
        w.emit(Event::ParamsChanged(0, params));
        return Ok(());
    };
    // The clock step first, with the old figures; its event after 16.
    let now = w.now();
    let moved = step(w, &pool, now)?;
    // Margin, part 2: the step's interest and rate, with the old figures too.
    let debts = match moved {
        Some(_) => crate::margin::clock_rows(w, &pool, now, true)?,
        None => None,
    };
    w.put_params(market, &params);
    w.emit(Event::ParamsChanged(market, params));
    if let Some(c) = moved {
        w.emit(Event::ClockChanged(c));
    }
    if let Some(mut debts) = debts {
        debts.write(w);
    }
    crate::margin::cover_check(w, market)
}
