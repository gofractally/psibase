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

use crate::AccountNumber;
use psio::pssz::schema_ir::{AnyType, SchemaBuilder};

/// The low 56 bits of an event's type: which of the service's events it
/// is. (The 8 above are the node's: the kind.)
pub const UI_EVENT_TYPE_BITS: u64 = (1 << 56) - 1;
/// The kind bit of a UI event in a subscription's mask (C++
/// `eventKindBit(EventKind::ui)`).
pub const UI_EVENT_KIND_BIT: u64 = 1 << 56;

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
        for readers in split_audience(audience) {
            crate::emit_ui_event(type_bit, readers, &data);
        }
    }

    /// Emits the event to anybody who can reach the node's API.
    fn emit_public(self) {
        let type_bit = 1u64 << self.ui_event_bit();
        crate::emit_public_ui_event(type_bit, &self.into_data());
    }
}

/// The most accounts one UI event names (C++ `maxUiEventAudience`).
pub const MAX_UI_EVENT_AUDIENCE: usize = 64;

/// The readers of each event that an `emit` to `audience` makes: 64 to an
/// event, in order (C++ `emitUi`, psibase/emitUi.hpp, which splits the
/// same way). An event that named more would be delivered to nobody.
pub fn split_audience(audience: &[AccountNumber]) -> std::slice::Chunks<'_, AccountNumber> {
    audience.chunks(MAX_UI_EVENT_AUDIENCE)
}

/// `accounts` in the order given, each once, without the null account:
/// the audience of an event that concerns several accounts, some of which
/// may be one account or nobody (C++ `psibase::eachOnce`).
pub fn each_once(accounts: &[AccountNumber]) -> Vec<AccountNumber> {
    let mut result: Vec<AccountNumber> = Vec::with_capacity(accounts.len());
    for account in accounts {
        if account.value != 0 && !result.contains(account) {
            result.push(*account);
        }
    }
    result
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

/// A packed event as the node holds it (the tester's
/// `EmittedEvent::event`), taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpackedEvent {
    /// The accounts whose connections are sent it. `None`: anybody who
    /// can reach the node's API.
    pub readers: Option<Vec<AccountNumber>>,
    /// The service that emitted it (the node writes it)
    pub service: AccountNumber,
    /// Its kind bits (the node writes them) and its one event bit
    pub r#type: u64,
    /// Its data
    pub data: Vec<u8>,
}

/// Takes a packed event apart: the record `emit_ui_event` and the history
/// emitters write. `None`: not that record.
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

    // The same cases as packages/psibase_tests/test/test_emitted_events.cpp,
    // "emitUi: an audience above 64 is one event for each 64 readers",
    // which reads what the C++ form emitted: 64 -> 64; 65 -> 64, 1;
    // 130 -> 64, 64, 2; in the order given.
    #[test]
    fn an_audience_above_64_is_one_event_for_each_64_readers() {
        let readers: Vec<AccountNumber> = (1..=130).map(AccountNumber::new).collect();
        let parts = |count: usize| -> Vec<Vec<AccountNumber>> {
            split_audience(&readers[..count])
                .map(|part| part.to_vec())
                .collect()
        };
        assert_eq!(parts(0), Vec::<Vec<AccountNumber>>::new());
        assert_eq!(parts(64), vec![readers[..64].to_vec()]);
        assert_eq!(
            parts(65),
            vec![readers[..64].to_vec(), readers[64..65].to_vec()]
        );
        assert_eq!(
            parts(130),
            vec![
                readers[..64].to_vec(),
                readers[64..128].to_vec(),
                readers[128..].to_vec()
            ]
        );
    }

    #[test]
    fn an_audience_names_each_account_once_and_never_the_null_account() {
        let a = AccountNumber::new(0x04dfae831b2ab800);
        let b = AccountNumber::new(0x055e340b1ba42900);
        let none = AccountNumber::new(0);
        assert_eq!(each_once(&[a, b, a, none, b]), vec![a, b]);
        assert_eq!(each_once(&[none]), vec![]);
        assert_eq!(each_once(&[b, a]), vec![b, a]);
    }

    #[test]
    fn a_packed_event_is_taken_apart() {
        let alice = AccountNumber::new(0x04dfae831b2ab800);
        let bob = AccountNumber::new(0x055e340b1ba42900);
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
