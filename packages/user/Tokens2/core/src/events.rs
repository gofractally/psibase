//! The events of the token service.
//!
//! Each event says who may read it. An event carries only what every one
//! of its readers may see, so an action that changes things with different
//! readers emits one event per group of readers: a burn tells the account
//! how much left its balance, and tells everybody the token's new totals.
//! Events shared by two parties carry the amount moved, never a balance.
//!
//! History events are the record of an account that a page shows and
//! pages through. UI events only tell a live page that something already
//! in a table changed; they are streamed and never stored.

use crate::wire::{Reader, Writer};
use crate::{Account, Amount, Hash, Nid, Tid};

pub use event_wire::{Audience, Kind};

/// Where a recall took the tokens from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The account's balance.
    Balance,
    /// What the account, as a custodian, holds for this account.
    Held(Account),
    /// What the account had credited to `debitor` and was still pending.
    Pending(Account),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    // History, public
    TokenCreated { token: Tid, precision: u8, max_issued: Amount, nft: Nid },
    TokenFlagsSet { token: Tid, flags: u8 },
    TokenPolicySet { token: Tid, policy: Account, hooks: u32 },
    // History, to the accounts named
    Minted { token: Tid, to: Account, amount: Amount, memo: String },
    Burned { token: Tid, account: Account, amount: Amount, memo: String },
    Recalled { token: Tid, from: Account, source: Source, amount: Amount, memo: String },
    Transferred { token: Tid, from: Account, to: Account, amount: Amount, memo: String },
    Credited { token: Tid, creditor: Account, debitor: Account, amount: Amount, memo: String },
    Debited { token: Tid, creditor: Account, debitor: Account, amount: Amount, memo: String },
    Uncredited { token: Tid, creditor: Account, debitor: Account, amount: Amount, memo: String },
    Rejected { token: Tid, creditor: Account, debitor: Account, amount: Amount, memo: String },
    Held { token: Tid, custodian: Account, account: Account, amount: Amount },
    Released { token: Tid, custodian: Account, account: Account, amount: Amount },
    // UI, public
    Supply { token: Tid, issued: Amount, burned: Amount },
    IconSet { token: Tid, hash: Hash },
    IconRemoved { token: Tid },
    SysTokenSet { token: Tid },
    // UI, to the account
    UserConfSet { account: Account, flags: u8 },
    BalConfSet { account: Account, token: Tid, flags: u8 },
    BalConfDeleted { account: Account, token: Tid },
    /// The account agreed to the token's terms: by accepting it for the
    /// first time, or by making it. Said once per account and token.
    Agreed { account: Account, token: Tid },
}

/// How many kinds of event there are. A service may have at most 56.
pub const EVENT_COUNT: u8 = 21;

impl Event {
    /// Which of the service's events this is: the bit a subscription
    /// selects it by. These numbers are part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::TokenCreated { .. } => 0,
            Event::TokenFlagsSet { .. } => 1,
            Event::TokenPolicySet { .. } => 2,
            Event::Minted { .. } => 3,
            Event::Burned { .. } => 4,
            Event::Recalled { .. } => 5,
            Event::Transferred { .. } => 6,
            Event::Credited { .. } => 7,
            Event::Debited { .. } => 8,
            Event::Uncredited { .. } => 9,
            Event::Rejected { .. } => 10,
            Event::Held { .. } => 11,
            Event::Released { .. } => 12,
            Event::Supply { .. } => 13,
            Event::IconSet { .. } => 14,
            Event::IconRemoved { .. } => 15,
            Event::SysTokenSet { .. } => 16,
            Event::UserConfSet { .. } => 17,
            Event::BalConfSet { .. } => 18,
            Event::BalConfDeleted { .. } => 19,
            Event::Agreed { .. } => 20,
        }
    }

    pub fn kind(&self) -> Kind {
        if self.index() <= 12 {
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
            Event::TokenPolicySet { token, policy, hooks } => {
                w.u32(*token).u64(*policy).u32(*hooks);
            }
            Event::Minted { token, to: account, amount, memo }
            | Event::Burned { token, account, amount, memo } => {
                w.u32(*token).u64(*account).u64(*amount).str(memo);
            }
            Event::Recalled { token, from, source, amount, memo } => {
                w.u32(*token).u64(*from);
                match source {
                    Source::Balance => {
                        w.u8(0);
                    }
                    Source::Held(account) => {
                        w.u8(1).u64(*account);
                    }
                    Source::Pending(debitor) => {
                        w.u8(2).u64(*debitor);
                    }
                }
                w.u64(*amount).str(memo);
            }
            Event::Transferred { token, from: a, to: b, amount, memo }
            | Event::Credited { token, creditor: a, debitor: b, amount, memo }
            | Event::Debited { token, creditor: a, debitor: b, amount, memo }
            | Event::Uncredited { token, creditor: a, debitor: b, amount, memo }
            | Event::Rejected { token, creditor: a, debitor: b, amount, memo } => {
                w.u32(*token).u64(*a).u64(*b).u64(*amount).str(memo);
            }
            Event::Held { token, custodian, account, amount }
            | Event::Released { token, custodian, account, amount } => {
                w.u32(*token).u64(*custodian).u64(*account).u64(*amount);
            }
            Event::Supply { token, issued, burned } => {
                w.u32(*token).u64(*issued).u64(*burned);
            }
            Event::IconSet { token, hash } => {
                w.u32(*token).hash(hash);
            }
            Event::IconRemoved { token } | Event::SysTokenSet { token } => {
                w.u32(*token);
            }
            Event::UserConfSet { account, flags } => {
                w.u64(*account).u8(*flags);
            }
            Event::BalConfSet { account, token, flags } => {
                w.u64(*account).u32(*token).u8(*flags);
            }
            Event::BalConfDeleted { account, token } | Event::Agreed { account, token } => {
                w.u64(*account).u32(*token);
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
            2 => Event::TokenPolicySet { token: r.u32()?, policy: r.u64()?, hooks: r.u32()? },
            3 => Event::Minted { token: r.u32()?, to: r.u64()?, amount: r.u64()?, memo: r.str()? },
            4 => Event::Burned {
                token: r.u32()?,
                account: r.u64()?,
                amount: r.u64()?,
                memo: r.str()?,
            },
            5 => {
                let token = r.u32()?;
                let from = r.u64()?;
                let source = match r.u8()? {
                    0 => Source::Balance,
                    1 => Source::Held(r.u64()?),
                    2 => Source::Pending(r.u64()?),
                    _ => return None,
                };
                Event::Recalled { token, from, source, amount: r.u64()?, memo: r.str()? }
            }
            6..=10 => {
                let (token, a, b, amount, memo) = (r.u32()?, r.u64()?, r.u64()?, r.u64()?, r.str()?);
                match index {
                    6 => Event::Transferred { token, from: a, to: b, amount, memo },
                    7 => Event::Credited { token, creditor: a, debitor: b, amount, memo },
                    8 => Event::Debited { token, creditor: a, debitor: b, amount, memo },
                    9 => Event::Uncredited { token, creditor: a, debitor: b, amount, memo },
                    _ => Event::Rejected { token, creditor: a, debitor: b, amount, memo },
                }
            }
            11 | 12 => {
                let (token, custodian, account, amount) = (r.u32()?, r.u64()?, r.u64()?, r.u64()?);
                if index == 11 {
                    Event::Held { token, custodian, account, amount }
                } else {
                    Event::Released { token, custodian, account, amount }
                }
            }
            13 => Event::Supply { token: r.u32()?, issued: r.u64()?, burned: r.u64()? },
            14 => Event::IconSet { token: r.u32()?, hash: r.hash()? },
            15 => Event::IconRemoved { token: r.u32()? },
            16 => Event::SysTokenSet { token: r.u32()? },
            17 => Event::UserConfSet { account: r.u64()?, flags: r.u8()? },
            18 => Event::BalConfSet { account: r.u64()?, token: r.u32()?, flags: r.u8()? },
            19 => Event::BalConfDeleted { account: r.u64()?, token: r.u32()? },
            20 => Event::Agreed { account: r.u64()?, token: r.u32()? },
            _ => return None,
        };
        r.end()?;
        Some(event)
    }

    /// The accounts the event is about. Every reader of a private event
    /// is one of these, or (for a recall) the token's owner.
    pub fn parties(&self) -> Vec<Account> {
        match self {
            Event::Minted { to: a, .. }
            | Event::Burned { account: a, .. }
            | Event::UserConfSet { account: a, .. }
            | Event::BalConfSet { account: a, .. }
            | Event::BalConfDeleted { account: a, .. }
            | Event::Agreed { account: a, .. } => vec![*a],
            Event::Recalled { from, source: Source::Pending(other), .. }
            | Event::Recalled { from, source: Source::Held(other), .. } => vec![*from, *other],
            Event::Recalled { from, .. } => vec![*from],
            Event::Transferred { from: a, to: b, .. }
            | Event::Held { custodian: a, account: b, .. }
            | Event::Released { custodian: a, account: b, .. }
            | Event::Credited { creditor: a, debitor: b, .. }
            | Event::Debited { creditor: a, debitor: b, .. }
            | Event::Uncredited { creditor: a, debitor: b, .. }
            | Event::Rejected { creditor: a, debitor: b, .. } => vec![*a, *b],
            _ => vec![],
        }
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
