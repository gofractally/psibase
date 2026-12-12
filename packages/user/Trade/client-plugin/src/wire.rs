//! The service's events as a subscriber is sent them (the text's
//! Amendment 3, E1 to E4, with W3's fields):
//!
//! - E1: one numbering: 0 `traded`, 1 `activity` (the history events),
//!   2 `marketCreated`, 3 `poolChanged`, 4 `levelChanged`,
//!   5 `balanceChanged`, 6 `orderChanged`, 7 `poolShareChanged`;
//! - E2: the data is the PSSZ packing of the record below: W3's fields
//!   in W3's order; a level's and an order's `shares`, `acc`, `acc0` are
//!   u128 (E4);
//! - E3: the two history events have the platform's `Audience` as their
//!   first member.
//!
//! A service builder may copy these records: they are the standard's.

use psio::{PsszPack, PsszUnpack};

pub mod index {
    pub const TRADED: u8 = 0;
    pub const ACTIVITY: u8 = 1;
    pub const MARKET_CREATED: u8 = 2;
    pub const POOL_CHANGED: u8 = 3;
    pub const LEVEL_CHANGED: u8 = 4;
    pub const BALANCE_CHANGED: u8 = 5;
    pub const ORDER_CHANGED: u8 = 6;
    pub const POOL_SHARE_CHANGED: u8 = 7;
}

/// Who may read a stored event: the platform's record (`psibase::Audience`),
/// with an account as its number.
#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct Audience {
    pub readers: Vec<u64>,
    pub everyone: bool,
}

/// `activity`'s kinds (W3).
pub mod kind {
    pub const DEPOSIT: u8 = 0;
    pub const WITHDRAW: u8 = 1;
    pub const CREATE: u8 = 2;
    pub const JOIN: u8 = 3;
    pub const LEAVE: u8 = 4;
    pub const PLACE: u8 = 5;
    pub const CANCEL: u8 = 6;
    pub const CLAIM: u8 = 7;
    pub const TAKE: u8 = 8;
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct MarketCreated {
    pub market: u32,
    pub base: u32,
    pub quote: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct PoolChanged {
    pub market: u32,
    pub pool_base: u64,
    pub pool_quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct LevelChanged {
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub remaining: u64,
    pub shares: u128,
    pub acc: u128,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct Traded {
    pub audience: Audience,
    pub market: u32,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub pool_base: u64,
    pub legs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct BalanceChanged {
    pub account: u64,
    pub token: u32,
    pub amount: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct OrderChanged {
    pub account: u64,
    pub order: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub shares: u128,
    pub acc0: u128,
    pub taken: u64,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct PoolShareChanged {
    pub account: u64,
    pub market: u32,
    pub shares: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, PsszPack, PsszUnpack)]
pub struct Activity {
    pub audience: Audience,
    pub account: u64,
    pub market: u32,
    pub kind: u8,
    pub token: u32,
    pub amount: u64,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    MarketCreated(MarketCreated),
    PoolChanged(PoolChanged),
    LevelChanged(LevelChanged),
    Traded(Traded),
    BalanceChanged(BalanceChanged),
    OrderChanged(OrderChanged),
    PoolShareChanged(PoolShareChanged),
    Activity(Activity),
}

/// One event's data. `None`: not one of the eight, or not such a record.
pub fn decode(index: u8, data: &[u8]) -> Option<Event> {
    Some(match index {
        index::MARKET_CREATED => Event::MarketCreated(psio::from_pssz(data).ok()?),
        index::POOL_CHANGED => Event::PoolChanged(psio::from_pssz(data).ok()?),
        index::LEVEL_CHANGED => Event::LevelChanged(psio::from_pssz(data).ok()?),
        index::TRADED => Event::Traded(psio::from_pssz(data).ok()?),
        index::BALANCE_CHANGED => Event::BalanceChanged(psio::from_pssz(data).ok()?),
        index::ORDER_CHANGED => Event::OrderChanged(psio::from_pssz(data).ok()?),
        index::POOL_SHARE_CHANGED => Event::PoolShareChanged(psio::from_pssz(data).ok()?),
        index::ACTIVITY => Event::Activity(psio::from_pssz(data).ok()?),
        _ => return None,
    })
}

/// An event's body as the socket sends it: the event, if `service` emitted it.
pub fn of_body(body: &[u8], service: u64) -> Option<Event> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    decode(index, data)
}

/// The same event as the service packs it for `emitEvent`, less the
/// audience: its index and data. For tests and test doubles.
pub fn encode(event: &Event) -> (u8, Vec<u8>) {
    match event {
        Event::MarketCreated(e) => (index::MARKET_CREATED, psio::to_pssz(e)),
        Event::PoolChanged(e) => (index::POOL_CHANGED, psio::to_pssz(e)),
        Event::LevelChanged(e) => (index::LEVEL_CHANGED, psio::to_pssz(e)),
        Event::Traded(e) => (index::TRADED, psio::to_pssz(e)),
        Event::BalanceChanged(e) => (index::BALANCE_CHANGED, psio::to_pssz(e)),
        Event::OrderChanged(e) => (index::ORDER_CHANGED, psio::to_pssz(e)),
        Event::PoolShareChanged(e) => (index::POOL_SHARE_CHANGED, psio::to_pssz(e)),
        Event::Activity(e) => (index::ACTIVITY, psio::to_pssz(e)),
    }
}

/// Digits as a number below 2^128 (a GraphQL answer may write a u128 so); 0 for anything else.
pub fn wide(text: &str) -> u128 {
    text.trim().parse().unwrap_or(0)
}
