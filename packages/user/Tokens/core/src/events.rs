//! The events of the token service.
//!
//! Each event says who may read it. Every movement of funds is one
//! `Transferred`, to the accounts of the two addresses it moved between:
//! it is streamed to their open pages with the transfer's NUMBER
//! (`crate::log::Seq`), so that each side applies it in order and exactly
//! once. There is no quiet path and no other event of a movement: a mint,
//! a burn, an acceptance, a refusal and the issuer taking funds are all
//! transfers. An event carries the amount moved, never a balance.
//!
//! EVERY EVENT IS A UI EVENT: it tells a live page that something already
//! in a table changed; it is streamed and never stored. What is kept of a
//! movement and of a change to a token is its entry in the history log
//! (`crate::log`), a row of the service read by queries.

use crate::ledger::Addr;
use crate::log::Seq;
use crate::name::TokenName;
use crate::wire::{Reader, Writer};
use crate::{Account, Amount, Handle, State, Tid};

pub use event_wire::{Audience, Kind};

/// An event of the token service, as the rules make it: one variant
/// for each, in the order of their numbers. Each says who may read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    // History, public
    /// A TOKEN WAS CREATED (`create`, `createWith`, `createNamed`). It is
    /// followed by `Accepted` for its issuer. A page that lists tokens
    /// adds this one.
    /// `flags`: the settings the token was created with.
    TokenCreated {
        /// The new token's number.
        token: Tid,
        /// Its decimal places, 0 to 8.
        precision: u8,
        /// The most that may ever be issued, in the smallest unit.
        max_issued: Amount,
        /// The account that created it: its issuer, for good.
        issuer: Account,
        /// The `token_flag` bits it starts with.
        flags: u8,
    },
    /// THE TOKEN'S SETTINGS CHANGED (`setTokenConf`): the issuer gave a
    /// right up. A page that shows what the issuer may do replaces the
    /// settings it holds.
    TokenFlagsSet {
        /// The number of the token whose settings changed.
        token: Tid,
        /// The whole settings byte from now on (`token_flag` bits), not
        /// the bit that changed.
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
    /// temporary escrow `{sender, receiver, WAITING, tag}`, not the
    /// receiver's balance. That address is what links the two events of
    /// one waiting transfer: it is `to` of the event that sent it and
    /// `from` of the event that ends it.
    ///
    /// `from_terms` and `to_terms` are the terms of the rows at the two
    /// addresses where they are escrows, so that a reader who did not
    /// hold the row knows what it is; 0 for an own balance (whose arrival
    /// bits are its account's alone) and for unissued and retired.
    Transferred {
        /// The token that moved.
        token: Tid,
        /// THE TRANSFER'S NUMBER: the key of its entry in the history
        /// log, larger than that of every transfer before it. Where the
        /// transfer waits it is also the tag of `to`.
        seq: Seq,
        /// The address the funds left. Kind 2 (unissued): a mint.
        from: Addr,
        /// The terms of the row at `from` where it is an escrow; 0 for an
        /// own balance, for unissued, and in an issuer's own account of a
        /// movement (`flags` 128).
        from_terms: u8,
        /// The address the funds are at now. Kind 1: the transfer waits,
        /// and this is its temporary escrow. Kind 3 (retired): a burn.
        to: Addr,
        /// The terms of the row at `to` where it is an escrow (for a row
        /// this transfer opened: the terms it opened with); 0 for an own
        /// balance and for retired.
        to_terms: u8,
        /// How much moved, in the token's smallest unit. Never a balance.
        amount: Amount,
        /// The transfer's `flag` bits, as it was sent: 1 prove, 2 wait.
        /// 128 (`flag::BY_ISSUER`) alone: not a movement this service
        /// made but the issuer's own account of one (`issuerEvent`); a
        /// view shows it in history and changes no amount for it.
        flags: u8,
        /// The sender's text for people, at most 80 bytes; may be empty.
        memo: String,
        /// The sender's bytes for programs: empty, or at most 256 bytes
        /// of pjson.
        data: Vec<u8>,
        /// The account whose act it was: a party of `from`, or the
        /// token's issuer acting by its right (which is how a holder
        /// tells that the issuer took from it).
        by: Account,
    },
    // UI, public
    /// THE TOKEN'S SUPPLY TOTALS ARE THESE NOW: after a mint, a burn, or a
    /// sweep that removed rows holding funds. It follows the
    /// `Transferred` (or the `Swept` events) of the same action. In
    /// circulation: `issued - retired`.
    Supply {
        /// The number of the token whose supply totals these are.
        token: Tid,
        /// Everything ever minted (less what sweeping removed), in the
        /// smallest unit: the new total, not the change.
        issued: Amount,
        /// Everything ever burned: the new total.
        retired: Amount,
    },
    /// THE TOKEN'S ICON IS THIS FILE NOW (`setIcon`): its first icon, or
    /// another in place of the one it had. Emitted only where the handle
    /// changed. A page asks for the image through its own host, by the
    /// handle (`/proxy/ipfs/ipfs/<the handle as text>`).
    IconSet {
        /// The number of the token that got the icon.
        token: Tid,
        /// The handle of the image file in the content store: 36 bytes
        /// (`crate::Handle`).
        handle: Handle,
    },
    /// THE TOKEN HAS NO ICON NOW (`removeIcon`). (Sweeping a cancelled
    /// token's record removes its icon too, and says `TokenRemoved`.)
    IconRemoved {
        /// The number of the token that has no icon now.
        token: Tid,
    },
    /// What `trustee` offers for a kind of escrow in a token; `None`: the
    /// offer is withdrawn.
    OfferSet {
        /// The account that offers to keep funds for others.
        trustee: Account,
        /// The number of the token the offer is in.
        token: Tid,
        /// The address type the offer is for: 0, or 16 to 255.
        kind: u8,
        /// The `terms` bits an escrow of that kind opens with from now
        /// on. Escrows already open keep theirs.
        terms: Option<u8>,
    },
    // UI, to the account
    /// WHAT HAPPENS TO OTHERS' DEPOSITS INTO THE ACCOUNT'S OWN BALANCE
    /// from now on (`setState`). Emitted only where it changed.
    StateSet {
        /// The account whose balance it is; the event's only reader.
        account: Account,
        /// The number of the token the setting is for (an account has one
        /// setting per token).
        token: Tid,
        /// Ask (they wait), accept (they land) or reject (refused).
        state: State,
    },
    // UI, to the account and the token's issuer
    /// What the token's issuer has recorded for `account`, in advance of
    /// its accepting the token: 0 nothing, 1 approved, 2 rejected.
    HolderSet {
        /// The number of the token whose issuer made the record.
        token: Tid,
        /// The account the record is about.
        account: Account,
        /// The token's issuer, which is told too; 0 where the token's
        /// record is gone (a sweep), and then only `account` is told.
        issuer: Account,
        /// The record from now on: 0 nothing, 1 approved, 2 rejected.
        holder: u8,
    },
    // UI, to the accounts of the address
    /// The orders of the row at `addr` are these from now on, changed
    /// (a transfer never changes them): the issuer froze or unfroze it,
    /// or a party set or cleared its standing order.
    /// `terms` are the row's terms (0 for an own balance): the row may
    /// have been opened by this very act, so a reader may not have it.
    OrdersSet {
        /// The number of the token the address is in.
        token: Tid,
        /// The address whose row changed (or was opened, empty, by its
        /// trustee's `setOrder`).
        addr: Addr,
        /// The row's `terms` bits; 0 for an own balance.
        terms: u8,
        /// The row's whole `orders` byte from now on: 1 the trustee's
        /// standing order, 2 the beneficiary's, 4 frozen.
        orders: u8,
    },
    // To the account, and to the token's issuer if it sees all. (Not
    // history: the acceptance is in the account's balance row.)
    /// `account` accepted `token`: it agreed to its issuer's terms, and
    /// holds a balance of it from now on. `issuer`: the token's issuer
    /// where the event is also for it (a token whose issuer sees all, or
    /// the issuer's own acceptance by creating the token); else 0.
    Accepted {
        /// The number of the token that was accepted.
        token: Tid,
        /// The account that accepted: its own balance row exists from
        /// now on, empty, with deposits by others set to wait.
        account: Account,
        /// The token's issuer where the event is for it too; else 0.
        issuer: Account,
    },
    // History, public
    /// ISSUER OVERRIDES: the groups of actions (`proxy` bits) the token
    /// routes to its issuer's service from now on, and those it may
    /// still come to route.
    ProxiesSet {
        /// The number of the token whose routing changed.
        token: Tid,
        /// The whole `proxy` byte asked now: 1 transfer and burn, 2
        /// accept, 4 set-up, 8 read.
        proxies: u8,
        /// The groups that may still come to be asked; 0: never again.
        may_proxy: u8,
    },
    /// The token's issuance is cancelled, for good: nothing of it moves
    /// again, and from `deadline` (seconds) anyone may sweep its rows.
    Cancelled {
        /// The number of the token whose issuance is cancelled.
        token: Tid,
        /// Seconds since 1970: until then only the issuer sweeps. It is
        /// the token record's `cancelled` from now on.
        deadline: u32,
    },
    // UI, to the accounts of the address
    /// The row at `addr` of a cancelled token was removed, with whatever
    /// it held.
    Swept {
        /// The number of the cancelled token the row was of.
        token: Tid,
        /// The address whose row is gone. A view removes the row and
        /// what it held from its sums.
        addr: Addr,
    },
    // UI, public
    /// The record of a cancelled token was removed: there is no such
    /// token any more.
    TokenRemoved {
        /// The number that is no token any more (and never will be
        /// again). A view drops the token and everything of it.
        token: Tid,
    },
    // UI, public
    /// The token's issuer named it: its name from now on, for good.
    NameSet {
        /// The number of the token that was named.
        token: Tid,
        /// The name; with the issuer (known from the token) the token
        /// is called `issuer.name` (`crate::name::label`).
        name: TokenName,
    },
    // History, public
    /// THE TOKEN'S TOTALS AT THE CLOSE OF A DAY on which it moved
    /// (`crate::stats`): emitted once, at the first counted movement of
    /// a later day. Cumulative: a day's own figures are the difference
    /// from the event before.
    DayClosed {
        /// The number of the token whose totals these are.
        token: Tid,
        /// The day that closed, in days since 1 January 1970.
        day: u16,
        /// Movements that changed the funds' beneficiary, to that close.
        transfers: u64,
        /// The sum of their amounts, in the smallest unit.
        volume: u128,
        /// Movements that kept the beneficiary and changed the trustee.
        moves: u64,
        /// The sum of their amounts.
        moved: u128,
        /// Accounts whose own balance was not zero at that close.
        holders: u32,
        /// What had been issued and what had been retired by then.
        issued: Amount,
        /// Everything ever burned, at that close: the total, not the
        /// day's own.
        retired: Amount,
    },
    // UI, public: the display data (gofractally/psibase#2987)
    /// THE TOKEN'S ISSUER SAID WHAT IT IS, or took its words away
    /// (`describe`). The event names the token and says none of the
    /// words: whoever shows the token reads them (the query service's
    /// `tokensDisplay`). Emitted only where a text changed.
    Described {
        /// The number of the token whose words changed.
        token: Tid,
    },
    /// AN ACCOUNT'S MARK IS THIS FILE NOW (`setMark`): the back of the
    /// coins of the tokens it issues. Emitted only where the handle
    /// changed.
    MarkSet {
        /// The account whose mark it is.
        issuer: Account,
        /// The handle of the image file in the content store: 36 bytes
        /// (`crate::Handle`).
        handle: Handle,
    },
    /// The account has no mark now (`removeMark`).
    MarkRemoved {
        /// The account that has no mark now.
        issuer: Account,
    },
    /// A TRUSTEE NAMED ONE OF ITS KINDS OF ACCOUNT (`nameKind`), or took
    /// the name away. Emitted only where the name changed.
    KindNamed {
        /// The account that keeps accounts of this kind.
        trustee: Account,
        /// The kind, 16 to 255.
        kind: u8,
        /// What the trustee calls it, at most 24 bytes; empty: it has no
        /// name now.
        name: String,
    },
    /// THE TWO TOKENS A TOKEN STANDS FOR (`setHalves`: a pool's share),
    /// or that it stands for none now. Emitted only where they changed.
    HalvesSet {
        /// The number of the token that stands for the two.
        token: Tid,
        /// The first half's token number; 0 with `b` 0: none now.
        a: Tid,
        /// The second half's token number.
        b: Tid,
    },
}

/// How many kinds of event there are: their numbers are 0 to one less,
/// with none left out. A service may have at most 56.
pub const EVENT_COUNT: u8 = 22;

fn put_addr(w: &mut Writer, a: &Addr) {
    w.u64(a.trustee).u64(a.beneficiary).u8(a.kind).u64(a.tag);
}

fn get_addr(r: &mut Reader) -> Option<Addr> {
    Some(Addr {
        trustee: r.u64()?,
        beneficiary: r.u64()?,
        kind: r.u8()?,
        tag: r.u64()?,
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
            Event::HolderSet { .. } => 8,
            Event::OrdersSet { .. } => 9,
            Event::Accepted { .. } => 10,
            Event::ProxiesSet { .. } => 11,
            Event::Cancelled { .. } => 12,
            Event::Swept { .. } => 13,
            Event::TokenRemoved { .. } => 14,
            Event::NameSet { .. } => 15,
            Event::DayClosed { .. } => 16,
            Event::Described { .. } => 17,
            Event::MarkSet { .. } => 18,
            Event::MarkRemoved { .. } => 19,
            Event::KindNamed { .. } => 20,
            Event::HalvesSet { .. } => 21,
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
                seq,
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
                w.u32(*token).u64(*seq);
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
            Event::IconSet { token, handle } => {
                w.u32(*token);
                crate::wire::put_handle(&mut w, handle);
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
                w.u32(*token).u64(name.number());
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
            Event::Described { token } => {
                w.u32(*token);
            }
            Event::MarkSet { issuer, handle } => {
                w.u64(*issuer);
                crate::wire::put_handle(&mut w, handle);
            }
            Event::MarkRemoved { issuer } => {
                w.u64(*issuer);
            }
            Event::KindNamed {
                trustee,
                kind,
                name,
            } => {
                w.u64(*trustee).u8(*kind).str(name);
            }
            Event::HalvesSet { token, a, b } => {
                w.u32(*token).u32(*a).u32(*b);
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
                seq: r.u64()?,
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
                handle: crate::wire::handle(&mut r)?,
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
            8 => Event::HolderSet {
                token: r.u32()?,
                account: r.u64()?,
                issuer: r.u64()?,
                holder: crate::Holder::to_u8(crate::Holder::from_u8(r.u8()?)?),
            },
            9 => Event::OrdersSet {
                token: r.u32()?,
                addr: get_addr(&mut r)?,
                terms: r.u8()?,
                orders: r.u8()?,
            },
            10 => Event::Accepted {
                token: r.u32()?,
                account: r.u64()?,
                issuer: r.u64()?,
            },
            11 => Event::ProxiesSet {
                token: r.u32()?,
                proxies: r.u8()?,
                may_proxy: r.u8()?,
            },
            12 => Event::Cancelled {
                token: r.u32()?,
                deadline: r.u32()?,
            },
            13 => Event::Swept {
                token: r.u32()?,
                addr: get_addr(&mut r)?,
            },
            14 => Event::TokenRemoved { token: r.u32()? },
            15 => Event::NameSet {
                token: r.u32()?,
                name: TokenName::from_number(r.u64()?)?,
            },
            16 => Event::DayClosed {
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
            17 => Event::Described { token: r.u32()? },
            18 => Event::MarkSet {
                issuer: r.u64()?,
                handle: crate::wire::handle(&mut r)?,
            },
            19 => Event::MarkRemoved { issuer: r.u64()? },
            20 => Event::KindNamed {
                trustee: r.u64()?,
                kind: r.u8()?,
                name: r.str()?,
            },
            21 => Event::HalvesSet {
                token: r.u32()?,
                a: r.u32()?,
                b: r.u32()?,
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
