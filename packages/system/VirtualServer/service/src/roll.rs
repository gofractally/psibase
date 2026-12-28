//! # The roll: the figures brought up to the block being built
//!
//! THIS SERVICE IS TOLD OF NO BLOCK'S START (gofractally/psibase#3478).
//! Three of its figures move once a block: the use of bandwidth and of
//! CPU averaged over the last blocks, each with the adjuster of its
//! price, and the network's rate of taking disk with the adjuster of
//! the surge; and the index's running sum takes the spot price in once
//! a block. They were moved by a call `transact` made at every block's
//! start, and a service that failed in that call stopped every block.
//!
//! They are now moved WHEN SOMEBODY NEEDS THEM: the figures are kept
//! with the block and the time they are of, and whoever reads them in a
//! later block gets them as the blocks passed in between would have
//! left them. THAT IS THE ROLL, and this file is all of it: arithmetic
//! on plain figures, with no row read and none written, so that the
//! write that stores the figures and every read that only looks at them
//! use the same function and cannot come to two answers.
//!
//! ## What a block passed does
//!
//! `Rate::step` and `Surge::step` are ONE BLOCK'S START AS IT WAS, the
//! lines the block's start ran, moved here and not changed
//! (`update_average_usage` of `tables/rate_limit_pricing.rs` and
//! `DiskSurge::new_block` of `tables/disk.rs`). The first block passed
//! takes in the use counted since the figures were written; every block
//! after it was quiet, since any use would have brought the figures up
//! to its block, and takes in a use of 0.
//!
//! ## The time of a block passed
//!
//! The adjusters move by time, and the time of a block passed is in no
//! row. It is rebuilt from the two times there are: the time of the
//! block the figures are of and the time of the block they are rolled
//! to. THE TIME PASSED IS SPREAD EVENLY OVER THE BLOCKS PASSED, in
//! whole microseconds, what does not divide going before the first of
//! them (`Span`). Two nodes that roll the same figures to the same
//! block take the same steps at the same times. For blocks that came
//! at an even pace the times are the blocks' own (cut to the second,
//! as a block's time is). Where the pace was not even the roll cannot
//! know it, and an adjuster may take a window in a block earlier or
//! later than it would have; the time passed in all is the same.
//!
//! ## The time a single step is handed
//!
//! A STEP THAT TAKES A USE IN IS HANDED NO MORE THAN ONE WINDOW OF ITS
//! ADJUSTER RUN OUT (`single_step_time`): its block's time, or the last
//! second before a second window has run out, whichever is earlier.
//! THE LAST BLOCK PASSED IS HANDED ITS OWN TIME, always: that is the
//! time rolled to, the one time of a block passed that is known, and
//! after it the record is of that time with nothing left behind. The
//! steps taken at once (below) are at their blocks' times too. So THE
//! TIME A SINGLE STEP IS NOT HANDED IS NOT LOST: it stays in the record
//! as a window that began longer ago, and is taken in by the closed
//! step, or, where every block passed is a single step, by the last of
//! them.
//!
//! THE TIME HANDED IS BY THE RECORD AND THE SPAN ALONE, not by where a
//! roll begins. The writer takes a roll in two parts (at a tenth block,
//! for the history) and a reader takes it whole, and both come to the
//! same figures: `tests/roll.rs` parts a roll at every block
//! (`a_roll_taken_in_two_parts_at_any_block_is_the_roll_taken_whole`).
//!
//! WHERE THE BLOCKS PASSED CAME NO MORE THAN A WINDOW APART, NOTHING IS
//! HELD BACK (a window is a second, for all three adjusters): at an
//! even pace the roll is then to the figure what a call at every
//! block's start was, at every block's own time. `tests/roll.rs` holds
//! that against the steps taken one by one. So is a roll over ONE
//! block, however long that block took to come: it is the last passed.
//!
//! WHERE THEY CAME FURTHER APART (a chain that stood still, or blocks
//! that came slowly), the time beyond one window a block goes to the
//! end of the roll. WHY:
//!
//! * THE COST. A single step that takes many windows in can make a
//!   whole fall; a use still averaged can drive the value up again in
//!   that step; and the next step falls again. By the types that is a
//!   fall for every single step, 10,028 of them, in the transaction
//!   that brings the figures up: and a transaction that fails by its
//!   run limit moves no figure, so the next one would fail the same
//!   way. Handed one window a single step makes one round, and a roll
//!   makes one fall ("The rounds of a fall", below).
//! * AND IT IS NO LESS TRUE. Where in a stand-still its blocks came is
//!   not known, and the even spread is a guess as well. It let a use
//!   counted in one block hold a price up through the hours that
//!   followed, in which nothing was used. Here a block's use speaks
//!   for one window, and the rest of the time is judged once, where it
//!   is taken in.
//!
//! WHAT IS THE SAME AND WHAT IS NOT. A value that falls for every
//! window (its use under the lower target at every step) ends at the
//! same figure however the time is given out, since a fall over many
//! windows is the falls taken one by one. Otherwise the time held back
//! falls or does not by THE USE CARRIED TO THE STEP THAT TAKES IT IN
//! (the adjuster's rule for the windows an operation takes in), not by
//! the use of each block it was spread over; and a rise made in a
//! single step comes before the fall of that time, not between its
//! parts. `tests/roll.rs` holds both.
//!
//! ## The cost is bounded whatever the number of blocks passed
//!
//! A figure is stepped block by block only WHILE ITS AVERAGE IS ABOVE
//! 0. From then on every step is the same, a use of 0 into an average
//! of 0, and all that are left are taken at once (`quiet_steps`, and
//! `Index::roll` for the running sum and its points).
//!
//! An average over `n` blocks that takes in a use of 0 falls to
//! `(n - 1) / n` of itself, rounded down, so it is at 0 after a number
//! of steps that depends on `n` alone. `n` is AT MOST 255
//! (`MOST_BLOCKS_AVERAGED`: 8 bits for bandwidth and CPU, a refusal of
//! the setter for the surge), and from the largest 64-bit average that
//! is 10,027 steps; the first step, which takes the use counted in, is
//! one more. SO A ROLL TAKES AT MOST 10,028 SINGLE STEPS OF A FIGURE
//! (`MOST_SINGLE_STEPS`) AND THEN ONE CLOSED STEP, for each of the
//! three figures, over a thousand blocks or a thousand million.
//! (At the 60 blocks the surge starts with: 2,432; at the 5 of
//! bandwidth and CPU: 196.) `tests/roll.rs` rolls from the largest
//! figures and counts.
//!
//! ## The rounds of a fall
//!
//! A step in which windows of an adjuster ran out with too little use
//! counted makes the value fall, in the adjuster's own loop, one round
//! a window (`Adjuster::apply_decrease`), as every read of a price
//! does. ONE FALL IS AT MOST `MAX_FALL_ROUNDS` ROUNDS (200,000), from
//! any value there is: the setters take no rate of falling at which the
//! largest value needs more to reach its floor
//! (`adjuster::falls_too_slowly`). The roll cuts no loop and has no
//! second way to work a fall out; the bound is on what may be set.
//!
//! A ROLL OF ONE FIGURE MAKES ONE FALL, and beside it at most a round
//! for each single step and one more:
//!
//! * A SINGLE STEP MAKES AT MOST ONE ROUND, being handed one window at
//!   most. But the last block passed, where that is a single step: it
//!   is handed its own time, and makes one fall at most.
//! * THE CLOSED STEP MAKES ONE FALL, AND AT MOST ONE ROUND MORE. It
//!   runs the adjuster twice (`quiet_steps`) and nothing is counted in
//!   between, so the second run goes on where the first stopped, or
//!   finds the value at its floor, where the loop makes one round and
//!   ends.
//! * A ROLL HAS THE ONE OR THE OTHER: no closed step follows a single
//!   step of the last block passed.
//!
//! So the rounds of one roll (`Rolled::fall_rounds`) are at most its
//! single steps, `MAX_FALL_ROUNDS` and 1: AT MOST 210,029 ROUNDS FOR
//! EACH OF THE THREE FIGURES, whatever the time passed, the blocks
//! passed and the figures. `tests/roll.rs` holds it over the longest
//! time there is.
//!
//! WHERE A ROLL IS TAKEN IN TWO PARTS (`figures::brought_up` parts it at
//! the newest tenth block passed), each part may end in a closed step,
//! and the adjuster of a quiet figure then runs four times, not twice.
//! The single steps of the two parts are those of the roll taken whole
//! and the fall is one; each run after the one that ended the fall
//! finds the value at its floor and makes one round. So the two parts
//! make AT MOST TWO ROUNDS MORE than the roll taken whole: 210,031 for
//! each of the three figures. `tests/roll.rs` holds the two rounds as
//! "at most", and REACHES, EACH BY ITSELF: the fall of the slowest rate
//! a setter takes and three rounds, in two parts (the roll taken whole
//! makes that fall and one); and 10,028 single steps. 210,031 ROUNDS IN
//! ONE BRINGING-UP IS THE STATED BOUND, WHICH NO TEST REACHES AND NONE
//! CAN: no rate a setter takes needs 200,000 rounds for its fall (the
//! slowest need 199,580 for a price and 199,610 for the surge).

use crate::adjuster::Adjuster;
use crate::math_utils::{ratio_to_ppm, PPM};
use psibase::services::virtual_server::SURGE_FLOOR;
use psibase::TimePointSec;

/// A point of the index's running sum is kept every sixteenth of the
/// index's window.
pub const INDEX_POINTS: u32 = 16;

/// THE MOST BLOCKS AN AVERAGE IS TAKEN OVER. The bound on a roll's
/// steps rests on it (`MOST_SINGLE_STEPS`). Bandwidth and CPU keep
/// their count in 8 bits; the setter of the disk parameters refuses a
/// `surge_blocks_avg` over it.
pub const MOST_BLOCKS_AVERAGED: u32 = 255;

/// THE MOST SINGLE STEPS A ROLL TAKES OF ONE FIGURE, whatever the
/// number of blocks passed: one that takes in the use counted, and the
/// 10,027 in which the largest 64-bit average, over
/// `MOST_BLOCKS_AVERAGED` blocks, falls to 0.
pub const MOST_SINGLE_STEPS: u32 = 10_028;

const MICROSECONDS: i64 = 1_000_000;

/// The blocks passed between the block the figures are of and the block
/// they are rolled to, and the time each of them is taken to have: the
/// time passed, spread evenly.
///
/// THE BLOCKS PASSED ARE NUMBERED FROM 1: the block after the one the
/// figures are of, to `blocks()`, the block rolled to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    from_block: u32,
    from_us: i64,
    blocks: u32,
    /// The time between two blocks passed, in whole microseconds
    each_us: i64,
    /// What the time passed is more than `blocks` times that: under
    /// `blocks` microseconds, and all before the first block passed
    rest_us: i64,
}

impl Span {
    /// From the block and time the figures are of (microseconds since
    /// 1970) to the block and time they are rolled to. Nothing: no
    /// block has passed.
    ///
    /// (A time that is not later than the figures' leaves no time
    /// passed: every block passed is at the figures' own time, which
    /// moves no adjuster. A chain's blocks do not go back in time.)
    pub fn new(from_block: u32, from_us: i64, to_block: u32, to_us: i64) -> Option<Span> {
        let blocks = to_block
            .checked_sub(from_block)
            .filter(|blocks| *blocks > 0)?;
        let passed = to_us.saturating_sub(from_us).max(0);
        Some(Span {
            from_block,
            from_us,
            blocks,
            each_us: passed / blocks as i64,
            rest_us: passed % blocks as i64,
        })
    }

    /// How many blocks passed: the number of the last of them.
    pub fn blocks(&self) -> u32 {
        self.blocks
    }

    /// The chain's number of the `j`-th block passed.
    pub fn block(&self, j: u32) -> u32 {
        self.from_block + j
    }

    /// The number, among the blocks passed, of the chain's block
    /// `block`; nothing: it is not one of them.
    pub fn number_of(&self, block: u32) -> Option<u32> {
        block
            .checked_sub(self.from_block)
            .filter(|j| (1..=self.blocks).contains(j))
    }

    /// The time of the `j`-th block passed, in microseconds: the last
    /// of them is at the time rolled to, to the microsecond.
    /// (No sum passes 64 bits: `rest + each * j` is at most the time
    /// passed, which is the difference of two times that fit.)
    pub fn time_us(&self, j: u32) -> i64 {
        self.from_us + self.rest_us + self.each_us * j as i64
    }

    /// The time of the `j`-th block passed as an adjuster is handed
    /// it: cut to the second, as a block's time is.
    pub fn time(&self, j: u32) -> TimePointSec {
        TimePointSec::from_ticks(self.time_us(j).div_euclid(MICROSECONDS))
    }

    /// The first of the blocks passed `first ..= last` whose time is at
    /// `seconds` or later; nothing: none is. (The times do not go back,
    /// so it is found by halving.)
    fn first_at(&self, first: u32, last: u32, seconds: i64) -> Option<u32> {
        if first > last || self.time(last).ticks() < seconds {
            return None;
        }
        let (mut low, mut high) = (first, last);
        while low < high {
            let middle = low + (high - low) / 2;
            if self.time(middle).ticks() >= seconds {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Some(low)
    }
}

/// The blocks passed `first ..= last` (there is at least one), for an
/// adjuster whose figure is at 0 in every one of them: a use of 0 is
/// counted in each. Returns what the last of them answers: the value at
/// its time.
///
/// WHY TWO OPERATIONS ARE ALL OF THEM. A use of 0 raises nothing (the
/// count an adjuster carries is never over `target_max` between two
/// operations), so each of these steps only takes in the windows that
/// ran out by its time. Until a window has run out a step changes
/// nothing. The first step at which one has is not like those after
/// it: it is the one that decides by THE COUNT CARRIED whether the
/// value falls for the windows run out so far, and it starts the count
/// again. After it the count is 0 in every step, each falls by the
/// windows run out since the step before (or none does, where the
/// lower target is 0), and a fall over several windows at once is the
/// falls taken one by one (`Adjuster::apply_decrease`): so they are
/// one operation at the time of the last.
///
/// (The windows that the single steps before were not handed have run
/// out by the first of these blocks, which takes them in with its own.)
///
/// Beside the value: the rounds the falls of the two made.
fn quiet_steps(adjuster: &mut Adjuster, span: &Span, first: u32, last: u32) -> (u64, u64) {
    let window_out = adjuster.last_update.ticks() + adjuster.window_seconds as i64;
    let mut rounds = 0;
    if let Some(j) = span.first_at(first, last, window_out) {
        rounds += adjuster.increment_counted(0, span.time(j)).1 as u64;
    }
    let (value, more) = adjuster.increment_counted(0, span.time(last));
    (value, rounds + more as u64)
}

/// THE TIME THE SINGLE STEP OF THE `j`-TH BLOCK PASSED HANDS ITS
/// ADJUSTER ("The time a single step is handed", at the head of this
/// file): the block's time, but no later than the last second before a
/// second window of the adjuster has run out. The last block passed is
/// handed its own time.
///
/// (So a single step of any other block takes one window in at most,
/// and its fall makes one round at most. It is by the record and the
/// span alone, so a roll taken in parts hands the same times.)
fn single_step_time(adjuster: &Adjuster, span: &Span, j: u32) -> TimePointSec {
    let own = span.time(j);
    if j == span.blocks() {
        return own;
    }
    let one_window = adjuster.last_update.ticks() + 2 * adjuster.window_seconds as i64 - 1;
    TimePointSec::from_ticks(own.ticks().min(one_window))
}

/// What a roll says of the last block it passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rolled {
    /// The figure of the block before that one: its averaged use in
    /// parts per million of the capacity (bandwidth, CPU) or of the
    /// target rate (the surge)
    pub ppm: u32,
    /// What the adjuster answered at that block's start: its value
    /// before it took the figure in
    pub value: u64,
    /// The steps taken one by one: at most `MOST_SINGLE_STEPS`
    pub single_steps: u32,
    /// The rounds the falls of the adjuster made, in all the steps
    /// taken ("The rounds of a fall", at the head of this file)
    pub fall_rounds: u64,
}

/// The use of bandwidth or of CPU, as its pricing row keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rate {
    /// The blocks the use is averaged over: 1 or more
    pub blocks: u8,
    /// A block's capacity; never 0
    pub capacity: u64,
    pub avg_usage: u64,
    /// The use counted since the figures were written
    pub current_usage: u64,
    pub adjuster: Adjuster,
}

impl Rate {
    /// One block's start, at the block's time: the use counted enters
    /// the average, and the average, in parts per million of the
    /// capacity, is counted into the adjuster. Returns that figure, and
    /// the price the block before was charged at.
    pub fn step(&mut self, now: TimePointSec) -> (u32, u64) {
        self.step_counted(now).0
    }

    /// `step`, and beside its answer the rounds the adjuster's fall
    /// made.
    fn step_counted(&mut self, now: TimePointSec) -> ((u32, u64), u32) {
        let n = self.blocks as u128;

        // Exponential moving average (https://en.wikipedia.org/wiki/Exponential_smoothing):
        //   avg = α * sample + (1 − α) * avg_prev
        // Setting α = 1/N and multiplying through by N to keep everything in integer arithmetic:
        //   avg = (sample + (N − 1) * avg_prev) / N
        // (In 128 bits, and nothing is dropped where it is narrowed: `n` is at
        // least 1, the setters and `init` giving no 0, and at most 255, so the
        // sum is under 2^72 and the quotient is at most the larger of the two
        // 64-bit figures it is the mean of.)
        self.avg_usage =
            ((self.current_usage as u128 + (n - 1) * self.avg_usage as u128) / n) as u64;

        let ppm = ratio_to_ppm(self.avg_usage, self.capacity);

        // We need to clamp this to fit in u32, which is what the adjuster counts use in.
        // This clamps it at u32 max, which means that if the usage is more than 4,294x over capacity,
        //   then we lose the real multiple.
        let ppm = ppm.min(u32::MAX as u128) as u32;

        // (The adjuster answers its value before it takes this figure in:
        // the price the block before was charged at.)
        let (price, rounds) = self.adjuster.increment_counted(ppm, now);

        self.current_usage = 0;

        ((ppm, price), rounds)
    }

    /// Whether a step changes nothing but the adjuster's windows: no
    /// use counted and an average of 0, which a step leaves so.
    fn quiet(&self) -> bool {
        self.avg_usage == 0 && self.current_usage == 0
    }

    /// The blocks passed `after + 1 ..= upto` of the span (at least
    /// one). One by one while the average is above 0, each handed
    /// `single_step_time`, then the rest at once.
    pub fn roll(&mut self, span: &Span, after: u32, upto: u32) -> Rolled {
        let mut j = after;
        let mut last = (0, 0);
        let mut single_steps = 0;
        let mut fall_rounds = 0;
        while j < upto && !self.quiet() {
            j += 1;
            let now = single_step_time(&self.adjuster, span, j);
            let rounds;
            (last, rounds) = self.step_counted(now);
            single_steps += 1;
            fall_rounds += rounds as u64;
        }
        if j < upto {
            let (value, rounds) = quiet_steps(&mut self.adjuster, span, j + 1, upto);
            last = (0, value);
            fall_rounds += rounds;
        }
        Rolled {
            ppm: last.0,
            value: last.1,
            single_steps,
            fall_rounds,
        }
    }
}

/// The network's rate of taking disk, as the disk pricing row keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surge {
    /// The blocks the rate is averaged over: 1 to
    /// `MOST_BLOCKS_AVERAGED`
    pub blocks_avg: u32,
    /// The rate the controller holds the average to; 0: it is told 0
    pub target_rate: u64,
    /// Net bytes taken from the market since the figures were written
    pub taken: i64,
    pub avg_taken: u64,
    /// The surge multiplier as the controller had it at the start of
    /// the block the figures are of
    pub multiplier: u64,
    pub adjuster: Adjuster,
}

impl Surge {
    /// One block's start, at the block's time: the block before enters
    /// the average and the average is given to the controller.
    ///
    /// The multiplier kept is what the controller answers BEFORE it
    /// takes this block's figure in: a rush in block N is averaged at
    /// the start of N + 1 and shows in the fee from N + 2.
    pub fn step(&mut self, now: TimePointSec) -> (u32, u64) {
        self.step_counted(now).0
    }

    /// `step`, and beside its answer the rounds the controller's fall
    /// made.
    fn step_counted(&mut self, now: TimePointSec) -> ((u32, u64), u32) {
        let n = self.blocks_avg.max(1) as u128;
        let sample = self.taken.max(0) as u128;
        self.avg_taken = ((sample + (n - 1) * self.avg_taken as u128) / n) as u64;
        // (`mul_div`'s figure: the product is under 2^84 and is not
        // taken in parts.)
        let ppm = if self.target_rate == 0 {
            0
        } else {
            (self.avg_taken as u128 * PPM / self.target_rate as u128).min(u32::MAX as u128) as u32
        };
        let (value, rounds) = self.adjuster.increment_counted(ppm, now);
        self.multiplier = value.max(SURGE_FLOOR);
        self.taken = 0;
        ((ppm, self.multiplier), rounds)
    }

    /// Whether a step changes nothing but the controller's windows:
    /// nothing taken on balance (bytes given back count as none) and an
    /// average of 0.
    fn quiet(&self) -> bool {
        self.avg_taken == 0 && self.taken <= 0
    }

    /// The blocks passed `after + 1 ..= upto` of the span (at least
    /// one). One by one while the average is above 0, each handed
    /// `single_step_time`, then the rest at once.
    pub fn roll(&mut self, span: &Span, after: u32, upto: u32) -> Rolled {
        let mut j = after;
        let mut last = (0, self.multiplier);
        let mut single_steps = 0;
        let mut fall_rounds = 0;
        while j < upto && !self.quiet() {
            j += 1;
            let now = single_step_time(&self.adjuster, span, j);
            let rounds;
            (last, rounds) = self.step_counted(now);
            single_steps += 1;
            fall_rounds += rounds as u64;
        }
        if j < upto {
            let (value, rounds) = quiet_steps(&mut self.adjuster, span, j + 1, upto);
            self.multiplier = value.max(SURGE_FLOOR);
            self.taken = 0;
            last = (0, self.multiplier);
            fall_rounds += rounds;
        }
        Rolled {
            ppm: last.0,
            value: last.1,
            single_steps,
            fall_rounds,
        }
    }
}

/// The index's running sum after `blocks` more blocks at the spot
/// price, modulo 2^64.
pub fn sum_after(cumulative: u64, spot: u64, blocks: u32) -> u64 {
    cumulative.wrapping_add(spot.wrapping_mul(blocks as u64))
}

/// The index's running sum and the points kept of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// The window the index averages over, in blocks
    pub window_blocks: u32,
    /// The block the sum is of
    pub block: u32,
    /// The sum, over the blocks so far, of the spot price at each
    /// block's start, modulo 2^64
    pub cumulative: u64,
    /// The points kept: (block, the sum at it), oldest first
    pub points: Vec<(u32, u64)>,
}

impl Index {
    /// The blocks after the one the sum is of, to `to` (which is later),
    /// at the spot price: it was the same at the start of each of them,
    /// since nothing moved disk in between. Returns WHETHER THE POINTS
    /// CHANGED; where they did not, their row is not written.
    ///
    /// AT ONCE, AND THE SAME AS BLOCK BY BLOCK. At each block's start
    /// the price joined the sum; a point was added where the block was
    /// a sixteenth of the window or more after the last point, and
    /// then, only then, the points the window of that block had left
    /// behind were dropped but one. So the points added are a run from
    /// the first block due, a sixteenth of the window apart; and the
    /// dropping after each is the dropping after the last, because a
    /// point once behind the window stays behind it. Of the run only
    /// those are made that the last dropping keeps: no more than
    /// `2 * INDEX_POINTS`, whatever the number of blocks.
    pub fn roll(&mut self, to: u32, spot: u64) -> bool {
        if to <= self.block {
            return false;
        }
        let from = self.block;
        let cumulative = self.cumulative;
        let sum_at = |block: u32| sum_after(cumulative, spot, block - from);
        let step = (self.window_blocks / INDEX_POINTS).max(1);
        // The first block passed at which a point is due
        let first = match self.points.last() {
            None => from + 1,
            Some(last) => (from + 1).max(last.0.saturating_add(step)),
        };
        self.cumulative = sum_at(to);
        self.block = to;
        if first > to {
            return false;
        }
        let count = (to - first) / step + 1;
        let last = first + (count - 1) * step;
        let far = last.saturating_sub(self.window_blocks);
        // (Every point of the run before this one is dropped: this one
        // is at the window's far end or beyond it, and comes after
        // them.)
        let kept_from = if far >= first {
            (far - first) / step
        } else {
            0
        };
        for i in kept_from..count {
            let block = first + i * step;
            self.points.push((block, sum_at(block)));
        }
        while self.points.len() > 1 && self.points[1].0 <= far {
            self.points.remove(0);
        }
        true
    }

    /// The index: the spot price averaged over the trailing window, from
    /// the oldest point kept that the window still holds (on a chain, or
    /// an index, younger than the window: from its first point, over the
    /// blocks there are; with no block yet: the spot price).
    pub fn average(&self, spot: u64) -> u64 {
        let far = self.block.saturating_sub(self.window_blocks);
        let from = self
            .points
            .iter()
            .find(|p| p.0 >= far)
            .or(self.points.last())
            .copied();
        match from {
            Some((block, cumulative)) if self.block > block => {
                self.cumulative.wrapping_sub(cumulative) / (self.block - block) as u64
            }
            _ => spot,
        }
    }
}
