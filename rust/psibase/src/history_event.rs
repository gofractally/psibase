//! Emitting a history event (gofractally/psibase#2311).
//!
//! A service's history events are handed to the node with the `emitEvent`
//! host function: one copy into the block's buffer. A thread of the node's
//! own stores and indexes them, beside the chain's thread; none of that is
//! done by the service or in its transaction's time.

use crate::{AccountNumber, MethodNumber};

/// Who a history event is streamed to, said by the event itself: an event
/// whose FIRST argument is an `Audience` is sent to the connections of
/// those accounts (or of anybody the node serves, with `everyone`) as it
/// happens. Any other history event is streamed to nobody: it is stored and
/// indexed, and seen only through its service's own queries, which decide
/// who may. The audience is an argument like the rest and is stored with
/// the event.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
    async_graphql::SimpleObject,
)]
pub struct Audience {
    pub readers: Vec<AccountNumber>,
    pub everyone: bool,
}

impl Audience {
    pub fn of(readers: &[AccountNumber]) -> Self {
        Audience {
            readers: readers.to_vec(),
            everyone: false,
        }
    }
    pub fn public() -> Self {
        Audience {
            readers: Vec::new(),
            everyone: true,
        }
    }
}

/// What every argument of an event of a service with GraphQL queries has
/// to be: a GraphQL output type, because the event is returned by the
/// service's event queries as an object with one field per argument. A
/// record of your own used as an argument derives
/// `async_graphql::SimpleObject` (or implements `OutputType` some other
/// way); the built-in types already do.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is an argument of an event, and an event's arguments are fields of a GraphQL object",
    label = "this argument type is not a GraphQL output type",
    note = "derive `async_graphql::SimpleObject` on `{Self}` (with `#[graphql(complex)]` or a scalar if it is not a plain record), or declare the service with `gql = false` if its events are not queried through GraphQL"
)]
pub trait EventArgument {}
impl<T: async_graphql::OutputType> EventArgument for T {}

/// Compiles only if `T` can be an argument of an event (see
/// [`EventArgument`]). Called by what the service macro generates, so that
/// the error names the argument and says what to do.
pub const fn assert_event_argument<T: EventArgument>() {}

/// The history kind (psibase/UiEvent.hpp: EventKind::history)
const KIND_HISTORY: u32 = 1;
/// The most data an event carries (psibase/UiEvent.hpp: maxUiEventData)
const MAX_EVENT_DATA: usize = 2048;
/// The most accounts it names (maxUiEventAudience)
const MAX_AUDIENCE: usize = 64;

/// The packed record `emitEvent` takes (psibase/UiEvent.hpp: UiEvent), for
/// a history event of `type_bit` with this data, read by these accounts or,
/// with none given, by anybody the node serves.
///
/// Written out by hand: the record's members are bounded, which makes its
/// offsets two bytes wide, and it is fixed by the node. Each record starts
/// with the size of its fixed part; an offset is counted from the start of
/// that part.
///
/// ```text
/// event:    [u16 4][u16 4][u16 4 + size of audience] audience body
/// audience: [u8 0][u16 2][u16 2] accounts...      (these accounts)
///           [u8 1] 32 zero bytes                  (anybody)
/// body:     [u16 18][u64 service][u64 type][u16 18] data
/// ```
///
/// (psibase's own tests check this against what the node's encoder writes:
/// an event that is not exactly this is delivered and stored nowhere.)
pub fn pack_history_event(
    readers: Option<&[AccountNumber]>,
    type_bit: u64,
    data: &[u8],
) -> Vec<u8> {
    let audience_size = match readers {
        Some(accounts) => 1 + 2 + 2 + 8 * accounts.len(),
        None => 1 + 32,
    };
    let mut out = Vec::with_capacity(6 + audience_size + 20 + data.len());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&((4 + audience_size) as u16).to_le_bytes());
    match readers {
        Some(accounts) => {
            out.push(0);
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            for account in accounts {
                out.extend_from_slice(&account.value.to_le_bytes());
            }
        }
        None => {
            out.push(1);
            out.extend_from_slice(&[0u8; 32]);
        }
    }
    out.extend_from_slice(&18u16.to_le_bytes());
    // The node writes the service and the kind bits
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&type_bit.to_le_bytes());
    out.extend_from_slice(&18u16.to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Emits the history event `name` of the calling service, which is its
/// `index`th history event, with its packed argument list. Used by the
/// emitters the service macro generates.
pub fn emit_history_event(
    index: usize,
    name: MethodNumber,
    audience: Option<&Audience>,
    args: &[u8],
) {
    // The event's data: its name, then its arguments
    let mut data = Vec::with_capacity(8 + args.len());
    data.extend_from_slice(&name.value.to_le_bytes());
    data.extend_from_slice(args);
    if data.len() > MAX_EVENT_DATA {
        crate::abort_message("event too large: an event carries at most 2040 bytes of arguments");
    }
    let none: [AccountNumber; 0] = [];
    let readers = match audience {
        Some(a) if a.everyone => None,
        Some(a) => Some(&a.readers[..a.readers.len().min(MAX_AUDIENCE)]),
        None => Some(&none[..]),
    };
    let packed = pack_history_event(readers, 1u64 << (index % 56), &data);
    unsafe { crate::native_raw::emitEvent(KIND_HISTORY, packed.as_ptr(), packed.len() as u32) }
}

/// `EventKind::ui`.
const KIND_UI: u32 = 0;
/// The most bytes of data a UI event carries (C++ `maxUiEventData`).
pub const MAX_UI_EVENT_DATA: usize = 2048;

/// What `emit_ui_event` refuses, as the words of its abort. `None`: the
/// event is one the node takes.
fn ui_event_refusal(type_bit: u64, readers: usize, data: usize) -> Option<&'static str> {
    if type_bit.count_ones() != 1 || type_bit >> 56 != 0 {
        Some("a UI event's type is one bit of the low 56: which of the service's events it is")
    } else if readers > MAX_AUDIENCE {
        Some("a UI event names at most 64 accounts: emit it once for each 64 of its readers")
    } else if data > MAX_UI_EVENT_DATA {
        Some("event too large: a UI event carries at most 2048 bytes")
    } else {
        None
    }
}

/// What `emit_ui_event_notify` refuses, as the words of its abort: what
/// `emit_ui_event` refuses, then a how-soon step there is not. THE C++
/// SDK'S `emitUiEventNotify` REFUSES THE SAME IN THE SAME ORDER
/// (`libraries/psibase/common/src/api.cpp`).
fn ui_event_notify_refusal(
    type_bit: u64,
    readers: usize,
    data: usize,
    soon: u8,
) -> Option<&'static str> {
    if let Some(why) = ui_event_refusal(type_bit, readers, data) {
        Some(why)
    } else if soon > 15 {
        Some("a UI event's how-soon step is 0 to 15")
    } else {
        None
    }
}

/// Emits a UI event of the calling service (C++ `emitUiEvent`): `type_bit`
/// is the one bit (of the low 56) that says which of its events this is,
/// `data` its packed arguments, `audience` the accounts whose connections
/// are sent it (at most 64; none: nobody). The node keeps nothing of it:
/// it is streamed to the sockets subscribed when its block is the head.
///
/// What it costs the transaction: one host call and one copy of the bytes
/// into the block's buffer, whoever is subscribed. Pack an event once,
/// into its final bytes, and emit it: gathering events in the service to
/// emit them together only adds a copy.
pub fn emit_ui_event(type_bit: u64, audience: &[AccountNumber], data: &[u8]) {
    if let Some(why) = ui_event_refusal(type_bit, audience.len(), data.len()) {
        crate::abort_message(why);
    }
    let packed = pack_history_event(Some(audience), type_bit, data);
    unsafe { crate::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
}

/// Emits a UI event of the calling service with the notify mark (C++
/// `emitUiEventNotify`): as [`emit_ui_event`], and the node may also tell
/// the accounts of `audience` of it when no page of theirs is open, within
/// the time of the step `soon` (0 to 15, `UI_EVENT_SOON_SECONDS`).
///
/// Only the accounts named here can be told, and each of them only if
/// they turned the service's notifications on for a device of theirs: the
/// mark makes the event eligible and decides nothing else. There is no
/// marked form of a public event: the node drops the mark from one.
pub fn emit_ui_event_notify(type_bit: u64, audience: &[AccountNumber], data: &[u8], soon: u8) {
    if let Some(why) = ui_event_notify_refusal(type_bit, audience.len(), data.len(), soon) {
        crate::abort_message(why);
    }
    let packed = pack_history_event(Some(audience), type_bit | crate::ui_event_mark(soon), data);
    unsafe { crate::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
}

/// Emits a UI event that anybody who can reach the node's API is sent
/// (C++ `emitPublicUiEvent`).
pub fn emit_public_ui_event(type_bit: u64, data: &[u8]) {
    if let Some(why) = ui_event_refusal(type_bit, 0, data.len()) {
        crate::abort_message(why);
    }
    let packed = pack_history_event(None, type_bit, data);
    unsafe { crate::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    #[test]
    fn a_ui_event_the_node_would_not_take_is_refused_before_it_is_emitted() {
        assert_eq!(ui_event_refusal(1, 64, 2048), None);
        assert_eq!(ui_event_refusal(1 << 55, 0, 0), None);
        // No bit, two bits, a kind bit
        for ty in [0, 3, 1 << 56] {
            assert!(ui_event_refusal(ty, 0, 0)
                .unwrap()
                .contains("one bit of the low 56"));
        }
        assert!(ui_event_refusal(1, 65, 0)
            .unwrap()
            .contains("at most 64 accounts"));
        assert!(ui_event_refusal(1, 0, 2049)
            .unwrap()
            .contains("at most 2048 bytes"));
    }

    // The bytes the node's encoder (C++ psio, psibase::UiEvent) writes for
    // the same events
    #[test]
    fn the_packed_event_is_what_the_node_writes() {
        let alice = AccountNumber::new(0x09178f0000000000);
        let bob = AccountNumber::new(0x5c5dc00000000000);
        let ty = 0x0102030405060708u64;
        assert_eq!(
            hex(&pack_history_event(Some(&[alice, bob]), ty, b"ABC")),
            "040004001900000200020000000000008f17090000000000c05d5c1200000000000000000008070605040302011200414243"
        );
        assert_eq!(
            hex(&pack_history_event(Some(&[]), ty, b"ABC")),
            "04000400090000020002001200000000000000000008070605040302011200414243"
        );
        assert_eq!(
            hex(&pack_history_event(None, ty, b"ABC")),
            "0400040025000100000000000000000000000000000000000000000000000000000000000000001200000000000000000008070605040302011200414243"
        );
    }

    // What a marked emit refuses, in order: the type, the readers, the
    // data, the step. (The C++ SDK's `emitUiEventNotify` is held to the
    // same on a chain: test_emitted_events.cpp.)
    #[test]
    fn a_marked_emit_refuses_what_an_emit_does_and_then_a_step_there_is_not() {
        assert_eq!(ui_event_notify_refusal(1, 64, 2048, 15), None);
        assert_eq!(ui_event_notify_refusal(1 << 55, 0, 0, 0), None);
        // A type with a bit of the top byte: a kind's, the notify bit, a
        // how-soon bit (step 8 with soon 4 would be emitted as step 12)
        for ty in [0, 3, 1 << 56, 1 << 57, 1 << 58, 1 << 59, 1 << 60, 1 << 63] {
            assert!(ui_event_notify_refusal(ty, 65, 2049, 16)
                .unwrap()
                .contains("one bit of the low 56"));
        }
        assert!(ui_event_notify_refusal(1, 65, 2049, 16)
            .unwrap()
            .contains("at most 64 accounts"));
        assert!(ui_event_notify_refusal(1, 64, 2049, 16)
            .unwrap()
            .contains("at most 2048 bytes"));
        for soon in [16, 17, 31, 32, 255] {
            assert!(ui_event_notify_refusal(1, 64, 2048, soon)
                .unwrap()
                .contains("0 to 15"));
        }
    }

    // A step there is not is refused by the mark itself, not wrapped to
    // "now" (as a constant, `ui_event_mark(16)` does not compile).
    #[test]
    #[should_panic(expected = "a UI event's how-soon step is 0 to 15")]
    fn the_mark_of_a_step_there_is_not_is_refused() {
        let _ = crate::ui_event_mark(std::hint::black_box(16));
    }

    // The notify mark (gofractally/psibase#2853): what a marked emit
    // packs. THE BYTES ARE THE ONES THE C++ TEST'S OWN ENCODER WRITES
    // (UiEventsTests.cpp, "the notify mark is kept only on a UI event
    // with named readers"); the two SDKs' emits are compared on a chain
    // (this crate's test_contract; test_emitted_events.cpp).
    #[test]
    fn a_marked_event_has_the_mark_in_the_top_byte_of_its_type() {
        assert_eq!(crate::ui_event_mark(0), 1 << 58);
        assert_eq!(crate::ui_event_mark(4), (1 << 58) | (4 << 60));
        assert_eq!(crate::ui_event_mark(15), (1 << 58) | (15 << 60));
        assert_eq!(crate::UI_EVENT_MARK_BITS, 0xf4 << 56);
        // The step of a type as a subscriber is sent it
        assert_eq!(crate::ui_event_soon(1 | crate::UI_EVENT_KIND_BIT), None);
        // (the how-soon bits without the notify bit are not a step)
        assert_eq!(crate::ui_event_soon(1 | (4 << 60)), None);
        for step in 0..16u8 {
            assert_eq!(
                crate::ui_event_soon(1 | crate::UI_EVENT_KIND_BIT | crate::ui_event_mark(step)),
                Some(step)
            );
        }
        // The steps, every one: THE SAME LIST IS IN THE C++ TEST
        // (UiEventsTests.cpp, "the notify mark is kept only on a UI event
        // with named readers"). A change here without the same change
        // there is a disagreement of the two.
        assert_eq!(
            crate::UI_EVENT_SOON_SECONDS,
            [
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
                0xffff_ffff
            ]
        );
        // They only grow, and the last has no time of its own.
        assert!(crate::UI_EVENT_SOON_SECONDS.windows(2).all(|w| w[0] < w[1]));

        let alice = AccountNumber::new(0x09178f0000000000);
        assert_eq!(
            hex(&pack_history_event(
                Some(&[alice]),
                (1 << 3) | crate::ui_event_mark(4),
                b"ABC"
            )),
            MARKED_TO_ALICE
        );
    }
    // [fixed part 4][audience at 4][body at 0x11][readers: which 0, one
    // offset, alice][body: fixed 0x12, service 0, type 0x4400000000000008
    // (event bit 3, notify, step 4), data at 0x12, "ABC"]
    const MARKED_TO_ALICE: &str =
        "040004001100000200020000000000008f17091200000000000000000008000000000000441200414243";
}
