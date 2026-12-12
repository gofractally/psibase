//! The UI events (Amendment 2, W3): streamed to open pages, stored
//! nowhere. An event is its number and the PSSZ packing of its record.
//! The two history events (`traded`, `activity`) are the service
//! macro's and take the numbers 0 and 1.

use crate::math::{digits_string, Price};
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
    pub const TAKE: u8 = 8;
}

macro_rules! record {
    ($name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        #[allow(non_snake_case)]
        #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
        pub struct $name { $(pub $field: $ty),* }
    };
}

record!(MarketCreated { market: u32, base: u32, quote: u32 });
record!(PoolChanged { market: u32, poolBase: u64, poolQuote: u64, shares: u64, feeBase: u64, feeQuote: u64 });
record!(LevelChanged { market: u32, side: u8, m: u16, x: i8, generation: u32, remaining: u64, shares: String, acc: String, open: bool });
record!(BalanceChanged { account: u64, token: u32, amount: u64 });
record!(OrderChanged { account: u64, order: u64, market: u32, side: u8, m: u16, x: i8, generation: u32, shares: String, acc0: String, taken: u64, open: bool });
record!(PoolShareChanged { account: u64, market: u32, shares: u64 });

/// Hands a UI event to the node: the readers, then the body
/// (psibase/UiEvent.hpp). `reader` 0: anybody.
///
/// ```text
/// [u16 4][u16 4][u16 4 + size of audience] audience body
/// audience: [u8 0][u16 2][u16 2] account     one reader
///           [u8 1] 32 zero bytes             anybody
/// body:     [u16 18][u64 service (the node's)][u64 type bit][u16 18] data
/// ```
fn emit(number: u8, reader: u64, data: &[u8]) {
    let mut out = [0u8; 6 + 33 + 20 + 160];
    let audience = if reader == 0 { 33 } else { 13 };
    out[0] = 4;
    out[2] = 4;
    out[4] = 4 + audience as u8;
    let mut at = 6;
    if reader == 0 {
        out[at] = 1;
    } else {
        out[at + 1] = 2;
        out[at + 3] = 2;
        out[at + 5..at + 13].copy_from_slice(&reader.to_le_bytes());
    }
    at += audience;
    out[at] = 18;
    out[at + 10..at + 18].copy_from_slice(&(1u64 << number).to_le_bytes());
    out[at + 18] = 18;
    at += 20;
    out[at..at + data.len()].copy_from_slice(data);
    at += data.len();
    unsafe { native_raw::emitEvent(0, out.as_ptr(), at as u32) }
}

pub fn market_created(market: u32, base: u32, quote: u32) {
    emit(MARKET_CREATED, 0, &psio::to_pssz(&MarketCreated { market, base, quote }));
}

pub fn pool_changed(market: u32, m: &Market) {
    emit(POOL_CHANGED, 0, &psio::to_pssz(&PoolChanged { market, poolBase: m.x, poolQuote: m.y, shares: m.t, feeBase: m.fx, feeQuote: m.fy }));
}

pub fn level_changed(market: u32, side: u8, p: Price, l: &Level, open: bool) {
    let e = LevelChanged { market, side, m: p.m, x: p.x, generation: l.g, remaining: l.r, shares: digits_string(l.s), acc: digits_string(l.acc), open };
    emit(LEVEL_CHANGED, 0, &psio::to_pssz(&e));
}

pub fn balance_changed(account: u64, token: u32, amount: u64) {
    emit(BALANCE_CHANGED, account, &psio::to_pssz(&BalanceChanged { account, token, amount }));
}

pub fn order_changed(id: u64, o: &Order, open: bool) {
    let e = OrderChanged {
        account: o.owner,
        order: id,
        market: o.market,
        side: o.side,
        m: o.m,
        x: o.x,
        generation: o.g,
        shares: digits_string(o.s),
        acc0: digits_string(o.acc0),
        taken: o.taken,
        open,
    };
    emit(ORDER_CHANGED, o.owner, &psio::to_pssz(&e));
}

pub fn pool_share_changed(account: u64, market: u32, shares: u64) {
    emit(POOL_SHARE_CHANGED, account, &psio::to_pssz(&PoolShareChanged { account, market, shares }));
}
