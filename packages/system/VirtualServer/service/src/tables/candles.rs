//! The bars of the network's resources (gofractally/psibase#2445):
//! THE OPEN BAR of each resolution is
//! objective state (one row for all of them), brought up to date by the
//! first call `transact` makes of this service in a block
//! (`figures::bring_up`); A BAR THAT HAS CLOSED is a history
//! event of its resolution (`candle2h`, `candle8h`, `candle1d`,
//! `candle4d`) and nothing of it stays in objective state. A read takes
//! the open bar and the newest closed ones, at most 100, by their place
//! in the history: no scan, no grouping.
//!
//! A BAR TAKES THE FIGURES OF THE BLOCKS IN WHICH A TRANSACTION WAS
//! BILLED, one sample a block. No bar is made up for a time in which
//! none was: nobody tells this service of a block's start
//! (gofractally/psibase#3478), and the figures of a stretch of blocks
//! without one are brought up at its end, as one sample.
//!
//! A BAR IS NOT SHOWN OPEN AFTER ITS TIME HAS ENDED. The stored open bar
//! closes in the history at the next write; a read between its end and
//! that write shows it closed, as that write will store it, and beside
//! it the bar that is open at the read's block (`figures::bars_now`).

use crate::tables::tables::CurrentCandleTable;
use psibase::services::virtual_server::{Candle, CANDLE_INTERVALS, CANDLE_MOST};
use psibase::{ServiceWrapper, Table};
use serde_json::Value;

/// The figures of one block's start: the block the figures were brought
/// up to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sample {
    pub time_sec: u32,
    pub spot: u64,
    pub surge: u64,
    pub cpu: u64,
    pub net: u64,
    pub used: u64,
    pub reserved: u64,
    pub pool: u64,
    pub unpaid: u64,
    pub capacity: u64,
    pub index: u64,
}

pub fn event(interval: u32) -> Option<&'static str> {
    match interval {
        7_200 => Some("candle2h"),
        28_800 => Some("candle8h"),
        86_400 => Some("candle1d"),
        345_600 => Some("candle4d"),
        _ => None,
    }
}

/// The open bar after `sample`, and the bar that closed, if one did.
/// Arithmetic alone.
pub fn advance(
    previous: Option<&Candle>,
    interval: u32,
    sample: &Sample,
) -> (Candle, Option<Candle>) {
    let bucket = sample.time_sec / interval * interval;
    let mut candle = match previous {
        Some(previous) if previous.bucket == bucket => previous.clone(),
        _ => Candle {
            interval,
            bucket,
            spot_open: sample.spot,
            spot_high: sample.spot,
            spot_low: sample.spot,
            surge_open: sample.surge,
            surge_high: sample.surge,
            surge_low: sample.surge,
            cpu_open: sample.cpu,
            cpu_high: sample.cpu,
            cpu_low: sample.cpu,
            net_open: sample.net,
            net_high: sample.net,
            net_low: sample.net,
            ..Default::default()
        },
    };
    candle.spot_high = candle.spot_high.max(sample.spot);
    candle.spot_low = candle.spot_low.min(sample.spot);
    candle.spot_close = sample.spot;
    candle.surge_high = candle.surge_high.max(sample.surge);
    candle.surge_low = candle.surge_low.min(sample.surge);
    candle.surge_close = sample.surge;
    candle.cpu_high = candle.cpu_high.max(sample.cpu);
    candle.cpu_low = candle.cpu_low.min(sample.cpu);
    candle.cpu_close = sample.cpu;
    candle.net_high = candle.net_high.max(sample.net);
    candle.net_low = candle.net_low.min(sample.net);
    candle.net_close = sample.net;
    candle.disk_used = sample.used;
    candle.disk_reserved = sample.reserved;
    candle.disk_pool = sample.pool;
    candle.disk_unpaid = sample.unpaid;
    candle.disk_capacity = sample.capacity;
    candle.disk_index = sample.index;
    let closed = previous
        .filter(|previous| previous.bucket != bucket)
        .cloned();
    (candle, closed)
}

/// Once a block at most, where the figures are brought up to it
/// (`figures::bring_up`): one read and one write of the row of open bars,
/// and an event for each bar whose bucket has closed.
pub fn record(sample: &Sample) {
    let table = crate::db::write::<CurrentCandleTable, _>();
    let mut row = table.get_index_pk().get(&()).unwrap_or_default();
    let mut next = Vec::with_capacity(CANDLE_INTERVALS.len());
    for interval in CANDLE_INTERVALS {
        let previous = row.candles.iter().find(|c| c.interval == interval);
        let (current, closed) = advance(previous, interval, sample);
        if let Some(candle) = closed {
            let emit = crate::Wrapper::emit().history();
            match interval {
                7_200 => emit.candle2h(candle),
                28_800 => emit.candle8h(candle),
                86_400 => emit.candle1d(candle),
                _ => emit.candle4d(candle),
            };
        }
        next.push(current);
    }
    row.candles = next;
    table.put(&row).unwrap();
}

/// THE BARS START AGAIN HERE: the open ones are dropped, and the next
/// block a transaction is billed in opens new ones. For a change that
/// moves the whole scale of the price at a stroke
/// (`DiskSurge::restart_index`): the price before billing is set up is
/// of a budget without bound, and would be the open and the high of the
/// first bar of every resolution.
///
/// (The figures are stored at the block this run is in first: a sample
/// of this block taken after the bars were dropped would open them
/// again at the price before.)
pub fn restart() {
    crate::figures::bring_up();
    let table = crate::db::write::<CurrentCandleTable, _>();
    if let Some(mut row) = table.get_index_pk().get(&()) {
        row.candles.clear();
        table.put(&row).unwrap();
    }
}

fn numeric(v: &Value) -> Result<u64, String> {
    v.as_u64()
        .or_else(|| v.as_str()?.parse().ok())
        .ok_or_else(|| "a bar in the history has a figure that is not a number".to_string())
}

fn decode(v: &Value) -> Result<Candle, String> {
    let owned;
    let v = if let Some(raw) = v.as_str() {
        owned =
            serde_json::from_str::<Value>(raw).map_err(|_| "a bar in the history is not JSON")?;
        &owned
    } else {
        v
    };
    let n = |name: &str| numeric(&v[name]);
    Ok(Candle {
        interval: n("interval")? as u32,
        bucket: n("bucket")? as u32,
        spot_open: n("spot_open")?,
        spot_high: n("spot_high")?,
        spot_low: n("spot_low")?,
        spot_close: n("spot_close")?,
        surge_open: n("surge_open")?,
        surge_high: n("surge_high")?,
        surge_low: n("surge_low")?,
        surge_close: n("surge_close")?,
        cpu_open: n("cpu_open")?,
        cpu_high: n("cpu_high")?,
        cpu_low: n("cpu_low")?,
        cpu_close: n("cpu_close")?,
        net_open: n("net_open")?,
        net_high: n("net_high")?,
        net_low: n("net_low")?,
        net_close: n("net_close")?,
        disk_used: n("disk_used")?,
        disk_reserved: n("disk_reserved")?,
        disk_pool: n("disk_pool")?,
        disk_unpaid: n("disk_unpaid")?,
        disk_capacity: n("disk_capacity")?,
        disk_index: n("disk_index")?,
    })
}

/// The newest `limit` closed bars of `interval` older than the event
/// `before` (the newest of all without it), newest first, each with its
/// event's number, and whether there are older ones. At most
/// `CANDLE_MOST`. The history's table of a resolution holds nothing but
/// its bars, in order, so this is a read of its newest end.
pub fn closed(
    interval: u32,
    limit: u32,
    before: Option<u64>,
) -> Result<(Vec<(u64, Candle)>, bool), String> {
    let event = event(interval).ok_or("a bar is 7200, 28800, 86400 or 345600 seconds")?;
    let limit = limit.min(CANDLE_MOST);
    if limit == 0 {
        return Ok((vec![], false));
    }
    let condition = before
        .map(|id| format!("WHERE ROWID < {id} "))
        .unwrap_or_default();
    let sql = format!(
        "SELECT ROWID AS event_id, candle FROM \"history.vserver.{event}\" {condition}ORDER BY ROWID DESC LIMIT {}",
        limit + 1
    );
    let body = psibase::services::r_events::Wrapper::call().sqlQuery(sql, vec![]);
    let rows: Vec<Value> =
        serde_json::from_slice(&body).map_err(|_| "the history did not answer rows")?;
    let more = rows.len() > limit as usize;
    let mut bars = Vec::with_capacity(rows.len().min(limit as usize));
    for row in rows.iter().take(limit as usize) {
        let candle = decode(&row["candle"])?;
        if candle.interval != interval {
            return Err("a bar in the history is of another resolution".into());
        }
        bars.push((numeric(&row["event_id"])?, candle));
    }
    Ok((bars, more))
}
