//! This service's history events (gofractally/psibase#2311): what is kept
//! of every movement of funds and of every change to a token.
//!
//! A history event is emitted once. The node's indexer stores and indexes
//! it, and streams it to the audience that is its first argument. So the
//! record an account pages through later and the event that keeps its
//! open wallet current are the same bytes: the event's name (its method
//! number) followed by its packed arguments. This module is the two
//! directions between those arguments and the rules' own `Event`, used by
//! the service to emit, and by everything that reads a stream (the
//! plugin, the tests) to get the event back.
//!
//! The events that only keep views current (supply, icons, offers, an
//! account's state, a symbol) are not history: they go out in the compact
//! form of `tokens2_core::events`, as UI events, and are kept nowhere.

use crate::{tag_text, tag_value};
use psibase::{AccountNumber, MethodNumber};
use tokens2_core::events::{self, Audience, Event};
use tokens2_core::ledger::Addr;
use tokens2_core::Account;

/// The place of each of the two among this service's history events, in
/// the order `service` declares them: the bit of a streamed body's type.
pub const ACTIVITY_BIT: u8 = 0;
pub const TOKEN_LOG_BIT: u8 = 1;

pub fn activity_name() -> u64 {
    MethodNumber::from("activity").value
}
pub fn token_log_name() -> u64 {
    MethodNumber::from("tokenLog").value
}

/// The rest of a movement, beside its accounts, amount and memo: what
/// tells its two addresses from others between the same accounts, and
/// what it carried. One argument of `activity` (an event has at most
/// twelve), and so one column of the kept row.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
    async_graphql::SimpleObject,
)]
pub struct Ends {
    /// The types of the address the funds left and of the one they are at.
    pub from_kind: u8,
    pub to_kind: u8,
    /// Empty, or the 32 hex digits of the address's tag.
    pub from_tag: String,
    pub to_tag: String,
    /// The settings of the escrow the funds are in now; 0 for a balance.
    pub to_settings: u8,
    pub data: Vec<u8>,
}

/// The arguments of `activity`, in the order they are declared and
/// packed. One movement: minted (kind 2), burned (3), recalled (4) or
/// transferred (5), `tokens2_core::events::Event::index`.
///
/// `a` held the funds for `b` before, and `c` holds them for `d` now; an
/// address that does not apply (what was minted came from nowhere) is
/// empty accounts. The same account twice with type 0 is its own balance.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ActivityArgs {
    pub who: psibase::Audience,
    pub token_id: u32,
    pub kind: u8,
    pub a: AccountNumber,
    pub b: AccountNumber,
    pub c: AccountNumber,
    pub d: AccountNumber,
    pub amount: u64,
    pub memo: String,
    pub ends: Ends,
}

/// The arguments of `tokenLog`: a token created (kind 0: `value` is the
/// most that may be minted) or its flags set (kind 1: `value` is the
/// flags).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct TokenLogArgs {
    pub who: psibase::Audience,
    pub token_id: u32,
    pub kind: u8,
    pub value: u64,
    pub precision: u8,
    pub nft: u32,
}

/// One of this service's history events, with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Activity(ActivityArgs),
    TokenLog(TokenLogArgs),
}

/// Who an event is streamed to, as the emitter takes it.
pub fn readers(audience: &Audience) -> psibase::Audience {
    match audience {
        Audience::Public => psibase::Audience::public(),
        Audience::Accounts(list) => {
            let accounts: Vec<AccountNumber> = list.iter().map(|a| AccountNumber::new(*a)).collect();
            psibase::Audience::of(&accounts)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn moved(
    audience: psibase::Audience,
    kind: u8,
    token: u32,
    from: &Addr,
    to: &Addr,
    amount: u64,
    to_settings: u8,
    memo: &str,
    data: &[u8],
) -> Stored {
    let n = AccountNumber::new;
    Stored::Activity(ActivityArgs {
        who: audience,
        token_id: token,
        kind,
        a: n(from.trustee),
        b: n(from.beneficiary),
        c: n(to.trustee),
        d: n(to.beneficiary),
        amount,
        memo: memo.to_string(),
        ends: Ends {
            from_kind: from.kind,
            to_kind: to.kind,
            from_tag: tag_text(from.tag),
            to_tag: tag_text(to.tag),
            to_settings,
            data: data.to_vec(),
        },
    })
}

/// The history event that records `event`; `None` for an event that only
/// keeps views current.
pub fn stored(audience: &Audience, event: &Event) -> Option<Stored> {
    let audience = readers(audience);
    let kind = event.index();
    let nowhere = Addr::own(0);
    Some(match event {
        Event::TokenCreated { token, precision, max_issued, nft } => Stored::TokenLog(TokenLogArgs {
            who: audience,
            token_id: *token,
            kind,
            value: *max_issued,
            precision: *precision,
            nft: *nft,
        }),
        Event::TokenFlagsSet { token, flags } => Stored::TokenLog(TokenLogArgs {
            who: audience,
            token_id: *token,
            kind,
            value: *flags as u64,
            precision: 0,
            nft: 0,
        }),
        Event::Minted { token, to, amount, memo } => {
            moved(audience, kind, *token, &nowhere, &Addr::own(*to), *amount, 0, memo, &[])
        }
        Event::Burned { token, account, amount, memo } => {
            moved(audience, kind, *token, &Addr::own(*account), &nowhere, *amount, 0, memo, &[])
        }
        Event::Recalled { token, from, amount, memo } => {
            moved(audience, kind, *token, from, &nowhere, *amount, 0, memo, &[])
        }
        Event::Transferred { token, from, to, amount, to_settings, memo, data } => {
            moved(audience, kind, *token, from, to, *amount, *to_settings, memo, data)
        }
        _ => return None,
    })
}

fn activity_event(args: ActivityArgs) -> Option<Event> {
    let ends = args.ends;
    let from = Addr {
        trustee: args.a.value,
        beneficiary: args.b.value,
        kind: ends.from_kind,
        tag: tag_value(&ends.from_tag)?,
    };
    let to = Addr {
        trustee: args.c.value,
        beneficiary: args.d.value,
        kind: ends.to_kind,
        tag: tag_value(&ends.to_tag)?,
    };
    let (token, amount, memo) = (args.token_id, args.amount, args.memo);
    Some(match args.kind {
        2 => Event::Minted { token, to: to.trustee, amount, memo },
        3 => Event::Burned { token, account: from.trustee, amount, memo },
        4 => Event::Recalled { token, from, amount, memo },
        5 => Event::Transferred { token, from, to, amount, to_settings: ends.to_settings, memo, data: ends.data },
        _ => return None,
    })
}

fn token_log_event(args: TokenLogArgs) -> Option<Event> {
    Some(match args.kind {
        0 => Event::TokenCreated {
            token: args.token_id,
            precision: args.precision,
            max_issued: args.value,
            nft: args.nft,
        },
        1 => Event::TokenFlagsSet { token: args.token_id, flags: u8::try_from(args.value).ok()? },
        _ => return None,
    })
}

/// The event a history event records, from its name and its packed
/// arguments; `None` if it is not one of this service's, or does not
/// read as one.
pub fn event_of(name: u64, args: &[u8]) -> Option<Event> {
    if name == activity_name() {
        activity_event(psio::from_pssz::<ActivityArgs>(args).ok()?)
    } else if name == token_log_name() {
        token_log_event(psio::from_pssz::<TokenLogArgs>(args).ok()?)
    } else {
        None
    }
}

/// The name and packed arguments a history event's data is.
pub fn data_of(stored: &Stored) -> Vec<u8> {
    let (name, args) = match stored {
        Stored::Activity(args) => (activity_name(), psio::to_pssz(args)),
        Stored::TokenLog(args) => (token_log_name(), psio::to_pssz(args)),
    };
    let mut data = Vec::with_capacity(8 + args.len());
    data.extend_from_slice(&name.to_le_bytes());
    data.extend_from_slice(&args);
    data
}

/// The bit the node writes into a body's type for a history event (the
/// top byte says the kind, one bit a kind: 0 UI, 1 history).
const HISTORY_KIND_BIT: u64 = 1 << 57;

/// What a subscriber is sent: a packed body, of either form. Gives the
/// emitting service and the event, or `None` if this is not an event of
/// this service's.
///
/// A body whose type says history is a history event (name, then packed
/// arguments). Any other is in the compact form.
pub fn unpack_body(body: &[u8]) -> Option<(Account, Event)> {
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty & HISTORY_KIND_BIT == 0 {
        return events::unpack_body(body);
    }
    let (service, bit, data) = event_wire::unpack_body(body)?;
    let name = u64::from_le_bytes(data.get(..8)?.try_into().ok()?);
    let event = event_of(name, &data[8..])?;
    // The bit is the event's place among the service's history events.
    let expected = match event {
        Event::TokenCreated { .. } | Event::TokenFlagsSet { .. } => TOKEN_LOG_BIT,
        _ => ACTIVITY_BIT,
    };
    (bit == expected).then_some((service, event))
}

/// The body a subscriber is sent for `event` of `service`, as the node
/// writes it: a history event in its own form, any other in the compact
/// one. For tests, which have no node to ask.
pub fn body_of(service: Account, audience: &Audience, event: &Event) -> Vec<u8> {
    let (kind_bit, bit, data) = match stored(audience, event) {
        Some(record) => {
            let bit = match record {
                Stored::Activity(_) => ACTIVITY_BIT,
                Stored::TokenLog(_) => TOKEN_LOG_BIT,
            };
            (HISTORY_KIND_BIT, bit, data_of(&record))
        }
        None => (1 << 56, event.index(), event.data()),
    };
    let mut body = Vec::with_capacity(20 + data.len());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&service.to_le_bytes());
    body.extend_from_slice(&(kind_bit | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&data);
    body
}
