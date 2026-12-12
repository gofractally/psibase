//! The UI events (Amendment 2, W3): streamed to open pages, stored
//! nowhere. An event is its number (Amendment 3, E1) and the PSSZ packing
//! of its record (E2): every field has a fixed width, so the packing is
//! one byte with the size of the fields (a record that may gain fields
//! starts with the size of its fixed part) and then the fields
//! little-endian one after the other, written here straight into a
//! buffer on the stack (the tests hold it to `psio::to_pssz`).
//!
//! All eight are UI events (Amendment 6, I1): `traded` and `activity`
//! are kept for `trades` and `history` by the index service
//! (`trade+2`), which is asked once per action ([`crate::index`]).

use crate::math::Price;
use crate::store::{Level, Market, Order};
use psibase::native_raw;

pub const TRADED: u8 = 0;
pub const ACTIVITY: u8 = 1;
pub const MARKET_CREATED: u8 = 2;
pub const POOL_CHANGED: u8 = 3;
pub const LEVEL_CHANGED: u8 = 4;
pub const BALANCE_CHANGED: u8 = 5;
pub const ORDER_CHANGED: u8 = 6;
pub const POOL_SHARE_CHANGED: u8 = 7;

/// `activity.kind`.
pub mod kind {
    pub const DEPOSIT: u8 = 0;
    pub const WITHDRAW: u8 = 1;
    pub const CREATE: u8 = 2;
    pub const JOIN: u8 = 3;
    pub const LEAVE: u8 = 4;
    pub const PLACE: u8 = 5;
    pub const CANCEL: u8 = 6;
    pub const CLAIM: u8 = 7;
    /// A take that bought base; one that sold it is `TAKE + 1`
    /// (Amendment 17, U1: the kind says the take's side).
    pub const TAKE: u8 = 8;
    pub const TAKE_SELL: u8 = 9;
}

macro_rules! record {
    ($name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        #[allow(non_snake_case)]
        #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
        pub struct $name { $(pub $field: $ty),* }
    };
}

record!(Traded { market: u32, side: u8, base: u64, quote: u64, fee: u64, poolBase: u64, legs: u32 });
record!(Activity { account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64 });
record!(MarketCreated { market: u32, base: u32, quote: u32 });
record!(PoolChanged { market: u32, poolBase: u64, poolQuote: u64, shares: u64, feeBase: u64, feeQuote: u64 });
record!(LevelChanged { market: u32, side: u8, m: u16, x: i8, generation: u32, remaining: u64, shares: u128, acc: u128, open: bool });
record!(BalanceChanged { account: u64, token: u32, amount: u64 });
record!(OrderChanged { account: u64, order: u64, market: u32, side: u8, m: u16, x: i8, generation: u32, shares: u128, acc0: u128, taken: u64, open: bool });
record!(PoolShareChanged { account: u64, market: u32, shares: u64 });

/// The longest record (`OrderChanged`).
const MAX_DATA: usize = 69;
/// Readers (33 at most), the body's head (20), the record's size, the data.
const MAX_EVENT: usize = 6 + 33 + 20 + 1 + MAX_DATA;

/// A packed UI event being written: the readers, then the body
/// (psibase/UiEvent.hpp). `reader` 0: anybody.
///
/// ```text
/// [u16 4][u16 4][u16 4 + size of audience] audience body
/// audience: [u8 0][u16 2][u16 2] account     one reader
///           [u8 1] 32 zero bytes             anybody
/// body:     [u16 18][u64 service (the node's)][u64 type bit][u16 18] data
/// data:     [u8 size of the fields] fields
/// ```
struct Out {
    bytes: [u8; MAX_EVENT],
    at: usize,
}

impl Out {
    fn new(number: u8, reader: u64, size: u8) -> Out {
        let mut bytes = [0u8; MAX_EVENT];
        let audience = if reader == 0 { 33 } else { 13 };
        bytes[0] = 4;
        bytes[2] = 4;
        bytes[4] = 4 + audience as u8;
        let mut at = 6;
        if reader == 0 {
            bytes[at] = 1;
        } else {
            bytes[at + 1] = 2;
            bytes[at + 3] = 2;
            bytes[at + 5..at + 13].copy_from_slice(&reader.to_le_bytes());
        }
        at += audience;
        bytes[at] = 18;
        bytes[at + 10..at + 18].copy_from_slice(&(1u64 << number).to_le_bytes());
        bytes[at + 18] = 18;
        bytes[at + 20] = size;
        Out { bytes, at: at + 21 }
    }
    fn put<const N: usize>(mut self, v: [u8; N]) -> Out {
        self.bytes[self.at..self.at + N].copy_from_slice(&v);
        self.at += N;
        self
    }
    fn u8(self, v: u8) -> Out {
        self.put([v])
    }
    fn u16(self, v: u16) -> Out {
        self.put(v.to_le_bytes())
    }
    fn u32(self, v: u32) -> Out {
        self.put(v.to_le_bytes())
    }
    fn u64(self, v: u64) -> Out {
        self.put(v.to_le_bytes())
    }
    fn u128(self, v: u128) -> Out {
        self.put(v.to_le_bytes())
    }
    fn emit(self) {
        unsafe { native_raw::emitEvent(0, self.bytes.as_ptr(), self.at as u32) }
    }
}

pub fn market_created(market: u32, base: u32, quote: u32) {
    Out::new(MARKET_CREATED, 0, 12).u32(market).u32(base).u32(quote).emit()
}

pub fn pool_changed(market: u32, m: &Market) {
    Out::new(POOL_CHANGED, 0, 44).u32(market).u64(m.x).u64(m.y).u64(m.t).u64(m.fx).u64(m.fy).emit()
}

pub fn level_changed(market: u32, side: u8, p: Price, l: &Level, open: bool) {
    Out::new(LEVEL_CHANGED, 0, 53).u32(market).u8(side).u16(p.m).u8(p.x as u8).u32(l.g).u64(l.r).u128(l.s).u128(l.acc).u8(open as u8).emit()
}

pub fn balance_changed(account: u64, token: u32, amount: u64) {
    Out::new(BALANCE_CHANGED, account, 20).u64(account).u32(token).u64(amount).emit()
}

pub fn order_changed(id: u64, o: &Order, open: bool) {
    Out::new(ORDER_CHANGED, o.owner, 69)
        .u64(o.owner)
        .u64(id)
        .u32(o.market)
        .u8(o.side)
        .u16(o.m)
        .u8(o.x as u8)
        .u32(o.g)
        .u128(o.s)
        .u128(o.acc0)
        .u64(o.taken)
        .u8(open as u8)
        .emit()
}

pub fn pool_share_changed(account: u64, market: u32, shares: u64) {
    Out::new(POOL_SHARE_CHANGED, account, 20).u64(account).u32(market).u64(shares).emit()
}

pub fn traded(market: u32, side: u8, base: u64, quote: u64, fee: u64, pool_base: u64, legs: u32) {
    Out::new(TRADED, 0, 41).u32(market).u8(side).u64(base).u64(quote).u64(fee).u64(pool_base).u32(legs).emit()
}

#[allow(clippy::too_many_arguments)]
pub fn activity(account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64) {
    Out::new(ACTIVITY, account, 57).u64(account).u32(market).u8(kind).u32(token).u64(amount).u64(base).u64(quote).u64(fee).u64(order).emit()
}
