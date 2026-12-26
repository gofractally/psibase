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
//!
//! WHAT A SEND OF THE PLUGIN'S OWN DID IS READ FROM THE ACTION'S ANSWER
//! ([`Heard`]). In a block is not done: at the most one action may collect
//! from covered borrowers the service accepts it AS A COLLECTION ONLY, and
//! only the action's own answer says so. A collection only is not the one
//! thing the person permitted, so the SAME action is sent again by itself,
//! at once, [`AUTO_SENDS_MOST`] sends in all at the most; then the view
//! asks. Where no answer was handed, or one that cannot be read, nothing is
//! said of done and nothing is sent again by itself.

use crate::api::{outcome, state, Receipt};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The permission in advance exists in this build: `autoPermission`.
pub const PERMISSION: bool = true;

/// THE MOST SENDS OF ONE STOP'S TAKE, OR OF ONE ORDER'S TIMED CANCEL, THAT
/// THE PLUGIN MAKES BY ITSELF: the first, and one more after each that the
/// service accepted as a collection only. 1: sent once, as before the rule
/// of the most an action may collect. THE ONE PLACE this figure stands.
/// (Built on the first option of the question put on it, 25 Dec: sent again
/// by itself, a few times; then the view asks.)
pub const AUTO_SENDS_MOST: u32 = 3;

/// What became of ONE send of a stop's take or of an order's cancel, as far
/// as the plugin knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// In a block, and the action's own answer says it was done: its
    /// transaction.
    Done(String),
    /// In a block, accepted AS A COLLECTION ONLY for this many covered
    /// borrowers: nothing of what was asked was done.
    Collected(u32),
    /// In a block (its transaction), and what its action did is NOT KNOWN:
    /// no answer was handed (`unread` false), or one that cannot be read.
    Unknown { tx: String, unread: bool },
    /// It left this device and NO REPLY CAME (the host's unknown-outcome
    /// kind): it may be in a block all the same.
    NoReply,
    /// It left this device and the chain refused it: the text.
    Refused(String),
    /// The person was asked after all, and said no: nothing left this
    /// device.
    Declined,
    /// The host did not send it: nothing left this device.
    NotSent,
}

impl Heard {
    /// What the receipt of a transaction that left this device says of its
    /// ONE action. The receipt is read and nothing else: what it learned of
    /// the action's own answer, it learned in one place (`wire::receipt`).
    pub fn of(receipt: &Receipt) -> Heard {
        let id = || receipt.id.clone().unwrap_or_default();
        match (receipt.state.as_str(), receipt.outcome.as_deref()) {
            (state::COLLECTED, _) => Heard::Collected(receipt.collected.unwrap_or(0)),
            (state::APPLIED, Some(outcome::DONE)) => Heard::Done(id()),
            (state::APPLIED, said) => Heard::Unknown {
                tx: id(),
                unread: said.is_some(),
            },
            _ => Heard::Refused(receipt.refused.clone().unwrap_or_default()),
        }
    }
}

/// DONE, FAILED, CANCELLED and DISMISSED stops are kept this long.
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
    /// SENT, and what became of its take was never known: the person put
    /// it away ([`super::dismiss`]). Never DONE, and never CANCELLED, which
    /// is of a stop that was not sent.
    pub const DISMISSED: &str = "DISMISSED";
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
    /// HOW MANY TIMES THIS DEVICE SENT THE CANCEL BY ITSELF, counted here
    /// BEFORE each leaves (none: not once, or a record of before the count
    /// was kept). Never more than [`AUTO_SENDS_MOST`]. (A trailing optional,
    /// added later: a record written before it reads as it did.)
    pub sends: Option<u32>,
}

impl Expiry {
    /// The permission for the one cancel is held: given and not used.
    pub fn permitted(&self) -> bool {
        self.auto && self.sent == 0 && self.sends.unwrap_or(0) < AUTO_SENDS_MOST
    }
}

/// What is done after ONE send of an order's cancel by the plugin itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelNext {
    /// Nothing more by itself: the record stays as it was written before
    /// the send. Its permission is used; if the order is still there the
    /// row is due and the view asks.
    Rest,
    /// The service accepted the cancel as a collection only: the SAME
    /// cancel is sent again, at once.
    Again,
    /// Nothing left this device: the record becomes this one again.
    Back(Expiry),
}

/// ONE SEND OF THE ORDER'S CANCEL BY THE PLUGIN ITSELF IS ABOUT TO LEAVE:
/// the record that is written to the device FIRST. It says the permission
/// is used and counts the send: whatever becomes of the send or of the app
/// after, no more than [`AUTO_SENDS_MOST`] ever leave for this record.
pub fn cancel_sending(record: &Expiry, now: u32) -> Expiry {
    Expiry {
        sent: now,
        sends: Some(record.sends.unwrap_or(0) + 1),
        ..record.clone()
    }
}

/// What became of that send. `sending`: the record as it was written
/// before it left ([`cancel_sending`]).
pub fn cancel_heard(sending: &Expiry, said: &Heard) -> CancelNext {
    // (Nothing left this device: the send is not counted, the permission not used.)
    let back = || Expiry {
        sent: 0,
        sends: sending
            .sends
            .map(|n| n.saturating_sub(1))
            .filter(|n| *n > 0),
        ..sending.clone()
    };
    match said {
        // (Refused `no order`: another device sent it first. Harmless: the picture says the order is gone.
        // Not known, or no reply: nothing is said of done, and nothing is sent again by itself.)
        Heard::Done(_) | Heard::Unknown { .. } | Heard::NoReply | Heard::Refused(_) => {
            CancelNext::Rest
        }
        Heard::Collected(_) if sending.sends.unwrap_or(0) < AUTO_SENDS_MOST => CancelNext::Again,
        // The last one, and still a collection only: the order stays open and the row asks.
        Heard::Collected(_) => CancelNext::Rest,
        // The person was asked after all and said no: the permission is withdrawn, the row asks.
        Heard::Declined => CancelNext::Back(Expiry {
            auto: false,
            ..back()
        }),
        Heard::NotSent => CancelNext::Back(back()),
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
    /// The transaction of its take that is in a block: of a DONE stop, the
    /// one that did it; of a SENT stop, one of which NOTHING IS KNOWN but
    /// that it is in a block.
    pub tx: Option<String>,
    pub refused: Option<String>,
    /// When it became DONE, FAILED, CANCELLED or DISMISSED (0: it has not).
    pub ended: u32,
    /// HOW MANY TIMES THIS DEVICE SENT ITS TAKE BY ITSELF, counted here
    /// BEFORE each leaves (none: not once, or a record of before the count
    /// was kept). Never more than [`AUTO_SENDS_MOST`]. A press is not
    /// counted: it is the person's own.
    pub sends: Option<u32>,
    /// THE LAST SEND OF ITS TAKE THAT CAME INTO A BLOCK WAS ACCEPTED AS A
    /// COLLECTION ONLY, for this many covered borrowers: nothing was sold
    /// or bought, and the stop asks. The view makes the sentence; the
    /// record holds the count.
    pub collected: Option<u32>,
    /// Of a SENT stop with a transaction: an answer of its take was handed
    /// and could not be read (none: no answer was handed at all).
    pub unread: Option<bool>,
    // (`sends`, `collected`, `unread`: trailing optionals, added later. A record written before them reads
    // as it did.)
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

/// THE PERSON PRESSED ON A STOP THAT ASKS, on `device`: true, and the stop
/// is SENT (the caller writes it to the device BEFORE its take leaves: a
/// take is not harmless twice). Only a stop that asks is sent by a press,
/// AND ONLY ON ITS OWN DEVICE, as it fires by itself only there: so the
/// record's device is always the one that sent its take, and the one that
/// may say what became of it ([`unknown`]).
pub fn press(stop: &mut StopRec, device: &str) -> bool {
    if stop.state != stop::ASK || stop.device != device {
        return false;
    }
    stop.state = stop::SENT.into();
    true
}

/// ONE SEND OF A SENT STOP'S TAKE BY THE PLUGIN ITSELF IS ABOUT TO LEAVE:
/// it is counted on the record, which the caller writes to the device
/// BEFORE the take leaves. Whatever becomes of the send or of the app
/// after, no more than [`AUTO_SENDS_MOST`] ever leave for this stop.
pub fn sending(stop: &mut StopRec) {
    stop.sends = Some(stop.sends.unwrap_or(0) + 1);
}

/// WHAT BECAME OF ONE SEND OF A SENT STOP'S TAKE. `press`: the person's
/// own press sent it (false: the plugin by itself, counted by [`sending`]).
/// True: the SAME take is to be sent again by itself, at once.
///
/// - DONE: the stop is DONE with its transaction.
/// - A COLLECTION ONLY: not done, never said as done. By itself it is sent
///   again until [`AUTO_SENDS_MOST`] were sent; after the last, and after
///   a press (which is one send), the stop is reached and ASKS, and the
///   record says for how many it collected.
/// - NOT KNOWN (no answer handed, or one that cannot be read): nothing is
///   said of done. The stop stays SENT with its transaction and is not
///   sent again by itself.
/// - NO REPLY CAME (to a press, or to what the plugin sent by itself): the
///   take may be in a block all the same. The stop stays SENT, with no
///   transaction: it is not FAILED, it is not put back to asking, and
///   nothing sends it again ([`unknown`]).
/// - REFUSED: what the plugin sent by itself FAILED with the text. A press
///   the chain refuses leaves the stop asking: the person has the refusal
///   as their receipt.
/// - Nothing left this device: the send is not counted, the stop asks.
pub fn heard(stop: &mut StopRec, said: Heard, press: bool, now: u32) -> bool {
    if stop.state != stop::SENT {
        return false;
    }
    match said {
        Heard::Done(tx) => {
            stop.state = stop::DONE.into();
            stop.tx = Some(tx);
            stop.collected = None;
            stop.ended = now;
        }
        Heard::Collected(count) => {
            stop.collected = Some(count);
            if !press && stop.sends.unwrap_or(0) < AUTO_SENDS_MOST {
                return true;
            }
            stop.state = stop::ASK.into();
        }
        Heard::Unknown { tx, unread } => {
            stop.tx = Some(tx);
            stop.unread = unread.then_some(true);
            stop.collected = None;
        }
        Heard::NoReply => stop.collected = None,
        Heard::Refused(_) if press => stop.state = stop::ASK.into(),
        Heard::Refused(text) => {
            stop.state = stop::FAILED.into();
            stop.refused = Some(text);
            stop.collected = None;
            stop.ended = now;
        }
        Heard::Declined | Heard::NotSent => {
            if !press {
                stop.sends = stop.sends.map(|n| n.saturating_sub(1)).filter(|n| *n > 0);
            }
            stop.state = stop::ASK.into();
        }
    }
    false
}

/// Whether this device would act on the stop: it armed it, the stop waits,
/// and the picture of its market is live.
pub fn watching(stop: &StopRec, device: &str, live: bool) -> bool {
    stop.device == device && live && (stop.state == stop::ARMED || stop.state == stop::ASK)
}

/// WHAT BECAME OF A SENT STOP'S TAKE IS NOT KNOWN, and nothing more will be
/// heard of it by itself: the stop is SENT, it is THIS DEVICE'S (`device`:
/// this device's name, against the record's), and its take is not out now
/// (`out`: this module sent it and has no answer yet). Its take is in a
/// block and no answer said what it did; or no reply came to the person's
/// press; or the app closed while the take was out. Nothing sends such a
/// stop again.
///
/// ONLY THE DEVICE WHOSE RECORD IT IS SAYS SO. On another device of the
/// person's that holds the record, "not out now" says nothing: the take may
/// be out on the device that sent it, whose answer is still to come there.
pub fn unknown(stop: &StopRec, device: &str, out: bool) -> bool {
    stop.state == stop::SENT && stop.device == device && !out
}

/// THE PERSON PUTS AWAY A STOP WHOSE RESULT IS NOT KNOWN ([`unknown`]):
/// true, and it ends as what it is, DISMISSED: sent, result not known. Its
/// transaction, where it has one, stays on the record, and the record
/// leaves the device as every ended stop's does ([`past`]). No other stop
/// is put away, and none on a device other than the record's: that would
/// write over a record its own device is about to end.
pub fn dismiss(stop: &mut StopRec, device: &str, out: bool, now: u32) -> bool {
    if !unknown(stop, device, out) {
        return false;
    }
    stop.state = stop::DISMISSED.into();
    stop.ended = now;
    true
}

/// A stop that ended longer ago than it is kept.
pub fn past(stop: &StopRec, now: u32) -> bool {
    stop.ended != 0 && now.saturating_sub(stop.ended) > STOP_KEPT_S
}
