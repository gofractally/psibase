//! STAGE 2 (`mocks/trade/build2/actions-2.md` section 1, P): the parts of
//! rule 20 and `MarginParams`.
//!
//! EVERY number of stage 2 is a field of `MarginParams`: no rule holds a
//! number of its own. The numbers in this file are the table's column
//! "Default" ([`MarginParams::DEFAULTS`], what the service's defaults are
//! until rule 21 sets them) and rule 21's own limits ([`MarginParams::valid`]).

/// The parts of stage 2 (rule 20): bits of `open` and of `built`.
pub mod part {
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
    /// Never cleared once set.
    pub const KEPT: u32 = MARGIN | BAND | COVER | QUEUE;
    /// WHAT THIS BUILD CONTAINS: 2a (the margin account), 2b (the clock
    /// and the band), 2c (the debt), 2d (the covers), 2e (lend orders)
    /// and 2f (the exit queue). Any other bit is `not built`: what comes
    /// after the queue is not here.
    pub const BUILT: u32 = MARGIN | BAND | BORROW | COVER | LEND | QUEUE;
}

pub const PPM: u32 = 1_000_000;
/// Seconds: what a rate of a year is charged over (C4), and rule 21's tie.
pub const YEAR: u64 = 31_536_000;

/// P: one per market, copied from the service's defaults at
/// `createMarket`, changed only by rule 21. The fields are
/// `service-2.schema`'s, in its order (the order event 16 carries them in).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MarginParams {
    pub creationMarginPpm: u32,
    pub maintenanceMarginPpm: u32,
    /// The band (9b); 0: off.
    pub speedPpm: u32,
    /// Seconds (C2).
    pub slowWindow: u32,
    pub utilTargetPpm: u32,
    pub debtLimitPpm: u32,
    pub ratePeriod: u32,
    pub rateGainPpm: u32,
    pub rateMaxUpPpm: u32,
    pub rateMaxDownPpm: u32,
    pub rateFloorPpm: u32,
    pub rateCeilingPpm: u32,
    pub rateInitialPpm: u32,
    pub rateStepsMax: u32,
    pub accrueMax: u32,
    pub equityCutPpm: u32,
    pub minDebtPpm: u32,
    pub minLendPpm: u32,
    pub positionCapPpm: u32,
    pub protectWeakest: bool,
    /// THE LEAST POSITION, in ATOMS of either token of the market (not ppm):
    /// a position that owes holds and owes at least this much (M4 (h)). Its
    /// floor is the tie's fourth line ([`MarginParams::least_position_floor`]).
    pub minPosition: u32,
    pub penaltyPpm: u32,
    pub coverRewardPpm: u32,
    /// The cover steps one action makes before its own legs (K1): at least
    /// one (rule 21).
    pub coversPerAction: u32,
    pub coverMax: u32,
    pub coverLevelsMax: u32,
    pub edgeWalkMax: u32,
    pub earnStep: u32,
    pub noticeSecs: u32,
    pub exitRatePpm: u32,
    pub exitDay: u32,
    pub exitGapCap: u32,
    /// Rule 18 (g): the most queue generations with shares waiting at once.
    pub exitGenerationsMax: u32,
    pub surchargeCapPpm: u32,
    pub nochaseWindow: u32,
    pub supportFactorPpm: u32,
    pub supportSharePpm: u32,
}

impl MarginParams {
    /// The column "Default" of the table P (`speedPpm` as the line of
    /// run 4 has it: 2.5% a block).
    pub const DEFAULTS: MarginParams = MarginParams {
        creationMarginPpm: 1_250_000,
        maintenanceMarginPpm: 1_055_000,
        speedPpm: 25_000,
        slowWindow: 600,
        utilTargetPpm: 105_573,
        debtLimitPpm: 500_000,
        ratePeriod: 3_600,
        rateGainPpm: 125_000,
        rateMaxUpPpm: 50_000,
        rateMaxDownPpm: 50_000,
        rateFloorPpm: 5_000,
        rateCeilingPpm: 5_000_000,
        rateInitialPpm: 50_000,
        rateStepsMax: 512,
        accrueMax: 3_600,
        equityCutPpm: 250_000,
        minDebtPpm: 100,
        minLendPpm: 1_000,
        positionCapPpm: 0,
        protectWeakest: false,
        // Its floor at these defaults is 8,355.
        minPosition: 10_000,
        penaltyPpm: 1_000,
        coverRewardPpm: 500_000,
        coversPerAction: 2,
        coverMax: 8,
        coverLevelsMax: 8,
        edgeWalkMax: 32,
        earnStep: 4,
        noticeSecs: 86_400,
        exitRatePpm: 50_000,
        exitDay: 86_400,
        exitGapCap: 600,
        exitGenerationsMax: 8,
        surchargeCapPpm: 0,
        nochaseWindow: 0,
        supportFactorPpm: 1_000_000,
        supportSharePpm: 500_000,
    };

    /// Rule 21: `bad params` unless every condition of section 1 holds: the
    /// bounds, and the tie ([`MarginParams::tied`]).
    /// `max_levels` is the service's level limit as it stands (N7).
    pub fn valid(&self, max_levels: u32) -> bool {
        self.bounded(max_levels) && self.tied()
    }

    /// THE TIE of rule 21 (what keeps "no default"), asked where anything
    /// can be borrowed (`debt_limit_ppm > 0`). Equality is allowed.
    /// (1) The band is on.
    /// (2) The cushion times the part of the reserve that is NOT lent at
    ///     the debt limit is at least 1.1 times the speed limit.
    /// (3) What one clock step can charge at the rate's ceiling is at most
    ///     a tenth of the cushion.
    /// (4) The least position is at least its floor.
    pub fn tied(&self) -> bool {
        let p = self;
        let cushion = (p.maintenanceMarginPpm as u128).saturating_sub(PPM as u128);
        p.debtLimitPpm == 0
            || (p.speedPpm >= 1
                && cushion * (PPM as u128).saturating_sub(p.debtLimitPpm as u128) * 10
                    >= p.speedPpm as u128 * 11 * PPM as u128
                && p.rateCeilingPpm as u128 * p.accrueMax as u128 * 10 <= cushion * YEAR as u128
                && p.least_position_floor()
                    .is_some_and(|floor| p.minPosition as u64 >= floor))
    }

    /// What of the cushion the tie's lines (2) and (3) leave for rounding,
    /// in ppm: the cushion, less the furthest the price after every cover
    /// can move in a block, less the most one clock step charges; 0 when
    /// nothing is left.
    pub fn rounding_slack_ppm(&self) -> u64 {
        let p = self;
        let cushion = (p.maintenanceMarginPpm as u64).saturating_sub(PPM as u64);
        let free = (PPM as u64).saturating_sub(p.debtLimitPpm as u64).max(1);
        let band = (p.speedPpm as u64 * PPM as u64).div_ceil(free);
        let step = (p.rateCeilingPpm as u64 * p.accrueMax as u64).div_ceil(YEAR);
        cushion.saturating_sub(band).saturating_sub(step)
    }

    /// The floor of `min_position`: the atoms one cover step can lose to
    /// rounding, `4 * cover_levels_max + 5`, against the slack. None: no
    /// slack, so no least is enough.
    pub fn least_position_floor(&self) -> Option<u64> {
        if self.debtLimitPpm == 0 {
            return Some(0);
        }
        let slack = self.rounding_slack_ppm();
        (slack > 0).then(|| ((4 * self.coverLevelsMax as u64 + 5) * PPM as u64).div_ceil(slack))
    }

    /// Rule 21's bounds: every condition of section 1 but the tie.
    fn bounded(&self, max_levels: u32) -> bool {
        let p = self;
        p.creationMarginPpm >= p.maintenanceMarginPpm
            && p.maintenanceMarginPpm >= PPM
            // The margin is tied to the speed limit: the cushion is at least 1.1 times it.
            && (p.maintenanceMarginPpm - PPM) as u64 * 10 >= p.speedPpm as u64 * 11
            && p.debtLimitPpm <= 900_000
            && p.rateFloorPpm >= 1
            && p.rateFloorPpm <= p.rateInitialPpm
            && p.rateInitialPpm <= p.rateCeilingPpm
            && p.rateCeilingPpm <= 100_000_000
            && p.ratePeriod >= 1
            && p.slowWindow >= 1
            && p.exitDay >= 1
            && p.exitRatePpm <= PPM
            // At least one cover step an action: a market where anything can be
            // owed is never one where nobody is covered.
            && (1..=8).contains(&p.coversPerAction)
            && p.coverMax <= 32
            && (1..=max_levels).contains(&p.coverLevelsMax)
            && (1..=256).contains(&p.edgeWalkMax)
            && (1..=32).contains(&p.earnStep)
            && p.rateStepsMax <= 4_096
            && (1..=32).contains(&p.exitGenerationsMax)
            // C3 divides by it.
            && p.utilTargetPpm >= 1
            // Every `_ppm` not named above.
            && [
                p.utilTargetPpm,
                p.rateGainPpm,
                p.rateMaxUpPpm,
                p.rateMaxDownPpm,
                p.equityCutPpm,
                p.minDebtPpm,
                p.minLendPpm,
                p.positionCapPpm,
                p.penaltyPpm,
                p.coverRewardPpm,
                p.surchargeCapPpm,
                p.supportFactorPpm,
                p.supportSharePpm,
            ]
            .iter()
            .all(|v| *v <= PPM)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults are a market's parameters as they are: rule 21 accepts
    /// them. The line before the tie (the cushion at least 1.1 times the
    /// speed limit, whatever the debt limit) is at its edge where the text
    /// says, shown where nothing can be borrowed so that the tie is silent.
    #[test]
    fn the_defaults_are_accepted_and_the_tie_is_at_its_edge_where_the_text_says() {
        let d = MarginParams::DEFAULTS;
        assert!(d.valid(32));
        let unlent = MarginParams {
            debtLimitPpm: 0,
            ..d
        };
        // With the default margin a speed of 50,000 stands on the line; one more is refused.
        assert!(MarginParams {
            speedPpm: 50_000,
            ..unlent
        }
        .valid(32));
        assert!(!MarginParams {
            speedPpm: 50_001,
            ..unlent
        }
        .valid(32));
        // With the default speed the least maintenance margin is 1,027,500.
        assert!(MarginParams {
            maintenanceMarginPpm: 1_027_500,
            ..unlent
        }
        .valid(32));
        assert!(!MarginParams {
            maintenanceMarginPpm: 1_027_499,
            ..unlent
        }
        .valid(32));
        // At least one cover step an action, at most eight.
        assert!(!MarginParams {
            coversPerAction: 0,
            ..d
        }
        .valid(32));
        assert!(MarginParams {
            coversPerAction: 1,
            ..d
        }
        .valid(32));
        assert!(MarginParams {
            coversPerAction: 8,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            coversPerAction: 9,
            ..d
        }
        .valid(32));
        // `cover_levels_max` is tested against the level limit as it stands.
        assert!(!MarginParams {
            coverLevelsMax: 8,
            ..d
        }
        .valid(7));
    }

    /// The tie, line by line, at the figures of `actions-2.md` rule 21.
    #[test]
    fn the_tie_holds_where_anything_can_be_borrowed_and_each_line_has_its_edge() {
        let d = MarginParams::DEFAULTS;
        // (1) The band is on where anything can be borrowed.
        assert!(!MarginParams { speedPpm: 0, ..d }.valid(32));
        assert!(MarginParams { speedPpm: 1, ..d }.valid(32));
        assert!(MarginParams {
            speedPpm: 0,
            debtLimitPpm: 0,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            speedPpm: 0,
            debtLimitPpm: 1,
            ..d
        }
        .valid(32));
        // (2) The defaults stand ON it: 55,000 * 500,000 * 10 = 25,000 * 11 * 1,000,000.
        assert!(!MarginParams {
            speedPpm: 25_001,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            maintenanceMarginPpm: 1_054_999,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            debtLimitPpm: 500_001,
            ..d
        }
        .valid(32));
        // (3) With a speed of 20,000 (so that (4) has slack): `accrue_max` up to 34,689.
        let slower = MarginParams {
            speedPpm: 20_000,
            ..d
        };
        assert!(MarginParams {
            accrueMax: 34_689,
            ..slower
        }
        .valid(32));
        assert!(!MarginParams {
            accrueMax: 34_690,
            ..slower
        }
        .valid(32));
        // (4) The slack of the defaults is 55,000 - 50,000 - 571; 37 atoms a step.
        assert_eq!(d.rounding_slack_ppm(), 4_429);
        assert_eq!(d.least_position_floor(), Some(8_355));
        assert!(MarginParams {
            minPosition: 8_355,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            minPosition: 8_354,
            ..d
        }
        .valid(32));
        // With 32 levels a step: 133 atoms.
        assert!(MarginParams {
            coverLevelsMax: 32,
            minPosition: 30_030,
            ..d
        }
        .valid(32));
        assert!(!MarginParams {
            coverLevelsMax: 32,
            minPosition: 30_029,
            ..d
        }
        .valid(32));
        // Nothing can be borrowed: no least is asked.
        assert!(MarginParams {
            debtLimitPpm: 0,
            minPosition: 0,
            ..d
        }
        .valid(32));
        // (2) and (3) at equality together leave no slack: no least is enough.
        assert_eq!(
            MarginParams {
                accrueMax: 34_689,
                ..d
            }
            .least_position_floor(),
            None
        );
        assert!(!MarginParams {
            accrueMax: 34_689,
            minPosition: u32::MAX,
            ..d
        }
        .valid(32));
    }
}
