//! What the plugin says to the service `ex` and what it hears from it:
//! the texts of its queries (`service.schema`), their answers read into the
//! picture's parts, and the UI events' records (`actions.md` section 5).
//! Nothing else in the plugin knows the service's shapes.

use crate::history::{Line, Stand};
use crate::picture::{
    Base, Candle, Ev, Gen, MarketP, Mine, MyOrder, Open, Point, Rank, Side, Trade,
};
use ex_model::Price;
use psibase::AccountNumber;
use psio::{PsszPack, PsszUnpack};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

// ------------------------------------------- arguments of the actions

/// `Ratio`, `Pair` and `placeLimit`'s `OrderInput` as the service packs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Ratio {
    pub quote: u64,
    pub base: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Pair {
    pub base: u64,
    pub quote: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OrderIn {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: Ratio,
    pub kind: u8,
}

// ----------------------------------------------------------- UI events

pub mod index {
    pub const MARKET_CREATED: u8 = 0;
    pub const POOL_CHANGED: u8 = 1;
    pub const LEVEL_CHANGED: u8 = 2;
    pub const TRADED: u8 = 3;
    pub const ORDER_CHANGED: u8 = 4;
    // (5 was `balanceChanged`: the service has no such event, and the number is not used again.)
    pub const CONFIG_CHANGED: u8 = 6;
}

// The records, fields in the order of actions.md section 5 (pssz).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct MarketCreated {
    pub market: u32,
    pub base: u32,
    pub quote: u32,
    pub fee_ppm: u32,
    pub share_token: u32,
    pub base_precision: u8,
    pub side_pool_of: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PoolChanged {
    pub market: u32,
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
    /// The block's time, seconds (contract list 11).
    pub time: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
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
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Traded {
    pub market: u32,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub pool_base: u64,
    pub levels: u32,
    pub px: PxW,
    pub time: u32,
    pub seq: u64,
}
/// List 14: a printed price, 5 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PxW {
    pub m: u32,
    pub x: i8,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OrderChanged {
    pub account: AccountNumber,
    pub order: u64,
    pub market: u32,
    pub side: u8,
    pub m: u16,
    pub x: i8,
    pub generation: u32,
    pub s: u128,
    pub acc0: u128,
    pub kind: u8,
    pub open: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ConfigChanged {
    pub max_levels: u32,
}

/// An event's body as a subscriber is sent it: what it says, if it is one
/// of `service`'s six.
pub fn event(body: &[u8], service: u64) -> Option<Ev> {
    let (emitter, number, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    Some(match number {
        index::MARKET_CREATED => {
            let e = psio::from_pssz::<MarketCreated>(data).ok()?;
            Ev::MarketCreated {
                market: e.market,
                base: e.base,
                quote: e.quote,
                fee_ppm: e.fee_ppm,
                share_token: e.share_token,
                base_precision: e.base_precision,
                side_pool_of: e.side_pool_of,
            }
        }
        index::POOL_CHANGED => {
            let e = psio::from_pssz::<PoolChanged>(data).ok()?;
            Ev::PoolChanged {
                market: e.market,
                x: e.base,
                y: e.quote,
                t: e.shares,
                fx: e.fee_base,
                fy: e.fee_quote,
                time: e.time,
            }
        }
        index::LEVEL_CHANGED => {
            let e = psio::from_pssz::<LevelChanged>(data).ok()?;
            Ev::LevelChanged {
                market: e.market,
                side: e.side,
                m: e.m,
                x: e.x,
                generation: e.generation,
                r: e.remaining,
                s: e.shares,
                acc: e.acc,
                open: e.open,
            }
        }
        index::TRADED => {
            let e = psio::from_pssz::<Traded>(data).ok()?;
            Ev::Traded {
                market: e.market,
                side: e.side,
                base: e.base,
                quote: e.quote,
                fee: e.fee,
                pool_base: e.pool_base,
                levels: e.levels,
                px: (e.px.m, e.px.x),
                time: e.time,
                seq: e.seq,
            }
        }
        index::ORDER_CHANGED => {
            let e = psio::from_pssz::<OrderChanged>(data).ok()?;
            Ev::OrderChanged {
                account: e.account.value,
                order: e.order,
                market: e.market,
                side: e.side,
                m: e.m,
                x: e.x,
                generation: e.generation,
                s: e.s,
                acc0: e.acc0,
                kind: e.kind,
                open: e.open,
            }
        }
        index::CONFIG_CHANGED => Ev::ConfigChanged {
            max_levels: psio::from_pssz::<ConfigChanged>(data).ok()?.max_levels,
        },
        _ => return None,
    })
}

// --------------------------------------------------------- the queries
//
// HOW AN ARGUMENT IS WRITTEN, as the real query service reads it (found by
// the join on a chain, tests/src/join): a number, a u64 too, is a plain
// literal (`after: 12884901888`); in quotes it is refused ("expected type
// Int"). A connection's cursor is a string (`after: "7"`).

const MARKET: &str = "id base quote basePrecision feePpm shareToken sidePoolOf pool { base quote feeBase feeQuote shares } last { m x } prevClose { m x } day { start open { m x } high { m x } low { m x } close { m x } base quote } bestBid { m x } bestAsk { m x }";
const LEVEL: &str =
    "edges { node { price { m x } generation remaining shares acc } } pageInfo { hasNextPage }";
const TRADE: &str = "seq side base quote fee px { m x } time";
const ORDER: &str =
    "id market side kind price { m x } generation shares acc0 remaining claimable open";

/// The list's subscription: the configuration and the first page of markets.
pub fn base_query() -> String {
    format!("query {{ public {{ config {{ maxLevels }} indexBlock markets(first: 100) {{ edges {{ node {{ {MARKET} }} }} pageInfo {{ hasNextPage }} }} }} }}")
}

/// THE ONE SUBSCRIPTION'S TEXT (list (17)(ii)): every part in use under a
/// name of its own, in one query. A part's text is its own query's
/// ([`base_query`], [`open_query`], [`mine_query`]) under that name, so the
/// service answers each part as it answers that query alone.
pub fn union_query(parts: &[(String, String)]) -> String {
    let named: Vec<String> = parts
        .iter()
        .map(|(name, text)| {
            format!(
                "{name}: {}",
                text.strip_prefix("query { ")
                    .and_then(|t| t.strip_suffix(" }"))
                    .expect("a part's own query")
            )
        })
        .collect();
    format!("query {{ {} }}", named.join(" "))
}

/// The one subscription's answer, by the parts' names.
pub struct Parts(serde_json::Map<String, serde_json::Value>);

/// Reads the one subscription's answer. A refusal of the query is every part's.
pub fn parts(answer: &[u8]) -> Result<Parts, String> {
    let mut said: serde_json::Value =
        serde_json::from_slice(answer).map_err(|e| format!("the exchange's answer: {e}"))?;
    match (
        said.get_mut("data").map(serde_json::Value::take),
        said.get("errors"),
    ) {
        (Some(serde_json::Value::Object(data)), None) => Ok(Parts(data)),
        (_, errors) => Err(format!(
            "the exchange refused the query: {}",
            errors.cloned().unwrap_or_default()
        )),
    }
}

impl Parts {
    /// One part's answer, as the body its own query is answered with (`root`: `public` or `me`).
    pub fn body(&mut self, name: &str, root: &str) -> Result<Vec<u8>, String> {
        let part = self.0.remove(name).ok_or_else(|| missing(name))?;
        Ok(serde_json::json!({ "data": { root: part } })
            .to_string()
            .into_bytes())
    }
}

/// A further page of the list (a navigation), and the list's handover read.
pub fn markets_query(after: Option<u32>) -> String {
    let after = after
        .map(|id| format!(", after: \"{id}\""))
        .unwrap_or_default();
    format!("query {{ public {{ indexBlock markets(first: 100{after}) {{ edges {{ node {{ {MARKET} }} }} pageInfo {{ hasNextPage }} }} }} }}")
}

/// One open market's subscription: its row, the best levels of both sides, the tape.
pub fn open_query(market: u32, levels: usize) -> String {
    format!(
        "query {{ public {{ config {{ maxLevels }} indexBlock market(id: {market}) {{ {MARKET} }} bids: book(market: {market}, side: BUY, first: {levels}) {{ {LEVEL} }} asks: book(market: {market}, side: SELL, first: {levels}) {{ {LEVEL} }} trades(market: {market}, last: 100) {{ {TRADE} }} }} }}"
    )
}

/// One deeper page of a side (caused by events that removed levels).
pub fn book_query(market: u32, side: u8, after: Rank, levels: usize) -> String {
    let side = if side == 0 { "BUY" } else { "SELL" };
    format!("query {{ public {{ book(market: {market}, side: {side}, first: {levels}, after: \"{after}\") {{ {LEVEL} }} }} }}")
}

/// The handover read (live.md 2, item 4).
pub fn trades_after_query(market: u32, after: u64) -> String {
    format!("query {{ public {{ tradesAfter(market: {market}, after: {after}) {{ known rows {{ {TRADE} }} more }} }} }}")
}

/// An older page of the tape: closed trades, never changing.
pub fn trades_query(market: u32, before: u64) -> String {
    format!("query {{ public {{ trades(market: {market}, last: 100, before: {before}) {{ {TRADE} }} }} }}")
}

pub fn interval_name(seconds: u32) -> Option<&'static str> {
    Some(match seconds {
        60 => "M1",
        300 => "M5",
        900 => "M15",
        3600 => "H1",
        14_400 => "H4",
        86_400 => "D1",
        _ => return None,
    })
}

pub fn candles_query(market: u32, interval: u32, before: Option<u32>) -> String {
    let before = before.map(|t| format!(", before: {t}")).unwrap_or_default();
    format!(
        "query {{ public {{ indexBlock candles(market: {market}, interval: {}, last: 500{before}) {{ start open {{ m x }} high {{ m x }} low {{ m x }} close {{ m x }} base quote }} }} }}",
        interval_name(interval).unwrap_or("M1")
    )
}

pub fn points_query(market: u32, interval: u32, before: Option<u32>) -> String {
    let before = before.map(|t| format!(", before: {t}")).unwrap_or_default();
    format!("query {{ public {{ indexBlock poolPoints(market: {market}, interval: {}, last: 500{before}) {{ start base quote shares feeBase feeQuote }} }} }}", interval_name(interval).unwrap_or("M1"))
}

/// The person's subscription: their orders. (Their balances are the
/// wallet's to say: `seam_held`.) `user`: the person's NUMBER, asked for
/// by its text ([`crate::names::text`]), here and below.
pub fn mine_query(user: u64) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(first: 100) {{ edges {{ node {{ {ORDER} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}")
}

/// A further page of the person's orders.
pub fn orders_query(user: u64, after: &str) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(first: 100, after: \"{after}\") {{ edges {{ node {{ {ORDER} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}")
}

/// Whether the person has an order in `market`: ONE row of theirs there,
/// asked of the service's index (owner, market, order id).
pub fn order_left_query(user: u64, market: u32) -> String {
    let user = crate::names::text(user);
    format!("query {{ me(user: \"{user}\") {{ orders(market: {market}, first: 1) {{ edges {{ node {{ id }} }} }} }} }}")
}

/// One page of the person's transfers with `ex`, newest first.
pub fn transfers_query(user: u64, before: Option<u64>) -> String {
    let user = crate::names::text(user);
    let before = before
        .map(|seq| format!("before: {seq}, "))
        .unwrap_or_default();
    format!("query {{ me(user: \"{user}\") {{ transfers({before}limit: 100) {{ rows {{ seq time tokenId from {{ trustee beneficiary kind tag }} to {{ trustee beneficiary kind tag }} amount memo data }} upTo more }} }} }}")
}

/// The person's own lines (`me.history`), newest first: at most `last`,
/// under `before` (a line's number). `market`: with them, how the index
/// stands in that market ([`crate::history::Stand`]).
pub fn lines_query(user: u64, last: usize, before: Option<u64>, market: Option<u32>) -> String {
    let user = crate::names::text(user);
    let before = before.map(|n| format!(", before: {n}")).unwrap_or_default();
    let stand = market
        .map(|m| format!(" public {{ indexBlock indexed(market: {m}) {{ handed done }} }}"))
        .unwrap_or_default();
    format!("query {{ me(user: \"{user}\") {{ history(last: {last}{before}) {{ n kind time market baseToken quoteToken side base quote fee order }} }}{stand} }}")
}

// ------------------------------------------------------- the answers

/// A u64 as the SDK writes it: a number or a decimal string.
fn u64_any<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        N(u64),
        S(String),
    }
    match Any::deserialize(d)? {
        Any::N(n) => Ok(n),
        Any::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

/// The same where the answer may say null.
fn u64_maybe<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    struct Said(#[serde(deserialize_with = "u64_any")] u64);
    Ok(Option::<Said>::deserialize(d)?.map(|said| said.0))
}

fn u128_text<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Any {
        N(u64),
        S(String),
    }
    match Any::deserialize(d)? {
        Any::N(n) => Ok(n as u128),
        Any::S(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

fn side<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match String::deserialize(d)?.as_str() {
        "BUY" => Ok(0),
        "SELL" => Ok(1),
        other => Err(serde::de::Error::custom(format!("{other} is no side"))),
    }
}

fn kind<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match String::deserialize(d)?.as_str() {
        "STANDARD" => Ok(0),
        "POST_ONLY" => Ok(1),
        "LEND" => Ok(2),
        other => Err(serde::de::Error::custom(format!(
            "{other} is no kind of order"
        ))),
    }
}

#[derive(Deserialize, Clone, Copy)]
struct JPrice {
    m: u16,
    x: i8,
}
impl JPrice {
    fn price(self) -> Price {
        Price {
            m: self.m,
            x: self.x,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JPool {
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_base: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_quote: u64,
    #[serde(deserialize_with = "u64_any")]
    shares: u64,
}

/// A printed price: two JSON numbers.
#[derive(Deserialize, Clone, Copy)]
struct JPx {
    m: u32,
    x: i8,
}
impl JPx {
    fn pair(self) -> (u32, i8) {
        (self.m, self.x)
    }
}

#[derive(Deserialize)]
struct JCandle {
    start: u32,
    open: JPx,
    high: JPx,
    low: JPx,
    close: JPx,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
}
impl JCandle {
    fn candle(&self) -> Candle {
        Candle {
            start: self.start,
            open: self.open.pair(),
            high: self.high.pair(),
            low: self.low.pair(),
            close: self.close.pair(),
            base: self.base,
            quote: self.quote,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JMarket {
    id: u32,
    base: u32,
    quote: u32,
    base_precision: u8,
    fee_ppm: u32,
    share_token: u32,
    side_pool_of: Option<u32>,
    pool: JPool,
    last: Option<JPx>,
    prev_close: Option<JPx>,
    day: Option<JCandle>,
    best_bid: Option<JPrice>,
    best_ask: Option<JPrice>,
}
impl JMarket {
    fn market(&self) -> MarketP {
        MarketP {
            id: self.id,
            base: self.base,
            quote: self.quote,
            bp: self.base_precision,
            fee_ppm: self.fee_ppm,
            share_token: self.share_token,
            side_pool_of: self.side_pool_of.unwrap_or(0),
            x: self.pool.base,
            y: self.pool.quote,
            t: self.pool.shares,
            fx: self.pool.fee_base,
            fy: self.pool.fee_quote,
            last: self.last.map(JPx::pair),
            last_seq: 0,
            prev_close: self.prev_close.map(JPx::pair),
            day: self.day.as_ref().map(JCandle::candle),
            best_bid: self.best_bid.map(JPrice::price),
            best_ask: self.best_ask.map(JPrice::price),
        }
    }
}

#[derive(Deserialize)]
struct Edge<T> {
    node: T,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    #[serde(default)]
    end_cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connection<T> {
    edges: Vec<Edge<T>>,
    page_info: PageInfo,
}

#[derive(Deserialize)]
struct JLevel {
    price: JPrice,
    generation: u32,
    #[serde(deserialize_with = "u64_any")]
    remaining: u64,
    #[serde(deserialize_with = "u128_text")]
    shares: u128,
    #[serde(deserialize_with = "u128_text")]
    acc: u128,
}

#[derive(Deserialize)]
struct JTrade {
    #[serde(deserialize_with = "u64_any")]
    seq: u64,
    #[serde(deserialize_with = "side")]
    side: u8,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    fee: u64,
    px: JPx,
    time: u32,
}
impl JTrade {
    fn trade(&self) -> Trade {
        Trade {
            seq: self.seq,
            side: self.side,
            base: self.base,
            quote: self.quote,
            fee: self.fee,
            px: self.px.pair(),
            time: self.time,
        }
    }
}

#[derive(Deserialize)]
struct JOrder {
    #[serde(deserialize_with = "u64_any")]
    id: u64,
    market: u32,
    #[serde(deserialize_with = "side")]
    side: u8,
    #[serde(deserialize_with = "kind")]
    kind: u8,
    price: JPrice,
    generation: u32,
    #[serde(deserialize_with = "u128_text")]
    shares: u128,
    #[serde(deserialize_with = "u128_text")]
    acc0: u128,
    #[serde(deserialize_with = "u64_any")]
    remaining: u64,
    #[serde(deserialize_with = "u64_any")]
    claimable: u64,
    open: bool,
}
impl JOrder {
    fn order(&self) -> MyOrder {
        MyOrder {
            id: self.id,
            market: self.market,
            side: self.side,
            m: self.price.m,
            x: self.price.x,
            generation: self.generation,
            s: self.shares,
            acc0: self.acc0,
            kind: self.kind,
            remaining: self.remaining,
            earned: self.claimable,
            open: self.open,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JConfig {
    max_levels: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JTail {
    rows: Vec<JTrade>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JPoint {
    start: u32,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    shares: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_base: u64,
    #[serde(deserialize_with = "u64_any")]
    fee_quote: u64,
}

/// An account as an answer writes it (the text of its number), read as
/// its NUMBER; 0 for text that is no account's.
fn account<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(crate::names::number(&String::deserialize(d)?))
}

/// An address of the token service: its two accounts as their NUMBERS.
#[derive(Deserialize)]
pub struct JAddress {
    #[serde(deserialize_with = "account")]
    pub trustee: u64,
    #[serde(deserialize_with = "account")]
    pub beneficiary: u64,
    pub kind: u8,
    #[serde(deserialize_with = "u64_any")]
    pub tag: u64,
}

/// A Tokens transfer between the person and `ex`, as `me.transfers` gives it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JTransfer {
    #[serde(deserialize_with = "u64_any")]
    pub seq: u64,
    pub time: u32,
    pub token_id: u32,
    pub from: JAddress,
    pub to: JAddress,
    #[serde(deserialize_with = "u64_any")]
    pub amount: u64,
    pub memo: String,
    /// The record's data as pjson TEXT.
    pub data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferPage {
    pub rows: Vec<JTransfer>,
    #[serde(deserialize_with = "u64_any")]
    pub up_to: u64,
    pub more: bool,
}

/// One line of `me.history`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JLine {
    #[serde(deserialize_with = "u64_any")]
    n: u64,
    kind: String,
    time: u32,
    market: u32,
    base_token: u32,
    quote_token: u32,
    side: String,
    #[serde(deserialize_with = "u64_any")]
    base: u64,
    #[serde(deserialize_with = "u64_any")]
    quote: u64,
    #[serde(deserialize_with = "u64_any")]
    fee: u64,
    #[serde(default, deserialize_with = "u64_maybe")]
    order: Option<u64>,
}

/// A market's records: handed over by `ex`, taken by the index.
#[derive(Deserialize)]
struct JIndexed {
    #[serde(deserialize_with = "u64_any")]
    handed: u64,
    #[serde(deserialize_with = "u64_any")]
    done: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct JPublic {
    config: Option<JConfig>,
    index_block: Option<u32>,
    indexed: Option<JIndexed>,
    market: Option<JMarket>,
    markets: Option<Connection<JMarket>>,
    bids: Option<Connection<JLevel>>,
    asks: Option<Connection<JLevel>>,
    book: Option<Connection<JLevel>>,
    trades: Option<Vec<JTrade>>,
    trades_after: Option<JTail>,
    candles: Option<Vec<JCandle>>,
    pool_points: Option<Vec<JPoint>>,
}

#[derive(Deserialize, Default)]
struct JMe {
    orders: Option<Connection<JOrder>>,
    transfers: Option<TransferPage>,
    history: Option<Vec<JLine>>,
}

#[derive(Deserialize)]
struct Data {
    public: Option<JPublic>,
    me: Option<JMe>,
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

fn data(body: &[u8]) -> Result<Data, String> {
    let answer: Answer =
        serde_json::from_slice(body).map_err(|e| format!("the exchange's answer: {e}"))?;
    match (answer.data, answer.errors) {
        (Some(data), None) => Ok(data),
        (_, errors) => Err(format!(
            "the exchange refused the query: {}",
            errors.unwrap_or_default()
        )),
    }
}

fn public(body: &[u8]) -> Result<JPublic, String> {
    data(body)?
        .public
        .ok_or_else(|| "the exchange's answer has no public part".to_string())
}

fn me(body: &[u8]) -> Result<JMe, String> {
    data(body)?
        .me
        .ok_or_else(|| "the exchange's answer has no personal part".to_string())
}

fn missing(what: &str) -> String {
    format!("the exchange's answer has no {what}")
}

/// The answer of [`base_query`], read at `block`.
pub fn base(body: &[u8], block: u32) -> Result<Base, String> {
    let p = public(body)?;
    let markets = p.markets.ok_or_else(|| missing("markets"))?;
    let index_block = p.index_block.ok_or_else(|| missing("indexBlock"))?;
    Ok(Base {
        block,
        loaded: block,
        chain_time: markets
            .edges
            .iter()
            .filter_map(|e| e.node.day.as_ref().map(|d| d.start))
            .max()
            .unwrap_or(0),
        followed: true,
        max_levels: p.config.ok_or_else(|| missing("config"))?.max_levels,
        index_block,
        behind: index_block < block,
        handover_asked: false,
        waiting: Vec::new(),
        more: markets.page_info.has_next_page,
        markets: markets
            .edges
            .iter()
            .map(|e| (e.node.id, e.node.market()))
            .collect(),
    })
}

/// The answer of [`markets_query`]: the rows, whether more exist, and the index's block.
pub fn markets(body: &[u8]) -> Result<(Vec<MarketP>, bool, u32), String> {
    let p = public(body)?;
    let markets = p.markets.ok_or_else(|| missing("markets"))?;
    Ok((
        markets.edges.iter().map(|e| e.node.market()).collect(),
        markets.page_info.has_next_page,
        p.index_block.ok_or_else(|| missing("indexBlock"))?,
    ))
}

fn levels(page: &Connection<JLevel>) -> Vec<(Rank, Gen)> {
    page.edges
        .iter()
        .map(|e| {
            (
                e.node.price.price().rank(),
                Gen {
                    generation: e.node.generation,
                    r: e.node.remaining,
                    s: e.node.shares,
                    acc: e.node.acc,
                },
            )
        })
        .collect()
}

/// The answer of [`open_query`], read at `block`; none: no such market.
pub fn open(body: &[u8], block: u32) -> Result<Option<Open>, String> {
    let p = public(body)?;
    let Some(market) = p.market else {
        return Ok(None);
    };
    let index_block = p.index_block.ok_or_else(|| missing("indexBlock"))?;
    let side = |page: Option<Connection<JLevel>>| -> Result<Side, String> {
        let page = page.ok_or_else(|| missing("book"))?;
        Ok(Side {
            levels: levels(&page).into_iter().collect(),
            more: page.page_info.has_next_page,
        })
    };
    let tape: BTreeMap<u64, Trade> = p
        .trades
        .ok_or_else(|| missing("trades"))?
        .iter()
        .map(|t| (t.seq, t.trade()))
        .collect();
    Ok(Some(Open {
        block,
        loaded: block,
        chain_time: tape.values().map(|t| t.time).max().unwrap_or(0),
        pool_time: 0,
        followed: true,
        market: market.market(),
        max_levels: p.config.ok_or_else(|| missing("config"))?.max_levels,
        sides: [side(p.bids)?, side(p.asks)?],
        folded: tape
            .keys()
            .next_back()
            .copied()
            .unwrap_or(0)
            .max(((index_block as u64) << 32) | 0xffff_ffff),
        tape,
        index_block,
        caught_up: index_block >= block,
        candles: BTreeMap::new(),
        points: BTreeMap::new(),
    }))
}

pub fn book_page(body: &[u8]) -> Result<(Vec<(Rank, Gen)>, bool), String> {
    let page = public(body)?.book.ok_or_else(|| missing("book"))?;
    Ok((levels(&page), page.page_info.has_next_page))
}

pub fn trades_after(body: &[u8]) -> Result<Vec<Trade>, String> {
    Ok(public(body)?
        .trades_after
        .ok_or_else(|| missing("tradesAfter"))?
        .rows
        .iter()
        .map(JTrade::trade)
        .collect())
}

pub fn trades(body: &[u8]) -> Result<Vec<Trade>, String> {
    Ok(public(body)?
        .trades
        .ok_or_else(|| missing("trades"))?
        .iter()
        .map(JTrade::trade)
        .collect())
}

pub fn candles(body: &[u8]) -> Result<(u32, Vec<Candle>), String> {
    let p = public(body)?;
    Ok((
        p.index_block.ok_or_else(|| missing("indexBlock"))?,
        p.candles
            .ok_or_else(|| missing("candles"))?
            .iter()
            .map(JCandle::candle)
            .collect(),
    ))
}

pub fn points(body: &[u8]) -> Result<(u32, Vec<Point>), String> {
    let p = public(body)?;
    let rows = p.pool_points.ok_or_else(|| missing("poolPoints"))?;
    Ok((
        p.index_block.ok_or_else(|| missing("indexBlock"))?,
        rows.iter()
            .map(|r| Point {
                start: r.start,
                base: r.base,
                quote: r.quote,
                shares: r.shares,
                fee_base: r.fee_base,
                fee_quote: r.fee_quote,
            })
            .collect(),
    ))
}

/// The answer of [`mine_query`], read at `block`: the part, and the cursor
/// of a further page of orders if there is one.
pub fn mine(body: &[u8], block: u32, user: u64) -> Result<(Mine, Option<String>), String> {
    let me = me(body)?;
    let orders = me.orders.ok_or_else(|| missing("orders"))?;
    let next = orders
        .page_info
        .has_next_page
        .then(|| orders.page_info.end_cursor.clone())
        .flatten();
    let mine = Mine {
        block,
        followed: true,
        user,
        orders: orders
            .edges
            .iter()
            .map(|e| (e.node.id, e.node.order()))
            .collect(),
        ..Mine::default()
    };
    Ok((mine, next))
}

pub fn orders_page(body: &[u8]) -> Result<(Vec<MyOrder>, Option<String>), String> {
    let orders = me(body)?.orders.ok_or_else(|| missing("orders"))?;
    let next = orders
        .page_info
        .has_next_page
        .then(|| orders.page_info.end_cursor.clone())
        .flatten();
    Ok((orders.edges.iter().map(|e| e.node.order()).collect(), next))
}

/// The answer of [`order_left_query`]: whether a row came.
pub fn order_left(body: &[u8]) -> Result<bool, String> {
    let answer: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("the exchange's answer: {e}"))?;
    if !answer["errors"].is_null() {
        return Err(format!(
            "the exchange refused the query: {}",
            answer["errors"]
        ));
    }
    answer["data"]["me"]["orders"]["edges"]
        .as_array()
        .map(|rows| !rows.is_empty())
        .ok_or_else(|| missing("orders"))
}

pub fn transfers(body: &[u8]) -> Result<TransferPage, String> {
    me(body)?.transfers.ok_or_else(|| missing("transfers"))
}

/// The answer of [`lines_query`]: the lines, newest first; and how the
/// index stands, where a market was asked of.
pub fn lines(body: &[u8]) -> Result<(Vec<Line>, Option<Stand>), String> {
    let data = data(body)?;
    let rows = data
        .me
        .ok_or_else(|| "the exchange's answer has no personal part".to_string())?
        .history
        .ok_or_else(|| missing("history"))?;
    let stand = data.public.and_then(|p| {
        let indexed = p.indexed?;
        Some(Stand {
            index_block: p.index_block?,
            handed: indexed.handed,
            done: indexed.done,
        })
    });
    let lines = rows
        .into_iter()
        .map(|l| {
            let took = match l.kind.as_str() {
                "TOOK" => true,
                "PAID" => false,
                other => return Err(format!("the exchange's answer: a line of kind {other}")),
            };
            Ok(Line {
                n: l.n,
                took,
                time: l.time,
                market: l.market,
                base_token: l.base_token,
                quote_token: l.quote_token,
                side: l.side,
                base: l.base,
                quote: l.quote,
                fee: l.fee,
                order: l.order,
            })
        })
        .collect::<Result<Vec<Line>, String>>()?;
    Ok((lines, stand))
}
