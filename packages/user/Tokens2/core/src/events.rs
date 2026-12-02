//! The events of the token service.
//!
//! Each event says who may read it. Every movement of funds is one history
//! event to the accounts of the two addresses it moved between: it is
//! streamed to their open pages and kept as their record. There is no
//! quiet path. An event carries the amount moved, never a balance.
//!
//! UI events only tell a live page that something already in a table
//! changed; they are streamed and never stored.

use crate::ledger::Addr;
use crate::wire::{Reader, Writer};
use crate::{Account, Amount, Hash, Nid, State, Tid};

pub use event_wire::{Audience, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    // History, public
    TokenCreated { token: Tid, precision: u8, max_issued: Amount, nft: Nid },
    TokenFlagsSet { token: Tid, flags: u8 },
    // History, to the accounts named
    Minted { token: Tid, to: Account, amount: Amount, memo: String },
    Burned { token: Tid, account: Account, amount: Amount, memo: String },
    /// The token's owner destroyed `amount` at `from`, an escrow with
    /// `from_settings` if it is one (0 for a balance), stored in a row of
    /// its own if `from_has_row`.
    Recalled { token: Tid, from: Addr, from_settings: u8, from_has_row: bool, amount: Amount, memo: String },
    /// `amount` moved from `from` to `to`. `to` is where it is now: for a
    /// transfer that waits, the escrow it waits in (the sender holds it
    /// for the receiver), not the receiver's balance. `to_settings` are
    /// the settings of the escrow at `to` (0 for a balance), so that a
    /// reader who did not know of it does now; `from_settings` those of
    /// the escrow at `from`, so that a reader who does not hold that
    /// escrow (its list is longer than what the reader has read of it)
    /// still knows what the movement did to its totals.
    ///
    /// `from_has_row` and `to_has_row` say where each escrow is stored:
    /// in a row of its own, or (false) in its beneficiary's record, as is
    /// a balance. An escrow that may be withdrawn from and has no tag is
    /// in the record while the record has room and in a row once it is
    /// full, which only the service knows; a reader that holds part of
    /// each list has to know which list a movement is in.
    Transferred {
        token: Tid,
        from: Addr,
        from_settings: u8,
        from_has_row: bool,
        to: Addr,
        amount: Amount,
        to_settings: u8,
        to_has_row: bool,
        memo: String,
        data: Vec<u8>,
    },
    // UI, public
    Supply { token: Tid, issued: Amount, burned: Amount },
    IconSet { token: Tid, hash: Hash },
    IconRemoved { token: Tid },
    /// What `trustee` offers for a type of escrow in a token; `None`: the
    /// offer is withdrawn.
    OfferSet { trustee: Account, token: Tid, kind: u8, settings: Option<u8> },
    // UI, to the account
    StateSet { account: Account, token: Tid, state: State },
    // UI, public
    /// The symbol on a token, as an account number; 0: it has none now.
    SymbolSet { token: Tid, symbol: Account },
    // UI, to the account
    /// What `token` is in `account`'s list of the tokens it controls
    /// from now on (`owned::held`): nothing, offered to it, or
    /// controlled by it. Sent whenever that changes, whoever's act
    /// changed it, so a reader that holds the list keeps it current and
    /// one that holds none of it loses nothing by that.
    OwnedSet { account: Account, token: Tid, held: u8 },
}

/// How many kinds of event there are. A service may have at most 56.
pub const EVENT_COUNT: u8 = 13;
/// Events with a number up to this are history; the rest are UI.
pub const LAST_HISTORY: u8 = 5;

fn put_addr(w: &mut Writer, a: &Addr) {
    w.u64(a.trustee).u64(a.beneficiary).u8(a.kind).u128(a.tag);
}

fn get_addr(r: &mut Reader) -> Option<Addr> {
    Some(Addr { trustee: r.u64()?, beneficiary: r.u64()?, kind: r.u8()?, tag: r.u128()? })
}

impl Event {
    /// Which of the service's events this is: the bit a subscription
    /// selects it by. These numbers are part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::TokenCreated { .. } => 0,
            Event::TokenFlagsSet { .. } => 1,
            Event::Minted { .. } => 2,
            Event::Burned { .. } => 3,
            Event::Recalled { .. } => 4,
            Event::Transferred { .. } => 5,
            Event::Supply { .. } => 6,
            Event::IconSet { .. } => 7,
            Event::IconRemoved { .. } => 8,
            Event::OfferSet { .. } => 9,
            Event::StateSet { .. } => 10,
            Event::SymbolSet { .. } => 11,
            Event::OwnedSet { .. } => 12,
        }
    }

    pub fn kind(&self) -> Kind {
        if self.index() <= LAST_HISTORY {
            Kind::History
        } else {
            Kind::Ui
        }
    }

    /// The event's arguments, as the `data` of the event's body.
    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::TokenCreated { token, precision, max_issued, nft } => {
                w.u32(*token).u8(*precision).u64(*max_issued).u32(*nft);
            }
            Event::TokenFlagsSet { token, flags } => {
                w.u32(*token).u8(*flags);
            }
            Event::Minted { token, to: account, amount, memo }
            | Event::Burned { token, account, amount, memo } => {
                w.u32(*token).u64(*account).u64(*amount).str(memo);
            }
            Event::Recalled { token, from, from_settings, from_has_row, amount, memo } => {
                w.u32(*token);
                put_addr(&mut w, from);
                w.u8(*from_settings).u8(*from_has_row as u8).u64(*amount).str(memo);
            }
            Event::Transferred {
                token,
                from,
                from_settings,
                from_has_row,
                to,
                amount,
                to_settings,
                to_has_row,
                memo,
                data,
            } => {
                w.u32(*token);
                put_addr(&mut w, from);
                // Which of the two has a row: bit 0 `from`, bit 1 `to`.
                w.u8(*from_settings).u8(*from_has_row as u8 | (*to_has_row as u8) << 1);
                put_addr(&mut w, to);
                w.u64(*amount).u8(*to_settings).str(memo).bytes(data);
            }
            Event::Supply { token, issued, burned } => {
                w.u32(*token).u64(*issued).u64(*burned);
            }
            Event::IconSet { token, hash } => {
                w.u32(*token).hash(hash);
            }
            Event::IconRemoved { token } => {
                w.u32(*token);
            }
            Event::OfferSet { trustee, token, kind, settings } => {
                w.u64(*trustee).u32(*token).u8(*kind);
                match settings {
                    Some(settings) => w.u8(1).u8(*settings),
                    None => w.u8(0),
                };
            }
            Event::StateSet { account, token, state } => {
                w.u64(*account).u32(*token).u8(*state as u8);
            }
            Event::SymbolSet { token, symbol } => {
                w.u32(*token).u64(*symbol);
            }
            Event::OwnedSet { account, token, held } => {
                w.u64(*account).u32(*token).u8(*held);
            }
        }
        w.0
    }

    /// The event with this index and these arguments; `None` if the bytes
    /// are not exactly one such event.
    pub fn from_data(index: u8, data: &[u8]) -> Option<Event> {
        let mut r = Reader(data);
        let event = match index {
            0 => Event::TokenCreated {
                token: r.u32()?,
                precision: r.u8()?,
                max_issued: r.u64()?,
                nft: r.u32()?,
            },
            1 => Event::TokenFlagsSet { token: r.u32()?, flags: r.u8()? },
            2 => Event::Minted { token: r.u32()?, to: r.u64()?, amount: r.u64()?, memo: r.str()? },
            3 => Event::Burned {
                token: r.u32()?,
                account: r.u64()?,
                amount: r.u64()?,
                memo: r.str()?,
            },
            4 => Event::Recalled {
                token: r.u32()?,
                from: get_addr(&mut r)?,
                from_settings: r.u8()?,
                from_has_row: match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
                amount: r.u64()?,
                memo: r.str()?,
            },
            5 => {
                let token = r.u32()?;
                let from = get_addr(&mut r)?;
                let from_settings = r.u8()?;
                let rows = r.u8()?;
                if rows > 3 {
                    return None;
                }
                Event::Transferred {
                    token,
                    from,
                    from_settings,
                    from_has_row: rows & 1 != 0,
                    to: get_addr(&mut r)?,
                    amount: r.u64()?,
                    to_settings: r.u8()?,
                    to_has_row: rows & 2 != 0,
                    memo: r.str()?,
                    data: r.bytes()?,
                }
            }
            6 => Event::Supply { token: r.u32()?, issued: r.u64()?, burned: r.u64()? },
            7 => Event::IconSet { token: r.u32()?, hash: r.hash()? },
            8 => Event::IconRemoved { token: r.u32()? },
            9 => Event::OfferSet {
                trustee: r.u64()?,
                token: r.u32()?,
                kind: r.u8()?,
                settings: match r.u8()? {
                    0 => None,
                    1 => Some(r.u8()?),
                    _ => return None,
                },
            },
            10 => Event::StateSet {
                account: r.u64()?,
                token: r.u32()?,
                state: State::from_u8(r.u8()?)?,
            },
            11 => Event::SymbolSet { token: r.u32()?, symbol: r.u64()? },
            12 => Event::OwnedSet {
                account: r.u64()?,
                token: r.u32()?,
                held: match r.u8()? {
                    held @ 0..=crate::owned::held::CONTROLLED => held,
                    _ => return None,
                },
            },
            _ => return None,
        };
        r.end()?;
        Some(event)
    }

    /// The accounts the event is about. Every reader of a private event
    /// is one of these, or (for a recall) the token's owner.
    pub fn parties(&self) -> Vec<Account> {
        let mut accounts = match self {
            Event::Minted { to: a, .. }
            | Event::Burned { account: a, .. }
            | Event::StateSet { account: a, .. }
            | Event::OwnedSet { account: a, .. } => vec![*a],
            Event::Recalled { from, .. } => from.parties(),
            Event::Transferred { from, to, .. } => {
                let mut both = from.parties();
                both.extend(to.parties());
                both
            }
            _ => vec![],
        };
        accounts.sort_unstable();
        accounts.dedup();
        accounts
    }
}

pub use event_wire::{unpack, MAX_EVENT_DATA, TYPE_MASK};

/// The packed record the node's `emitEvent` takes for this event.
pub fn pack(audience: &Audience, event: &Event) -> Vec<u8> {
    event_wire::pack(audience, event.index(), &event.data())
}

/// What a subscriber is sent: a packed body. Gives the emitting service
/// and the event, or `None` if this is not one of this service's events.
pub fn unpack_body(body: &[u8]) -> Option<(Account, Event)> {
    let (service, index, data) = event_wire::unpack_body(body)?;
    Some((service, Event::from_data(index, data)?))
}
