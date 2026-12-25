//! Stage 2: `MarginParams` (actions-2.md P) and the bits of rule 20.
//!
//! EVERY number of stage 2 is a field here; no rule of stage 2 holds a
//! number of its own. The defaults below are "the service's defaults" that
//! `createMarket` copies; rule 21 changes them. The limits of rule 21
//! itself (`bad params`) are the only other numbers, in `valid`.
//!
//! 20 Dec: the old stage 2 margin left this crate (borrowing, the line,
//! covers, interest, lending by people: readable at 46ddd102b8). What is
//! here is what the clock, the band and the gradual pool exit read.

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
    pub const KEPT: u32 = BAND | QUEUE | MARGIN;
    /// What THIS build of the model contains: 2b (the clock and the band),
    /// 2f (the gradual pool exit) and margin part 2 (positions, interest, the
    /// rate: src/margin.rs). Every other bit is `not built`.
    pub const BUILT: u32 = BAND | QUEUE | MARGIN;
}

pub const PPM: u64 = 1_000_000;

/// One per market. The field order is the order event 16 carries them in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarginParams {
    pub speed_ppm: u32,
    pub slow_window: u32,
    pub exit_rate_ppm: u32,
    pub exit_day: u32,
    pub exit_gap_cap: u32,
    /// Rule 18: the most generations of the exit queue that may hold waiting shares at once.
    pub exit_generations_max: u32,
    /// The most a pool leg pays, the market's fee and the surcharge together (the tested
    /// model's `cap_ppm`). No pool leg pays less than the market's fee: where the fee is
    /// over this figure, or this figure was set under the fee (0 is accepted), a leg pays
    /// the fee and there is no surcharge (`clock::rate`).
    pub surcharge_cap_ppm: u32,
    /// The least one deviation is, in millionths of the price (the tested `vol_floor_ppm`).
    pub deviation_floor_ppm: u32,
    /// Margin, part 2: the fields it appends (src/margin.rs), after part 1's.
    pub pos: crate::margin::PositionParams,
    /// Margin, part 3: the fields it appends (src/cover.rs), after part 2's.
    pub cover: crate::cover::CoverParams,
}

impl Default for MarginParams {
    /// actions-2.md P, the column "Default".
    fn default() -> MarginParams {
        MarginParams {
            // The tested 50,000: the pool stops where its price is e^0.05 times the slow
            // average (5.127% over for a buy, 4.877% under for a sell).
            speed_ppm: 50_000,
            slow_window: 600,
            exit_rate_ppm: 50_000,
            exit_day: 86_400,
            exit_gap_cap: 600,
            exit_generations_max: 8,
            surcharge_cap_ppm: 30_000,
            deviation_floor_ppm: 2_500,
            pos: crate::margin::PositionParams::default(),
            cover: crate::cover::CoverParams::default(),
        }
    }
}

/// One field: its name in the schema (camel case), and its value as a number.
pub type Field = (&'static str, u64);

impl MarginParams {
    /// Every field in the schema's order.
    pub fn fields(&self) -> Vec<Field> {
        let mut all = vec![
            ("speedPpm", self.speed_ppm as u64),
            ("slowWindow", self.slow_window as u64),
            ("exitRatePpm", self.exit_rate_ppm as u64),
            ("exitDay", self.exit_day as u64),
            ("exitGapCap", self.exit_gap_cap as u64),
            ("exitGenerationsMax", self.exit_generations_max as u64),
            ("surchargeCapPpm", self.surcharge_cap_ppm as u64),
            ("deviationFloorPpm", self.deviation_floor_ppm as u64),
        ];
        all.extend(self.pos.fields());
        all.extend(self.cover.fields());
        all
    }

    /// Sets one field by its schema name. False: no such field, or the
    /// value does not fit it.
    pub fn set(&mut self, name: &str, v: u64) -> bool {
        let Ok(n) = u32::try_from(v) else {
            return false;
        };
        let slot = match name {
            "speedPpm" => &mut self.speed_ppm,
            "slowWindow" => &mut self.slow_window,
            "exitRatePpm" => &mut self.exit_rate_ppm,
            "exitDay" => &mut self.exit_day,
            "exitGapCap" => &mut self.exit_gap_cap,
            "exitGenerationsMax" => &mut self.exit_generations_max,
            "surchargeCapPpm" => &mut self.surcharge_cap_ppm,
            "deviationFloorPpm" => &mut self.deviation_floor_ppm,
            other => return self.pos.set(other, n) || self.cover.set(other, n),
        };
        *slot = n;
        true
    }

    /// Rule 21: `bad params` unless every condition holds.
    pub fn valid(&self) -> bool {
        let p = self;
        let million = PPM as u32;
        p.slow_window >= 1
            && p.exit_day >= 1
            && p.exit_rate_ppm <= million
            && (1..=32).contains(&p.exit_generations_max)
            && p.surcharge_cap_ppm <= million / 2
            && p.pos.valid()
            && p.cover.valid()
    }
}
