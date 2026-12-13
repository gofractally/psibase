#[psibase::service_tables]
pub mod tables {
    use psibase::services::nft::Wrapper as Nft;
    use psibase::services::transact::Wrapper as TransactSvc;
    use psibase::{get_sender, AccountNumber, ServiceWrapper, Table, TimePointSec};

    use async_graphql::{ComplexObject, SimpleObject};

    const ONE_MILLION: u32 = 1_000_000;

    #[table(name = "RateLimitTable", index = 0)]
    #[derive(
        Default,
        SimpleObject,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct RateLimit {
        #[primary_key]
        pub nft_id: u32,
        pub window_seconds: u32,
        pub activity_count: u32,
        pub target_min: u32,
        pub target_max: u32,
        pub floor_difficulty: u64,
        pub active_difficulty: u64,
        pub last_update: TimePointSec,
        pub increase_ppm: u32,
        pub decrease_ppm: u32,
        pub consumer: AccountNumber,
    }

    impl RateLimit {
        fn new(
            nft_id: u32,
            consumer: AccountNumber,
            initial_difficulty: u64,
            window_seconds: u32,
            target_min: u32,
            target_max: u32,
            floor_difficulty: u64,
            last_update: TimePointSec,
            increase_ppm: u32,
            decrease_ppm: u32,
        ) -> Self {
            Self {
                nft_id,
                active_difficulty: initial_difficulty,
                activity_count: 0,
                floor_difficulty,
                target_min,
                target_max,
                window_seconds,
                last_update,
                increase_ppm,
                decrease_ppm,
                consumer,
            }
        }

        fn check_targets(target_min: u32, target_max: u32) {
            assert!(
                target_min <= target_max,
                "target_min must not exceed target_max",
            );
        }

        fn check_window_seconds(seconds: u32) {
            assert!(seconds > 0, "window seconds must be above 0");
        }

        fn check_decrease_ppm(decrease_ppm: u32) {
            assert!(
                decrease_ppm <= ONE_MILLION,
                "decrease_ppm must not exceed 1_000_000",
            );
        }

        pub fn add(
            initial_difficulty: u64,
            window_seconds: u32,
            target_min: u32,
            target_max: u32,
            floor_difficulty: u64,
            increase_ppm: u32,
            decrease_ppm: u32,
        ) -> Self {
            Self::check_targets(target_min, target_max);
            Self::check_window_seconds(window_seconds);
            Self::check_decrease_ppm(decrease_ppm);

            let nft_id = Nft::call().mint(None);
            let sender = get_sender();
            Nft::call().credit(nft_id, sender, "RateLimit administration NFT".into());

            let last_updated = TransactSvc::call()
                .currentBlock()
                .time
                .floor::<psibase::psio::time::Seconds>()
                + psibase::Seconds::from_ticks(1); // See comment in check_difficulty_increase

            let new_instance = Self::new(
                nft_id,
                sender,
                initial_difficulty,
                window_seconds,
                target_min,
                target_max,
                floor_difficulty,
                last_updated,
                increase_ppm,
                decrease_ppm,
            );
            new_instance.save();

            new_instance
        }

        fn ratio_increase(&self) -> f64 {
            self.increase_ppm as f64 / ONE_MILLION as f64
        }

        fn ratio_decrease(&self) -> f64 {
            self.decrease_ppm as f64 / ONE_MILLION as f64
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

        fn apply_decrease(mut difficulty: u64, factor: f64, times: u32, floor: u64) -> u64 {
            if times == 0 {
                return difficulty;
            }
            let factor = factor.max(0.0);
            if factor == 0.0 {
                return floor;
            }
            if factor == 1.0 {
                return difficulty;
            }
            // Per-window truncate + floor so batching N windows matches N single-window steps.
            for _ in 0..times {
                let diff_as_f64 = difficulty as f64 * factor;
                assert!(
                    !diff_as_f64.is_nan(),
                    "diffadjust decrease computation resulted in NaN",
                );
                difficulty = diff_as_f64 as u64;
                if difficulty <= floor {
                    return floor;
                }
            }
            difficulty
        }

        pub fn check_difficulty_decrease(&mut self) -> u64 {
            let now = TransactSvc::call()
                .currentBlock()
                .time
                .floor::<psibase::psio::time::Seconds>();
            let seconds_elapsed = (now.ticks() - self.last_update.ticks()).max(0) as u32;
            let windows_elapsed = seconds_elapsed / self.window_seconds;
            if windows_elapsed > 0 {
                let below_target = self.activity_count < self.target_min;
                let seconds_remainder = seconds_elapsed % self.window_seconds;
                self.activity_count = 0;
                self.last_update = TimePointSec::from_ticks(now.ticks() - seconds_remainder as i64);
                if below_target {
                    let factor = 1.0 - self.ratio_decrease();
                    self.active_difficulty = Self::apply_decrease(
                        self.active_difficulty,
                        factor,
                        windows_elapsed,
                        self.floor_difficulty,
                    );
                }
            }
            self.active_difficulty = self.active_difficulty.max(self.floor_difficulty);
            self.active_difficulty
        }

        fn check_difficulty_increase(&mut self, clamp_increase: bool) -> u64 {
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
                // updates happens at the "end" of the block. Without this, a one-second block window would
                // cause a decrease every block, because an increase zeroes out the activity_count, so each block
                // would consider a window to have elapsed.
                self.last_update = TransactSvc::call()
                    .currentBlock()
                    .time
                    .floor::<psibase::psio::time::Seconds>()
                    + psibase::Seconds::from_ticks(1);
                self.save();
            }
            self.active_difficulty
        }

        fn check_sender_has_nft(&self) {
            assert_eq!(
                Nft::call()
                    .getNft(self.nft_id)
                    .expect("NFT was burned")
                    .owner,
                get_sender(),
                "must be owner of rate limiter",
            );
        }

        fn check_sender_is_consumer(&self) {
            assert_eq!(self.consumer, get_sender(), "must be consumer");
        }

        pub fn increment(&mut self, activity: u32) -> u64 {
            self.check_sender_is_consumer();
            // The record is written only if it changed: a consumer that
            // reports every block (the resource service: three records a
            // block) changes nothing in a block with no activity and no
            // window run out (gofractally/psibase#2476).
            let before = psio::to_pssz(&*self);
            let difficulty = self.check_difficulty_decrease();
            self.activity_count = self.activity_count.saturating_add(activity);
            self.check_difficulty_increase(false);
            if psio::to_pssz(&*self) != before {
                self.save();
            }
            difficulty
        }

        pub fn set_window(&mut self, seconds: u32) {
            self.check_sender_has_nft();
            self.check_difficulty_decrease();
            Self::check_window_seconds(seconds);

            self.window_seconds = seconds;
            self.save();
        }

        pub fn set_targets(&mut self, target_min: u32, target_max: u32) {
            self.check_sender_has_nft();
            Self::check_targets(target_min, target_max);
            self.check_difficulty_decrease();
            self.target_min = target_min;
            self.target_max = target_max;
            self.check_difficulty_increase(true);
            self.save();
        }

        pub fn set_ppm(&mut self, increase_ppm: u32, decrease_ppm: u32) {
            self.check_sender_has_nft();
            Self::check_decrease_ppm(decrease_ppm);
            self.check_difficulty_decrease();
            self.increase_ppm = increase_ppm;
            self.decrease_ppm = decrease_ppm;
            self.save();
        }

        pub fn set_floor(&mut self, floor_difficulty: u64) {
            self.check_sender_has_nft();
            self.check_difficulty_decrease();
            self.floor_difficulty = floor_difficulty;
            self.active_difficulty = self.active_difficulty.max(floor_difficulty);
            self.save();
        }

        pub fn delete(&self) {
            self.check_sender_has_nft();
            RateLimitTable::read_write().remove(&self);
        }

        fn save(&self) {
            RateLimitTable::read_write()
                .put(&self)
                .expect("failed to save");
        }

        pub fn get(nft_id: u32) -> Option<Self> {
            RateLimitTable::read().get_index_pk().get(&nft_id)
        }

        pub fn get_assert(nft_id: u32) -> Self {
            Self::get(nft_id).expect("rate limit of NFT ID does not exist")
        }
    }

    #[ComplexObject]
    impl RateLimit {
        pub async fn admin(&self) -> Option<AccountNumber> {
            Nft::call().getNft(self.nft_id).map(|nft| nft.owner)
        }
    }
}

#[psibase::service(name = "diff-adj", tables = "tables")]
pub mod service {
    use crate::tables::RateLimit;

    /// Creates a new Rate limit
    ///
    /// # Arguments
    /// * `initial_difficulty` - Sets initial difficulty
    /// * `window_seconds` - Seconds duration before decay occurs
    /// * `target_min` - Minimum rate limit target
    /// * `target_max` - Maximum rate limit target
    /// * `floor_difficulty` - Minimum difficulty
    /// * `increase_ppm` - PPM to increase when over target, e.g. 50000 ppm = 5%
    /// * `decrease_ppm` - PPM to decrease when under target, e.g. 50000 ppm = 5%
    ///
    /// Returns the ID of the NFT that can be used for administration of the rate limit.
    #[action]
    fn create(
        initial_difficulty: u64,
        window_seconds: u32,
        target_min: u32,
        target_max: u32,
        floor_difficulty: u64,
        increase_ppm: u32,
        decrease_ppm: u32,
    ) -> u32 {
        RateLimit::add(
            initial_difficulty,
            window_seconds,
            target_min,
            target_max,
            floor_difficulty,
            increase_ppm,
            decrease_ppm,
        )
        .nft_id
    }

    /// Get RateLimit record
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    ///
    /// # Returns
    /// The RateLimit if it exists
    #[action]
    fn get(nft_id: u32) -> Option<RateLimit> {
        RateLimit::get(nft_id)
    }

    /// Get RateLimit difficulty
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    ///
    /// # Returns
    /// Difficulty of RateLimit
    #[action]
    fn get_diff(nft_id: u32) -> u64 {
        RateLimit::get_assert(nft_id).check_difficulty_decrease()
    }

    /// Increment RateLimit instance, potentially increasing the difficulty.
    ///
    /// The difficulty may increase multiple times if the `activity_count` exceeds `target_max`
    ///   by more than one multiple of `target_max`.
    ///
    /// Returns the difficulty before any difficulty adjustment due to the increment.
    ///
    /// * Requires sender to be consumer account.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    /// * `amount` - Amount to increment the activity_count by
    #[action]
    fn increment(nft_id: u32, amount: u32) -> u64 {
        RateLimit::get_assert(nft_id).increment(amount)
    }

    /// Update targets
    ///
    /// * Requires holding administration NFT.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    /// * `target_min` - Minimum target activity
    /// * `target_max` - Maximum target activity
    #[action]
    fn set_targets(nft_id: u32, target_min: u32, target_max: u32) {
        RateLimit::get_assert(nft_id).set_targets(target_min, target_max);
    }

    /// Update window
    ///
    /// * Requires holding administration NFT.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    /// * `seconds` - Seconds
    #[action]
    fn set_window(nft_id: u32, seconds: u32) {
        RateLimit::get_assert(nft_id).set_window(seconds);
    }

    /// Update floor difficulty
    ///
    /// * Requires holding administration NFT.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    /// * `difficulty` - Difficulty
    #[action]
    fn set_floor(nft_id: u32, difficulty: u64) {
        RateLimit::get_assert(nft_id).set_floor(difficulty);
    }

    /// Update ppm change
    ///
    /// * Requires holding administration NFT.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    /// * `increase_ppm` - PPM to increase when over target, e.g. 50000 ppm = 5%
    /// * `decrease_ppm` - PPM to decrease when under target, e.g. 50000 ppm = 5%
    #[action]
    fn set_ppm(nft_id: u32, increase_ppm: u32, decrease_ppm: u32) {
        RateLimit::get_assert(nft_id).set_ppm(increase_ppm, decrease_ppm);
    }

    /// Delete RateLimit instance
    ///
    /// * Requires holding administration NFT.
    ///
    /// # Arguments
    /// * `nft_id` - RateLimit / NFT ID
    #[action]
    fn delete(nft_id: u32) {
        RateLimit::get_assert(nft_id).delete()
    }

    /// Get targets
    ///
    /// Gets the minimum and maximum targets for the specified DiffAdjust
    ///
    /// Returns (target_min, target_max)
    #[action]
    fn get_targets(nft_id: u32) -> (u32, u32) {
        let r = RateLimit::get_assert(nft_id);
        (r.target_min, r.target_max)
    }
}

#[cfg(test)]
mod tests;
