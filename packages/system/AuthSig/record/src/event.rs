//! AUTH-SIG'S EVENT, READ IN ONE PLACE (gofractally/psibase#2712).
//!
//! auth-sig emits one UI event, `Changed { account }`, bit 0 of its
//! events: what is stored of `account` changed, its record or the sets of
//! new keys that wait for its partner while it is frozen. An action that
//! changed it emits it once, and one that is refused does not. It is sent
//! to the account and, by the table at `changed` in the service, to its
//! recovery partner; to nobody else.
//!
//! [`changed_account`] is the ONE reader of what a subscriber is sent for
//! it: whoever follows the service's events hands every body to it and
//! reads no byte of one itself.
//!
//! THE EVENT NAMES THE ACCOUNT AND CARRIES NOTHING OF THE RECORD, on
//! purpose, and in this it differs from auth-multi's events, which carry
//! what changed whole. An event's data is at most 2048 bytes, and a record
//! with its 8 sets of new keys (three keys each), a pending change and the
//! replaced owner keys does not fit. So whoever holds something of the
//! account reads it again, by the request this crate makes, at the event's
//! block. Do not "complete" the event with members of the record, here or
//! in the service: what fits today stops fitting with the next key type.
//!
//! NOTHING IS SAID AS TIME PASSES. A pause that runs out, the change that
//! takes effect with it and a replaced owner key that expires are no
//! action, so no event says them: an answer carries the times.
//!
//! HELD TO THE SERVICE'S OWN BYTES: `../test/vectors/ui-changed.json`,
//! which the service's own test writes from the running service
//! (`tests/event.rs`).
//!
//! NO CHAIN CRATE, as everywhere in this crate: the body and the event's
//! data are declared here as the node and the service declare them, and
//! read by psio, so a member that either gains later is skipped as psio
//! skips it.

use psio::{PsszPack, PsszUnpack};

/// What a subscriber is sent for an event: the service that emitted it,
/// written by the node whatever the service wrote; the event's type; the
/// event's data, which the node does not look at.
///
/// A COPY of the node's declaration, member for member: `UiEventBody` in
/// libraries/psibase/common/include/psibase/UiEvent.hpp and its twin in
/// rust/node/psinode-native/src/ui_events.rs. A change there is made here.
#[derive(PsszPack, PsszUnpack)]
struct Body {
    service: u64,
    r#type: u64,
    #[psio(max = 2048)]
    data: Vec<u8>,
}

/// The data of `Changed`, as the service declares it: one member.
#[derive(PsszPack, PsszUnpack)]
struct Changed {
    account: u64,
}

/// The bit the node writes into a type for the kind of a UI event.
const UI_KIND: u64 = 1 << 56;
/// The bits of a type that say which of the service's events it is: one
/// of the low 56. What is above the kinds in the top byte (a mark that the
/// event is worth telling its readers of) is neither.
const EVENT_BITS: u64 = (1 << 56) - 1;
/// `Changed` among the service's events: bit 0.
const CHANGED: u64 = 1;

/// THE ONE READER OF THE EVENT. `body` is what a subscriber is sent for an
/// event, `service` the number of auth-sig's account. The number of the
/// account whose stored record or sets of new keys changed.
///
/// None: `body` is not that event. It is another service's (any service
/// may emit the same bit with the same data), another event of this
/// service, no UI event, or no body.
pub fn changed_account(body: &[u8], service: u64) -> Option<u64> {
    let body: Body = psio::from_pssz(body).ok()?;
    if body.service != service || body.r#type & UI_KIND == 0 || body.r#type & EVENT_BITS != CHANGED
    {
        return None;
    }
    let changed: Changed = psio::from_pssz(&body.data).ok()?;
    Some(changed.account)
}
