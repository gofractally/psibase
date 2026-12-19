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
    /// WHAT THIS BUILD CONTAINS: 2a (the margin account, no debt), 2b
    /// (the clock and the band) and 2f (the exit queue). Any other bit is
    /// `not built`, so BORROW cannot open: 2c and 2d are not here.
    pub const BUILT: u32 = MARGIN | BAND | QUEUE;
}

pub const PPM: u32 = 1_000_000;

/// P: one per market, copied from the service's defaults at
/// `createMarket`, changed only by rule 21. The fields are
/// `service-2.schema`'s, in its order (the order event 16 carries them in).
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    pub penaltyPpm: u32,
    pub coverRewardPpm: u32,
    pub coverStepPpm: u32,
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
        penaltyPpm: 1_000,
        coverRewardPpm: 500_000,
        coverStepPpm: 100_000,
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

    /// Rule 21: `bad params` unless every condition of section 1 holds.
    /// `max_levels` is the service's level limit as it stands (N7).
    pub fn valid(&self, max_levels: u32) -> bool {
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
            && (1..=PPM).contains(&p.coverStepPpm)
            && p.coversPerAction <= 8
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
    /// them, and the tie of the margin to the speed limit has room
    /// (550,000 against 275,000).
    #[test]
    fn the_defaults_are_accepted_and_the_tie_is_at_its_edge_where_the_text_says() {
        let d = MarginParams::DEFAULTS;
        assert!(d.valid(32));
        // With the default margin a speed of 50,000 stands on the tie; one more is refused.
        assert!(MarginParams { speedPpm: 50_000, ..d }.valid(32));
        assert!(!MarginParams { speedPpm: 50_001, ..d }.valid(32));
        // With the default speed the least maintenance margin is 1,027,500.
        assert!(MarginParams { maintenanceMarginPpm: 1_027_500, ..d }.valid(32));
        assert!(!MarginParams { maintenanceMarginPpm: 1_027_499, ..d }.valid(32));
        // `cover_levels_max` is tested against the level limit as it stands.
        assert!(!MarginParams { coverLevelsMax: 8, ..d }.valid(7));
    }
}
