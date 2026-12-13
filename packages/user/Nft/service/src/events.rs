//! The events of the nft service, each with its readers.
//!
//! Reading an NFT is by capability: whoever knows an NFT's number may ask
//! for its details. Its events are not public. A change is told to the
//! accounts it is to or from, and nobody else, so nobody can watch
//! everything move.
//!
//! These go to the node's `emitEvent` and are streamed to the pages of the
//! accounts that may read them. The stored `ownerChange` event is still
//! written beside them, for history, until the node indexes history
//! events itself (gofractally/psibase#2311).

use event_wire::bytes::{Reader, Writer};
use event_wire::{Account, Audience, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new NFT. Its issuer is its first owner.
    Minted { nft: u32, issuer: Account },
    /// The NFT no longer exists.
    Burned { nft: u32, owner: Account },
    /// `creditor`, who owns it, offered it to `debitor`. It is still
    /// the creditor's until accepted.
    Offered {
        nft: u32,
        creditor: Account,
        debitor: Account,
        memo: String,
    },
    /// `debitor` accepted it and now owns it.
    Accepted {
        nft: u32,
        creditor: Account,
        debitor: Account,
        memo: String,
    },
    /// `creditor` took the offer back.
    TakenBack {
        nft: u32,
        creditor: Account,
        debitor: Account,
        memo: String,
    },
    /// The account's choice about accepting offers at once: on, off, or
    /// none, which leaves the default (on for an account with no code,
    /// off for a service).
    AutoAcceptSet {
        account: Account,
        setting: Option<bool>,
    },
}

impl Event {
    /// Which of the service's events this is: the bit a subscription
    /// selects it by. Part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::Minted { .. } => 0,
            Event::Burned { .. } => 1,
            Event::Offered { .. } => 2,
            Event::Accepted { .. } => 3,
            Event::TakenBack { .. } => 4,
            Event::AutoAcceptSet { .. } => 5,
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Event::AutoAcceptSet { .. } => Kind::Ui,
            _ => Kind::History,
        }
    }

    /// Who is told: the accounts the change is to or from.
    pub fn audience(&self) -> Audience {
        match self {
            Event::Minted { issuer: a, .. }
            | Event::Burned { owner: a, .. }
            | Event::AutoAcceptSet { account: a, .. } => Audience::of(&[*a]),
            Event::Offered {
                creditor, debitor, ..
            }
            | Event::Accepted {
                creditor, debitor, ..
            }
            | Event::TakenBack {
                creditor, debitor, ..
            } => Audience::of(&[*creditor, *debitor]),
        }
    }

    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::Minted { nft, issuer: a } | Event::Burned { nft, owner: a } => {
                w.u32(*nft).u64(*a);
            }
            Event::Offered {
                nft,
                creditor,
                debitor,
                memo,
            }
            | Event::Accepted {
                nft,
                creditor,
                debitor,
                memo,
            }
            | Event::TakenBack {
                nft,
                creditor,
                debitor,
                memo,
            } => {
                w.u32(*nft).u64(*creditor).u64(*debitor).str(memo);
            }
            Event::AutoAcceptSet { account, setting } => {
                w.u64(*account).u8(match setting {
                    Some(false) => 0,
                    Some(true) => 1,
                    None => 2,
                });
            }
        }
        w.0
    }

    pub fn from_data(index: u8, data: &[u8]) -> Option<Event> {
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
                let (nft, creditor, debitor, memo) = (r.u32()?, r.u64()?, r.u64()?, r.str()?);
                match index {
                    2 => Event::Offered {
                        nft,
                        creditor,
                        debitor,
                        memo,
                    },
                    3 => Event::Accepted {
                        nft,
                        creditor,
                        debitor,
                        memo,
                    },
                    _ => Event::TakenBack {
                        nft,
                        creditor,
                        debitor,
                        memo,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_read_their_own_bytes() {
        let all = [
            Event::Minted { nft: 7, issuer: 11 },
            Event::Burned { nft: 7, owner: 11 },
            Event::Offered {
                nft: 7,
                creditor: 11,
                debitor: 12,
                memo: "for you".into(),
            },
            Event::Accepted {
                nft: 7,
                creditor: 11,
                debitor: 12,
                memo: String::new(),
            },
            Event::TakenBack {
                nft: 7,
                creditor: 11,
                debitor: 12,
                memo: "no".into(),
            },
            Event::AutoAcceptSet {
                account: 11,
                setting: None,
            },
            Event::AutoAcceptSet {
                account: 11,
                setting: Some(true),
            },
        ];
        for event in all {
            let data = event.data();
            assert_eq!(Event::from_data(event.index(), &data), Some(event.clone()));
            for cut in 0..data.len() {
                assert_eq!(Event::from_data(event.index(), &data[..cut]), None);
            }
            // Nobody but the accounts it is to or from.
            match event.audience() {
                Audience::Accounts(readers) => assert!(!readers.is_empty() && readers.len() <= 2),
                Audience::Public => panic!("{event:?} is public"),
            }
        }
    }
}

/// One account's picture of the nft service: what it owns, what is on
/// offer to or from it, and its own setting. Started by a query and kept
/// current by applying the events the account is sent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    pub me: Account,
    /// The NFTs the account owns, including ones it has on offer.
    pub owned: std::collections::BTreeSet<u32>,
    /// Offers the account is either side of: NFT to (creditor, debitor).
    pub offers: std::collections::BTreeMap<u32, (Account, Account)>,
    /// The account's stored choice about accepting at once; none means
    /// the default applies.
    pub auto_accept: Option<bool>,
}

impl View {
    pub fn apply(&mut self, event: &Event) {
        let me = self.me;
        match event {
            Event::Minted { nft, issuer } => {
                if *issuer == me {
                    self.owned.insert(*nft);
                }
            }
            Event::Burned { nft, owner } => {
                if *owner == me {
                    self.owned.remove(nft);
                }
            }
            Event::Offered {
                nft,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me || *debitor == me {
                    self.offers.insert(*nft, (*creditor, *debitor));
                }
            }
            Event::Accepted {
                nft,
                creditor,
                debitor,
                ..
            } => {
                self.offers.remove(nft);
                if *creditor == me {
                    self.owned.remove(nft);
                }
                if *debitor == me {
                    self.owned.insert(*nft);
                }
            }
            Event::TakenBack { nft, .. } => {
                self.offers.remove(nft);
            }
            Event::AutoAcceptSet { account, setting } => {
                if *account == me {
                    self.auto_accept = *setting;
                }
            }
        }
    }
}
