//! Stage 2: `MarginParams` (actions-2.md P) and the bits of rule 20.
//!
//! EVERY number of stage 2 is a field here; no rule of stage 2 holds a
//! number of its own. The defaults below are "the service's defaults" that
//! `createMarket` copies; rule 21 changes them. The limits of rule 21
//! itself (`bad params`) are the only other numbers, in `valid`.

use crate::fault::{Fault, Faults};

/// The parts of stage 2 (rule 20): bits of `Config.open` and `Config.built`.
pub mod bit {
    pub const MARGIN: u32 = 1;
    pub const BAND: u32 = 2;
    pub const BORROW: u32 = 4;
    pub const COVER: u32 = 8;
    pub const LEND: u32 = 16;
    pub const QUEUE: u32 = 32;
    pub const DISCIPLINE: u32 = 64;
    pub const SUPPORT: u32 = 128;
    pub const CLOSE: u32 = 256;
    pub const REST: u32 = 512;
    pub const ALL: u32 = 1023;
    /// Never cleared once set.
    pub const KEPT: u32 = MARGIN | BAND | COVER | QUEUE;
    /// What THIS build of the model contains: 2a, 2b, 2c, 2d, 2f. (BORROW
    /// opens only with COVER, rule 20: 2c and 2d come to a build together.)
    pub const BUILT: u32 = MARGIN | BAND | BORROW | COVER | QUEUE;
}

pub const PPM: u64 = 1_000_000;
pub const YEAR: u64 = 31_536_000;

/// One per market. The field order is `service-2.schema`'s `MarginParams`
/// (the order event 16 carries them in).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarginParams {
    pub creation_margin_ppm: u32,
    pub maintenance_margin_ppm: u32,
    pub speed_ppm: u32,
    pub slow_window: u32,
    pub util_target_ppm: u32,
    pub debt_limit_ppm: u32,
    pub rate_period: u32,
    pub rate_gain_ppm: u32,
    pub rate_max_up_ppm: u32,
    pub rate_max_down_ppm: u32,
    pub rate_floor_ppm: u32,
    pub rate_ceiling_ppm: u32,
    pub rate_initial_ppm: u32,
    pub rate_steps_max: u32,
    pub accrue_max: u32,
    pub equity_cut_ppm: u32,
    pub min_debt_ppm: u32,
    pub min_lend_ppm: u32,
    pub position_cap_ppm: u32,
    pub protect_weakest: bool,
    /// Run 5 (the coordinator's 21:00 decision, point 5): THE LEAST POSITION, in ATOMS: a
    /// position that owes holds at least this many atoms of its collateral and owes at least
    /// this many atoms (M4, K3). Its floor: `least_position_floor`.
    pub min_position: u32,
    pub penalty_ppm: u32,
    pub cover_reward_ppm: u32,
    pub cover_step_ppm: u32,
    pub covers_per_action: u32,
    pub cover_max: u32,
    pub cover_levels_max: u32,
    pub edge_walk_max: u32,
    pub earn_step: u32,
    pub notice_secs: u32,
    pub exit_rate_ppm: u32,
    pub exit_day: u32,
    pub exit_gap_cap: u32,
    /// Rule 18: the most generations of the exit queue that may hold waiting shares at once.
    pub exit_generations_max: u32,
    pub surcharge_cap_ppm: u32,
    pub nochase_window: u32,
    pub support_factor_ppm: u32,
    pub support_share_ppm: u32,
}

impl Default for MarginParams {
    /// actions-2.md P, the column "Default".
    fn default() -> MarginParams {
        MarginParams {
            creation_margin_ppm: 1_250_000,
            maintenance_margin_ppm: 1_055_000,
            // Run 4 (the coordinator's (ii)): 2.5% a block. It was 50,000.
            speed_ppm: 25_000,
            slow_window: 600,
            util_target_ppm: 105_573,
            debt_limit_ppm: 500_000,
            rate_period: 3_600,
            rate_gain_ppm: 125_000,
            rate_max_up_ppm: 50_000,
            rate_max_down_ppm: 50_000,
            rate_floor_ppm: 5_000,
            rate_ceiling_ppm: 5_000_000,
            rate_initial_ppm: 50_000,
            rate_steps_max: 512,
            accrue_max: 3_600,
            equity_cut_ppm: 250_000,
            min_debt_ppm: 100,
            min_lend_ppm: 1_000,
            position_cap_ppm: 0,
            protect_weakest: false,
            // The floor at these defaults is 8,355 (`least_position_floor`).
            min_position: 10_000,
            penalty_ppm: 1_000,
            cover_reward_ppm: 500_000,
            cover_step_ppm: 100_000,
            covers_per_action: 2,
            cover_max: 8,
            cover_levels_max: 8,
            edge_walk_max: 32,
            earn_step: 4,
            notice_secs: 86_400,
            exit_rate_ppm: 50_000,
            exit_day: 86_400,
            exit_gap_cap: 600,
            exit_generations_max: 8,
            surcharge_cap_ppm: 0,
            nochase_window: 0,
            support_factor_ppm: 1_000_000,
            support_share_ppm: 500_000,
        }
    }
}

/// One field: its name in the schema (camel case), and its value as a number.
pub type Field = (&'static str, u64);

impl MarginParams {
    /// Every field in the schema's order; `protectWeakest` as 0 or 1.
    pub fn fields(&self) -> [Field; 38] {
        [
            ("creationMarginPpm", self.creation_margin_ppm as u64),
            ("maintenanceMarginPpm", self.maintenance_margin_ppm as u64),
            ("speedPpm", self.speed_ppm as u64),
            ("slowWindow", self.slow_window as u64),
            ("utilTargetPpm", self.util_target_ppm as u64),
            ("debtLimitPpm", self.debt_limit_ppm as u64),
            ("ratePeriod", self.rate_period as u64),
            ("rateGainPpm", self.rate_gain_ppm as u64),
            ("rateMaxUpPpm", self.rate_max_up_ppm as u64),
            ("rateMaxDownPpm", self.rate_max_down_ppm as u64),
            ("rateFloorPpm", self.rate_floor_ppm as u64),
            ("rateCeilingPpm", self.rate_ceiling_ppm as u64),
            ("rateInitialPpm", self.rate_initial_ppm as u64),
            ("rateStepsMax", self.rate_steps_max as u64),
            ("accrueMax", self.accrue_max as u64),
            ("equityCutPpm", self.equity_cut_ppm as u64),
            ("minDebtPpm", self.min_debt_ppm as u64),
            ("minLendPpm", self.min_lend_ppm as u64),
            ("positionCapPpm", self.position_cap_ppm as u64),
            ("protectWeakest", self.protect_weakest as u64),
            ("minPosition", self.min_position as u64),
            ("penaltyPpm", self.penalty_ppm as u64),
            ("coverRewardPpm", self.cover_reward_ppm as u64),
            ("coverStepPpm", self.cover_step_ppm as u64),
            ("coversPerAction", self.covers_per_action as u64),
            ("coverMax", self.cover_max as u64),
            ("coverLevelsMax", self.cover_levels_max as u64),
            ("edgeWalkMax", self.edge_walk_max as u64),
            ("earnStep", self.earn_step as u64),
            ("noticeSecs", self.notice_secs as u64),
            ("exitRatePpm", self.exit_rate_ppm as u64),
            ("exitDay", self.exit_day as u64),
            ("exitGapCap", self.exit_gap_cap as u64),
            ("exitGenerationsMax", self.exit_generations_max as u64),
            ("surchargeCapPpm", self.surcharge_cap_ppm as u64),
            ("nochaseWindow", self.nochase_window as u64),
            ("supportFactorPpm", self.support_factor_ppm as u64),
            ("supportSharePpm", self.support_share_ppm as u64),
        ]
    }

    /// Sets one field by its schema name. False: no such field, or the
    /// value does not fit it.
    pub fn set(&mut self, name: &str, v: u64) -> bool {
        let Ok(n) = u32::try_from(v) else {
            return false;
        };
        let slot = match name {
            "creationMarginPpm" => &mut self.creation_margin_ppm,
            "maintenanceMarginPpm" => &mut self.maintenance_margin_ppm,
            "speedPpm" => &mut self.speed_ppm,
            "slowWindow" => &mut self.slow_window,
            "utilTargetPpm" => &mut self.util_target_ppm,
            "debtLimitPpm" => &mut self.debt_limit_ppm,
            "ratePeriod" => &mut self.rate_period,
            "rateGainPpm" => &mut self.rate_gain_ppm,
            "rateMaxUpPpm" => &mut self.rate_max_up_ppm,
            "rateMaxDownPpm" => &mut self.rate_max_down_ppm,
            "rateFloorPpm" => &mut self.rate_floor_ppm,
            "rateCeilingPpm" => &mut self.rate_ceiling_ppm,
            "rateInitialPpm" => &mut self.rate_initial_ppm,
            "rateStepsMax" => &mut self.rate_steps_max,
            "accrueMax" => &mut self.accrue_max,
            "equityCutPpm" => &mut self.equity_cut_ppm,
            "minDebtPpm" => &mut self.min_debt_ppm,
            "minPosition" => &mut self.min_position,
            "minLendPpm" => &mut self.min_lend_ppm,
            "positionCapPpm" => &mut self.position_cap_ppm,
            "protectWeakest" => {
                self.protect_weakest = n != 0;
                return n <= 1;
            }
            "penaltyPpm" => &mut self.penalty_ppm,
            "coverRewardPpm" => &mut self.cover_reward_ppm,
            "coverStepPpm" => &mut self.cover_step_ppm,
            "coversPerAction" => &mut self.covers_per_action,
            "coverMax" => &mut self.cover_max,
            "coverLevelsMax" => &mut self.cover_levels_max,
            "edgeWalkMax" => &mut self.edge_walk_max,
            "earnStep" => &mut self.earn_step,
            "noticeSecs" => &mut self.notice_secs,
            "exitRatePpm" => &mut self.exit_rate_ppm,
            "exitDay" => &mut self.exit_day,
            "exitGapCap" => &mut self.exit_gap_cap,
            "exitGenerationsMax" => &mut self.exit_generations_max,
            "surchargeCapPpm" => &mut self.surcharge_cap_ppm,
            "nochaseWindow" => &mut self.nochase_window,
            "supportFactorPpm" => &mut self.support_factor_ppm,
            "supportSharePpm" => &mut self.support_share_ppm,
            _ => return false,
        };
        *slot = n;
        true
    }

    /// Rule 21: `bad params` unless every condition of actions-2.md
    /// section 1 holds. `max_levels` is the service's (N7).
    /// (Run 5, the coordinator's 21:00 decision, point 4: `holds` is part of
    /// rule 21.) The tie that keeps "no default" (I16): where
    /// borrowing is possible the band is on, and the cushion times the part
    /// of the reserve that is NOT lent at the debt limit is at least 1.1
    /// times the speed limit:
    /// `(maintenance_margin_ppm - 1,000,000) * (1,000,000 - debt_limit_ppm) * 10 >= speed_ppm * 11 * 1,000,000`.
    /// And the most one clock step can charge is small against the cushion:
    /// `rate_ceiling_ppm * accrue_max * 10 <= (maintenance_margin_ppm - 1,000,000) * YEAR`.
    /// (With a part `u` of the reserve lent, the price after every debt is
    /// covered moves `1 / (1 - u)` times as far as the average does.)
    pub fn holds(&self) -> bool {
        self.holds_but(Faults::NONE)
    }

    /// Rule 21's tie (run 5, the coordinator's 21:00 decision, point 4), line by line;
    /// `f`: the planted faults that let a line through.
    pub fn holds_but(&self, f: Faults) -> bool {
        let cushion = (self.maintenance_margin_ppm as u128).saturating_sub(PPM as u128);
        self.debt_limit_ppm == 0
            || ((self.speed_ppm >= 1 || f.has(Fault::TieBandOff))
                && (cushion * (PPM as u128).saturating_sub(self.debt_limit_ppm as u128) * 10
                    >= self.speed_ppm as u128 * 11 * PPM as u128
                    || f.has(Fault::CushionNotTied))
                // One clock step's interest at the ceiling is at most a tenth of the cushion.
                && (self.rate_ceiling_ppm as u128 * self.accrue_max as u128 * 10
                    <= cushion * YEAR as u128
                    || f.has(Fault::TieInterest))
                // Point 5: the least position is at least what rounding can eat.
                && (self
                    .least_position_floor()
                    .is_some_and(|floor| self.min_position as u64 >= floor)
                    || f.has(Fault::LeastUnderFloor)))
    }

    /// Run 5 (the coordinator's 21:00 decision, point 5): what of the cushion the tie's
    /// other two lines leave for rounding, in ppm:
    /// `(maintenance_margin_ppm - 1,000,000) - ceil(speed_ppm * 1,000,000 / (1,000,000 - debt_limit_ppm)) - ceil(rate_ceiling_ppm * accrue_max / YEAR)`
    /// (the cushion, less the furthest the price after every cover can move in a block,
    /// less the most one clock step charges); 0 when nothing is left.
    pub fn rounding_slack_ppm(&self) -> u64 {
        let cushion = (self.maintenance_margin_ppm as u64).saturating_sub(PPM);
        let free = PPM.saturating_sub(self.debt_limit_ppm as u64).max(1);
        let band = (self.speed_ppm as u64 * PPM).div_ceil(free);
        let step = (self.rate_ceiling_ppm as u64 * self.accrue_max as u64).div_ceil(YEAR);
        cushion.saturating_sub(band).saturating_sub(step)
    }

    /// The floor of `min_position`: THE ATOMS ONE COVER STEP CAN LOSE TO ROUNDING,
    /// `4 * cover_levels_max + 5`, against the slack: `ceil((4 * cover_levels_max + 5) *
    /// 1,000,000 / rounding_slack_ppm)`. A step makes at most `cover_levels_max` level legs
    /// and a pool leg before each and after the last (`2 * cover_levels_max + 1` legs); a
    /// leg rounds twice against the position, each time by less than an atom (selling: the
    /// proceeds down, the fee up; buying: the cost up, the fee up); the repayment rounds
    /// twice (the shares burnt down, what they are worth down) and the debt itself is
    /// counted up (M2): `2 * (2 * cover_levels_max + 1) + 3`. With at least the least on
    /// each side an atom is at most `1 / min_position` of the position, so all of them
    /// together are within the slack. None: no slack (no least is enough).
    pub fn least_position_floor(&self) -> Option<u64> {
        if self.debt_limit_ppm == 0 {
            return Some(0);
        }
        let slack = self.rounding_slack_ppm();
        (slack > 0).then(|| ((4 * self.cover_levels_max as u64 + 5) * PPM).div_ceil(slack))
    }

    pub fn valid(&self, max_levels: u32, f: Faults) -> bool {
        let p = self;
        let million = PPM as u32;
        // The margin is tied to the speed limit: the cushion is at least 1.1 times it.
        let tied =
            (p.maintenance_margin_ppm as u64).saturating_sub(PPM) * 10 >= p.speed_ppm as u64 * 11;
        p.creation_margin_ppm >= p.maintenance_margin_ppm
            && p.maintenance_margin_ppm >= million
            && (tied || f.has(Fault::CushionNotTied))
            && p.debt_limit_ppm <= 900_000
            && p.rate_floor_ppm >= 1
            && p.rate_floor_ppm <= p.rate_initial_ppm
            && p.rate_initial_ppm <= p.rate_ceiling_ppm
            && p.rate_ceiling_ppm <= 100_000_000
            && p.rate_period >= 1
            && p.slow_window >= 1
            && p.exit_day >= 1
            && p.exit_rate_ppm <= million
            && (1..=32).contains(&p.exit_generations_max)
            && (1..=million).contains(&p.cover_step_ppm)
            // Run 5 (the coordinator's 22:30 decision, G): at least one cover step an action.
            // PLANTED (CoversNone): 0 is taken.
            && ((1..=8).contains(&p.covers_per_action)
                || (p.covers_per_action == 0 && f.has(Fault::CoversNone)))
            && p.cover_max <= 32
            && (1..=max_levels).contains(&p.cover_levels_max)
            && (1..=256).contains(&p.edge_walk_max)
            && (1..=32).contains(&p.earn_step)
            && p.rate_steps_max <= 4_096
            // C3 divides by it (A2, run 2).
            && p.util_target_ppm >= 1
            // Every `_ppm` not named above.
            && [p.util_target_ppm, p.rate_gain_ppm, p.rate_max_up_ppm, p.rate_max_down_ppm, p.equity_cut_ppm, p.min_debt_ppm, p.min_lend_ppm, p.position_cap_ppm, p.penalty_ppm, p.cover_reward_ppm, p.surcharge_cap_ppm, p.support_factor_ppm, p.support_share_ppm]
                .iter()
                .all(|v| *v <= million)
    }
}
