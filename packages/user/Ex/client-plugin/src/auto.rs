//! CLIENT-SIDE EXPIRATION AND STOPS (`plugin.schema`, the section of that
//! name). Nothing of this is in the service. Pure: the records, and what is
//! due when the clock or the pool's price says so. No clock and no host
//! here: the caller hands in the time and the picture's figures.
//!
//! THE PERMISSION IN ADVANCE (plugin.schema LIMIT (ii); confirmed by the
//! owner 2026-12-18). The plugin sends ONE `ex.cancel(order)` at an order's
//! time, and ONE take when a stop's price is reached, with no press at that
//! moment. The permission is PER RECORD and the person's own: the `auto` of
//! the [`Expiry`] or [`StopRec`] they made when placing (or when setting a
//! time on a resting order). It is used ONCE; it is gone when it was used,
//! when the order is gone, and when the person withdraws it
//! (`set_expiry(order, expires, auto = false)`, `cancel_stop`). A record
//! without it sends nothing: at the time the view asks ("Expired: cancel?",
//! "Stop reached: sell?") and the person's press sends.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The permission in advance exists in this build: `autoPermission`.
pub const PERMISSION: bool = true;

/// DONE, FAILED and CANCELLED stops are kept this long.
pub const STOP_KEPT_S: u32 = 30 * 86_400;

pub mod auto {
    pub const NONE: &str = "NONE";
    pub const ARMED: &str = "ARMED";
    pub const ASK: &str = "ASK";
    pub const DUE: &str = "DUE";
}

pub mod stop {
    pub const ARMED: &str = "ARMED";
    pub const ASK: &str = "ASK";
    pub const SENT: &str = "SENT";
    pub const DONE: &str = "DONE";
    pub const FAILED: &str = "FAILED";
    pub const CANCELLED: &str = "CANCELLED";
}

/// The expiration of one resting order: (order id, market, expires).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Expiry {
    pub order: u64,
    pub market: u32,
    pub expires: u32,
    /// The person's permission for the ONE cancel at the time, sent with
    /// no press (false: the view asks at the time).
    pub auto: bool,
    /// The cancel was sent by this device at this time (0: not): the
    /// permission is used.
    pub sent: u32,
}

impl Expiry {
    /// The permission for the one cancel is held: given and not used.
    pub fn permitted(&self) -> bool {
        self.auto && self.sent == 0
    }
}

/// An expiration written BEFORE its order's transaction is sent: bound to
/// the order's id when the service says the order rests; dropped if it
/// does not.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Unbound {
    /// The key of the transaction's record on this device.
    pub key: String,
    pub market: u32,
    pub side: u8,
    /// The rank of the price the order would rest at.
    pub rank: u32,
    pub expires: u32,
    pub auto: bool,
    /// The block the transaction was applied in (0: not yet known).
    pub block: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StopRec {
    pub id: String,
    pub market: u32,
    /// 0 buy, 1 sell.
    pub side: u8,
    pub trigger_quote: u64,
    pub trigger_base: u64,
    pub amount: u64,
    pub worst_quote: u64,
    pub worst_base: u64,
    pub at_least: u64,
    pub state: String,
    pub made: u32,
    /// The device that armed it and alone may fire it.
    pub device: String,
    pub tx: Option<String>,
    pub refused: Option<String>,
    /// When it became DONE, FAILED or CANCELLED (0: it has not).
    pub ended: u32,
}

/// What `Order.auto` says of an order with this record at `now`.
pub fn order_state(record: Option<&Expiry>, now: u32) -> &'static str {
    match record {
        None => auto::NONE,
        Some(r) if now >= r.expires => auto::DUE,
        Some(r) if r.permitted() => auto::ARMED,
        Some(_) => auto::ASK,
    }
}

/// What the wake-up, the app's opening or a change of the picture does
/// with one expiration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
    /// Nothing: not yet time, or the view asks (the record carries no
    /// permission, or it was withdrawn), or the cancel was sent already.
    Wait,
    /// The picture shows the order gone: the record is dropped, nothing is sent.
    Drop,
    /// The time has come, the order is still there and the record's
    /// permission is held: ONE `ex.cancel(order)`.
    Cancel,
}

/// `resting`: the picture has the order; none: the person's orders are not
/// pictured (nothing is decided without the picture).
pub fn expiry_due(record: &Expiry, now: u32, resting: Option<bool>) -> Due {
    match resting {
        None => Due::Wait,
        Some(false) => Due::Drop,
        Some(true) if now < record.expires => Due::Wait,
        Some(true) if record.permitted() => Due::Cancel,
        Some(true) => Due::Wait,
    }
}

/// The earliest time anything is to be done: what the ONE wake-up is set for.
pub fn next_wake(records: &[Expiry], now: u32) -> Option<u32> {
    records
        .iter()
        .filter(|r| r.expires > now)
        .map(|r| r.expires)
        .min()
}

/// The exact comparison of plugin.schema: a SELL stop is reached when
/// `Y * trigger.base <= X * trigger.quote`, a BUY stop when `>=`. `x`, `y`:
/// the pool's reserves without the fee pots.
pub fn reached(side: u8, x: u64, y: u64, trigger_quote: u64, trigger_base: u64) -> bool {
    let (pool, trigger) = (
        (y as u128) * (trigger_base as u128),
        (x as u128) * (trigger_quote as u128),
    );
    if side == 1 {
        pool <= trigger
    } else {
        pool >= trigger
    }
}

/// The state a new stop has: ARMED with the person's permission for its
/// one take, ASK without.
pub fn armed_state(auto: bool) -> &'static str {
    if auto {
        stop::ARMED
    } else {
        stop::ASK
    }
}

/// A `poolChanged` of the stop's market arrived on `device`, whose picture
/// of it is `live`. True: the ONE take is to be sent now, and the stop is
/// SENT (it never fires again). Only an ARMED stop fires, only on the
/// device that armed it, only with a live picture.
pub fn fire(stop: &mut StopRec, device: &str, live: bool, x: u64, y: u64) -> bool {
    if stop.state != stop::ARMED || stop.device != device || !live {
        return false;
    }
    if !reached(stop.side, x, y, stop.trigger_quote, stop.trigger_base) {
        return false;
    }
    stop.state = stop::SENT.into();
    true
}

/// The take's result: DONE with its transaction, or FAILED with the text.
pub fn sent(stop: &mut StopRec, result: Result<String, String>, now: u32) {
    if stop.state != stop::SENT {
        return;
    }
    match result {
        Ok(tx) => {
            stop.state = stop::DONE.into();
            stop.tx = Some(tx);
        }
        Err(text) => {
            stop.state = stop::FAILED.into();
            stop.refused = Some(text);
        }
    }
    stop.ended = now;
}

/// The host did not send the take (nothing left this device): the stop is
/// reached and the view asks ("Stop reached: sell?"); the person's press
/// sends it.
pub fn unsent(stop: &mut StopRec) {
    if stop.state == stop::SENT {
        stop.state = stop::ASK.into();
    }
}

/// Whether this device would act on the stop: it armed it, the stop waits,
/// and the picture of its market is live.
pub fn watching(stop: &StopRec, device: &str, live: bool) -> bool {
    stop.device == device && live && (stop.state == stop::ARMED || stop.state == stop::ASK)
}

/// A stop that ended longer ago than it is kept.
pub fn past(stop: &StopRec, now: u32) -> bool {
    stop.ended != 0 && now.saturating_sub(stop.ended) > STOP_KEPT_S
}
