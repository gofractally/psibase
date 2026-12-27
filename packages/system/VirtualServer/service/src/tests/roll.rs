//! The roll's arithmetic (`roll.rs`), on its own: no chain
//! (gofractally/psibase#3478).
//!
//! WHAT IS HELD: figures rolled over a number of blocks at once are the
//! figures a step at every one of those blocks leaves, to the last bit,
//! and the roll takes no more single steps than its bound, over any
//! number of blocks.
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
//! apart (one, as the tester's and the chain's are; and three). They
//! are figured here from the pace, by nothing of the roll's.

use crate::adjuster::Adjuster;
use crate::roll::{
    Index, Rate, Span, Surge, INDEX_POINTS, MOST_BLOCKS_AVERAGED, MOST_SINGLE_STEPS,
};
use psibase::services::virtual_server::SURGE_FLOOR;
use psibase::TimePointSec;
use std::hint::black_box;

/// The block the figures are of, and its time in seconds.
const BLOCK: u32 = 4_000;
const START: i64 = 1_700_000_000;
const SECOND: i64 = 1_000_000;

/// The seconds between two blocks: the chain's, and a slower one.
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
    let mut rolled_at_once = 0;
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
                            for j in 1..=passed {
                                last = stepped.step(block_time(pace, j));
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
    // (The test is of the closed step and not only of single steps.)
    assert!(rolled_at_once > 1_000, "{rolled_at_once}");
}

#[test]
fn a_surge_rolled_is_the_surge_stepped_block_by_block() {
    // The band the surge's controller is held to as it starts: 50% to
    // 100% of the target rate
    const TARGETS: (u32, u32) = (500_000, 1_000_000);
    let mut rolled_at_once = 0;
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
                            for j in 1..=passed {
                                last = stepped.step(block_time(pace, j));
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
    // Half a second a block: some 63 years.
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
