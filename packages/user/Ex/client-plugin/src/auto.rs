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
//! THE PERSON'S SWITCH DECIDES FOR EVERY RECORD OF THE DEVICE, AT THE
//! MOMENT EACH IS REACHED. The host signs what the plugin sends by itself
//! only while the person has "Background transactions" on for this app
//! (`host::background()`; the plugin asks, and keeps the last answer: `on`
//! below). While it is off, a record that carries the permission sends
//! nothing either: its stop is said and treated as one that asks, its
//! order's time as one that asks, and the person's press sends. The record
//! itself is not changed by the switch: on again, it is armed again. A stop
//! the person pressed meanwhile, whose take did not do it, waits again as
//! its record was ([`heard`]): armed again with the switch. So no stop is
//! in a state the person cannot see the reason for.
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

/// WHY THE APP ASKS TO SEND BY ITSELF: its purposes, in its own words, as
/// the host shows them set apart in its own question
/// (`host::background_ask`; at most `host::BACKGROUND_REASON_MAX`
/// characters, one line). THE ONE PLACE these words stand.
pub const REASON: &str =
    "Send your stop's order when its price is reached. Cancel your orders at the time you set.";

/// THE MOST SENDS OF ONE STOP'S TAKE, OR OF ONE ORDER'S TIMED CANCEL, THAT
/// THE PLUGIN MAKES BY ITSELF: the first, and one more after each that the
/// service accepted as a collection only. 1: sent once, as before the rule
/// of the most an action may collect. THE ONE PLACE this figure stands.
/// OF A STOP, THE PERSON'S OWN PRESSES ARE COUNTED AMONG ITS SENDS: it
/// goes by itself only while fewer than this were sent in all.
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
    /// HOW MANY TIMES THIS DEVICE SENT ITS TAKE IN ALL, by itself and at
    /// the person's press, counted here BEFORE each leaves (none: not
    /// once, or a record of before the count was kept). The stop goes BY
    /// ITSELF only while this is under [`AUTO_SENDS_MOST`]; a press is the
    /// person's own and is never held back by it.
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

/// What `Order.auto` says of an order with this record at `now`. `on`: the
/// person's switch (the head of this file): armed only while it is.
pub fn order_state(record: Option<&Expiry>, now: u32, on: bool) -> &'static str {
    match record {
        None => auto::NONE,
        Some(r) if now >= r.expires => auto::DUE,
        Some(r) if r.permitted() && on => auto::ARMED,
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
/// pictured (nothing is decided without the picture). `on`: the person's
/// switch at this moment (the head of this file): off, the view asks.
pub fn expiry_due(record: &Expiry, now: u32, resting: Option<bool>, on: bool) -> Due {
    match resting {
        None => Due::Wait,
        Some(false) => Due::Drop,
        Some(true) if now < record.expires => Due::Wait,
        Some(true) if record.permitted() && on => Due::Cancel,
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

/// The state a new stop's RECORD has: ARMED with the person's permission
/// for its one take, ASK without. (What a view is told of it goes by the
/// person's switch as well: [`said_state`].)
pub fn armed_state(auto: bool) -> &'static str {
    if auto {
        stop::ARMED
    } else {
        stop::ASK
    }
}

/// WHAT A VIEW ON `device` IS TOLD OF A STOP'S STATE: the record's, but
/// that an ARMED stop OF THIS DEVICE is one that ASKS while the person's
/// switch is off here (`on`: the head of this file). Another device's stop
/// goes by that device's switch, which this one does not know: its record's
/// state is said. THE ONE PLACE the switch is put on a stop's state: what is
/// said (`query.rs`) and what a press is taken on ([`press`]) are the same.
pub fn said_state<'a>(stop: &'a StopRec, device: &str, on: bool) -> &'a str {
    if stop.state == stop::ARMED && stop.device == device && !on {
        stop::ASK
    } else {
        &stop.state
    }
}

/// The pool of the stop's market as `device` holds it now (`x`, `y`: a
/// `poolChanged` arrived, or its picture has become live), and whether that
/// picture is `live`: true where it REACHES THE PRICE OF A STOP THAT MAY GO BY
/// ITSELF (an ARMED record, on the device that armed it, with a live
/// picture). NOTHING IS CHANGED HERE: whether its take is sent is the
/// person's switch's to say AT THIS MOMENT, so the host is asked first
/// ([`fire`]).
pub fn reached_armed(stop: &StopRec, device: &str, live: bool, x: u64, y: u64) -> bool {
    stop.state == stop::ARMED
        && stop.device == device
        && live
        && reached(stop.side, x, y, stop.trigger_quote, stop.trigger_base)
}

/// THE PRICE OF AN ARMED STOP WAS REACHED ([`reached_armed`]), and the host
/// said whether the person's switch is on at that moment (`on`). True: the
/// ONE take is to be sent now, and the stop is SENT (it never fires again).
/// Off: nothing is sent and the record is not changed: it stays ARMED, the
/// view is told it asks ([`said_state`]), and the person's press sends
/// ([`press`]). Only an ARMED stop fires, only on the device that armed it.
pub fn fire(stop: &mut StopRec, device: &str, on: bool) -> bool {
    if !on || stop.state != stop::ARMED || stop.device != device {
        return false;
    }
    stop.state = stop::SENT.into();
    true
}

/// WHO SENT ONE SEND OF A STOP'S TAKE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The plugin, by itself: the stop fired ([`fire`]).
    Itself,
    /// The person's press ([`press`]). `armed`: the stop's RECORD was ARMED
    /// (it carries the person's permission, and asked only because their
    /// switch was off).
    Press { armed: bool },
}

/// THE PERSON PRESSED ON A STOP THAT ASKS, on `device`: the stop is SENT
/// (the caller counts the send, [`sending`], and writes it to the device
/// BEFORE its take leaves: a take is not harmless twice), and what sent it
/// is said, for [`heard`]. None: no press sends this stop. Only a stop
/// that asks is sent by a press: one the view was TOLD asks
/// ([`said_state`]: an ARMED record too, while the person's switch is off:
/// `on`). AND ONLY ON ITS OWN DEVICE, as it fires by itself only there: so
/// the record's device is always the one that sent its take, and the one
/// that may say what became of it ([`unknown`]).
pub fn press(stop: &mut StopRec, device: &str, on: bool) -> Option<By> {
    if said_state(stop, device, on) != stop::ASK || stop.device != device {
        return None;
    }
    let by = By::Press {
        armed: stop.state == stop::ARMED,
    };
    stop.state = stop::SENT.into();
    Some(by)
}

/// ONE SEND OF A SENT STOP'S TAKE IS ABOUT TO LEAVE, by itself or at the
/// person's press: it is counted on the record, which the caller writes to
/// the device BEFORE the take leaves. Whatever becomes of the send or of
/// the app after, the stop goes by itself only while fewer than
/// [`AUTO_SENDS_MOST`] were sent in all.
pub fn sending(stop: &mut StopRec) {
    stop.sends = Some(stop.sends.unwrap_or(0) + 1);
}

/// WHAT BECAME OF ONE SEND OF A SENT STOP'S TAKE. `by`: who sent it (each
/// send was counted by [`sending`]). True: the SAME take is to be sent
/// again by itself, at once.
///
/// WHERE THE STOP WAITS AGAIN after a send that did not do it, IT WAITS AS
/// ITS RECORD WAS. A stop the person pressed while their switch was off
/// (an ARMED record) is ARMED again: a waiting stop like any other, which
/// goes by itself once the switch is on. What bounds it is what bounds
/// every stop: the sends in all, the person's presses among them; when
/// [`AUTO_SENDS_MOST`] were sent, it ASKS. Every other stop that waits
/// again asks.
///
/// - DONE: the stop is DONE with its transaction.
/// - A COLLECTION ONLY: not done, never said as done, and the record says
///   for how many it collected. By itself it is sent again, at once, until
///   [`AUTO_SENDS_MOST`] were sent in all; after the last, and after a
///   press (which is one send), the stop waits again.
/// - NOT KNOWN (no answer handed, or one that cannot be read): nothing is
///   said of done. The stop stays SENT with its transaction and is not
///   sent again by itself.
/// - NO REPLY CAME (to a press, or to what the plugin sent by itself): the
///   take may be in a block all the same. The stop stays SENT, with no
///   transaction: it is not FAILED, it is not put back to waiting, and
///   nothing sends it again ([`unknown`]).
/// - REFUSED: what the plugin sent by itself FAILED with the text. After a
///   press the chain refuses, the stop waits again: the person has the
///   refusal as their receipt.
/// - Nothing left this device: the send is not counted. The stop waits
///   again (after what the plugin sent by itself: it asks).
pub fn heard(stop: &mut StopRec, said: Heard, by: By, now: u32) -> bool {
    if stop.state != stop::SENT {
        return false;
    }
    // (Looked at where it is used: after the count is put right.)
    let waits = |stop: &StopRec| match by {
        By::Press { armed: true } if stop.sends.unwrap_or(0) < AUTO_SENDS_MOST => stop::ARMED,
        _ => stop::ASK,
    };
    match said {
        Heard::Done(tx) => {
            stop.state = stop::DONE.into();
            stop.tx = Some(tx);
            stop.collected = None;
            stop.ended = now;
        }
        Heard::Collected(count) => {
            stop.collected = Some(count);
            if by == By::Itself && stop.sends.unwrap_or(0) < AUTO_SENDS_MOST {
                return true;
            }
            stop.state = waits(stop).into();
        }
        Heard::Unknown { tx, unread } => {
            stop.tx = Some(tx);
            stop.unread = unread.then_some(true);
            stop.collected = None;
        }
        Heard::NoReply => stop.collected = None,
        Heard::Refused(text) if by == By::Itself => {
            stop.state = stop::FAILED.into();
            stop.refused = Some(text);
            stop.collected = None;
            stop.ended = now;
        }
        Heard::Refused(_) => stop.state = waits(stop).into(),
        Heard::Declined | Heard::NotSent => {
            stop.sends = stop.sends.map(|n| n.saturating_sub(1)).filter(|n| *n > 0);
            stop.state = waits(stop).into();
        }
    }
    false
}

/// Whether this device would act on the stop: it armed it, the stop waits,
/// and the picture of its market is live.
pub fn watching(stop: &StopRec, device: &str, live: bool) -> bool {
    stop.device == device && live && (stop.state == stop::ARMED || stop.state == stop::ASK)
}

/// THE PERSON CANCELS A WAITING STOP (ARMED or ASK), on `device`: true, and
/// it ends CANCELLED. No other stop is cancelled, AND NONE ON A DEVICE OTHER
/// THAN THE RECORD'S, as the press and the put-away are taken only there
/// ([`press`], [`dismiss`]). The device that placed a stop holds it in
/// memory and reads its records once, when the app opens: CANCELLED written
/// to the record from another device would not keep that device from
/// sending the stop's take, after the person was told it is cancelled.
pub fn cancel(stop: &mut StopRec, device: &str, now: u32) -> bool {
    if (stop.state != stop::ARMED && stop.state != stop::ASK) || stop.device != device {
        return false;
    }
    stop.state = stop::CANCELLED.into();
    stop.ended = now;
    true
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
