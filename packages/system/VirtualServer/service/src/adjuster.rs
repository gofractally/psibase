//! # The price adjuster
//!
//! A value that follows use: it rises while the use counted in a window
//! is over a target and falls while it is under one. Three figures of
//! this service are such a value (gofractally/psibase#2599): the price
//! of a unit of network bandwidth and the price of a unit of CPU (the
//! rows of `RateLimitPricing`), and the surge multiplier of disk
//! (`DiskSurge`, in the row of `CapacityPricing`). The record is kept IN
//! THE ROW THAT IS PRICED BY IT, so that a price is read with the row
//! every charge reads anyway and written with the row the first billed
//! transaction of a block writes anyway (`figures::bring_up`): no row,
//! no read and no write is the adjuster's own.
//!
//! THE ARITHMETIC IS THE `diff-adj` SERVICE'S, LINE FOR LINE (it stood
//! in `packages/user/DiffAdjust/service/src/lib.rs`; the package left
//! the tree when nothing called it any more, and is in its history),
//! where these records were kept and from where this service called
//! for every price: the same operations on the same types in the same
//! order, 64-bit floats among them, so that every value is the one that
//! service gave. Its tests are this file's (`tests/adjuster.rs`), with
//! their figures.
//! What is not here is what a record of another service needed and a
//! record of one's own does not: the record's number, the account that
//! may report use, the NFT that may change the settings. What changed:
//!
//! * THE TIME IS HANDED IN. That service asked `transact` for the block
//!   being built at every operation, by a call. Here every operation
//!   takes `now`: the time of the block the run is in, in seconds,
//!   which this service reads from the node's status row
//!   (`db::block_time`), the row `transact` answers from.
//! * NOTHING IS WRITTEN HERE. An operation changes the record it is
//!   given; whoever holds the row writes it. (That service wrote its
//!   record only when an operation had changed it; the rows these
//!   records are in are written by their holders whether or not.)
//! * A SETTING THAT IS REFUSED IS AN ERROR TO THE CALLER, in the words
//!   that service aborted with, so that the refusals are tested as the
//!   arithmetic is. The callers in this service abort with them.
//! * THE LOOP OF A FALL COUNTS ITS ROUNDS, beside the value it gives
//!   (`apply_decrease`), and an operation that may fall hands the count
//!   on (`increment_counted`), so that tests hold their bound.
//! * A FALL IS AT MOST `MAX_FALL_ROUNDS` ROUNDS, BY WHAT MAY BE SET
//!   (gofractally/psibase#3478). That service took any rate. Here the
//!   setter of a rate of falling asks first what the worst fall at it
//!   counts to (`worst_fall_rounds`, the loop itself) and refuses a rate
//!   that passes the bound (`falls_too_slowly`).
//!
//! The value is called a difficulty and its parts keep the names that
//! service gave them, so that the two can be read side by side.

use psibase::TimePointSec;

const ONE_MILLION: u32 = 1_000_000;

/// THE MOST ROUNDS ONE FALL MAY MAKE (gofractally/psibase#3478): the
/// rounds of the loop of `apply_decrease` from the largest value there
/// is down to the floor. No loop is cut at it. IT IS A BOUND ON WHAT MAY
/// BE SET: every setter of a rate of falling refuses one whose worst
/// fall passes it (`falls_too_slowly`), so no record this service keeps
/// can make a longer fall.
///
/// WHY IT IS NEEDED. A fall runs where the figures of a block are
/// brought up (`figures::bring_up`): in the first billed transaction of
/// a block, under `transact`'s run limit, and its time is that
/// transaction's. After a long quiet time the fall is as long as the
/// rate lets it be, and one that outran the limit would fail every
/// billed transaction from then on.
///
/// WHAT THE RATES OF `init` COUNT TO: 96,283 for a price (halving in
/// 1,800 seconds, from 2^64 - 1 to its floor of 1) and 158,241 for the
/// disk surge (halving in 3,600 seconds, to its floor of 1,000,000).
/// THE LONGEST HALVING TIME A SETTER TAKES is therefore 3,818 seconds
/// for a price and 4,545 for the surge. `tests/roll.rs` holds the
/// counts, and `tests/adjuster_inside.rs` the times on a chain.
///
/// (A fall worked out in one power, with no loop and so no such limit,
/// is weighed and NOT BUILT: the package's INTERFACE.md, "NOT BUILT: a
/// fall in one power".)
pub const MAX_FALL_ROUNDS: u32 = 200_000;

/// The words a rate of falling is refused with where the worst fall at
/// it passes `MAX_FALL_ROUNDS`; nothing: it is taken. `name` is the
/// setting as its setter calls it (`halving time`), `figure` what falls
/// (`the price`), `decrease_ppm` the rate the setting makes and `floor`
/// the floor of the record it is set in.
///
/// ONE FUNCTION GIVES THE COUNT, to the setters and to the tests:
/// `Adjuster::worst_fall_rounds`.
pub fn falls_too_slowly(name: &str, figure: &str, decrease_ppm: u32, floor: u64) -> Option<String> {
    (Adjuster::worst_fall_rounds(decrease_ppm, floor) > MAX_FALL_ROUNDS).then(|| {
        format!(
            "{name} must be short enough that {figure} falls from its highest \
             to its lowest in at most {MAX_FALL_ROUNDS} steps"
        )
    })
}

/// An adjuster's record. A record with a window of 0 seconds (the
/// default record among them) is no adjuster: `new` makes one, and an
/// operation on such a record divides by its window and fails.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Adjuster {
    /// The length of a window, in seconds: the value is lowered once for
    /// each window that ran out with the use counted in it under
    /// `target_min`
    pub window_seconds: u32,
    /// The use counted since the window began, less what increases have
    /// taken out of it
    pub activity_count: u32,
    /// Under this much use in a window the value falls
    pub target_min: u32,
    /// Over this much use the value rises: once for every
    /// `target_max + 1` of use
    pub target_max: u32,
    /// The value is never under this
    pub floor_difficulty: u64,
    /// The value
    pub active_difficulty: u64,
    /// When the window began. One second after the time of the block
    /// for a record just made and after an increase (see
    /// `check_difficulty_increase`)
    pub last_update: TimePointSec,
    /// By how much one increase raises the value, in parts per million
    /// of it (50000: 5%)
    pub increase_ppm: u32,
    /// By how much one decrease lowers the value, in parts per million
    /// of it; at most 1000000
    pub decrease_ppm: u32,
}

impl Adjuster {
    fn check_targets(target_min: u32, target_max: u32) -> Result<(), &'static str> {
        if target_min <= target_max {
            Ok(())
        } else {
            Err("target_min must not exceed target_max")
        }
    }

    fn check_window_seconds(seconds: u32) -> Result<(), &'static str> {
        if seconds > 0 {
            Ok(())
        } else {
            Err("window seconds must be above 0")
        }
    }

    fn check_decrease_ppm(decrease_ppm: u32) -> Result<(), &'static str> {
        if decrease_ppm <= ONE_MILLION {
            Ok(())
        } else {
            Err("decrease_ppm must not exceed 1_000_000")
        }
    }

    /// A new record (that service's `create`): the value at
    /// `initial_difficulty`, no use counted, and the window beginning
    /// one second after `now`.
    pub fn new(
        initial_difficulty: u64,
        window_seconds: u32,
        target_min: u32,
        target_max: u32,
        floor_difficulty: u64,
        increase_ppm: u32,
        decrease_ppm: u32,
        now: TimePointSec,
    ) -> Result<Self, &'static str> {
        Self::check_targets(target_min, target_max)?;
        Self::check_window_seconds(window_seconds)?;
        Self::check_decrease_ppm(decrease_ppm)?;

        let last_updated = now + psibase::Seconds::from_ticks(1); // See comment in check_difficulty_increase

        Ok(Self {
            active_difficulty: initial_difficulty,
            activity_count: 0,
            floor_difficulty,
            target_min,
            target_max,
            window_seconds,
            last_update: last_updated,
            increase_ppm,
            decrease_ppm,
        })
    }

    fn ratio_increase(&self) -> f64 {
        self.increase_ppm as f64 / ONE_MILLION as f64
    }

    fn ratio_decrease(decrease_ppm: u32) -> f64 {
        decrease_ppm as f64 / ONE_MILLION as f64
    }

    fn apply_increase(difficulty: u64, factor: f64, times: u32) -> u64 {
        if times == 0 || difficulty == u64::MAX || factor <= 1.0 {
            return difficulty;
        }
        // `powi` takes i32, so `times` beyond i32::MAX can't be cast; saturate to infinity.
        let powered = if times > i32::MAX as u32 {
            f64::INFINITY
        } else {
            factor.powi(times as i32)
        };
        // Large exponents can overflow to inf or NaN on wasm; increases saturate, never collapse to zero.
        if !powered.is_finite() || powered >= u64::MAX as f64 {
            return u64::MAX;
        }
        let diff_as_f64 = difficulty as f64 * powered;
        assert!(
            !diff_as_f64.is_nan(),
            "diffadjust increase computation resulted in NaN",
        );
        let next = diff_as_f64 as u64;
        // Integer truncation can erase a small increase; always move by at least 1.
        next.max(difficulty.saturating_add(1))
    }

    /// The value after `times` windows of falling, and THE ROUNDS THE
    /// LOOP MADE (that service's `apply_decrease`, with the rounds
    /// counted beside it: its tests hold them).
    ///
    /// THE LOOP IS KEPT, one round a window: a fall over several windows
    /// taken at once is then the same figure as the falls taken one by
    /// one, cut to a whole number at each window, which one power of the
    /// rate with one cut at the end is not.
    ///
    /// ITS ROUNDS ARE BOUNDED BY THE FLOOR, not by `times`. At a rate
    /// of 1 part per million or more a round takes a millionth of the
    /// value or more off it, which is far over what a 64-bit float
    /// rounds away, and at least 1 once cut to a whole number; and the
    /// loop ends at the floor. So one run makes `min(times, R)` rounds,
    /// where `times` is the windows run out since the record was last
    /// written and R is what the value needs to reach the floor at the
    /// record's rate.
    ///
    /// R IS AT MOST `MAX_FALL_ROUNDS` IN THIS SERVICE, for any value: a
    /// setter takes no rate at which the largest value there is needs
    /// more to reach the record's floor (`worst_fall_rounds`,
    /// `falls_too_slowly`). The loop itself has no such limit, and
    /// called with any rate it makes what that rate takes: from
    /// u64::MAX to a floor of 1 at 0.999999, 31,123,109 rounds. (Under
    /// 1,000,000 a round at that factor takes exactly 1 off: the last
    /// 999,999 of them.)
    ///
    /// WHERE IT RUNS TODAY: the record is written by the first call
    /// `transact` makes of this service in a block (`figures::bring_up`,
    /// in `startTransaction`: under `transact`'s default run limit,
    /// before any payer's limit on its time is set, and its time is part
    /// of the transaction's), so `times` there is the seconds since a
    /// transaction was last billed, and a read between two writes
    /// (`value`, in a query or a trial run) repeats at most those.
    pub(crate) fn apply_decrease(
        mut difficulty: u64,
        factor: f64,
        times: u32,
        floor: u64,
    ) -> (u64, u32) {
        if times == 0 {
            return (difficulty, 0);
        }
        let factor = factor.max(0.0);
        if factor == 0.0 {
            return (floor, 0);
        }
        if factor == 1.0 {
            return (difficulty, 0);
        }
        // Per-window truncate + floor so batching N windows matches N single-window steps.
        let mut rounds = 0;
        for _ in 0..times {
            rounds += 1;
            let diff_as_f64 = difficulty as f64 * factor;
            assert!(
                !diff_as_f64.is_nan(),
                "diffadjust decrease computation resulted in NaN",
            );
            difficulty = diff_as_f64 as u64;
            if difficulty <= floor {
                return (floor, rounds);
            }
        }
        (difficulty, rounds)
    }

    /// What one window of falling multiplies the value by.
    pub(crate) fn decrease_factor(&self) -> f64 {
        Self::factor_at(self.decrease_ppm)
    }

    /// What one window of falling at `decrease_ppm` multiplies a value
    /// by.
    fn factor_at(decrease_ppm: u32) -> f64 {
        1.0 - Self::ratio_decrease(decrease_ppm)
    }

    /// THE WORST FALL at a rate and a floor: the rounds the loop makes
    /// from the largest value there is (2^64 - 1) down to `floor`, at
    /// `decrease_ppm` a window.
    ///
    /// COUNTED BY THE LOOP ITSELF (`apply_decrease`, with the factor a
    /// record of that rate falls by), not worked out a second way: it
    /// is the count a fall makes, to the round. The loop is asked for
    /// one round more than `MAX_FALL_ROUNDS` and no more, so this costs
    /// at most that: an answer over the bound says "more than the
    /// bound", not how many.
    ///
    /// (A rate of 0 does not fall and a rate of 1,000,000 is at the
    /// floor at once: the loop makes no round for either.)
    pub fn worst_fall_rounds(decrease_ppm: u32, floor: u64) -> u32 {
        Self::apply_decrease(
            u64::MAX,
            Self::factor_at(decrease_ppm),
            MAX_FALL_ROUNDS + 1,
            floor,
        )
        .1
    }

    /// The windows that ran out by `now` are taken in: the count of use
    /// starts again, and the value falls once for each of them if the
    /// use counted was under `target_min`. Returns the value, and the
    /// rounds the fall made (0: there was none).
    ///
    /// (The seconds run out are narrowed to 32 bits as that service
    /// narrowed them, and nothing is dropped by it in this service: `now`
    /// is a block's time, 32 bits of seconds widened, and `last_update`
    /// is only ever a `now` of before, one second more, or a `now` less
    /// part of a window, so the difference is under 2^32.)
    fn check_difficulty_decrease(&mut self, now: TimePointSec) -> (u64, u32) {
        let seconds_elapsed = (now.ticks() - self.last_update.ticks()).max(0) as u32;
        let windows_elapsed = seconds_elapsed / self.window_seconds;
        let mut rounds = 0;
        if windows_elapsed > 0 {
            let below_target = self.activity_count < self.target_min;
            let seconds_remainder = seconds_elapsed % self.window_seconds;
            self.activity_count = 0;
            self.last_update = TimePointSec::from_ticks(now.ticks() - seconds_remainder as i64);
            if below_target {
                let factor = self.decrease_factor();
                (self.active_difficulty, rounds) = Self::apply_decrease(
                    self.active_difficulty,
                    factor,
                    windows_elapsed,
                    self.floor_difficulty,
                );
            }
        }
        self.active_difficulty = self.active_difficulty.max(self.floor_difficulty);
        (self.active_difficulty, rounds)
    }

    fn check_difficulty_increase(&mut self, clamp_increase: bool, now: TimePointSec) -> u64 {
        if self.activity_count > self.target_max {
            let factor = 1.0 + self.ratio_increase();
            // `target_max` activity accumulates with no adjustment; the next unit triggers
            //   one. So one adjustment is applied per `target_max + 1` activity, and the
            //   cumulative adjustments for `activity_count` in a window is
            //   floor(activity_count / (target_max + 1)).
            // The remainder is carried in `activity_count` so a batched
            //   increment produces the same result as the equivalent single increments.
            // (u64 math avoids overflow when target_max == u32::MAX.)
            let activity_per_adjustment = self.target_max as u64 + 1;
            let mut adjustments = (self.activity_count as u64 / activity_per_adjustment) as u32;
            if clamp_increase {
                adjustments = adjustments.min(1);
            }
            self.active_difficulty =
                Self::apply_increase(self.active_difficulty, factor, adjustments);
            self.activity_count = if clamp_increase {
                0
            } else {
                (self.activity_count as u64 % activity_per_adjustment) as u32
            };
            // The update is happening "mid block", so we round up to the next second. In other words,
            // updates happens at the "end" of the block. Without this, where a window is no longer than
            // the time to the next block, every block would see a decrease: an increase zeroes out the
            // activity_count, so each block would consider a window to have elapsed.
            self.last_update = now + psibase::Seconds::from_ticks(1);
        }
        self.active_difficulty
    }

    /// `activity` more use is counted (that service's `increment`), and
    /// the value rises once for every `target_max + 1` of use counted;
    /// what is left of the count is carried.
    ///
    /// Returns THE VALUE BEFORE ANY INCREASE THIS USE MAKES: with the
    /// windows that ran out by `now` taken in, and nothing more.
    pub fn increment(&mut self, activity: u32, now: TimePointSec) -> u64 {
        self.increment_counted(activity, now).0
    }

    /// `increment`, and beside its answer THE ROUNDS ITS FALL MADE: the
    /// roll adds them up over the blocks it passes (`roll::Rolled`),
    /// where a test holds their bound.
    pub(crate) fn increment_counted(&mut self, activity: u32, now: TimePointSec) -> (u64, u32) {
        let (difficulty, rounds) = self.check_difficulty_decrease(now);
        self.activity_count = self.activity_count.saturating_add(activity);
        self.check_difficulty_increase(false, now);
        (difficulty, rounds)
    }

    /// The targets are set (that service's `set_targets`). The windows
    /// that ran out by `now` are taken in first, at the targets as they
    /// were; and if the use already counted is over the new `target_max`
    /// the value rises ONCE, however far over it is, and the count
    /// starts again.
    pub fn set_targets(
        &mut self,
        target_min: u32,
        target_max: u32,
        now: TimePointSec,
    ) -> Result<(), &'static str> {
        Self::check_targets(target_min, target_max)?;
        self.check_difficulty_decrease(now);
        self.target_min = target_min;
        self.target_max = target_max;
        self.check_difficulty_increase(true, now);
        Ok(())
    }

    /// The two rates are set (that service's `set_ppm`). The windows
    /// that ran out by `now` are taken in first, at the rate as it was.
    pub fn set_ppm(
        &mut self,
        increase_ppm: u32,
        decrease_ppm: u32,
        now: TimePointSec,
    ) -> Result<(), &'static str> {
        Self::check_decrease_ppm(decrease_ppm)?;
        self.check_difficulty_decrease(now);
        self.increase_ppm = increase_ppm;
        self.decrease_ppm = decrease_ppm;
        Ok(())
    }

    /// The value at `now` (that service's `get_diff`): with the windows
    /// that ran out by then taken in. THE RECORD IS NOT CHANGED: the
    /// windows are taken in again, from the record as it is kept, by the
    /// next operation that changes it.
    pub fn value(&self, now: TimePointSec) -> u64 {
        self.clone().check_difficulty_decrease(now).0
    }

    /// `(target_min, target_max)` (that service's `get_targets`).
    pub fn targets(&self) -> (u32, u32) {
        (self.target_min, self.target_max)
    }
}
