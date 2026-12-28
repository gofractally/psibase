//! The roll's arithmetic (`roll.rs`), on its own: no chain
//! (gofractally/psibase#3478).
//!
//! WHAT IS HELD: figures rolled over a number of blocks at once are the
//! figures a step at every one of those blocks leaves, to the last bit;
//! the roll takes no more single steps than its bound, over any number
//! of blocks; the falls of one roll make no more rounds than one fall as
//! the setters let it be and a round for each single step; the time a
//! single step is not handed falls at the end of the roll; a roll
//! taken in two parts, at any block, is the roll taken whole; and what
//! the first of two parts says of its last block is what the step at
//! that block said, with at most two rounds more in the two parts than
//! in the roll taken whole.
//!
//! THE ORACLE IS THE STEP AT EVERY BLOCK. For the use of bandwidth and
//! CPU and for the surge it is `Rate::step` and `Surge::step`, which
//! are the lines a block's start ran before this service stopped being
//! told of one, moved and not changed; that those lines still give the
//! figures they gave is held on a chain, by the pinned figures of
//! `adjuster_inside.rs`. For the index it is `old_index_step` below:
//! the lines of `DiskSurge::new_block` and `keep_index_point` as they
//! were, kept here because the roll has no step of the index to call.
//!
//! THE TIMES OF THE ORACLE'S STEPS ARE THE BLOCKS' OWN: a block's time
//! is whole seconds, and the blocks are a whole number of seconds
//! apart (one, and three). They are figured here from the pace, by
//! nothing of the roll's.
//!
//! BUT FOR THE TIME HELD BACK. A step that takes a use in is handed no
//! more than one window of its adjuster run out, at every block but the
//! last passed (`roll.rs`, "The time a single step is handed"; the rule
//! is written out a second time here, `handed`). WHERE THE BLOCKS CAME
//! NO MORE THAN A WINDOW APART NOTHING IS HELD BACK, and the two tests
//! of the steps say so of every such case: there the oracle is the step
//! at every block's own time and nothing else.

use crate::adjuster::{falls_too_slowly, Adjuster, MAX_FALL_ROUNDS};
use crate::roll::{
    Index, Rate, Rolled, Span, Surge, INDEX_POINTS, MOST_BLOCKS_AVERAGED, MOST_SINGLE_STEPS,
};
use psibase::services::virtual_server::SURGE_FLOOR;
use psibase::TimePointSec;
use std::hint::black_box;

/// The block the figures are of, and its time in seconds.
const BLOCK: u32 = 4_000;
const START: i64 = 1_700_000_000;
const SECOND: i64 = 1_000_000;

/// The seconds between two blocks: two paces.
const PACES: [i64; 2] = [1, 3];

/// The time of the block `j` after the figures' block.
fn block_time(pace: i64, j: u32) -> TimePointSec {
    TimePointSec::from_ticks(START + pace * j as i64)
}

/// The figures' block to the block `blocks` after it, as the service
/// makes the span: from the two blocks' numbers and times.
fn span(pace: i64, blocks: u32) -> Span {
    Span::new(
        BLOCK,
        START * SECOND,
        BLOCK + blocks,
        block_time(pace, blocks).ticks() * SECOND,
    )
    .expect("a block has passed")
}

/// An adjuster in a state of its own: `carried` is the use it has
/// counted, `since` the seconds its window began before the figures'
/// block (-1: a second after it, as an increase leaves it).
fn adjuster(
    window_seconds: u32,
    (target_min, target_max): (u32, u32),
    floor: u64,
    value: u64,
    carried: u32,
    since: i64,
) -> Adjuster {
    black_box(Adjuster {
        window_seconds,
        activity_count: carried,
        target_min,
        target_max,
        floor_difficulty: floor,
        active_difficulty: value,
        last_update: TimePointSec::from_ticks(START - since),
        // A price's rates as `init` makes them: doubling in 600
        // seconds, halving in 1800
        increase_ppm: 1_155,
        decrease_ppm: 385,
    })
}

/// The states an adjuster is rolled from: what it carries is under the
/// lower target, at it, between the two and at the upper one; its
/// window began at the block, before it, long before it, and after it.
fn adjusters(window_seconds: u32, targets: (u32, u32), floor: u64) -> Vec<Adjuster> {
    let (min, max) = targets;
    let mut all = Vec::new();
    for value in [floor, floor.saturating_mul(5_000), u64::MAX / 2] {
        for carried in [0, min.saturating_sub(1), min, max] {
            for since in [0, 2, 100, -1] {
                all.push(adjuster(
                    window_seconds,
                    targets,
                    floor,
                    value,
                    carried,
                    since,
                ));
            }
        }
    }
    all
}

/// THE TIME A STEP OF THE ORACLE IS HANDED, at the block `j` of the
/// `passed` whose own time is `own`. It is the block's own, but that A
/// FIGURE WHICH IS NOT QUIET (`quiet`: no use counted and an average of
/// 0) IS HANDED NO MORE THAN ONE WINDOW RUN OUT, at every block but the
/// last passed. Counts in `held` the steps handed less than their own
/// time.
fn handed(
    adjuster: &Adjuster,
    quiet: bool,
    (j, passed): (u32, u32),
    own: TimePointSec,
    held: &mut u32,
) -> TimePointSec {
    // The last second by which fewer than two windows have run out
    let one_window = adjuster.last_update.ticks() + 2 * adjuster.window_seconds as i64 - 1;
    if quiet || j == passed || own.ticks() <= one_window {
        return own;
    }
    *held += 1;
    TimePointSec::from_ticks(one_window)
}

/// Whether the oracle's steps from `adjuster` hold nothing back at this
/// pace: the blocks come no more than a window apart, and the record's
/// window began within a window of its block (as every write of the
/// figures leaves it).
fn nothing_to_hold(adjuster: &Adjuster, pace: i64) -> bool {
    let window = adjuster.window_seconds as i64;
    pace <= window && START - adjuster.last_update.ticks() < window
}

/// The numbers of blocks passed that are tried, for an average over
/// `window` blocks: 1, 2, the window, one more, ten windows, and many.
fn blocks_passed(window: u32) -> [u32; 6] {
    [1, 2, window, window + 1, 10 * window, 3_000]
}

#[test]
fn no_block_passed_is_no_span() {
    assert_eq!(
        Span::new(BLOCK, START * SECOND, BLOCK, START * SECOND),
        None
    );
    assert_eq!(
        Span::new(BLOCK, START * SECOND, BLOCK, (START + 9) * SECOND),
        None
    );
    assert_eq!(
        Span::new(BLOCK, START * SECOND, BLOCK - 1, (START + 9) * SECOND),
        None
    );
}

#[test]
fn the_time_passed_is_spread_evenly_and_the_rest_goes_first() {
    // 3 blocks in 7 microseconds: 2 each, and 1 before the first.
    let three = Span::new(10, 100, 13, 107).unwrap();
    assert_eq!(three.blocks(), 3);
    assert_eq!(
        [three.time_us(1), three.time_us(2), three.time_us(3)],
        [103, 105, 107]
    );
    assert_eq!(three.number_of(10), None);
    assert_eq!(three.number_of(11), Some(1));
    assert_eq!(three.number_of(13), Some(3));
    assert_eq!(three.number_of(14), None);

    // Blocks a whole number of seconds apart are at their own times,
    // and the last block passed is at the time rolled to.
    for pace in PACES {
        for blocks in [1, 2, 7, 12_345] {
            let span = span(pace, blocks);
            for j in 1..=blocks {
                assert_eq!(span.time(j), block_time(pace, j), "{pace} {blocks} {j}");
            }
        }
    }

    // Two blocks a second: the first of each pair is in the second
    // before. A time that does not go forward leaves every block at
    // the figures' own.
    let halves = Span::new(0, START * SECOND, 4, (START + 2) * SECOND).unwrap();
    assert_eq!(
        [1, 2, 3, 4].map(|j| halves.time(j).ticks() - START),
        [0, 1, 1, 2]
    );
    let back = Span::new(0, START * SECOND, 4, (START - 5) * SECOND).unwrap();
    assert_eq!([1, 4].map(|j| back.time(j).ticks()), [START, START]);
}

/// The states a use is rolled from: none, a use counted and no
/// average, an average and no use, both, an average that is at 0 in a
/// step or two, and the largest figures there are.
fn uses(capacity: u64) -> [(u64, u64); 7] {
    [
        (0, 0),
        (0, capacity / 2),
        (capacity, 0),
        (capacity * 3, capacity * 10),
        (3, 0),
        (1, 1),
        (u64::MAX, u64::MAX),
    ]
}

#[test]
fn a_use_rolled_is_the_use_stepped_block_by_block() {
    const CAPACITY: u64 = 1_000_000;
    // The band a price is held to as `init` makes it: 45% to 55%
    const TARGETS: (u32, u32) = (450_000, 550_000);
    let (mut rolled_at_once, mut held_back) = (0, 0);
    // (A price's window is a second; 7 seconds is for the roll's own
    // arithmetic, which is not written for one length.)
    for (pace, window_seconds) in [(1, 1), (3, 1), (1, 7), (3, 7)] {
        for blocks in [1u8, 5, 255] {
            {
                for adjuster in adjusters(window_seconds, TARGETS, 1) {
                    for (avg_usage, current_usage) in uses(CAPACITY) {
                        let start = Rate {
                            blocks,
                            capacity: CAPACITY,
                            avg_usage,
                            current_usage,
                            adjuster: adjuster.clone(),
                        };
                        for passed in blocks_passed(blocks as u32) {
                            let mut stepped = start.clone();
                            let mut last = (0, 0);
                            let mut held = 0;
                            for j in 1..=passed {
                                let quiet = stepped.avg_usage == 0 && stepped.current_usage == 0;
                                let now = handed(
                                    &stepped.adjuster,
                                    quiet,
                                    (j, passed),
                                    block_time(pace, j),
                                    &mut held,
                                );
                                last = stepped.step(now);
                            }
                            let mut rolled = start.clone();
                            let told = rolled.roll(&span(pace, passed), 0, passed);
                            let what = || format!("{pace} s, {passed} blocks, from {start:?}");
                            assert_eq!(rolled, stepped, "{}", what());
                            assert_eq!((told.ppm, told.value), last, "{}", what());
                            assert!(told.single_steps <= MOST_SINGLE_STEPS, "{}", what());
                            if told.single_steps < passed {
                                rolled_at_once += 1;
                            }
                            // (Every step above was at its block's own
                            // time.)
                            if nothing_to_hold(&adjuster, pace) {
                                assert_eq!(held, 0, "{}", what());
                            }
                            held_back += held;

                            // In two parts, as the roll is taken where a
                            // block's figures are wanted on the way.
                            for part in [1, passed / 2, passed - 1] {
                                if part == 0 || part >= passed {
                                    continue;
                                }
                                let mut parted = start.clone();
                                parted.roll(&span(pace, passed), 0, part);
                                let told_parted = parted.roll(&span(pace, passed), part, passed);
                                assert_eq!(parted, stepped, "in two parts at {part}: {}", what());
                                assert_eq!(
                                    (told_parted.ppm, told_parted.value),
                                    last,
                                    "in two parts at {part}: {}",
                                    what()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    // (The test is of the closed step and not only of single steps, and
    // of steps handed less than their own time.)
    assert!(rolled_at_once > 1_000, "{rolled_at_once}");
    assert!(held_back > 1_000, "{held_back}");
}

#[test]
fn a_surge_rolled_is_the_surge_stepped_block_by_block() {
    // The band the surge's controller is held to as it starts: 50% to
    // 100% of the target rate
    const TARGETS: (u32, u32) = (500_000, 1_000_000);
    let (mut rolled_at_once, mut held_back) = (0, 0);
    for pace in PACES {
        for blocks_avg in [1, 60, MOST_BLOCKS_AVERAGED] {
            for target_rate in [0, 32_768] {
                for adjuster in adjusters(1, TARGETS, SURGE_FLOOR) {
                    for (avg_taken, taken) in [
                        (0, 0),
                        (0, -5_000),
                        (0, 40_000),
                        (32_768, 0),
                        (100_000, 1_000_000),
                        (2, -1),
                        (u64::MAX, i64::MAX),
                    ] {
                        let start = Surge {
                            blocks_avg,
                            target_rate,
                            taken,
                            avg_taken,
                            multiplier: adjuster.active_difficulty.max(SURGE_FLOOR),
                            adjuster: adjuster.clone(),
                        };
                        for passed in blocks_passed(blocks_avg) {
                            let mut stepped = start.clone();
                            let mut last = (0, 0);
                            let mut held = 0;
                            for j in 1..=passed {
                                let quiet = stepped.avg_taken == 0 && stepped.taken <= 0;
                                let now = handed(
                                    &stepped.adjuster,
                                    quiet,
                                    (j, passed),
                                    block_time(pace, j),
                                    &mut held,
                                );
                                last = stepped.step(now);
                            }
                            let mut rolled = start.clone();
                            let told = rolled.roll(&span(pace, passed), 0, passed);
                            let what = || format!("{pace} s, {passed} blocks, from {start:?}");
                            assert_eq!(rolled, stepped, "{}", what());
                            assert_eq!((told.ppm, told.value), last, "{}", what());
                            assert!(told.single_steps <= MOST_SINGLE_STEPS, "{}", what());
                            if told.single_steps < passed {
                                rolled_at_once += 1;
                            }
                            if nothing_to_hold(&adjuster, pace) {
                                assert_eq!(held, 0, "{}", what());
                            }
                            held_back += held;
                            for part in [1, passed / 2, passed - 1] {
                                if part == 0 || part >= passed {
                                    continue;
                                }
                                let mut parted = start.clone();
                                parted.roll(&span(pace, passed), 0, part);
                                let told_parted = parted.roll(&span(pace, passed), part, passed);
                                assert_eq!(parted, stepped, "in two parts at {part}: {}", what());
                                assert_eq!(
                                    (told_parted.ppm, told_parted.value),
                                    last,
                                    "in two parts at {part}: {}",
                                    what()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(rolled_at_once > 1_000, "{rolled_at_once}");
    assert!(held_back > 1_000, "{held_back}");
}

/// ONE BLOCK'S START OF THE INDEX AS IT WAS (`DiskSurge::new_block`,
/// the lines of the running sum, and `keep_index_point`), on the
/// figures alone. Returns whether the points were written.
fn old_index_step(index: &mut Index, block: u32, spot: u64) -> bool {
    let blocks = block.saturating_sub(index.block).max(1);
    index.cumulative = index
        .cumulative
        .wrapping_add(spot.wrapping_mul(blocks as u64));
    index.block = block;

    let step = (index.window_blocks / INDEX_POINTS).max(1);
    let due = index
        .points
        .last()
        .is_none_or(|last| index.block.saturating_sub(last.0) >= step);
    if !due {
        return false;
    }
    index.points.push((index.block, index.cumulative));
    let far = index.block.saturating_sub(index.window_blocks);
    while index.points.len() > 1 && index.points[1].0 <= far {
        index.points.remove(0);
    }
    true
}

#[test]
fn an_index_rolled_is_the_index_stepped_block_by_block() {
    // (A sum that wraps is a sum too: the last price is a large one.)
    for spot in [977, u64::MAX / 3] {
        for window_blocks in [1, 5, 16, 17, 31, 32, 100, 86_400] {
            // The states an index is rolled from: its first point only
            // (as `startBilling` and `restart_index` leave it), no point
            // at all, and what some blocks one by one leave.
            let first_point = Index {
                window_blocks,
                block: BLOCK,
                cumulative: 12_345,
                points: vec![(BLOCK, 12_345)],
            };
            let mut starts = vec![
                first_point.clone(),
                Index {
                    points: vec![],
                    ..first_point.clone()
                },
            ];
            for lived in [
                1,
                3,
                window_blocks / 2 + 1,
                window_blocks + 7,
                3 * window_blocks,
            ] {
                let mut index = first_point.clone();
                for block in BLOCK + 1..=BLOCK + lived {
                    old_index_step(&mut index, block, 500);
                }
                starts.push(index);
            }
            for start in starts {
                let step = (window_blocks / INDEX_POINTS).max(1);
                for passed in [
                    1,
                    2,
                    step,
                    step + 1,
                    window_blocks,
                    window_blocks + 1,
                    10 * window_blocks,
                ] {
                    let to = start.block + passed;
                    let mut stepped = start.clone();
                    let mut written = false;
                    for block in start.block + 1..=to {
                        written |= old_index_step(&mut stepped, block, spot);
                    }
                    let mut rolled = start.clone();
                    let changed = rolled.roll(to, spot);
                    let what = || {
                        format!(
                            "a window of {window_blocks}, {passed} blocks, at {spot}, from {start:?}"
                        )
                    };
                    assert_eq!(rolled, stepped, "{}", what());
                    assert_eq!(changed, written, "{}", what());
                    assert!(
                        rolled.points.len() <= 2 * INDEX_POINTS as usize,
                        "{}",
                        what()
                    );

                    // In two parts.
                    for part in [1, passed / 2, passed - 1] {
                        if part == 0 || part >= passed {
                            continue;
                        }
                        let mut parted = start.clone();
                        parted.roll(start.block + part, spot);
                        parted.roll(to, spot);
                        assert_eq!(parted, stepped, "in two parts at {part}: {}", what());
                    }
                }
            }
        }
    }
}

/// THE BOUND. From the largest figures, over the most blocks an average
/// may be taken over, a roll takes `MOST_SINGLE_STEPS` single steps and
/// not one more, over four thousand million blocks; and those blocks in
/// two parts are the same figures.
#[test]
fn a_roll_over_any_number_of_blocks_takes_no_more_steps_than_its_bound() {
    const BLOCKS: u32 = 4_000_000_000;
    // 4,000 million blocks in 2,000 million seconds: some 63 years.
    let long = Span::new(0, START * SECOND, BLOCKS, (START + 2_000_000_000) * SECOND).unwrap();

    let rate = Rate {
        blocks: MOST_BLOCKS_AVERAGED as u8,
        capacity: 1,
        avg_usage: u64::MAX,
        current_usage: u64::MAX,
        adjuster: adjuster(1, (450_000, 550_000), 1, 1, 0, 0),
    };
    let mut rolled = rate.clone();
    let told = rolled.roll(&long, 0, BLOCKS);
    assert_eq!(told.single_steps, MOST_SINGLE_STEPS);
    assert_eq!((rolled.avg_usage, rolled.current_usage), (0, 0));
    // (and the price, which the use took to the largest there is, is
    // back at its floor after that long)
    assert_eq!((told.ppm, told.value), (0, 1));
    assert_eq!(rolled.adjuster.active_difficulty, 1);
    for part in [
        1,
        9,
        MOST_SINGLE_STEPS,
        MOST_SINGLE_STEPS + 1,
        3_999_999_990,
    ] {
        let mut parted = rate.clone();
        let first = parted.roll(&long, 0, part);
        let second = parted.roll(&long, part, BLOCKS);
        assert_eq!(parted, rolled, "in two parts at {part}");
        assert_eq!(first.single_steps + second.single_steps, MOST_SINGLE_STEPS);
    }
    // One block less to average over is fewer steps: the bound is the
    // count's.
    let mut fewer = Rate {
        blocks: MOST_BLOCKS_AVERAGED as u8 - 1,
        ..rate.clone()
    };
    assert!(fewer.roll(&long, 0, BLOCKS).single_steps < MOST_SINGLE_STEPS);

    let surge = Surge {
        blocks_avg: MOST_BLOCKS_AVERAGED,
        target_rate: 1,
        taken: i64::MAX,
        avg_taken: u64::MAX,
        multiplier: SURGE_FLOOR,
        adjuster: adjuster(1, (500_000, 1_000_000), SURGE_FLOOR, SURGE_FLOOR, 0, 0),
    };
    let mut rolled = surge.clone();
    let told = rolled.roll(&long, 0, BLOCKS);
    assert_eq!(told.single_steps, MOST_SINGLE_STEPS);
    assert_eq!((rolled.avg_taken, rolled.taken), (0, 0));
    assert_eq!((told.ppm, told.value), (0, SURGE_FLOOR));
    assert_eq!(rolled.multiplier, SURGE_FLOOR);
    for part in [
        1,
        9,
        MOST_SINGLE_STEPS,
        MOST_SINGLE_STEPS + 1,
        3_999_999_990,
    ] {
        let mut parted = surge.clone();
        parted.roll(&long, 0, part);
        parted.roll(&long, part, BLOCKS);
        assert_eq!(parted, rolled, "in two parts at {part}");
    }

    // The index: its points are made for the window, not for the
    // blocks.
    let mut index = Index {
        window_blocks: 86_400,
        block: 0,
        cumulative: 0,
        points: vec![(0, 0)],
    };
    assert!(index.roll(BLOCKS, 7));
    assert_eq!(index.block, BLOCKS);
    assert_eq!(index.cumulative, 7 * BLOCKS as u64);
    assert!(index.points.len() <= 2 * INDEX_POINTS as usize);
    let step = 86_400 / INDEX_POINTS;
    let newest = *index.points.last().unwrap();
    assert_eq!(
        newest,
        (BLOCKS - BLOCKS % step, 7 * (BLOCKS - BLOCKS % step) as u64)
    );
    // (one point is kept at the window's far end or beyond it, and the
    // next is inside the window)
    assert!(index.points[0].0 <= newest.0 - 86_400);
    assert!(index.points[1].0 > newest.0 - 86_400);
}

/// The slowest rate of falling a setter takes for a record with this
/// floor, in parts per million a window: the least the setters' own
/// check takes (`falls_too_slowly`; a setter makes no rate under 1).
fn slowest_fall_taken(floor: u64) -> u32 {
    (1..=1_000_000)
        .find(|ppm| falls_too_slowly("the time", "the figure", *ppm, floor).is_none())
        .expect("some rate is taken")
}

/// The use a figure is rolled with: the blocks it is averaged over, a
/// block's capacity (for the surge: the target rate), the use averaged
/// and the use counted since the figures were written.
#[derive(Clone, Copy)]
struct Use {
    blocks: u32,
    capacity: u64,
    averaged: u64,
    counted: u64,
}

/// No use at all: the figure is quiet, and a roll of it is one closed
/// step.
const QUIET: Use = Use {
    blocks: MOST_BLOCKS_AVERAGED,
    capacity: 1,
    averaged: 0,
    counted: 0,
};

/// The largest figures there are, against a capacity of 1 and over the
/// most blocks: the value is driven up in every single step, and there
/// are the most single steps.
const LARGEST: Use = Use {
    blocks: MOST_BLOCKS_AVERAGED,
    capacity: 1,
    averaged: u64::MAX,
    counted: u64::MAX,
};

/// A price's use, or the surge: a figure to roll.
#[derive(Debug, Clone, PartialEq)]
enum Figure {
    Price(Rate),
    Surge(Surge),
}

impl Figure {
    fn roll(&mut self, span: &Span, after: u32, upto: u32) -> Rolled {
        match self {
            Figure::Price(rate) => rate.roll(span, after, upto),
            Figure::Surge(surge) => surge.roll(span, after, upto),
        }
    }

    fn adjuster(&self) -> &Adjuster {
        match self {
            Figure::Price(rate) => &rate.adjuster,
            Figure::Surge(surge) => &surge.adjuster,
        }
    }

    /// One block's start at this time: the oracle's step (`Rate::step`,
    /// `Surge::step`).
    fn step(&mut self, now: TimePointSec) -> (u32, u64) {
        match self {
            Figure::Price(rate) => rate.step(now),
            Figure::Surge(surge) => surge.step(now),
        }
    }

    /// Whether a step changes nothing but the adjuster's windows: read
    /// from the figures here, as the two tests of the steps read it.
    fn is_quiet(&self) -> bool {
        match self {
            Figure::Price(rate) => rate.avg_usage == 0 && rate.current_usage == 0,
            Figure::Surge(surge) => surge.avg_taken == 0 && surge.taken <= 0,
        }
    }
}

/// A figure whose value is AT THE LARGEST THERE IS: a price (the floor
/// is 1) or the surge. Its adjuster has counted nothing and its window
/// begins at the first second there is, where the spans it is rolled
/// over begin; its band is a price's as `init` makes it, 45% to 55%.
fn at_the_top(floor: u64, (increase_ppm, decrease_ppm): (u32, u32), used: Use) -> Figure {
    let adjuster = black_box(Adjuster {
        window_seconds: 1,
        activity_count: 0,
        target_min: 450_000,
        target_max: 550_000,
        floor_difficulty: floor,
        active_difficulty: u64::MAX,
        last_update: TimePointSec::from_ticks(0),
        increase_ppm,
        decrease_ppm,
    });
    if floor == SURGE_FLOOR {
        Figure::Surge(Surge {
            blocks_avg: used.blocks,
            target_rate: used.capacity,
            taken: used.counted.min(i64::MAX as u64) as i64,
            avg_taken: used.averaged,
            multiplier: u64::MAX,
            adjuster,
        })
    } else {
        Figure::Price(Rate {
            blocks: used.blocks as u8,
            capacity: used.capacity,
            avg_usage: used.averaged,
            current_usage: used.counted,
            adjuster,
        })
    }
}

/// One roll, whole, of a figure at the top (`at_the_top`). Returns what
/// the roll said and the adjuster as the roll left it.
fn roll_from_the_top(floor: u64, rates: (u32, u32), used: Use, span: &Span) -> (Rolled, Adjuster) {
    let mut figure = at_the_top(floor, rates, used);
    let told = figure.roll(span, 0, span.blocks());
    (told, figure.adjuster().clone())
}

/// THE MOST ROUNDS THE FALLS OF ONE ROLL OF ONE FIGURE MAKE: a round
/// for each single step, one fall as long as the setters let a fall
/// be, and the round more a closed step may make.
fn most_rounds(single_steps: u32) -> u64 {
    single_steps as u64 + MAX_FALL_ROUNDS as u64 + 1
}

/// THE ROUNDS OF A FALL (gofractally/psibase#3478). A value falls in a
/// loop of one round a window, and the roll runs that loop in the first
/// billed transaction of a block, under a run limit. The loop is cut
/// nowhere. THE SETTERS TAKE NO RATE OF FALLING AT WHICH THE LARGEST
/// VALUE THERE IS NEEDS MORE THAN `MAX_FALL_ROUNDS` ROUNDS TO REACH ITS
/// FLOOR, and A ROLL MAKES ONE FALL: a single step is handed one window
/// at most, and the time left goes to the roll's end. What is held
/// here, for a price and for the surge, at the slowest rate the
/// setters' own check takes:
///
/// * the count of the worst fall at that rate is within the bound, the
///   next slower rate is refused, and the rates of `init` count to the
///   figures the texts give;
/// * a roll of a quiet figure from the largest value, over THE LONGEST
///   QUIET TIME THERE IS, in one block, in two, and in thousands of
///   millions: one fall, and at most one round more;
/// * a roll from the largest figures over blocks that came a second
///   apart: no more than a round for each single step, and the closed
///   step's;
/// * A CHAIN THAT STOOD STILL (a time of months, and of the longest
///   there is, spread over a few blocks and over many) with its use
///   averaged at the largest there is: a round for each single step
///   and ONE fall, made by the last block where every step is a single
///   one and by the closed step where one follows. Handed the whole
///   time of its block, every single step made a fall of its own:
///   7,983,200 rounds for a price over 40 blocks.
///
/// FAULTS this fails from: a setter's check that takes a slower rate
/// (with the check taken out: 31,123,109 rounds for a price); a count
/// worked out some other way than by the loop; a second run of the
/// adjuster in the closed step that starts a fall anew; a single step
/// handed the whole time of its block.
#[test]
fn a_roll_makes_no_more_rounds_than_the_setters_let_a_fall_take() {
    // The longest quiet time there is: from the first second a block's
    // time can name to the last.
    const LONGEST_QUIET: i64 = u32::MAX as i64;
    // The rates of rising a setter makes: a price's as `init` makes it,
    // and the fastest (a doubling time of one second)
    const RISE_OF_INIT: u32 = 1_155;
    const FASTEST_RISE: u32 = 693_147;

    for (figure, floor, slowest_taken, init_ppm, init_worst) in [
        ("a price", 1, 182, 385, 96_283),
        ("the surge", SURGE_FLOOR, 153, 193, 158_241),
    ] {
        // THE SLOWEST RATE A SETTER TAKES
        let slowest = slowest_fall_taken(floor);

        // A QUIET FIGURE AT THE TOP, OVER THE LONGEST QUIET TIME
        let mut most = 0;
        for blocks in [1, 2, 3, 1_000, 4_000_000_000] {
            let span = Span::new(0, 0, blocks, LONGEST_QUIET * SECOND).unwrap();
            let (told, left) = roll_from_the_top(floor, (RISE_OF_INIT, slowest), QUIET, &span);
            assert_eq!(told.single_steps, 0, "{figure}, {blocks} blocks");
            assert_eq!(left.active_difficulty, floor, "{figure}, {blocks} blocks");
            assert!(
                told.fall_rounds <= most_rounds(0),
                "{figure}, {blocks} blocks: {} rounds",
                told.fall_rounds
            );
            most = most.max(told.fall_rounds);
        }

        // ITS COUNT, and the figures the texts give
        assert_eq!(slowest, slowest_taken, "{figure}");
        let worst = Adjuster::worst_fall_rounds(slowest, floor);
        assert!(worst <= MAX_FALL_ROUNDS, "{figure}: {worst}");
        assert!(
            Adjuster::worst_fall_rounds(slowest - 1, floor) > MAX_FALL_ROUNDS,
            "{figure}: the next slower rate is within the bound too"
        );
        // (no faster rate is refused: the slowest taken is the worst)
        for faster in (slowest..slowest + 200).chain([1_000, 10_000, 500_000, 1_000_000]) {
            let rounds = Adjuster::worst_fall_rounds(faster, floor);
            assert!(rounds <= worst, "{figure}: {rounds} rounds at {faster}");
        }
        assert_eq!(
            Adjuster::worst_fall_rounds(init_ppm, floor),
            init_worst,
            "{figure}: the rate of init"
        );
        println!(
            "{figure}: the slowest fall a setter takes is {slowest} parts per million, \
             {worst} rounds from the top; the rate of init, {init_ppm}: {init_worst}"
        );
        // (The round more is made: in two blocks the first run of the
        // adjuster reaches the floor and the second finds it there.)
        assert_eq!(most, worst as u64 + 1, "{figure}");

        // THE LARGEST FIGURES, OVER BLOCKS THAT CAME A SECOND APART
        const BLOCKS: u32 = 3_000_000;
        let span = Span::new(0, 0, BLOCKS, BLOCKS as i64 * SECOND).unwrap();
        for rise in [RISE_OF_INIT, FASTEST_RISE] {
            let (told, left) = roll_from_the_top(floor, (rise, slowest), LARGEST, &span);
            assert_eq!(told.single_steps, MOST_SINGLE_STEPS, "{figure}");
            assert_eq!(left.active_difficulty, floor, "{figure}");
            assert!(
                told.fall_rounds <= most_rounds(told.single_steps),
                "{figure}, rising {rise}: {} rounds",
                told.fall_rounds
            );
            println!(
                "{figure}: the largest figures over blocks a second apart, rising {rise}: \
                 {} rounds",
                told.fall_rounds
            );
        }

        // A CHAIN THAT STOOD STILL: 40 blocks, 400,000 seconds each. The
        // use averaged is over the upper target in every one of them,
        // at the fastest rise the value is back at the top after each,
        // and each has more windows than a fall has rounds. EVERY STEP
        // IS A SINGLE ONE: each makes one round, and the last block
        // takes the time left and makes the one fall.
        const STOOD: u32 = 40;
        let span = Span::new(0, 0, STOOD, STOOD as i64 * 400_000 * SECOND).unwrap();
        let (told, _) = roll_from_the_top(floor, (FASTEST_RISE, slowest), LARGEST, &span);
        assert_eq!(told.single_steps, STOOD, "{figure}");
        assert!(
            told.fall_rounds <= most_rounds(told.single_steps),
            "{figure}, {STOOD} blocks of a chain that stood still: {} rounds",
            told.fall_rounds
        );
        assert_eq!(
            told.fall_rounds,
            STOOD as u64 - 1 + worst as u64,
            "{figure}"
        );
        println!(
            "{figure}: a chain that stood still, {STOOD} blocks: {} rounds",
            told.fall_rounds
        );

        // AND OVER MORE BLOCKS THAN THERE ARE SINGLE STEPS: 20,000 in the
        // longest time there is, some 214,000 seconds each. One round
        // for each single step, and the closed step takes the time
        // left: one fall, and at most a round more.
        const MANY: u32 = 20_000;
        let span = Span::new(0, 0, MANY, LONGEST_QUIET * SECOND).unwrap();
        let (told, left) = roll_from_the_top(floor, (FASTEST_RISE, slowest), LARGEST, &span);
        assert_eq!(told.single_steps, MOST_SINGLE_STEPS, "{figure}");
        assert_eq!(left.active_difficulty, floor, "{figure}");
        assert!(
            told.fall_rounds <= most_rounds(told.single_steps),
            "{figure}, {MANY} blocks of a chain that stood still: {} rounds",
            told.fall_rounds
        );
        println!(
            "{figure}: a chain that stood still, {MANY} blocks: {} rounds",
            told.fall_rounds
        );
    }
}

/// THE TIME A SINGLE STEP IS NOT HANDED IS NOT LOST
/// (gofractally/psibase#3478). A value at the top, a stand-still of
/// 100,000 seconds (about half of what the slowest fall takes, so that
/// no value ends at its floor, where every count would agree), and a
/// figure whose use is UNDER THE LOWER TARGET in every step, so that
/// every window run out is a window of falling. However the time is
/// given out, THE VALUE FALLS FOR ALL OF IT AND ENDS THE SAME:
///
/// * in one block, which is handed all of it;
/// * in 40 blocks that are all single steps: one window each, and the
///   last block takes what is left;
/// * in 400 blocks of which the first are single steps and the rest one
///   closed step, which takes what is left;
/// * and for a quiet figure, where all of it is the closed step's.
///
/// The value they end at is the loop's own, asked for 100,000 rounds,
/// and the window of each begins anew at the roll's last second.
///
/// WHERE IT IS NOT THE SAME, by the adjuster's rule and not the roll's:
/// the windows an operation takes in are judged by THE USE CARRIED TO
/// IT. A figure whose use is within its band when the last block takes
/// the time left does not fall for that time, as it would not have at
/// that block's start on a chain that reported one. Held here too.
///
/// FAULTS this fails from: the last block handed one window like the
/// others (the time left stays behind in the record: one round where
/// 100,000 are due); a single step handed the whole time of its block
/// (the figure within its band falls 2,500 rounds in its first step),
/// two windows, or none; every step a block early.
#[test]
fn the_time_a_single_step_is_not_handed_falls_at_the_end_of_the_roll() {
    const STOOD_STILL: i64 = 100_000;
    let span = |blocks: u32| Span::new(0, 0, blocks, STOOD_STILL * SECOND).unwrap();

    for (figure, floor) in [("a price", 1), ("the surge", SURGE_FLOOR)] {
        let rates = (1_155, slowest_fall_taken(floor));

        // A QUIET FIGURE: all the time is the closed step's.
        let (told, quiet) = roll_from_the_top(floor, rates, QUIET, &span(40));
        let fall_of = |windows: u32| {
            Adjuster::apply_decrease(u64::MAX, quiet.decrease_factor(), windows, floor).0
        };
        let fallen = fall_of(STOOD_STILL as u32);
        assert!(floor < fallen && fallen < u64::MAX, "{figure}: {fallen}");
        assert_eq!(told.single_steps, 0, "{figure}");
        assert_eq!(told.fall_rounds, STOOD_STILL as u64, "{figure}");
        assert_eq!(
            (quiet.active_difficulty, quiet.last_update.ticks()),
            (fallen, STOOD_STILL),
            "{figure}"
        );

        // A USE OF 40% OF CAPACITY, under the lower target of 45%:
        // averaged over the most blocks it lasts the 40, and averaged
        // over 5 it is at 0 before the 400 are over.
        for (blocks_avg, blocks, all_single) in [
            (MOST_BLOCKS_AVERAGED, 1, true),
            (MOST_BLOCKS_AVERAGED, 40, true),
            (5, 400, false),
        ] {
            let under = Use {
                blocks: blocks_avg,
                capacity: 1_000_000,
                averaged: 400_000,
                counted: 400_000,
            };
            let (told, left) = roll_from_the_top(floor, rates, under, &span(blocks));
            let what = || format!("{figure}, {blocks} blocks, {} single", told.single_steps);
            if all_single {
                assert_eq!(told.single_steps, blocks, "{}", what());
            } else {
                assert!(
                    1 < told.single_steps && told.single_steps < blocks,
                    "{}",
                    what()
                );
            }
            assert_eq!(told.fall_rounds, STOOD_STILL as u64, "{}", what());
            assert_eq!(
                (left.active_difficulty, left.last_update.ticks()),
                (fallen, STOOD_STILL),
                "{}",
                what()
            );
        }

        // WITHIN ITS BAND: 54% of capacity, averaged over the most
        // blocks, is still over 45% forty blocks on. The first step
        // falls for its one window (nothing was carried to it); no step
        // after it falls; and the last block, which takes the time
        // left, has a use within the band carried to it: no fall for
        // that time.
        let within = Use {
            blocks: MOST_BLOCKS_AVERAGED,
            capacity: 1_000_000,
            averaged: 540_000,
            counted: 540_000,
        };
        let (told, left) = roll_from_the_top(floor, rates, within, &span(40));
        assert_eq!((told.single_steps, told.fall_rounds), (40, 1), "{figure}");
        assert_eq!(
            (left.active_difficulty, left.last_update.ticks()),
            (fall_of(1), STOOD_STILL),
            "{figure}"
        );
    }
}

/// A ROLL TAKEN IN TWO PARTS, AT ANY BLOCK, IS THE ROLL TAKEN WHOLE
/// (gofractally/psibase#3478). The writer of the figures takes a roll
/// in two parts, at the newest block passed whose number is a multiple
/// of ten (`figures::brought_up`, for the history), and a reader takes
/// it whole (`figures::rate_now`, `figures::disk_now`): the two must
/// come to one answer. The time a single step is handed is by the
/// record and the span alone, and by nothing of the part it is taken
/// in. Held here AFTER A STAND-STILL, where steps are handed less than
/// their blocks' times, with the roll parted at EVERY block passed: so
/// at the tenth, wherever it lies.
///
/// The figure is one for which it matters where the time is taken in:
/// its use is within the band at the first blocks and under it at the
/// last, so that the time left falls or does not by the step that
/// takes it. Averaged over the most blocks every block is a single
/// step; averaged over 2, a closed step follows the single ones.
///
/// FAULT this fails from: the first step of a part handed its block's
/// whole time, as the first block of a roll might be thought to be
/// owed (a roll then depends on where it is parted).
#[test]
fn a_roll_taken_in_two_parts_at_any_block_is_the_roll_taken_whole() {
    const STOOD_STILL: i64 = 100_000;
    const BLOCKS: u32 = 40;
    let span = Span::new(0, 0, BLOCKS, STOOD_STILL * SECOND).unwrap();

    for (figure, floor) in [("a price", 1), ("the surge", SURGE_FLOOR)] {
        let rates = (1_155, slowest_fall_taken(floor));
        for (blocks_avg, all_single) in [(MOST_BLOCKS_AVERAGED, true), (2, false)] {
            // 50% of capacity, within the band of 45% to 55%; with no
            // more use counted the average is under it some blocks on.
            let used = Use {
                blocks: blocks_avg,
                capacity: 1_000_000,
                averaged: 500_000,
                counted: 500_000,
            };
            let start = at_the_top(floor, rates, used);
            let mut whole = start.clone();
            let told = whole.roll(&span, 0, BLOCKS);
            let what = || format!("{figure}, averaged over {blocks_avg}");
            assert_eq!(told.single_steps == BLOCKS, all_single, "{}", what());
            // (The value fell, and not to its floor: where the time was
            // taken in shows in it.)
            let value = whole.adjuster().active_difficulty;
            assert!(floor < value && value < u64::MAX, "{}: {value}", what());
            assert_eq!(whole.adjuster().last_update.ticks(), STOOD_STILL);

            for part in 1..BLOCKS {
                let mut parted = start.clone();
                parted.roll(&span, 0, part);
                let told_parted = parted.roll(&span, part, BLOCKS);
                assert_eq!(parted, whole, "parted at {part}: {}", what());
                assert_eq!(
                    (told_parted.ppm, told_parted.value),
                    (told.ppm, told.value),
                    "parted at {part}: {}",
                    what()
                );
            }
        }
    }
}

/// THE MOST ROUNDS THE FALLS OF ONE FIGURE MAKE WHERE THE FIGURES ARE
/// BROUGHT UP, which takes the roll in two parts (`figures::brought_up`):
/// a round for each single step, one fall as long as the setters let a
/// fall be, and THREE rounds more, where one roll makes one
/// (`most_rounds`). Each part may end in a closed step, each closed step
/// runs its adjuster twice, and every run after the one that ended the
/// fall finds the value at its floor and makes one round.
fn most_rounds_in_two_parts(single_steps: u32) -> u64 {
    single_steps as u64 + MAX_FALL_ROUNDS as u64 + 3
}

/// WHAT A ROLL IN TWO PARTS TELLS (gofractally/psibase#3478). The writer
/// of the figures takes the roll in two parts at the newest block passed
/// whose number is a multiple of ten (`figures::brought_up`), and THE
/// HISTORY IS TOLD WHAT THE FIRST PART SAID of that block: the figure of
/// the block before it and the value its adjuster answered there
/// (`block_summary`). The tests above hold the record the two parts
/// leave and what the second part says. Held here:
///
/// * THE FIRST PART SAYS OF ITS LAST BLOCK WHAT THE STEP AT THAT BLOCK
///   SAID, for a price and for the surge, parted at every block passed:
///   where the blocks came within a window, where time is held back,
///   and where the first part ends in a closed step. (The block a first
///   part ends at is not the last passed, so its step is handed one
///   window like any other: the oracle's rule, `handed`, with the last
///   block of the SPAN.)
/// * THE SINGLE STEPS of the two parts are those of the roll taken
///   whole.
/// * THE ROUNDS of the two parts are the whole's and AT MOST TWO MORE.
///   A roll taken whole runs the adjuster of a quiet figure twice; two
///   parts that both end in a closed step run it four times, and a run
///   that finds the value at its floor makes one round. So bringing the
///   figures up makes at most a round for each single step, one fall and
///   three rounds more (`most_rounds_in_two_parts`), which is two over
///   the bound of one roll. THE THREE ROUNDS MORE ARE REACHED: a quiet
///   figure at the top over the longest time there is, parted anywhere
///   but at its first or last block, makes the fall of its rate and
///   three. The most single steps are reached by themselves, below.
///   THE BOUND'S OWN NUMBER IS NOT, and cannot be: no rate a setter
///   takes needs `MAX_FALL_ROUNDS` rounds for its fall.
/// * THE CASE AS IT COMES ON A CHAIN: figures of block 8, quiet, their
///   value at its floor, brought up to block 13, the blocks a second
///   apart. Parted where the writer parts it, at block 10: four rounds,
///   where the roll taken whole makes two.
///
/// FAULTS this fails from: a closed step whose answer is told only by
/// the part that ends the roll; the rounds of a second part not told; a
/// bound of bringing up stated as the bound of one roll.
#[test]
fn a_roll_in_two_parts_tells_its_first_part_and_two_rounds_more_at_most() {
    const PASSED: u32 = 13;

    // THE FIRST PART'S ANSWER, AND THE COUNTS, against the step at every
    // block.
    let (mut closed_first, mut held_back, mut two_more) = (0, 0, 0);
    for pace in PACES {
        for blocks_avg in [1u32, 5] {
            let mut starts = Vec::new();
            // (a price: the band of `init`, 45% to 55%)
            for adjuster in adjusters(1, (450_000, 550_000), 1) {
                const CAPACITY: u64 = 1_000_000;
                for (avg_usage, current_usage) in [
                    (0, 0),
                    (0, CAPACITY / 2),
                    (CAPACITY, 0),
                    (3, 0),
                    (CAPACITY * 3, CAPACITY * 10),
                ] {
                    starts.push(Figure::Price(Rate {
                        blocks: blocks_avg as u8,
                        capacity: CAPACITY,
                        avg_usage,
                        current_usage,
                        adjuster: adjuster.clone(),
                    }));
                }
            }
            // (the surge: the band it starts with, 50% to 100%)
            for adjuster in adjusters(1, (500_000, 1_000_000), SURGE_FLOOR) {
                for (avg_taken, taken) in [
                    (0, 0),
                    (0, 40_000),
                    (32_768, 0),
                    (2, -1),
                    (100_000, 1_000_000),
                ] {
                    starts.push(Figure::Surge(Surge {
                        blocks_avg,
                        target_rate: 32_768,
                        taken,
                        avg_taken,
                        multiplier: adjuster.active_difficulty.max(SURGE_FLOOR),
                        adjuster: adjuster.clone(),
                    }));
                }
            }
            let span = &span(pace, PASSED);
            for start in starts {
                // What the step at each block said
                let mut stepped = start.clone();
                let mut said = Vec::new();
                for j in 1..=PASSED {
                    let now = handed(
                        stepped.adjuster(),
                        stepped.is_quiet(),
                        (j, PASSED),
                        block_time(pace, j),
                        &mut held_back,
                    );
                    said.push(stepped.step(now));
                }
                let mut whole = start.clone();
                let told = whole.roll(span, 0, PASSED);
                assert_eq!(whole, stepped, "{pace} s, from {start:?}");

                for part in 1..PASSED {
                    let what = || format!("{pace} s, parted at {part}, from {start:?}");
                    let mut parted = start.clone();
                    let first = parted.roll(span, 0, part);
                    assert_eq!(
                        (first.ppm, first.value),
                        said[part as usize - 1],
                        "the first part: {}",
                        what()
                    );
                    let second = parted.roll(span, part, PASSED);
                    assert_eq!(
                        (second.ppm, second.value),
                        said[PASSED as usize - 1],
                        "the second part: {}",
                        what()
                    );
                    assert_eq!(parted, stepped, "{}", what());
                    assert_eq!(
                        first.single_steps + second.single_steps,
                        told.single_steps,
                        "{}",
                        what()
                    );
                    let rounds = first.fall_rounds + second.fall_rounds;
                    assert!(
                        told.fall_rounds <= rounds && rounds <= told.fall_rounds + 2,
                        "{rounds} rounds in two parts, {} whole: {}",
                        told.fall_rounds,
                        what()
                    );
                    if first.single_steps < part {
                        closed_first += 1;
                    }
                    if rounds == told.fall_rounds + 2 {
                        two_more += 1;
                    }
                }
            }
        }
    }
    // (The test is of a first part that ends in a closed step, of steps
    // handed less than their own time, and of the two rounds more.)
    assert!(closed_first > 1_000, "{closed_first}");
    assert!(held_back > 1_000, "{held_back}");
    assert!(two_more > 100, "{two_more}");

    // THE THREE ROUNDS MORE ARE REACHED: two over what the roll taken
    // whole makes.
    const LONGEST_QUIET: i64 = u32::MAX as i64;
    for (figure, floor) in [("a price", 1), ("the surge", SURGE_FLOOR)] {
        let slowest = slowest_fall_taken(floor);
        let rates = (1_155, slowest);
        let worst = Adjuster::worst_fall_rounds(slowest, floor) as u64;

        // A QUIET FIGURE AT THE TOP, over the longest quiet time: the
        // first run of the adjuster makes the fall, and every run after
        // it that takes a window in makes one round. The roll taken
        // whole has one such run. Two parts have three; but a part of
        // one block runs its adjuster twice at one time, and the second
        // of those takes no window in.
        let span = Span::new(0, 0, PASSED, LONGEST_QUIET * SECOND).unwrap();
        let (told, _) = roll_from_the_top(floor, rates, QUIET, &span);
        assert_eq!(told.fall_rounds, worst + 1, "{figure}");
        let mut most = 0;
        for part in 1..PASSED {
            let mut parted = at_the_top(floor, rates, QUIET);
            let first = parted.roll(&span, 0, part);
            let second = parted.roll(&span, part, PASSED);
            let rounds = first.fall_rounds + second.fall_rounds;
            let more = 1 + (part > 1) as u64 + (part < PASSED - 1) as u64;
            assert_eq!(rounds, worst + more, "{figure}, parted at {part}");
            assert_eq!(parted.adjuster().active_difficulty, floor, "{figure}");
            most = most.max(rounds);
        }
        assert_eq!(most, worst + 3, "{figure}");
        assert!(
            most <= most_rounds_in_two_parts(0),
            "{figure}: {most} rounds"
        );
        println!("{figure}: a quiet figure from the top in two parts, {most} rounds");

        // THE LARGEST FIGURES, over more blocks than there are single
        // steps in the longest time there is: parted among the single
        // steps, where they end, and in the closed step.
        const MANY: u32 = 20_000;
        let span = Span::new(0, 0, MANY, LONGEST_QUIET * SECOND).unwrap();
        let (told, _) = roll_from_the_top(floor, (693_147, slowest), LARGEST, &span);
        assert_eq!(told.single_steps, MOST_SINGLE_STEPS, "{figure}");
        for part in [
            1,
            5_000,
            MOST_SINGLE_STEPS - 1,
            MOST_SINGLE_STEPS,
            MOST_SINGLE_STEPS + 1,
            15_000,
            MANY - 1,
        ] {
            let mut parted = at_the_top(floor, (693_147, slowest), LARGEST);
            let first = parted.roll(&span, 0, part);
            let second = parted.roll(&span, part, MANY);
            let singles = first.single_steps + second.single_steps;
            let rounds = first.fall_rounds + second.fall_rounds;
            assert_eq!(singles, MOST_SINGLE_STEPS, "{figure}, parted at {part}");
            assert!(
                told.fall_rounds <= rounds && rounds <= told.fall_rounds + 2,
                "{figure}, parted at {part}: {rounds} rounds, {} whole",
                told.fall_rounds
            );
            assert!(
                rounds <= most_rounds_in_two_parts(singles),
                "{figure}, parted at {part}: {rounds} rounds"
            );
        }

        // AS IT COMES ON A CHAIN: figures of block 8, quiet, the value
        // at its floor, brought up to block 13, the blocks a second
        // apart. The writer parts the roll at block 10.
        let quiet_at_the_floor = || {
            let adjuster = adjuster(1, (450_000, 550_000), floor, floor, 0, 0);
            if floor == SURGE_FLOOR {
                Figure::Surge(Surge {
                    blocks_avg: 60,
                    target_rate: 32_768,
                    taken: 0,
                    avg_taken: 0,
                    multiplier: floor,
                    adjuster,
                })
            } else {
                Figure::Price(Rate {
                    blocks: 5,
                    capacity: 1_000_000,
                    avg_usage: 0,
                    current_usage: 0,
                    adjuster,
                })
            }
        };
        let span = Span::new(8, START * SECOND, 13, (START + 5) * SECOND).unwrap();
        let tenth = span.number_of(10).expect("block 10 is among those passed");
        assert_eq!(tenth, 2);
        let whole = quiet_at_the_floor().roll(&span, 0, 5);
        let mut parted = quiet_at_the_floor();
        let first = parted.roll(&span, 0, tenth);
        let second = parted.roll(&span, tenth, 5);
        assert_eq!(whole.fall_rounds, 2, "{figure}");
        assert_eq!(first.fall_rounds + second.fall_rounds, 4, "{figure}");
    }
}
