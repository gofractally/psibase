//! # The figures of a block, at the block a run is in
//!
//! NOBODY REPORTS A BLOCK'S START TO THIS SERVICE
//! (gofractally/psibase#3478). Some of what it keeps are FIGURES OF A
//! BLOCK, which a block's start moved while `transact` reported one:
//!
//! * the use of bandwidth and of CPU in the block, its average over the
//!   last blocks, and the adjuster of each price (the two rows of
//!   `RateLimitPricing`);
//! * the bytes taken from the market in the block, their average, the
//!   surge multiplier with its controller, and the index's running sum
//!   (`DiskSurge`, in the row of `CapacityPricing`);
//! * the points kept of that sum (`IndexPoints`);
//! * the open bars (`CurrentCandles`).
//!
//! THEY ARE KEPT WITH THE BLOCK AND THE TIME THEY ARE OF
//! (`DiskSurge::block`, `DiskSurge::time_us`: fields of a row every
//! write of the figures writes anyway), and whoever needs them in a
//! later block has them BROUGHT UP to it: as the starts of the blocks
//! passed would have left them. The arithmetic is `roll.rs`; this file
//! is what reads and writes for it.
//!
//! * `bring_up` STORES them. It is the first thing in every call
//!   `transact` makes of this service in a transaction
//!   (`startTransaction`, `endTransaction`, `settlementStored`), and
//!   before any other write of one of these rows
//!   (`RateLimitPricing::save`, `CapacityPricing::put`): so a write
//!   never lands on figures of an earlier block.
//! * WHICH BLOCK THE STORED FIGURES ARE OF IS READ FROM THE ROW THAT
//!   SAYS SO, EVERY TIME: nothing in this service's memory says it.
//!   What a node does with a service's memory between two runs is the
//!   node's affair, and a mark kept there ("brought up already") would
//!   be true of the run that set it and of no other. So every look is
//!   two reads, of the node's status row (the block this run is in) and
//!   of the disk pricing row (the block the figures are of), and what
//!   is stored depends on those two rows alone.
//! * EVERY READ gets them brought up in memory, by the same arithmetic,
//!   and stores nothing: `RateLimitPricing::get`, `CapacityPricing::get`
//!   (and through it `DiskSurge::get`), the points (`points_now`), the
//!   bars (`bars_now`). No reader has an arithmetic of its own, so a
//!   query, a quote and the transaction that follows them are told the
//!   same figures.
//!
//! ## What it costs
//!
//! THE LOOK: one read of the node's status row and one of the disk
//! pricing row; no write and no call when the figures are of the block.
//! It is made in each of the calls `transact` makes of this service
//! in a billed transaction, before each write of one of the rows
//! (`save`, `put`), and in each read of a row of bandwidth or of CPU
//! (`RateLimitPricing::get`), of the points and of the bars; a read of
//! the disk pricing row (`CapacityPricing::get`) holds that row already
//! and reads the status row alone.
//!
//! THE ROLL: the first billed transaction after a block's start pays it
//! and its writes (the
//! two rows of bandwidth and CPU, the disk pricing row and the row of
//! open bars; the row of the index's points when a point is due, and a
//! history event when a bar has closed or a tenth block has passed).
//! What they store is the system's own, as everything is that this
//! service stores in a call of the billing interface: `transact` tells
//! it in `systemStored` of `endTransaction`, and no account is charged
//! for it.
//!
//! The roll itself is bounded whatever the number of blocks passed and
//! whatever the time. It is taken in two parts where a tenth block
//! passed before the last one (`brought_up`: to that block, and on), so
//! for each of the three figures it is at most 10,028 single steps
//! (`roll.rs`, `MOST_SINGLE_STEPS`: the two parts' together are those of
//! the roll taken whole) and two closed steps, and in them at most
//! 210,031 rounds of an adjuster's fall: a round for each single step,
//! 200,000 for the one fall there is to make, and three more, one for
//! each run of an adjuster after the one that ended the fall ("The
//! rounds of a fall", there, counts one roll: 210,029). ITS TIME IS PART OF
//! WHAT THE BLOCK'S FIRST PAYER IS BILLED: it is run time of that
//! payer's transaction, under `transact`'s run limit. Nothing is added
//! to a transaction for the bound: no call, no row, no byte recorded.
//!
//! ## What a stretch of blocks with no billed transaction loses
//!
//! The figures lose nothing where its blocks came no more than a window
//! of an adjuster apart: they are what a step at every block leaves.
//! (After a stand-still the time beyond one window a block is taken in
//! at the roll's end: `roll.rs`, "The time a single step is handed".)
//! Two things that were written at every block's start are written once
//! for the whole stretch, by the transaction that ends it:
//!
//! * THE HISTORY keeps the network's figures of every tenth block
//!   (`block_summary`). Of the tenth blocks passed in a stretch it keeps
//!   the newest, with that block's figures; the others have no event.
//! * THE BARS take one figure, that of the block brought up to. A bar
//!   whose whole time passed inside a stretch does not exist, and a bar
//!   that was open when the stretch began closes with what it had.

use crate::resource_type::ResourceType;
use crate::roll::{sum_after, Index, Rolled, Span};
use crate::tables::candles::{self, Sample};
use crate::tables::disk;
use crate::tables::tables::*;
use psibase::services::virtual_server::{Candle, Summary};
use psibase::{abort_message, Table};

/// The blocks passed since the block the figures of `pricing` are of, to
/// the block this run is in. Nothing: none has, or the row holds no
/// figures yet (`startBilling` makes them: a surge with no controller is
/// none).
fn behind(pricing: &CapacityPricing) -> Option<Span> {
    let surge = &pricing.surge;
    if surge.adjuster.window_seconds == 0 {
        return None;
    }
    let (block, time_us) = crate::db::block_and_time_us();
    Span::new(surge.block, surge.time_us, block, time_us)
}

/// The blocks passed since the block the stored figures are of, with the
/// disk pricing row as it is stored; nothing where they are of the block
/// this run is in. READ EVERY TIME (the row, and the node's status row):
/// see the head of this file for why nothing is remembered.
fn passed() -> Option<(CapacityPricing, Span)> {
    let pricing = CapacityPricing::stored(ResourceType::Disk)?;
    let span = behind(&pricing)?;
    Some((pricing, span))
}

/// WHETHER THE FIGURES STORED ARE OF AN EARLIER BLOCK than `block`: then
/// nothing has been used in that block yet. One read, of the disk
/// pricing row; the node's status row is not read (the queue's question
/// names the block it asks about). Not so where the row holds no
/// figures yet (`behind`).
pub fn stored_before(block: u32) -> bool {
    CapacityPricing::stored(ResourceType::Disk).is_some_and(|pricing| {
        pricing.surge.adjuster.window_seconds != 0 && pricing.surge.block < block
    })
}

fn stored_points() -> IndexPoints {
    crate::db::read::<IndexPointsTable, _>()
        .get_index_pk()
        .get(&())
        .unwrap_or_default()
}

/// The index's running sum and its points as the roll moves them
/// (`roll.rs`), from the surge figures and the row of points.
pub fn index_of(surge: &DiskSurge, points: &IndexPoints) -> Index {
    Index {
        window_blocks: surge.index_window_blocks,
        block: surge.block,
        cumulative: surge.cumulative,
        points: points
            .points
            .iter()
            .map(|point| (point.block, point.cumulative))
            .collect(),
    }
}

fn points_of(index: &Index) -> IndexPoints {
    IndexPoints {
        points: index
            .points
            .iter()
            .map(|(block, cumulative)| IndexPoint {
                block: *block,
                cumulative: *cumulative,
            })
            .collect(),
    }
}

/// What the start of one of the blocks passed leaves, beside the rows:
/// the figures the history and the bars are told.
#[derive(Clone)]
struct Start {
    block: u32,
    /// (A block's time is 32 bits of seconds, widened to 64 for the
    /// adjusters: nothing is dropped going back.)
    time_sec: u32,
    /// The use of the block before in parts per million of the capacity,
    /// and the price it was charged at
    net: Rolled,
    cpu: Rolled,
    multiplier: u64,
    index: u64,
}

/// All the figures, brought up to the block this run is in.
struct Brought {
    net: RateLimitPricing,
    cpu: RateLimitPricing,
    pricing: CapacityPricing,
    points: IndexPoints,
    /// Whether the points are other than the stored ones: their row is
    /// written only then.
    points_changed: bool,
    /// The block brought up to
    last: Start,
    /// THE NEWEST BLOCK PASSED WHOSE NUMBER IS A MULTIPLE OF TEN: the
    /// history keeps its figures. (The roll is taken in two parts where
    /// that block is not the last: to it, and on.)
    tenth: Option<Start>,
}

/// The stored figures (`pricing` is the disk pricing row as stored)
/// brought up over the blocks passed. Reads the two rows of bandwidth
/// and CPU, a block's capacity for each, and the index's points; writes
/// nothing.
fn brought_up(mut pricing: CapacityPricing, span: &Span) -> Brought {
    let stored = |resource: ResourceType| {
        RateLimitPricing::stored(resource).unwrap_or_else(|| {
            abort_message(&format!("resource {} not initialized", resource.name()))
        })
    };
    let (mut net_row, mut cpu_row) = (stored(ResourceType::Net), stored(ResourceType::Cpu));
    let (mut net, mut cpu) = (net_row.rate(), cpu_row.rate());
    let mut surge = pricing.surge.rate();
    let mut index = index_of(&pricing.surge, &stored_points());
    // (The price at the start of every block passed: nothing moved disk
    // in between, or the figures would be of a later block.)
    let spot = pricing.spot();

    let blocks = span.blocks();
    let to = span.block(blocks);
    let tenth_at = span.number_of(to - to % 10);
    let (mut after, mut points_changed) = (0, false);
    let (mut last, mut tenth) = (None, None);
    for upto in [tenth_at.unwrap_or(blocks), blocks] {
        if upto == after {
            continue;
        }
        let (net_told, cpu_told) = (net.roll(span, after, upto), cpu.roll(span, after, upto));
        surge.roll(span, after, upto);
        points_changed |= index.roll(span.block(upto), spot);
        let start = Start {
            block: span.block(upto),
            time_sec: span.time(upto).ticks() as u32,
            net: net_told,
            cpu: cpu_told,
            multiplier: surge.multiplier,
            index: index.average(spot),
        };
        if tenth_at == Some(upto) {
            tenth = Some(start.clone());
        }
        last = Some(start);
        after = upto;
    }

    net_row.keep(net);
    cpu_row.keep(cpu);
    pricing.surge.keep(surge);
    pricing.surge.cumulative = index.cumulative;
    pricing.surge.block = to;
    pricing.surge.time_us = span.time_us(blocks);
    Brought {
        net: net_row,
        cpu: cpu_row,
        pricing,
        points: points_of(&index),
        points_changed,
        last: last.expect("a block has passed"),
        tenth,
    }
}

/// The network's figures at the start of one of the blocks passed.
fn summary(pricing: &CapacityPricing, at: &Start) -> Summary {
    let spot = pricing.spot();
    let pool_bytes = pricing.pool.bytes;
    Summary {
        block_num: at.block,
        time_sec: at.time_sec,
        spot_price: spot,
        surge_fee: disk::network_surge(spot, at.multiplier),
        surge_ppm: disk::network_surge_ppm(at.multiplier),
        disk_used: pricing.used(),
        disk_reserved: pricing.reserved.saturating_sub(pool_bytes),
        disk_pool: pool_bytes,
        disk_unpaid: pricing.unpaid.min(pricing.used()),
        disk_capacity: pricing.max_capacity,
        disk_index: at.index,
        // (What the block before was charged at.)
        cpu_price: at.cpu.value,
        net_price: at.net.value,
    }
}

fn sample(summary: &Summary) -> Sample {
    Sample {
        time_sec: summary.time_sec,
        spot: summary.spot_price,
        surge: summary.surge_fee,
        cpu: summary.cpu_price,
        net: summary.net_price,
        used: summary.disk_used,
        reserved: summary.disk_reserved,
        pool: summary.disk_pool,
        unpaid: summary.disk_unpaid,
        capacity: summary.disk_capacity,
        index: summary.disk_index,
    }
}

/// THE FIGURES ARE BROUGHT UP TO THE BLOCK THIS RUN IS IN, AND STORED.
/// Nothing where they are of that block already, which every call finds
/// by one read of the node's status row and one of the disk pricing row.
///
/// THE DISK PRICING ROW IS WRITTEN LAST OF THE ROWS: it names the block
/// all the figures are of. The rows are written as they lie here
/// (`store`), not through `save` and `put`, which begin with this
/// function.
///
/// CALLS NOBODY. Its writes are of rows that exist, but for the row of
/// open bars after the bars were started again, and the points' row
/// grows by a point until the window is full: what it stores is counted
/// like anything this service stores in the call it runs in.
pub fn bring_up() {
    let Some((pricing, span)) = passed() else {
        return;
    };
    let brought = brought_up(pricing, &span);
    brought.net.store();
    brought.cpu.store();
    if brought.points_changed {
        crate::db::write::<IndexPointsTable, _>()
            .put(&brought.points)
            .unwrap();
    }
    let pricing = &brought.pricing;
    pricing.store();

    // THE FIGURES OF THE BLOCK BROUGHT UP TO, once: for the open bars,
    // and for everybody who is looking (a UI event, stored nowhere).
    let now = summary(pricing, &brought.last);
    candles::record(&sample(&now));
    if crate::events::EMIT_BLOCK_SUMMARY {
        crate::events::summary(&now);
    }
    // And for the history, those of the newest tenth block passed.
    if let Some(tenth) = &brought.tenth {
        let told = summary(pricing, tenth);
        crate::Wrapper::emit().history().block_summary(
            told.block_num,
            told.time_sec,
            tenth.net.ppm,
            tenth.cpu.ppm,
            pricing.utilization_ppm(),
            told.cpu_price,
            told.net_price,
            told.disk_used,
            told.disk_reserved,
            told.disk_pool,
            told.disk_unpaid,
            told.disk_capacity,
            told.spot_price,
            told.surge_fee,
            told.surge_ppm,
            told.disk_index,
        );
    }
}

/// A row of bandwidth or of CPU as it is stored, brought up to the block
/// this run is in. Stores nothing.
pub fn rate_now(mut row: RateLimitPricing) -> RateLimitPricing {
    let Some((_, span)) = passed() else {
        return row;
    };
    let mut rate = row.rate();
    rate.roll(&span, 0, span.blocks());
    row.keep(rate);
    row
}

/// The disk pricing row as it is stored, its surge figures brought up to
/// the block this run is in. Stores nothing.
pub fn disk_now(mut row: CapacityPricing) -> CapacityPricing {
    let Some(span) = behind(&row) else {
        return row;
    };
    let blocks = span.blocks();
    let mut surge = row.surge.rate();
    surge.roll(&span, 0, blocks);
    row.surge.keep(surge);
    row.surge.cumulative = sum_after(row.surge.cumulative, row.spot(), blocks);
    row.surge.block = span.block(blocks);
    row.surge.time_us = span.time_us(blocks);
    row
}

/// The points of the index's running sum, brought up to the block this
/// run is in. Stores nothing.
pub fn points_now() -> IndexPoints {
    let stored = stored_points();
    let Some((pricing, span)) = passed() else {
        return stored;
    };
    let mut index = index_of(&pricing.surge, &stored);
    index.roll(span.block(span.blocks()), pricing.spot());
    points_of(&index)
}

/// THE BAR OF `interval` THAT IS OPEN in the block this run is in; and,
/// where the stored open bar's time has ended since the figures were
/// written, THAT BAR, WHICH IS CLOSED: the next write of the figures
/// puts it in the history as it is here. Stores nothing.
pub fn bars_now(interval: u32) -> (Option<Candle>, Option<Candle>) {
    let stored = crate::db::read::<CurrentCandleTable, _>()
        .get_index_pk()
        .get(&())
        .and_then(|row| row.candles.into_iter().find(|c| c.interval == interval));
    let Some((pricing, span)) = passed() else {
        return (stored, None);
    };
    let brought = brought_up(pricing, &span);
    let now = summary(&brought.pricing, &brought.last);
    let (open, closed) = candles::advance(stored.as_ref(), interval, &sample(&now));
    (Some(open), closed)
}
