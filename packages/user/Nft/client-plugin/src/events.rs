//! The nft service's events, read from the bytes a subscriber is sent:
//! THE ONE PLACE in this plugin that knows how the service lays them out
//! (`packages/user/Nft/service/src/events.rs`, `Event::data`: a
//! hand-written layout, in the order of the fields below, each event's
//! index the bit a subscription selects it by). When the service declares
//! its events as records, this file is what changes; [`Event`] and the
//! fold that takes it (`picture`) stay.
//!
//! The plugin has its own reader and does not link the service's crate: a
//! test (`tests/events.rs`) holds this reader to the service's own bytes.

use event_wire::bytes::Reader;

/// One change the service told the account of. An account is its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new NFT. Its issuer is its first owner.
    Minted { nft: u32, issuer: u64 },
    /// The NFT no longer exists.
    Burned { nft: u32, owner: u64 },
    /// `creditor`, who owns it, offered it to `debitor`.
    Offered {
        nft: u32,
        creditor: u64,
        debitor: u64,
    },
    /// `debitor` accepted it and now owns it.
    Accepted {
        nft: u32,
        creditor: u64,
        debitor: u64,
    },
    /// `creditor` took the offer back.
    TakenBack {
        nft: u32,
        creditor: u64,
        debitor: u64,
    },
    /// The account's stored choice about accepting offers at once; none:
    /// the service's default applies.
    AutoAcceptSet { account: u64, setting: Option<bool> },
}

/// The event in `body` (one event as a subscriber is sent it), if it is an
/// event of `service` (the plugin's own, by its number) that this reader
/// knows. Anything else is none: another service's event, an event added
/// later, bytes that are not an event.
pub fn decode(body: &[u8], service: u64) -> Option<Event> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    let mut r = Reader(data);
    let event = match index {
        0 => Event::Minted {
            nft: r.u32()?,
            issuer: r.u64()?,
        },
        1 => Event::Burned {
            nft: r.u32()?,
            owner: r.u64()?,
        },
        2..=4 => {
            // (The memo is the two accounts' to read in the history; the
            // picture has no place for it.)
            let (nft, creditor, debitor, _memo) = (r.u32()?, r.u64()?, r.u64()?, r.str()?);
            match index {
                2 => Event::Offered {
                    nft,
                    creditor,
                    debitor,
                },
                3 => Event::Accepted {
                    nft,
                    creditor,
                    debitor,
                },
                _ => Event::TakenBack {
                    nft,
                    creditor,
                    debitor,
                },
            }
        }
        5 => Event::AutoAcceptSet {
            account: r.u64()?,
            setting: match r.u8()? {
                0 => Some(false),
                1 => Some(true),
                2 => None,
                _ => return None,
            },
        },
        _ => return None,
    };
    r.end()?;
    Some(event)
}
