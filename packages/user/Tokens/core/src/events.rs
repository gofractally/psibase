//! The events of the token service.
//!
//! Each event says who may read it. Every movement of funds is one
//! `Transferred`, to the accounts of the two addresses it moved between:
//! it is streamed to their open pages and kept as their record, and it is
//! the only place the transfer's memo and data are. There is no quiet
//! path and no other event of a movement: a mint, a burn, an acceptance,
//! a refusal and the issuer taking funds are all transfers. An event
//! carries the amount moved, never a balance.
//!
//! UI events only tell a live page that something already in a table
//! changed; they are streamed and never stored.

use crate::ledger::Addr;
use crate::name::TokenName;
use crate::wire::{Reader, Writer};
use crate::{Account, Amount, Hash, State, Tid};

pub use event_wire::{Audience, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    // History, public
    /// `flags`: the settings the token was created with.
    TokenCreated {
        token: Tid,
        precision: u8,
        max_issued: Amount,
        issuer: Account,
        flags: u8,
    },
    TokenFlagsSet {
        token: Tid,
        flags: u8,
    },
    // History, to the accounts of the two addresses
    /// THE ONE EVENT OF A MOVEMENT (gofractally/psibase#2404, decisions 1,
    /// 2 and 9). `amount` moved from `from` to `to`, with the memo and
    /// data of that transfer, which are kept nowhere else. A mint is one
    /// whose `from` is the unissued address, a burn one whose `to` is the
    /// retired address.
    ///
    /// `to` is where the funds are now: for a transfer that waits, the
    /// temporary escrow `{sender, receiver, PENDING, tag}`, not the
    /// receiver's balance. That address is what links the two events of
    /// one waiting transfer: it is `to` of the event that sent it and
    /// `from` of the event that ends it.
    ///
    /// `from_terms` and `to_terms` are the terms of the rows at the two
    /// addresses where they are escrows, so that a reader who did not
    /// hold the row knows what it is; 0 for an own balance (whose arrival
    /// bits are its account's alone) and for unissued and retired.
    Transferred {
        token: Tid,
        from: Addr,
        from_terms: u8,
        to: Addr,
        to_terms: u8,
        amount: Amount,
        /// The transfer's `flag` bits, as it was sent.
        flags: u8,
        memo: String,
        data: Vec<u8>,
        /// The account whose act it was: a party of `from`, or the
        /// token's issuer acting by its right (which is how a holder
        /// tells that the issuer took from it).
        by: Account,
    },
    // UI, public
    Supply {
        token: Tid,
        issued: Amount,
        retired: Amount,
    },
    IconSet {
        token: Tid,
        hash: Hash,
    },
    IconRemoved {
        token: Tid,
    },
    /// What `trustee` offers for a kind of escrow in a token; `None`: the
    /// offer is withdrawn.
    OfferSet {
        trustee: Account,
        token: Tid,
        kind: u8,
        terms: Option<u8>,
    },
    // UI, to the account
    StateSet {
        account: Account,
        token: Tid,
        state: State,
    },
    // UI, public
    /// The symbol on a token, as an account number; 0: it has none now.
    SymbolSet {
        token: Tid,
        symbol: Account,
    },
    // UI, to the account and the token's issuer
    /// What the token's issuer has recorded for `account`, in advance of
    /// its accepting the token: 0 nothing, 1 approved, 2 rejected.
    HolderSet {
        token: Tid,
        account: Account,
        issuer: Account,
        holder: u8,
    },
    // UI, to the accounts of the address
    /// The orders of the row at `addr` are these from now on, changed
    /// (a transfer never changes them): the issuer froze or unfroze it,
    /// or a party set or cleared its standing order.
    /// `terms` are the row's terms (0 for an own balance): the row may
    /// have been opened by this very act, so a reader may not have it.
    OrdersSet {
        token: Tid,
        addr: Addr,
        terms: u8,
        orders: u8,
    },
    // History, to the account, and to the token's issuer if it sees all
    /// `account` accepted `token`: it agreed to its issuer's terms, and
    /// holds a balance of it from now on. `issuer`: the token's issuer
    /// where the event is also for it (a token whose issuer sees all, or
    /// the issuer's own acceptance by creating the token); else 0.
    Accepted {
        token: Tid,
        account: Account,
        issuer: Account,
    },
    // History, public
    /// ISSUER OVERRIDES: the groups of actions (`proxy` bits) the token
    /// routes to its issuer's service from now on, and those it may
    /// still come to route.
    ProxiesSet {
        token: Tid,
        proxies: u8,
        may_proxy: u8,
    },
    /// The token's issuance is cancelled, for good: nothing of it moves
    /// again, and from `deadline` (seconds) anyone may sweep its rows.
    Cancelled {
        token: Tid,
        deadline: u32,
    },
    // UI, to the accounts of the address
    /// The row at `addr` of a cancelled token was removed, with whatever
    /// it held.
    Swept {
        token: Tid,
        addr: Addr,
    },
    // UI, public
    /// The record of a cancelled token was removed: there is no such
    /// token any more.
    TokenRemoved {
        token: Tid,
    },
    // UI, public
    /// The token's issuer named it: its name from now on, for good.
    NameSet {
        token: Tid,
        name: TokenName,
    },
    // History, public
    /// THE TOKEN'S TOTALS AT THE CLOSE OF A DAY on which it moved
    /// (`crate::stats`): emitted once, at the first counted movement of
    /// a later day. Cumulative: a day's own figures are the difference
    /// from the event before.
    DayClosed {
        token: Tid,
        day: u16,
        transfers: u64,
        volume: u128,
        moves: u64,
        moved: u128,
        holders: u32,
        /// What had been issued and what had been retired by then.
        issued: Amount,
        retired: Amount,
    },
}

/// How many kinds of event there are. A service may have at most 56.
pub const EVENT_COUNT: u8 = 18;
/// The numbers of the events that are history; the rest are UI.
pub const HISTORY: [u8; 7] = [0, 1, 2, 11, 12, 13, 17];

fn put_addr(w: &mut Writer, a: &Addr) {
    w.u64(a.trustee).u64(a.beneficiary).u8(a.kind).u128(a.tag);
}

fn get_addr(r: &mut Reader) -> Option<Addr> {
    Some(Addr {
        trustee: r.u64()?,
        beneficiary: r.u64()?,
        kind: r.u8()?,
        tag: r.u128()?,
    })
}

impl Event {
    /// Which of the service's events this is: the bit a subscription
    /// selects it by. These numbers are part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::TokenCreated { .. } => 0,
            Event::TokenFlagsSet { .. } => 1,
            Event::Transferred { .. } => 2,
            Event::Supply { .. } => 3,
            Event::IconSet { .. } => 4,
            Event::IconRemoved { .. } => 5,
            Event::OfferSet { .. } => 6,
            Event::StateSet { .. } => 7,
            Event::SymbolSet { .. } => 8,
            Event::HolderSet { .. } => 9,
            Event::OrdersSet { .. } => 10,
            Event::Accepted { .. } => 11,
            Event::ProxiesSet { .. } => 12,
            Event::Cancelled { .. } => 13,
            Event::Swept { .. } => 14,
            Event::TokenRemoved { .. } => 15,
            Event::NameSet { .. } => 16,
            Event::DayClosed { .. } => 17,
        }
    }

    pub fn kind(&self) -> Kind {
        if HISTORY.contains(&self.index()) {
            Kind::History
        } else {
            Kind::Ui
        }
    }

    /// The event's arguments, as the `data` of the event's body.
    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::TokenCreated {
                token,
                precision,
                max_issued,
                issuer,
                flags,
            } => {
                w.u32(*token)
                    .u8(*precision)
                    .u64(*max_issued)
                    .u64(*issuer)
                    .u8(*flags);
            }
            Event::TokenFlagsSet { token, flags } => {
                w.u32(*token).u8(*flags);
            }
            Event::Transferred {
                token,
                from,
                from_terms,
                to,
                to_terms,
                amount,
                flags,
                memo,
                data,
                by,
            } => {
                w.u32(*token);
                put_addr(&mut w, from);
                w.u8(*from_terms);
                put_addr(&mut w, to);
                w.u8(*to_terms)
                    .u64(*amount)
                    .u8(*flags)
                    .str(memo)
                    .bytes(data)
                    .u64(*by);
            }
            Event::Supply {
                token,
                issued,
                retired,
            } => {
                w.u32(*token).u64(*issued).u64(*retired);
            }
            Event::IconSet { token, hash } => {
                w.u32(*token).hash(hash);
            }
            Event::IconRemoved { token } => {
                w.u32(*token);
            }
            Event::OfferSet {
                trustee,
                token,
                kind,
                terms,
            } => {
                w.u64(*trustee).u32(*token).u8(*kind);
                match terms {
                    Some(terms) => w.u8(1).u8(*terms),
                    None => w.u8(0),
                };
            }
            Event::StateSet {
                account,
                token,
                state,
            } => {
                w.u64(*account).u32(*token).u8(*state as u8);
            }
            Event::SymbolSet { token, symbol } => {
                w.u32(*token).u64(*symbol);
            }
            Event::HolderSet {
                token,
                account,
                issuer,
                holder,
            } => {
                w.u32(*token).u64(*account).u64(*issuer).u8(*holder);
            }
            Event::OrdersSet {
                token,
                addr,
                terms,
                orders,
            } => {
                w.u32(*token);
                put_addr(&mut w, addr);
                w.u8(*terms).u8(*orders);
            }
            Event::Accepted {
                token,
                account,
                issuer,
            } => {
                w.u32(*token).u64(*account).u64(*issuer);
            }
            Event::ProxiesSet {
                token,
                proxies,
                may_proxy,
            } => {
                w.u32(*token).u8(*proxies).u8(*may_proxy);
            }
            Event::Cancelled { token, deadline } => {
                w.u32(*token).u32(*deadline);
            }
            Event::Swept { token, addr } => {
                w.u32(*token);
                put_addr(&mut w, addr);
            }
            Event::TokenRemoved { token } => {
                w.u32(*token);
            }
            Event::NameSet { token, name } => {
                let (group, name) = name.numbers();
                w.u32(*token).u128(group).u64(name);
            }
            Event::DayClosed {
                token,
                day,
                transfers,
                volume,
                moves,
                moved,
                holders,
                issued,
                retired,
            } => {
                w.u32(*token)
                    .u16(*day)
                    .u64(*transfers)
                    .u128(*volume)
                    .u64(*moves)
                    .u128(*moved)
                    .u32(*holders);
                w.u64(*issued).u64(*retired);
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
                issuer: r.u64()?,
                flags: r.u8()?,
            },
            1 => Event::TokenFlagsSet {
                token: r.u32()?,
                flags: r.u8()?,
            },
            2 => Event::Transferred {
                token: r.u32()?,
                from: get_addr(&mut r)?,
                from_terms: r.u8()?,
                to: get_addr(&mut r)?,
                to_terms: r.u8()?,
                amount: r.u64()?,
                flags: r.u8()?,
                memo: r.str()?,
                data: r.bytes()?,
                by: r.u64()?,
            },
            3 => Event::Supply {
                token: r.u32()?,
                issued: r.u64()?,
                retired: r.u64()?,
            },
            4 => Event::IconSet {
                token: r.u32()?,
                hash: r.hash()?,
            },
            5 => Event::IconRemoved { token: r.u32()? },
            6 => Event::OfferSet {
                trustee: r.u64()?,
                token: r.u32()?,
                kind: r.u8()?,
                terms: match r.u8()? {
                    0 => None,
                    1 => Some(r.u8()?),
                    _ => return None,
                },
            },
            7 => Event::StateSet {
                account: r.u64()?,
                token: r.u32()?,
                state: State::from_u8(r.u8()?)?,
            },
            8 => Event::SymbolSet {
                token: r.u32()?,
                symbol: r.u64()?,
            },
            9 => Event::HolderSet {
                token: r.u32()?,
                account: r.u64()?,
                issuer: r.u64()?,
                holder: crate::Holder::to_u8(crate::Holder::from_u8(r.u8()?)?),
            },
            10 => Event::OrdersSet {
                token: r.u32()?,
                addr: get_addr(&mut r)?,
                terms: r.u8()?,
                orders: r.u8()?,
            },
            11 => Event::Accepted {
                token: r.u32()?,
                account: r.u64()?,
                issuer: r.u64()?,
            },
            12 => Event::ProxiesSet {
                token: r.u32()?,
                proxies: r.u8()?,
                may_proxy: r.u8()?,
            },
            13 => Event::Cancelled {
                token: r.u32()?,
                deadline: r.u32()?,
            },
            14 => Event::Swept {
                token: r.u32()?,
                addr: get_addr(&mut r)?,
            },
            15 => Event::TokenRemoved { token: r.u32()? },
            16 => Event::NameSet {
                token: r.u32()?,
                name: TokenName::from_numbers(r.u128()?, r.u64()?)?,
            },
            17 => Event::DayClosed {
                token: r.u32()?,
                day: r.u16()?,
                transfers: r.u64()?,
                volume: r.u128()?,
                moves: r.u64()?,
                moved: r.u128()?,
                holders: r.u32()?,
                issued: r.u64()?,
                retired: r.u64()?,
            },
            _ => return None,
        };
        r.end()?;
        Some(event)
    }

    /// The accounts the event is about: the readers of a private event
    /// are exactly these.
    pub fn parties(&self) -> Vec<Account> {
        let mut accounts = match self {
            Event::StateSet { account: a, .. } => vec![*a],
            // (`issuer` 0: the record of a token that has no record any
            // more, swept; there is no issuer to tell.)
            Event::HolderSet {
                account, issuer: 0, ..
            } => vec![*account],
            Event::HolderSet {
                account, issuer, ..
            } => vec![*account, *issuer],
            Event::OrdersSet { addr, .. } | Event::Swept { addr, .. } => addr.parties(),
            Event::Accepted {
                account, issuer, ..
            } => {
                if *issuer == 0 {
                    vec![*account]
                } else {
                    vec![*account, *issuer]
                }
            }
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
