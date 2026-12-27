//! The price adjuster's arithmetic (`adjuster.rs`), on its own: no chain
//! (gofractally/psibase#2599).
//!
//! THE FIRST ELEVEN ARE THE TESTS OF THE SERVICE THE ARITHMETIC WAS TAKEN
//! FROM (`diff-adj`: they stood in
//! `packages/user/DiffAdjust/service/src/tests/`, its `adjustment.rs`,
//! `limits.rs` and `windows.rs`; the package has left the tree and is in
//! its history), one for one, in their order, under the names they had
//! there and WITH THEIR FIGURES: the same settings, the same use
//! reported at the same seconds, the same values expected. That is what
//! shows the arithmetic did not move. Read the two side by side; what
//! differs is what a record of one's own does not have:
//! * a chain there is a clock here: an operation is handed the time of
//!   the block it would be in, and `start_block` is that block's
//!   successor, a second later, as the tester's is;
//! * the record stands where its number stood: there is no NFT to accept
//!   before a setting is changed, and no account that reports the use;
//! * a refusal is an error returned, in the same words, where there it
//!   was a transaction that failed with them.
//!
//! THE THREE AFTER THEM hold what none of those would notice. Their
//! figures were first asked of the old service itself, on a chain, by a
//! test that stood in `adjuster_inside.rs` while this package still
//! brought that service to its chains, and are the figures it gave. (The
//! test is in that file's history, at the commit that pinned the old
//! service's figures:
//! `what_the_old_service_gives_where_its_own_tests_do_not_look`.) TWO
//! MORE, between them, are not of figures asked of that service: one
//! holds the count of use at its largest, which a comment of that
//! service's tests says and none of them shows; the other holds the
//! bound on the rounds of a fall (gofractally/psibase#3403).
//!
//! Every figure goes in and comes out through `black_box`, so that the
//! arithmetic is done when the test runs, by the code a service runs,
//! and none of it is worked out by the compiler (which may raise a known
//! number to a known power by a routine of its own).

use crate::adjuster::Adjuster;
use psibase::{Seconds, TimePointSec};
use std::hint::black_box;

const ONE_MILLION: f64 = 1_000_000.0;

/// The time of the block being built: what the chain was to those tests.
struct Clock(TimePointSec);

impl Clock {
    fn new() -> Self {
        Clock(TimePointSec::from_ticks(1_000_000))
    }

    /// The next block, 1 second after this one.
    fn start_block(&mut self) {
        self.start_block_after(1)
    }

    /// The next block, `seconds` after this one.
    fn start_block_after(&mut self, seconds: i64) {
        self.0 = self.0 + Seconds::from_ticks(seconds);
    }

    fn now(&self) -> TimePointSec {
        black_box(self.0)
    }
}

/// That service's `create`.
fn create(
    clock: &Clock,
    initial_difficulty: u64,
    window_seconds: u32,
    target_min: u32,
    target_max: u32,
    floor_difficulty: u64,
    increase_ppm: u32,
    decrease_ppm: u32,
) -> Result<Adjuster, &'static str> {
    black_box(Adjuster::new(
        black_box(initial_difficulty),
        black_box(window_seconds),
        black_box(target_min),
        black_box(target_max),
        black_box(floor_difficulty),
        black_box(increase_ppm),
        black_box(decrease_ppm),
        clock.now(),
    ))
}

/// That service's `increment`: the value before any increase this makes.
fn increment(adjuster: &mut Adjuster, clock: &Clock, amount: u32) -> u64 {
    black_box(black_box(adjuster).increment(black_box(amount), clock.now()))
}

/// That service's `get_diff`.
fn get_diff(adjuster: &Adjuster, clock: &Clock) -> u64 {
    black_box(black_box(adjuster).value(clock.now()))
}

/// That service's `set_ppm`.
fn set_ppm(
    adjuster: &mut Adjuster,
    clock: &Clock,
    increase_ppm: u32,
    decrease_ppm: u32,
) -> Result<(), &'static str> {
    black_box(black_box(adjuster).set_ppm(
        black_box(increase_ppm),
        black_box(decrease_ppm),
        clock.now(),
    ))
}

/// That service's `set_targets`.
fn set_targets(
    adjuster: &mut Adjuster,
    clock: &Clock,
    target_min: u32,
    target_max: u32,
) -> Result<(), &'static str> {
    black_box(black_box(adjuster).set_targets(
        black_box(target_min),
        black_box(target_max),
        clock.now(),
    ))
}

// ---------------------------------------------------------------------
// adjustment.rs
// ---------------------------------------------------------------------

#[test]
fn test_diff_adjust_basic() {
    let mut clock = Clock::new();

    let mut adjuster = create(&clock, 3000, 60, 5, 6, 500, 50000, 50000).unwrap();
    clock.start_block();

    // Difficulty does not increase after 4
    increment(&mut adjuster, &clock, 4);

    assert_eq!(get_diff(&adjuster, &clock), 3000);

    // Reduces after a minute
    clock.start_block_after(60);

    assert_eq!(get_diff(&adjuster, &clock), 2850);

    clock.start_block_after(5);

    increment(&mut adjuster, &clock, 7);

    // 7 sales increases the Difficulty by 5%
    assert_eq!(get_diff(&adjuster, &clock), 2992);

    // Adjustments = floor(activity_count / (target_max + 1)). The 7 sales above left no remainder
    // (7 % 7 == 0), so these 18 sales give floor(18 / 7) = 2 steps (5% x 2 on top of 2992).
    clock.start_block_after(5);

    increment(&mut adjuster, &clock, 18);

    assert_eq!(get_diff(&adjuster, &clock), 3298);
}

#[test]
fn test_asymmetric_ppm() {
    let mut clock = Clock::new();

    let mut adjuster = create(&clock, 10000, 60, 5, 6, 1000, 100000, 50000).unwrap();
    clock.start_block();

    assert_eq!(get_diff(&adjuster, &clock), 10000);

    increment(&mut adjuster, &clock, 7);

    clock.start_block();

    assert_eq!(get_diff(&adjuster, &clock), 11000);

    clock.start_block_after(60);

    assert_eq!(get_diff(&adjuster, &clock), 10450);
}

/// Verifies the core rule across targets: `target` activity accumulates with no adjustment and
/// the next unit triggers one, so the number of difficulty steps for `activity_count` accumulated in
/// a window is `floor(activity_count / (target + 1))` (which makes `target == 0` adjust every unit).
///
/// This reproduces the NameMarket usage pattern (`increment(nft, 1)` once per
/// purchase). For example with `target = 3` the steps land on activity 4, 8, 12, ... :
///   activity 1-3 -> 0 steps, activity 4-7 -> 1, activity 8-11 -> 2, activity 12 -> 3.
#[test]
fn test_adjustment_count_matches_floor_activity_over_target_plus_one() {
    let mut clock = Clock::new();

    const INITIAL: u64 = 10_000;
    const WINDOW: u32 = 86_400; // large enough that no window elapses during the test
    const FLOOR: u64 = 1;
    const PPM: u32 = 50_000; // 5%

    // Matches DiffAdjust's per-step math exactly (factor^1 then truncate to u64), so the
    // expected value after `k` single steps is deterministic.
    let factor = 1.0_f64 + (PPM as f64 / 1_000_000_f64);
    let diff_after_steps = |k: u32| -> u64 {
        let mut d = INITIAL;
        for _ in 0..k {
            d = (d as f64 * factor) as u64;
        }
        d
    };
    let expected_steps = |target: u32, activity: u32| -> u32 { activity / (target + 1) };

    for target in [0u32, 1, 2, 3, 5] {
        let mut adjuster =
            create(&clock, INITIAL, WINDOW, target, target, FLOOR, PPM, PPM).unwrap();
        clock.start_block();

        let total_activity = target.max(1) * 3 + 1;
        for activity in 1..=total_activity {
            increment(&mut adjuster, &clock, 1);
            clock.start_block();
            assert_eq!(
                get_diff(&adjuster, &clock),
                diff_after_steps(expected_steps(target, activity)),
                "target={target}: wrong difficulty after {activity} activity"
            );
        }
    }
}

#[test]
fn test_target_zero_increase_every_event() {
    let mut clock = Clock::new();

    let mut adjuster = create(&clock, 1000, 60, 0, 0, 100, 50_000, 50_000).unwrap();
    clock.start_block();

    // With target=0, every increment triggers an adjustment (unlike target=1).
    let expected_paid = [1000, 1050, 1102];
    let expected_post_diff = [1050, 1102, 1157];

    for (paid, post_diff) in expected_paid.iter().zip(expected_post_diff.iter()) {
        let returned = increment(&mut adjuster, &clock, 1);
        clock.start_block();
        assert_eq!(returned, *paid);
        assert_eq!(get_diff(&adjuster, &clock), *post_diff);
    }
}

/// The activity_count remainder must be CARRIED across increments (not reset to 0). A series of
/// individually-below-threshold batches must still earn the adjustments that their
/// cumulative activity count deserves, and a batched increment must match the same activity fed
/// one at a time.
///
/// With `target = 3` (one adjustment per `target + 1 = 4` activity), four increments of 3
/// (12 activity) trace the activity_count as: 3 (no step) -> 6 (1 step, carry 2) -> 5 (1 step,
/// carry 1) -> 4 (1 step, carry 0), i.e. 3 steps. A reset-to-0 implementation would instead
/// fire only on the 2nd and 4th batch (2 steps) and silently drop the carried remainder.
#[test]
fn test_remainder_carries_across_batches() {
    let mut clock = Clock::new();

    const INITIAL: u64 = 10_000;
    const WINDOW: u32 = 86_400; // large enough that no window elapses during the test
    const TARGET: u32 = 3;
    const PPM: u32 = 50_000; // 5%

    let mut batched = create(&clock, INITIAL, WINDOW, TARGET, TARGET, 1, PPM, PPM).unwrap();
    clock.start_block();
    let mut individual = create(&clock, INITIAL, WINDOW, TARGET, TARGET, 1, PPM, PPM).unwrap();
    clock.start_block();

    // Each batch is below the per-step threshold (3 < 4), but the carried remainder makes
    // the 2nd, 3rd and 4th batch each trigger one step. Dropping the remainder would leave
    // the difficulty stuck at 11_025 (only 2 steps).
    let expected_after_each_batch = [10_000u64, 10_500, 11_025, 11_576];
    for expected in expected_after_each_batch {
        increment(&mut batched, &clock, 3);
        clock.start_block();
        assert_eq!(get_diff(&batched, &clock), expected);
    }

    // The same 12 activity, one at a time, must land on the identical difficulty (11_576).
    let mut individual_diff = INITIAL;
    for _ in 0..12 {
        increment(&mut individual, &clock, 1);
        clock.start_block();
        individual_diff = get_diff(&individual, &clock);
    }
    assert_eq!(
        individual_diff, 11_576,
        "batched increments must equal the same activity fed one at a time"
    );
}

// ---------------------------------------------------------------------
// limits.rs
// ---------------------------------------------------------------------

const MAX_DECREASE_PPM: u32 = 1_000_000;
const DECREASE_PPM_ERROR: &str = "decrease_ppm must not exceed 1_000_000";

#[test]
fn test_max_ppm_unclamped() {
    let mut clock = Clock::new();

    let max_ppm = u32::MAX;

    // Max increase ppm (previously rejected above 1_000_000).
    let mut adjuster = create(&clock, 1000, 60, 0, 0, 1, max_ppm, 50_000).unwrap();
    clock.start_block();

    increment(&mut adjuster, &clock, 1);
    let increase_factor = 1.0 + f64::from(max_ppm) / ONE_MILLION;
    let expected_increase = (1000.0 * increase_factor).min(u64::MAX as f64) as u64;
    assert_eq!(get_diff(&adjuster, &clock), expected_increase);

    // set_ppm also accepts values above the old 100% cap for increase.
    let mut adjuster = create(&clock, 2000, 60, 0, 0, 1, 50_000, 50_000).unwrap();
    clock.start_block();
    set_ppm(&mut adjuster, &clock, max_ppm, 50_000).unwrap();
    increment(&mut adjuster, &clock, 1);
    let expected_set_ppm = (2000.0 * increase_factor).min(u64::MAX as f64) as u64;
    assert_eq!(get_diff(&adjuster, &clock), expected_set_ppm);
}

#[test]
fn test_decrease_ppm_rejected_above_100_percent() {
    let mut clock = Clock::new();

    assert_eq!(
        create(&clock, 8000, 0, 10, 10, 500, 50_000, 50_000).err(),
        Some("window seconds must be above 0")
    );

    assert_eq!(
        create(&clock, 8000, 60, 10, 10, 500, 50_000, 1_000_001).err(),
        Some(DECREASE_PPM_ERROR)
    );

    let mut adjuster = create(&clock, 8000, 60, 10, 10, 500, 50_000, MAX_DECREASE_PPM).unwrap();
    clock.start_block();

    assert_eq!(
        set_ppm(&mut adjuster, &clock, 50_000, u32::MAX).err(),
        Some(DECREASE_PPM_ERROR)
    );
}

// A counter past i32::MAX drives `apply_increase`'s `times` past i32::MAX, exercising the
// overflow shortcut. `target_max = 0` makes adjustments == counter, and a modest increase_ppm
// keeps this on the `times`-overflow path (not the separate factor-overflow path).
//
// This is what makes that shortcut's PRECONDITION safe: `factor` derives from `increase_ppm`, so
// it is ppm resolution or coarser (any factor > 1.0 is >= 1.0 + 1 ppm). Even that smallest factor
// raised past i32::MAX overflows f64, so saturating to u64::MAX is always correct here.
#[test]
fn test_increase_times_past_i32_max_saturates() {
    let mut clock = Clock::new();

    let mut adjuster = create(&clock, 1000, 60, 0, 0, 1, 50_000, 50_000).unwrap();
    clock.start_block();

    increment(&mut adjuster, &clock, u32::MAX);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), u64::MAX);
}

// Guards the unit of `increase_ppm`: 1_000_000 ppm must mean exactly +100% (a doubling).
// The expected value is a hard-coded literal on purpose: if someone rescaled the denominator
// (e.g. renamed to `increase_ppb` dividing by 1e9), 1_000_000 would become +0.1% and this
// literal would fail. Do NOT re-derive the expectation from ONE_MILLION.
#[test]
fn test_increase_ppm_is_parts_per_million() {
    let mut clock = Clock::new();

    let mut adjuster = create(&clock, 1000, 60, 0, 0, 1, 1_000_000, 50_000).unwrap();
    clock.start_block();

    increment(&mut adjuster, &clock, 1);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), 2000);
}

#[test]
fn test_saturated_difficulty_and_activity_count() {
    let mut clock = Clock::new();

    // At max difficulty, further increments are valid no-ops on difficulty.
    let mut adjuster = create(&clock, u64::MAX, 60, 0, 0, 1, 50_000, 50_000).unwrap();
    clock.start_block();

    assert_eq!(get_diff(&adjuster, &clock), u64::MAX);
    assert_eq!(increment(&mut adjuster, &clock, 1), u64::MAX);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), u64::MAX);

    // The largest use there is, at once, at the largest rate: the difficulty caps at u64::MAX
    // and stays there. (That service's comment said here that activity_count saturates at
    // u32::MAX instead of wrapping. This case does not hold that: the increase leaves the
    // count at a remainder under 6, so it is never near its largest. What holds it is
    // `the_count_of_use_stops_at_its_largest`, below.)
    let mut adjuster = create(&clock, 1000, 60, 5, 5, 1, u32::MAX, 50_000).unwrap();
    clock.start_block();

    increment(&mut adjuster, &clock, u32::MAX);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), u64::MAX);

    increment(&mut adjuster, &clock, 1);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), u64::MAX);
}

// ---------------------------------------------------------------------
// windows.rs
// ---------------------------------------------------------------------

#[test]
fn test_one_second_window() {
    let mut clock = Clock::new();

    // TEST START
    let mut adjuster = create(&clock, 1000, 1, 5, 5, 1, 20_0000, 50_0000).unwrap();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //         ^current_block
    //              ^last_update (+1 second added to "round up" to the nearest block)

    assert_eq!(get_diff(&adjuster, &clock), 1000);
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //              ^current_block
    //              ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 1000); // Does not decrease because a full second is not considered
                                                   // to have passed yet (because of the rounding up)
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                  ^current_block
    //              ^last_update
    //
    assert_eq!(get_diff(&adjuster, &clock), 500); // A window passed, therefore difficulty has decreased
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                      ^ current_block
    //              ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 250); // Last update hasn't actually changed because getting the window
                                                  // doesn't update when the difficulty is checked
                                                  // Therefore two windows have elapsed, and this shows difficulty
                                                  // decreased twice.
    increment(&mut adjuster, &clock, 6);
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                      ^current_block
    //                          ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 300); // It increments immediately since activity_count exceeded target, which also
                                                  // sets the last_update (window reset)
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                          ^current_block
    //                          ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 300); // Still 300! Just like on creation, no window has yet elapsed because the
                                                  // time of the last update rounds up.
    clock.start_block();
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                                  ^current_block
    //                          ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 75); // Now two whole blocks, and therefore two whole windows have elapsed,
                                                 // should decrease twice.

    // Increment back up a bit
    increment(&mut adjuster, &clock, 6);
    increment(&mut adjuster, &clock, 7);
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                                  ^current_block
    //                                      ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 108);

    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                                      ^current_block
    //                                      ^last_update

    // The 6 + 7 = 13 activity above gave floor(13 / (5 + 1)) = 2 steps and leave a carried
    // activity_count of 1 (13 % 6 == 1), so a single extra unit keeps the activity_count below the next
    // step threshold (target_max + 1 = 6).
    increment(&mut adjuster, &clock, 1);
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                                      ^current_block
    //                                      ^last_update - window not reset because the activity_count stayed below target
    assert_eq!(get_diff(&adjuster, &clock), 108); // difficulty also not changed: activity_count (2) did not exceed target_max
    clock.start_block();
    // Blocks: [0] [1] [2] [3] [4] [5] [6] [7] [8]
    //                                          ^current_block
    //                                      ^last_update
    assert_eq!(get_diff(&adjuster, &clock), 54); // Difficulty decreased because a window elapsed
}

// ---------------------------------------------------------------------
// What none of those would notice
// ---------------------------------------------------------------------

/// A value at which the last bits of a power of the rate are whole units.
const LARGE: u64 = 1_000_000_000_000_001;

// THE POWER OF AN INCREASE, TO THE LAST BIT. Several steps at once are one
// power of the rate, worked out by squaring (`powi`). Each of these
// figures is another by 1 or more if the steps are taken one by one, if
// the power is made by multiplying in turn, or if it is the power of a
// mathematics library (`powf`): for 11 steps of 5%, 1710339358116313 and
// 1710339358116316 (twice) against the 1710339358116315 here.
#[test]
fn several_steps_at_once_are_one_power_to_the_last_bit() {
    const DAY: u32 = 86_400;
    for (ppm, steps, after) in [
        (50_000, 11, 1_710_339_358_116_315u64),
        (50_000, 20, 2_653_297_705_144_423),
        (115_525, 13, 4_142_199_386_217_060),
    ] {
        let mut clock = Clock::new();
        let mut adjuster = create(&clock, LARGE, DAY, 0, 0, 1, ppm, 50_000).unwrap();
        clock.start_block();
        assert_eq!(increment(&mut adjuster, &clock, steps), LARGE);
        assert_eq!(
            get_diff(&adjuster, &clock),
            after,
            "{steps} steps of {ppm} ppm at once"
        );
    }
}

// A FALL OVER SEVERAL WINDOWS IS CUT TO A WHOLE NUMBER AT EACH WINDOW, not
// once at the end: 1000 falls by 5% to 950, to 902 (of 902.5) and to 856
// (of 856.9), where one power of the rate gives 857; and from the large
// value one power gives a figure 1 more than the one here.
#[test]
fn a_fall_over_several_windows_is_cut_at_each_window() {
    for (from, ppm, windows, after) in [
        (1000u64, 50_000, 3, 856u64),
        (LARGE, 231_049, 5, 268_839_655_553_940),
    ] {
        let mut clock = Clock::new();
        // Windows of 1 second; a record's first window begins a second
        // after the block it was made in.
        let adjuster = create(&clock, from, 1, 5, 5, 1, 50_000, ppm).unwrap();
        for _ in 0..windows + 1 {
            clock.start_block();
        }
        assert_eq!(
            get_diff(&adjuster, &clock),
            after,
            "{windows} windows of {ppm} ppm"
        );
    }
}

// THE COUNT OF USE STOPS AT ITS LARGEST: it does not go round to nothing.
// With the upper target at the largest count no increase cuts the count
// down, so the largest count and 1 more of use in one window is still the
// largest count when the window runs out. That is over the lower target
// of 1, and the value stays. A count that had gone round would be 0,
// under the target, and the value would fall by 5% to 950: as it does,
// at the same second, for a record made the same with no use counted.
// (Not a figure asked of the old service: it is that service's line, the
// same here, `saturating_add`.)
#[test]
fn the_count_of_use_stops_at_its_largest() {
    let mut clock = Clock::new();
    let mut adjuster = create(&clock, 1000, 60, 1, u32::MAX, 1, 50_000, 50_000).unwrap();
    let unused = create(&clock, 1000, 60, 1, u32::MAX, 1, 50_000, 50_000).unwrap();
    clock.start_block();
    assert_eq!(increment(&mut adjuster, &clock, u32::MAX), 1000);
    assert_eq!(increment(&mut adjuster, &clock, 1), 1000);
    assert_eq!(black_box(&adjuster).activity_count, u32::MAX);

    // The first window has run out.
    clock.start_block_after(60);
    assert_eq!(get_diff(&adjuster, &clock), 1000);
    assert_eq!(get_diff(&unused, &clock), 950);
}

// A FALL ENDS AT THE FLOOR, AND IN 31,123,109 ROUNDS AT MOST
// (gofractally/psibase#3403). A fall is one round of a loop for each
// window run out, until the floor (`Adjuster::apply_decrease`), and a
// price is read with the windows run out since its row was written
// taken in again at every read. What bounds a run is the floor: here at
// the lowest rate a setter can make, from the largest value there is to
// the least floor, with more windows run out than any fall needs.
// * THE LOWEST RATE A SETTER CAN MAKE IS 1 PART PER MILLION: of every
//   doubling or halving time the setters take, 1 second to the longest
//   (the test on a chain of the times that are refused holds that each
//   setter refuses a longer one), none makes less; and the first time
//   past the longest would make 0.
// * At that rate a record's factor is 0.999999, and the fall from
//   u64::MAX to a floor of 1, with u32::MAX windows run out, is
//   31,123,109 rounds: not one for each window.
// * The record's own reading of the value, 3,000,000,000 windows of a
//   second on, is the floor.
// A setter that could make a rate nearer to nothing, a factor made of
// the rate another way, or a loop that went on under the floor shows
// here as another count.
#[test]
fn a_fall_ends_at_the_floor_in_a_bounded_number_of_rounds() {
    use crate::tables::{time_to_rate_ppm, LONGEST_RATE_TIME_SEC};

    let longest = black_box(LONGEST_RATE_TIME_SEC);
    assert_eq!(longest, 1_386_294);
    let lowest = (1..=longest).map(time_to_rate_ppm).min().unwrap();
    assert_eq!(lowest, 1, "the lowest rate of the times a setter takes");
    assert_eq!(
        time_to_rate_ppm(longest + 1),
        0,
        "the first time a setter refuses"
    );

    let mut clock = Clock::new();
    let adjuster = create(&clock, u64::MAX, 1, 1, 1, 1, 50_000, lowest).unwrap();
    let factor = black_box(&adjuster).decrease_factor();
    assert_eq!(factor, 0.999999);
    assert_eq!(
        Adjuster::apply_decrease(
            black_box(u64::MAX),
            black_box(factor),
            black_box(u32::MAX),
            black_box(1)
        ),
        (1, 31_123_109)
    );

    clock.start_block_after(3_000_000_000);
    assert_eq!(get_diff(&adjuster, &clock), 1);
}

// NEW TARGETS UNDER THE USE ALREADY COUNTED ARE ONE STEP UP, however many
// steps the count holds, and the count starts again from nothing. A use
// of 5 is counted under targets of 5 and 6, and the targets are then set
// to 0 and 1: a step is now every 2 of use, so the count holds two steps
// and 1 over. ONE step is made (1050, not 1102), and nothing is carried:
// one more of use is not over the target of 1, and the one after it is.
// And targets the wrong way round are refused, in that service's words,
// with the record left as it was.
#[test]
fn new_targets_under_the_use_counted_are_one_step_and_the_count_starts_again() {
    let mut clock = Clock::new();
    let mut adjuster = create(&clock, 1000, 60, 5, 6, 1, 50_000, 50_000).unwrap();
    assert_eq!(adjuster.targets(), (5, 6));
    clock.start_block();
    assert_eq!(increment(&mut adjuster, &clock, 5), 1000);
    assert_eq!(get_diff(&adjuster, &clock), 1000);

    let before = adjuster.clone();
    assert_eq!(
        set_targets(&mut adjuster, &clock, 2, 1).err(),
        Some("target_min must not exceed target_max")
    );
    assert_eq!(adjuster, before);

    set_targets(&mut adjuster, &clock, 0, 1).unwrap();
    assert_eq!(adjuster.targets(), (0, 1));
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), 1050);
    assert_eq!(adjuster.activity_count, 0);

    assert_eq!(increment(&mut adjuster, &clock, 1), 1050);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), 1050);
    assert_eq!(increment(&mut adjuster, &clock, 1), 1050);
    clock.start_block();
    assert_eq!(get_diff(&adjuster, &clock), 1102);

    assert_eq!(
        create(&clock, 1000, 60, 7, 6, 1, 50_000, 50_000).err(),
        Some("target_min must not exceed target_max")
    );
}
