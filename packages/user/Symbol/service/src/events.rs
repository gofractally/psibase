//! The events of the symbol service, each with its readers.
//!
//! Which symbols exist, and which are in use, is public, as with domain
//! names: these events are to everybody. Who owns a symbol is a matter of
//! who owns its NFT, which the nft service tells to the parties only.
//!
//! These go to the node's `emitEvent`. The stored `symEvent` is still
//! written beside them until the node indexes history events itself
//! (gofractally/psibase#2311).
//!
//! The price of a length is not reported: it moves with every purchase
//! and with time, so a page asks for it when someone is about to buy.

use event_wire::bytes::{Reader, Writer};
use event_wire::{Account, Audience, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new symbol. `nft` is the NFT whose owner owns the symbol; it
    /// was offered to `recipient`.
    Created { symbol: Account, nft: u32, recipient: Account },
    /// The symbol was attached to a token of the `tokens` service.
    Mapped { symbol: Account, token: u32 },
    /// The symbol was put on a token of the `tokens2` service.
    Assigned { symbol: Account, token: u32 },
    /// The symbol was taken off that token and can be used again.
    Unassigned { symbol: Account, token: u32 },
    /// Symbols of this many letters can now be bought. `nft` is the NFT
    /// whose owner controls how their price moves.
    LengthListed { length: u8, nft: u32 },
    /// Symbols of this many letters can no longer be bought.
    LengthDelisted { length: u8 },
}

impl Event {
    /// Which of the service's events this is: the bit a subscription
    /// selects it by. Part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::Created { .. } => 0,
            Event::Mapped { .. } => 1,
            Event::LengthListed { .. } => 2,
            Event::LengthDelisted { .. } => 3,
            Event::Assigned { .. } => 4,
            Event::Unassigned { .. } => 5,
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Event::Created { .. }
            | Event::Mapped { .. }
            | Event::Assigned { .. }
            | Event::Unassigned { .. } => Kind::History,
            Event::LengthListed { .. } | Event::LengthDelisted { .. } => Kind::Ui,
        }
    }

    pub fn audience(&self) -> Audience {
        Audience::Public
    }

    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::Created { symbol, nft, recipient } => {
                w.u64(*symbol).u32(*nft).u64(*recipient);
            }
            Event::Mapped { symbol, token }
            | Event::Assigned { symbol, token }
            | Event::Unassigned { symbol, token } => {
                w.u64(*symbol).u32(*token);
            }
            Event::LengthListed { length, nft } => {
                w.u8(*length).u32(*nft);
            }
            Event::LengthDelisted { length } => {
                w.u8(*length);
            }
        }
        w.0
    }

    pub fn from_data(index: u8, data: &[u8]) -> Option<Event> {
        let mut r = Reader(data);
        let event = match index {
            0 => Event::Created { symbol: r.u64()?, nft: r.u32()?, recipient: r.u64()? },
            1 => Event::Mapped { symbol: r.u64()?, token: r.u32()? },
            2 => Event::LengthListed { length: r.u8()?, nft: r.u32()? },
            3 => Event::LengthDelisted { length: r.u8()? },
            4 => Event::Assigned { symbol: r.u64()?, token: r.u32()? },
            5 => Event::Unassigned { symbol: r.u64()?, token: r.u32()? },
            _ => return None,
        };
        r.end()?;
        Some(event)
    }
}

/// What a subscriber is sent, if it is one of this service's events.
pub fn unpack_body(body: &[u8]) -> Option<(Account, Event)> {
    let (service, index, data) = event_wire::unpack_body(body)?;
    Some((service, Event::from_data(index, data)?))
}

/// Emits an event to its readers. Inside a transaction only.
pub fn emit(event: &Event) {
    let packed = event_wire::pack(&event.audience(), event.index(), &event.data());
    // Streamed as a UI event: the node keeps nothing of it. What is kept
    // is the service's history event, which the node's indexer stores
    // (gofractally/psibase#2311); a history event's data is its name and
    // packed arguments, and this is the stream's own compact form, so it
    // must not go out as one.
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = packed;
}
