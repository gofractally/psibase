//! A service's UI events, declared once (`#[psibase::ui_events]`).
//!
//! A UI event is a small OPERATION a service sends to the signed-in
//! accounts it concerns ("transfer x from a to b"), as it happens; the
//! client plugin applies it to what it holds, so that it need not ask
//! again. The node keeps nothing of it. One enum declares a service's UI
//! events; the service emits a value of it and the plugin decodes the
//! same value:
//!
//! ```ignore
//! #[psibase::ui_events]
//! pub enum TokensUi {
//!     /// `amount` of `token_id` moved from `from` to `to`.
//!     #[bit(0)]
//!     Transferred { token_id: u32, from: AccountNumber, to: AccountNumber, amount: u64 },
//!     #[bit(1)]
//!     SupplyChanged { token_id: u32, supply: u64 },
//! }
//!
//! // in the service: once, to both accounts it concerns
//! TokensUi::Transferred { token_id, from, to, amount }.emit(&[from, to]);
//! // in the client plugin: the operation, typed
//! match TokensUi::decode(body.r#type, &body.data) { .. }
//! ```
//!
//! **The crate that holds the enum holds declarations only**: the enum
//! and the plain types its fields need. It is compiled into the service,
//! whose purpose and lifetime are not the plugin's: what the plugin does
//! with an event (its fold, its picture) is the plugin's own code, in the
//! plugin's crate. A service that only emits carries no decoding code.
//!
//! **The number of an event is written on it** (`#[bit(n)]`, 0 to 55) and
//! is what deployed plugins know it by: it is never changed or used
//! again for another event. The data of an event is the PSSZ record of
//! its fields; a variant grows only by an optional field at its end,
//! which an older reader skips. Anything else is a new variant.
//!
//! **What an emit costs** the transaction: one host call and one copy of
//! the bytes. So an event is packed once and emitted; a service does not
//! gather events to emit them together.

use crate::{AccountNumber, BlockNum, Checksum256};
use psio::pssz::schema_ir::{AnyType, SchemaBuilder};

/// The low 56 bits of an event's type: which of the service's events it
/// is. (The 8 above are the node's: the kind.)
pub const UI_EVENT_TYPE_BITS: u64 = (1 << 56) - 1;
/// The kind bit of a UI event in a subscription's mask (C++
/// `eventKindBit(EventKind::ui)`).
pub const UI_EVENT_KIND_BIT: u64 = 1 << 56;

// The notify mark (gofractally/psibase#2853; C++ `UiEvent.hpp`).
//
// A service may say of a UI event that it is worth telling its readers of
// when no page of theirs is open, and how soon. It says so in the top
// byte of the type it writes; the node keeps it there for the event's
// subscribers and for the node's notifier.
//
// THE PRIVACY RULE: the node keeps the mark ONLY on a UI event whose
// audience is named accounts. On a public event, an event for a key or a
// history event it is dropped, whatever the service wrote. A wake-up can
// therefore only ever go to accounts the service named in the event.
//
// The mark by itself tells nobody anything new: whether a reader is told,
// on which device and how often is the notifier's to decide, under the
// reader's own switch and the node's limits.

/// The notify bit of a UI event's type (C++ `eventNotifyBit`): bit 58.
pub const UI_EVENT_NOTIFY_BIT: u64 = 1 << 58;
/// Where the how-soon step is in a marked event's type (C++
/// `eventSoonShift`, `eventSoonBits`): bits 60 to 63.
pub const UI_EVENT_SOON_SHIFT: u32 = 60;
pub const UI_EVENT_SOON_BITS: u64 = 0xf << UI_EVENT_SOON_SHIFT;
/// Everything of the mark (C++ `eventMarkBits`). Bit 59 is spare: the
/// node drops it.
pub const UI_EVENT_MARK_BITS: u64 = UI_EVENT_NOTIFY_BIT | UI_EVENT_SOON_BITS;
// A kind's bit is never a bit of the mark (the kinds there are: UI at 56,
// history at 57; bit 59 is spare). The node holds the same of its own
// count of kinds (`psinode_native::ui_events`, C++ `UiEvent.hpp`).
const _: () = assert!((0b11 << 56) & (UI_EVENT_MARK_BITS | (1 << 59)) == 0);
/// The longest each how-soon step lets a notice wait, in seconds (C++
/// `eventSoonSeconds`): now, 5 s, 15 s, 30 s, 1 min, 2 min, 5 min, 10 min,
/// 15 min, 30 min, 1 h, 2 h, 6 h, 12 h, 1 day. Step 15 has no time of its
/// own: the notice goes along with the next thing told to the same
/// reader.
pub const UI_EVENT_SOON_SECONDS: [u32; 16] = [
    0,
    5,
    15,
    30,
    60,
    120,
    300,
    600,
    900,
    1800,
    3600,
    7200,
    21600,
    43200,
    86400,
    u32::MAX,
];
/// The step that goes at once.
pub const UI_EVENT_SOON_NOW: u8 = 0;
/// The step that never goes by itself.
pub const UI_EVENT_SOON_NEVER_ALONE: u8 = 15;

/// The mark for a how-soon step (0 to 15; C++ `eventMark`): what a
/// service adds to the event bit of a UI event it wants its readers told
/// of.
///
/// A STEP THERE IS NOT IS REFUSED, NOT WRAPPED (16 would read as 0, "now",
/// the step that interrupts most): as a constant it does not compile, and
/// at run time it panics, which in a service aborts.
pub const fn ui_event_mark(soon: u8) -> u64 {
    assert!(soon <= 15, "a UI event's how-soon step is 0 to 15");
    UI_EVENT_NOTIFY_BIT | ((soon as u64) << UI_EVENT_SOON_SHIFT)
}

/// The how-soon step of an event's type as a subscriber is sent it, if
/// the event is marked (C++ `eventSoon`).
pub const fn ui_event_soon(r#type: u64) -> Option<u8> {
    if r#type & UI_EVENT_NOTIFY_BIT != 0 {
        Some(((r#type & UI_EVENT_SOON_BITS) >> UI_EVENT_SOON_SHIFT) as u8)
    } else {
        None
    }
}

/// One UI event that carries the notify mark, as the node hands it to
/// the node-local service `x-notify` once its block is irreversible
/// (gofractally/psibase#2856): what the event's readers' own sockets were
/// sent, and who the readers are.
#[derive(
    Debug,
    Default,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MarkedEvent {
    /// The service that emitted it (the node writes it)
    pub service: AccountNumber,
    /// Its type as a subscriber is sent it: the one event bit, the UI
    /// kind's bit, and the notify mark with its how-soon step
    /// ([`ui_event_soon`])
    pub r#type: u64,
    /// The accounts the service named. A marked event always names its
    /// readers: nothing done with it may reach anybody else.
    pub readers: Vec<AccountNumber>,
    /// Its data
    pub data: Vec<u8>,
}

/// The marked events of one irreversible block, in the order they were
/// emitted: the argument of `x-notify::marked`. A block with none is not
/// handed over.
#[derive(
    Debug,
    Default,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MarkedBlock {
    pub block: BlockNum,
    pub id: Checksum256,
    /// The block's time, microseconds since the epoch
    pub time: i64,
    pub events: Vec<MarkedEvent>,
}

/// One UI event of a service, as its `UiEventsSchema` lists it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct UiEventInfo {
    /// Which bit of the event's type says it is this one (0 to 55)
    pub bit: u8,
    /// The variant's name as declared
    pub name: String,
    /// The record of its fields: the event's data
    pub r#type: AnyType,
}

/// The UI events of a service. Implemented by `#[psibase::ui_events]`.
pub trait UiEvents: Sized {
    /// The event bits of all of them. A subscription to every UI event of
    /// the service has the mask `UI_EVENT_KIND_BIT | MASK`.
    const MASK: u64;

    /// Which bit this event is (0 to 55).
    fn ui_event_bit(&self) -> u8;

    /// The event's data: the PSSZ record of its fields.
    fn into_data(self) -> Vec<u8>;

    /// The event a subscriber was sent, from its type and its data.
    /// `None`: not an event this declaration knows (a newer service's),
    /// or not the record it declares.
    fn decode(type_bits: u64, data: &[u8]) -> Option<Self>;

    /// The schema's list, in bit order.
    fn ui_schema(builder: &mut SchemaBuilder) -> Vec<UiEventInfo>;

    /// Emits the event to the connections of these accounts (none:
    /// nobody). Packed once. An event names at most 64 accounts, so more
    /// than that is one event for each 64 of them.
    fn emit(self, audience: &[AccountNumber]) {
        let type_bit = 1u64 << self.ui_event_bit();
        let data = self.into_data();
        for readers in audience.chunks(64) {
            crate::emit_ui_event(type_bit, readers, &data);
        }
    }

    /// Emits the event to anybody who can reach the node's API.
    fn emit_public(self) {
        let type_bit = 1u64 << self.ui_event_bit();
        crate::emit_public_ui_event(type_bit, &self.into_data());
    }
}

/// The events of a service's `UiEventsSchema`.
pub trait ToUiEventsSchema {
    fn to_schema(builder: &mut SchemaBuilder) -> Option<Vec<UiEventInfo>>;
}

impl<T: UiEvents> ToUiEventsSchema for T {
    fn to_schema(builder: &mut SchemaBuilder) -> Option<Vec<UiEventInfo>> {
        Some(T::ui_schema(builder))
    }
}

/// A service that declares no UI events: it has no `UiEventsSchema`.
pub struct NoUiEvents;

impl ToUiEventsSchema for NoUiEvents {
    fn to_schema(_builder: &mut SchemaBuilder) -> Option<Vec<UiEventInfo>> {
        None
    }
}

/// A packed event, taken apart ([`unpack_event`]).
///
/// WHAT `service` AND `type` HOLD DEPENDS ON WHERE THE RECORD WAS TAKEN
/// FROM. There are two places, and the record has the same shape in both:
///
/// 1. AS THE SERVICE PACKED IT, which is also how the Rust node's block
///    buffer keeps it (`psinode_native::block_context::EmittedEvent`): the
///    node has written nothing in it yet, so `service` is 0 and `type` is
///    the event's bit alone, with no kind's bit (and with the notify mark,
///    where the service emitted it marked).
/// 2. AFTER THE NODE'S CHECK, where it delivers
///    (`psinode_native::ui_events::check_event`): the service that emitted
///    it and the kind's bit are written in it, and the mark is kept only
///    where the node's rule allows one. This is what a tester's
///    `takeEvents` hands a test: the C++ tester's, and
///    `tester::EmittedEvent::event` of this crate.
///
/// So a test that reads the node's block buffer puts each record through
/// `check_event` and holds the service and the type to what that returns;
/// an assertion on `service` or on the kind's bit of a buffered record
/// fails with every build of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpackedEvent {
    /// The accounts whose connections are sent it. `None`: anybody who
    /// can reach the node's API.
    pub readers: Option<Vec<AccountNumber>>,
    /// As the service packed it and in the node's block buffer: 0. After
    /// the node's check: the service that emitted it.
    pub service: AccountNumber,
    /// As the service packed it and in the node's block buffer: its one
    /// event bit, and the notify mark if it was emitted marked. After the
    /// node's check: the event bit, the kind's bit, and the mark where
    /// the node keeps it.
    pub r#type: u64,
    /// Its data
    pub data: Vec<u8>,
}

/// Takes a packed event apart: the record `emit_ui_event` and the history
/// emitters write. `None`: not that record.
///
/// It reads what is there and writes nothing: of a record as the service
/// packed it (so also of one from the Rust node's block buffer) the service
/// is 0 and the type has no kind's bit; of a record after the node's check
/// (`psinode_native::ui_events::check_event`; what a tester's `takeEvents`
/// hands a test) they are the emitting service and the event's bit with
/// the kind's bit. See [`UnpackedEvent`].
pub fn unpack_event(event: &[u8]) -> Option<UnpackedEvent> {
    let u16_at = |at: usize| -> Option<usize> {
        Some(u16::from_le_bytes(event.get(at..at + 2)?.try_into().ok()?) as usize)
    };
    let u64_at = |at: usize| -> Option<u64> {
        Some(u64::from_le_bytes(event.get(at..at + 8)?.try_into().ok()?))
    };
    if u16_at(0)? != 4 || u16_at(2)? != 4 {
        return None;
    }
    // (the body's offset is counted from where it is written)
    let body = u16_at(4)?.checked_add(2)?;
    let readers = match *event.get(6)? {
        0 => {
            if u16_at(7)? != 2 || u16_at(9)? != 2 {
                return None;
            }
            let accounts = event.get(11..body)?;
            if accounts.len() % 8 != 0 {
                return None;
            }
            Some(
                accounts
                    .chunks(8)
                    .map(|a| AccountNumber::new(u64::from_le_bytes(a.try_into().expect("8"))))
                    .collect(),
            )
        }
        1 => {
            if body != 7 + 32 || event.get(7..body)?.iter().any(|b| *b != 0) {
                return None;
            }
            None
        }
        _ => return None,
    };
    if u16_at(body)? != 18 || u16_at(body + 18)? != 18 {
        return None;
    }
    Some(UnpackedEvent {
        readers,
        service: AccountNumber::new(u64_at(body + 2)?),
        r#type: u64_at(body + 10)?,
        data: event.get(body + 20..)?.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_event_is_taken_apart() {
        let alice = AccountNumber::new(0x09178f0000000000);
        let bob = AccountNumber::new(0x5c5dc00000000000);
        for readers in [Some(vec![alice, bob]), Some(vec![]), None] {
            let packed = crate::pack_history_event(readers.as_deref(), 1 << 9, b"ABC");
            assert_eq!(
                unpack_event(&packed),
                Some(UnpackedEvent {
                    readers: readers.clone(),
                    service: AccountNumber::new(0),
                    r#type: 1 << 9,
                    data: b"ABC".to_vec(),
                })
            );
            // Cut short anywhere, it is not that record
            for cut in 0..packed.len() - 3 {
                assert_eq!(unpack_event(&packed[..cut]), None, "{cut}");
            }
        }
    }
}
