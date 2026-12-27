use crate::adjuster::Adjuster;
use crate::math_utils::*;
use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use psibase::*;

// The price adjuster (`adjuster.rs`) uses the discrete compounding equation to relate total change
//   to a rate of change over some interval.
//   ```
//   F = (1 + r)^t
//   ```
// To solve for a rate, therefore, given a total change and a time interval, we find:
//   ```
//   r = (F^(1/t)) - 1
//   ```
//
// Using the identity a^x = e^(x * ln(a)), we can rewrite the equation as:
//   ```
//   r = e^(ln(F) / t) - 1
//   ```
//
// The first term of the taylor series expansion of e^x -1 gives us the equation:
//   ```
//   r = ln(F) / t
//   ```
//
// ...Which is actually the same as the equation for rate of change in continuous compounding (F=e^(rt)).
//
// Precomputed ln(2) therefore encodes the target total change = 2x (rate needed to double a value
//   over some interval).
// ln(1/F) == -ln(F), so ln(2) can also be used to compute a halving rate.
//
// The error for this approximation drops off as t increases, so we can use it here given that we don't
//   expect to have small time intervals over which to double/halve.
pub const LN2_PPM: u32 = 693_147;
// The equation is therefore: `ln(2) / t`. Using `(ln(2) + t/2) / t` is a small adjustment to
//   round to the nearest solution instead of just truncation.
pub fn time_to_rate_ppm(t: u32) -> u32 {
    (LN2_PPM + t / 2) / t
}

/// THE LONGEST DOUBLING OR HALVING TIME THERE IS, in seconds: 1,386,294,
/// some 16 days. It is the longest `time_to_rate_ppm` still makes a rate
/// of 1 part per million from, and any longer makes 0. A price with a
/// rate of 0 for its fall, once risen, stays where it is for good, and
/// one with a rate of 0 for its rise never answers congestion: so every
/// setter of such a time refuses a longer one (`too_long`), and the
/// lowest rate there is on a chain is 1 part per million
/// (gofractally/psibase#3403). The bound on the rounds of a fall rests
/// on that (`Adjuster::apply_decrease`).
///
/// (A rate is a whole number of parts per million, so the steps are
/// coarse up here: every time from 462,099 seconds to this one makes the
/// same 1, which doubles or halves a price in some 8 days whatever was
/// asked.)
pub const LONGEST_RATE_TIME_SEC: u32 = 2 * LN2_PPM;

/// The words a setter refuses a doubling or halving time with where it
/// is longer than the longest there is; nothing: it is not. `name` is
/// the setting as the setter calls it, and `never` what the price would
/// never do at the rate such a time makes (`raise the price`).
pub fn too_long(name: &str, never: &str, seconds: u32) -> Option<String> {
    (seconds > LONGEST_RATE_TIME_SEC).then(|| {
        format!(
            "{name} must be at most {LONGEST_RATE_TIME_SEC} seconds: \
             a longer one would never {never}"
        )
    })
}

/// The adjuster of a price as `init` makes it, from `now`: the price at 1,
/// which is also its floor, and windows of a second.
fn new_adjuster(doubling_time_sec: u32, halving_time_sec: u32, now: TimePointSec) -> Adjuster {
    const DEFAULT_INITIAL_DIFFICULTY: u64 = 1;
    const DEFAULT_FLOOR_DIFFICULTY: u64 = DEFAULT_INITIAL_DIFFICULTY;
    const DEFAULT_WINDOW_SECONDS: u32 = 1;
    // Target utilization band: 45%-55% (in ppm). Below 45% the price decreases,
    //   above 55% it increases; in between it holds steady.
    const DEFAULT_TARGET_MIN: u32 = 45_0000;
    const DEFAULT_TARGET_MAX: u32 = 55_0000;

    Adjuster::new(
        DEFAULT_INITIAL_DIFFICULTY,
        DEFAULT_WINDOW_SECONDS,
        DEFAULT_TARGET_MIN,
        DEFAULT_TARGET_MAX,
        DEFAULT_FLOOR_DIFFICULTY,
        time_to_rate_ppm(doubling_time_sec),
        time_to_rate_ppm(halving_time_sec),
        now,
    )
    .unwrap_or_else(|words| abort_message(words))
}

// Updates avg_usage with an exponentially-weighted average, then zeroes out current_usage.
// Counts the average usage, in PPM of total capacity, into the adjuster, as of `now`.
fn update_average_usage(
    avg_usage: &mut u64,
    last_block_usage: &mut u64,
    num_blocks_to_average: u8,
    capacity: u64,
    adjuster: &mut Adjuster,
    now: TimePointSec,
) -> (u32, u64) {
    let n = num_blocks_to_average as u128;

    // Exponential moving average (https://en.wikipedia.org/wiki/Exponential_smoothing):
    //   avg = α * sample + (1 − α) * avg_prev
    // Setting α = 1/N and multiplying through by N to keep everything in integer arithmetic:
    //   avg = (sample + (N − 1) * avg_prev) / N
    // (In 128 bits, and nothing is dropped where it is narrowed: `n` is at
    // least 1, the setters and `init` giving no 0, and at most 255, so the
    // sum is under 2^72 and the quotient is at most the larger of the two
    // 64-bit figures it is the mean of.)
    *avg_usage = ((*last_block_usage as u128 + (n - 1) * *avg_usage as u128) / n) as u64;

    let ppm = ratio_to_ppm(*avg_usage, capacity);

    // We need to clamp this to fit in u32, which is what the adjuster counts use in.
    // This clamps it at u32 max, which means that if the usage is more than 4,294x over capacity,
    //   then we lose the real multiple.
    let ppm = ppm.min(u32::MAX as u128) as u32;

    // (The adjuster answers its value before it takes this figure in:
    // the price the block before was charged at.)
    let price = adjuster.increment(ppm, now);

    *last_block_usage = 0;

    (ppm, price)
}

fn capacity(resource: ResourceType) -> u64 {
    let specs = NetworkSpecs::get_assert();
    match resource {
        ResourceType::Net => specs.net_bps,
        ResourceType::Cpu => specs.cpu_ns,
        ResourceType::Disk => abort_message("Disk is not a rate-limited resource"),
    }
}

impl RateLimitPricing {
    pub fn initialize(
        resource: ResourceType,
        num_blocks_to_average: u8,
        doubling_time_sec: u32,
        halving_time_sec: u32,
        billable_unit: u64,
        proof_ps_per_unit: u64,
    ) {
        let row = RateLimitPricing {
            resource_id: resource.as_id(),
            num_blocks_to_average,
            avg_usage: 0,
            current_usage: 0,
            adjuster: new_adjuster(doubling_time_sec, halving_time_sec, crate::db::block_time()),
            doubling_time_sec,
            halving_time_sec,
            billable_unit,
            proof_ps_per_unit,
        };
        crate::db::write::<RateLimitPricingTable, _>()
            .put(&row)
            .unwrap();
    }

    /// Writes the row back. The row was read by the caller (`get`,
    /// `get_assert`) and is changed in place, so that a change costs one
    /// read and one write, not a second read of the same row.
    ///
    /// WARNING: between the caller's read and this write, nothing may change
    /// the row in the database, because this writes the whole row as the
    /// caller holds it. So in that span: no call to another service that
    /// could come back into this one and update the row, and no database
    /// write of this service's whose size changes (the node reports such a
    /// write through `useDiskSys`, which updates pricing rows: that nested
    /// update would be overwritten here).
    /// (`consume`, `new_block` and the setters call no service in that
    /// span: the price's adjuster is in the row, and the block's time is
    /// read from the node.)
    fn save(&self) {
        crate::db::write::<RateLimitPricingTable, _>()
            .put(self)
            .unwrap();
    }

    pub fn get_assert(resource: ResourceType) -> Self {
        Self::get(resource).expect(&format!("resource {} not initialized", resource.name()))
    }

    pub fn get(resource: ResourceType) -> Option<Self> {
        let id = resource.as_id();
        crate::db::read::<RateLimitPricingTable, _>()
            .get_index_pk()
            .get(&id)
    }

    fn resource(&self) -> ResourceType {
        ResourceType::from_id(self.resource_id)
    }

    pub fn set_num_blocks_to_average(&mut self, num_blocks: u8) {
        self.num_blocks_to_average = num_blocks;
        self.save();
    }

    /// `amount` joins the block's use, and its price is returned: the
    /// amount in billable units, rounded up, at the price of now.
    ///
    /// THE BLOCK'S USE IS A SUM THAT NEVER WRAPS: an amount that would
    /// take it past 64 bits fails the transaction (`CPU usage of the
    /// block overflow`, `Net usage of the block overflow`), as a price
    /// that does not fit 64 bits does (`CPU usage overflow`, `Net usage
    /// overflow`).
    pub fn consume(&mut self, amount: u64) -> u64 {
        let resource = self.resource();

        self.current_usage = self.current_usage.checked_add(amount).unwrap_or_else(|| {
            abort_message(&format!("{} usage of the block overflow", resource.name()))
        });
        let price = self.price();
        let billable_unit = self.billable_unit;
        self.save();

        // Round up to the nearest billable unit
        let amount_units = amount.div_ceil(billable_unit);

        amount_units
            .checked_mul(price)
            .expect(&format!("{} usage overflow", resource.name()))
    }

    /// Once a block, at its start; `now` is the block's time. Returns the
    /// block before's use, in parts per million of the capacity, and the
    /// price it was charged at.
    pub fn new_block(&mut self, now: TimePointSec) -> (u32, u64) {
        let resource = self.resource();

        let last_block = update_average_usage(
            &mut self.avg_usage,
            &mut self.current_usage,
            self.num_blocks_to_average,
            capacity(resource),
            &mut self.adjuster,
            now,
        );
        self.save();

        last_block
    }

    /// The price of a billable unit now: the adjuster's value at the time
    /// of the block this run is in (one read of the node's status row, no
    /// call). The row is not changed.
    pub fn price(&self) -> u64 {
        self.adjuster.value(crate::db::block_time())
    }

    pub fn set_thresholds(&mut self, idle_ppm: u32, congested_ppm: u32) {
        assert!(
            idle_ppm < congested_ppm,
            "idle ppm must be less than congested ppm",
        );
        assert!(idle_ppm > 0, "idle ppm must be greater than 0%");
        assert!(
            congested_ppm < PPM as u32,
            "congested ppm must be less than 100%",
        );

        self.adjuster
            .set_targets(idle_ppm, congested_ppm, crate::db::block_time())
            .unwrap_or_else(|words| abort_message(words));
        self.save();
    }

    pub fn set_change_rates(&mut self, doubling_time_sec: u32, halving_time_sec: u32) {
        assert!(
            doubling_time_sec > 0,
            "doubling time must be greater than 0",
        );
        assert!(halving_time_sec > 0, "halving time must be greater than 0");
        for (name, never, seconds) in [
            ("doubling time", "raise the price", doubling_time_sec),
            ("halving time", "lower the price", halving_time_sec),
        ] {
            if let Some(words) = too_long(name, never, seconds) {
                abort_message(&words);
            }
        }

        self.doubling_time_sec = doubling_time_sec;
        self.halving_time_sec = halving_time_sec;
        self.adjuster
            .set_ppm(
                time_to_rate_ppm(doubling_time_sec),
                time_to_rate_ppm(halving_time_sec),
                crate::db::block_time(),
            )
            .unwrap_or_else(|words| abort_message(words));
        self.save();
    }

    /// The unit use is rounded up to and priced in. NEVER 0: it divides
    /// (`consume`, `get_cpu_cost`, `get_net_cost`, `cpu_limit`, the units
    /// a query says are available), and `init` writes none that is 0.
    /// (The unit of CPU is also never more than a block's CPU capacity:
    /// `cpu_min_unit` holds it to that before it comes here.)
    pub fn set_billable_unit(&mut self, unit: u64) {
        assert!(unit > 0, "Billable unit must be greater than 0");
        self.billable_unit = unit;
        self.save();
    }

    pub fn get_billable_unit(&self) -> u64 {
        self.billable_unit
    }

    pub fn set_proof_ps_per_unit(&mut self, ps_per_unit: u64) {
        self.proof_ps_per_unit = ps_per_unit;
        self.save();
    }

    pub fn is_full(&self) -> bool {
        self.current_usage >= capacity(self.resource())
    }
}

#[derive(psio::GraphqlObject)]
pub struct Thresholds {
    /// The percentage of average consumption below which the price of the
    /// resource will decrease
    pub idle_pct: String,
    /// The percentage of average consumption above which the price of the
    /// resource will increase
    pub congested_pct: String,
}

#[psio::graphql_object(complex)]
impl RateLimitPricing {
    /// The resource usage as a percentage of total capacity averaged over the
    /// last `num_blocks_to_average` blocks
    pub fn avg_usage_pct(&self) -> String {
        let ppm = ratio_to_ppm(self.avg_usage, capacity(self.resource())) as u64;
        ppm_to_pct(ppm).to_string()
    }

    /// The threshold percentages below/above which the price will decrease/increase
    pub fn thresholds(&self) -> Thresholds {
        let (target_min, target_max) = self.adjuster.targets();
        Thresholds {
            idle_pct: ppm_to_pct(target_min as u64).to_string(),
            congested_pct: ppm_to_pct(target_max as u64).to_string(),
        }
    }

    /// The price per billable unit
    pub fn price_per_unit(&self) -> u64 {
        self.price()
    }

    /// The total number of available billable units
    pub fn available_units(&self) -> u64 {
        capacity(self.resource()) / self.billable_unit
    }
}
