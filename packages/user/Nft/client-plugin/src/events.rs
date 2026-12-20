//! The nft service's UI events, read from the bytes a subscriber is sent.
//!
//! The service DECLARES its events (`nft_core::ui::NftUi`, one enum under
//! `#[psibase::ui_events]`: each variant the PSSZ record of its fields, its
//! number the bit a subscription selects it by), and this plugin reads
//! them by that declaration and by nothing of its own. What is here is the
//! one step before it: taking the emitting service, the event's number and
//! its data out of the body the node sends (`event_wire::unpack_body`).

use nft_core::ui::NftUi;
use psibase::{AccountNumber, UiEvents};

/// The event in `body` (one event as a subscriber is sent it), if it is an
/// event of `service` (the plugin's own) that the service's declaration
/// knows. Anything else is none: another service's event, an event a newer
/// service added, bytes that are not the record its number declares.
pub fn decode(body: &[u8], service: AccountNumber) -> Option<NftUi> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service.value {
        return None;
    }
    NftUi::decode(1u64 << index, data)
}
