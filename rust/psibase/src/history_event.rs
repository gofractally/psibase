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
pub fn pack_history_event(readers: Option<&[AccountNumber]>, type_bit: u64, data: &[u8]) -> Vec<u8> {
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
pub fn emit_history_event(index: usize, name: MethodNumber, audience: Option<&Audience>, args: &[u8]) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    // The bytes the node's encoder (C++ psio, psibase::UiEvent) writes for
    // the same events
    #[test]
    fn the_packed_event_is_what_the_node_writes() {
        let alice = AccountNumber::new(0x04dfae831b2ab800);
        let bob = AccountNumber::new(0x055e340b1ba42900);
        let ty = 0x0102030405060708u64;
        assert_eq!(
            hex(&pack_history_event(Some(&[alice, bob]), ty, b"ABC")),
            "040004001900000200020000b82a1b83aedf040029a41b0b345e051200000000000000000008070605040302011200414243"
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
}
