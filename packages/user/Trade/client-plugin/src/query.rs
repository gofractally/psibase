//! The one module that knows the query texts and the shape of an answer
//! (the text's section 4 with Amendment 2, W2). Every text sent is listed
//! in `SPEC-PROBLEMS.md` P4.
//!
//! PUBLIC and PERSONAL are never in one request: a public text names no
//! account and is the same for everybody, so one answer for each block
//! can be kept by a node or a proxy; a personal text is sent only for
//! the signed-in user.

use crate::fold::{BookRow, Gen, Held};
use crate::wire;
use psibase_client_plugin::{Error, Result};
use serde_json::Value;

pub const MARKETS_PAGE: u32 = 50;
pub const LEVELS_PAGE: u32 = 50;
pub const TRADES_PAGE: u32 = 30;
pub const OWN_PAGE: u32 = 100;
pub const HISTORY_PAGE: u32 = 20;

const PAGE_INFO: &str = "pageInfo { hasNextPage endCursor }";
const MARKET: &str = "id base quote poolBase poolQuote shares feeBase feeQuote";
const LEVEL: &str = "m x generation remaining shares acc";
const TRADE_BEFORE_D1: &str = "market side base quote fee poolBase legs";
const CANDLE: &str = "start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades";
const ORDER_BEFORE_G3: &str = "id market side m x generation shares acc0 taken remaining claimable";

thread_local! {
    /// False once a service refused `open` in an order (a build from before Amendment 7, G3): asked without it from then on.
    pub static ORDER_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

thread_local! {
    /// False once a service refused `page` in an order (a build from before Amendment 15, P9).
    pub static ORDER_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn order_fields() -> String {
    let mut fields = ORDER_BEFORE_G3.to_string();
    if ORDER_OPEN.with(|o| o.get()) {
        fields.push_str(" open");
    }
    if ORDER_PAGE.with(|p| p.get()) {
        fields.push_str(" page");
    }
    fields
}
const ACTIVITY_BEFORE_D1: &str = "market kind token amount base quote fee order";

thread_local! {
    /// What is asked of a trade and of a history entry beside the fields
    /// of the first standard: 2: `time` (Amendment 12, D1) and `block`
    /// (Amendment 16, R2); 1: `time`; 0: neither. One lower each time a
    /// service refuses a text that asked them (a build from before).
    pub static ENTRY_LEVEL: std::cell::Cell<u8> = const { std::cell::Cell::new(2) };
    /// False once a service refused the account's orders of every market
    /// and its history over every market (a build from before Amendment 16, R1 and R3).
    pub static ALL_MARKETS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// False once a service refused a market's best prices (a build from before Amendment 16, R4).
    pub static BEST_PRICES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn entry_extra() -> &'static str {
    match ENTRY_LEVEL.with(|l| l.get()) {
        0 => "",
        1 => " time",
        _ => " time block",
    }
}

fn trade_fields() -> String {
    format!("{TRADE_BEFORE_D1}{}", entry_extra())
}

fn activity_fields() -> String {
    format!("{ACTIVITY_BEFORE_D1}{}", entry_extra())
}

/// What the texts made now ask of an entry beside the first standard's
/// fields (see [`ENTRY_LEVEL`]). Read BEFORE a text is made: a refusal of
/// that text is then asked again with one less ([`lower_entries`]), also
/// when another call, on its way at the same time, was refused first
/// and has already lowered it.
pub fn entry_level() -> u8 {
    ENTRY_LEVEL.with(|l| l.get())
}

/// After a refusal of a text made at `asked`: from now on one less is
/// asked. True: the text is to be sent again.
pub fn lower_entries(asked: u8) -> bool {
    if asked == 0 {
        return false;
    }
    ENTRY_LEVEL.with(|l| l.set(l.get().min(asked - 1)));
    true
}

fn after(cursor: &str) -> String {
    if cursor.is_empty() {
        String::new()
    } else {
        // A cursor is what an earlier answer handed out; quoted as GraphQL text.
        format!(", after: {}", Value::String(cursor.to_string()))
    }
}

// ---- public ----

pub fn markets() -> String {
    format!("query {{ public {{ markets(first: {MARKETS_PAGE}) {{ edges {{ node {{ {MARKET} }} }} {PAGE_INFO} }} }} }}")
}

/// The markets with each one's best buyer's and best seller's price
/// (Amendment 16, R4). Its own text, asked when a view of all markets is
/// opened: the subscription's text stays the first standard's, which
/// every build answers.
pub fn markets_with_best() -> String {
    format!("query {{ public {{ markets(first: {MARKETS_PAGE}) {{ edges {{ node {{ {MARKET} bestBid {{ m x }} bestAsk {{ m x }} }} }} {PAGE_INFO} }} }} }}")
}

/// A market, the bids of its book and its newest trades.
pub fn market(id: u32) -> String {
    let trade = trade_fields();
    let TRADE = trade.as_str();
    format!(
        "query {{ public {{ market(id: {id}) {{ {MARKET} }} levels(market: {id}, side: 0, first: {LEVELS_PAGE}) {{ edges {{ node {{ {LEVEL} }} }} {PAGE_INFO} }} trades(market: {id}, first: {TRADES_PAGE}) {{ edges {{ node {{ {TRADE} }} }} {PAGE_INFO} }} }} }}"
    )
}

pub fn levels(market: u32, side: u8, cursor: &str) -> String {
    format!("query {{ public {{ levels(market: {market}, side: {side}, first: {LEVELS_PAGE}{}) {{ edges {{ node {{ {LEVEL} }} }} {PAGE_INFO} }} }} }}", after(cursor))
}

/// Candles of an interval, newest first (Amendment 11, C1). `with_trades`:
/// the newest trades in the same answer, read from the same index at the
/// same moment, so that the events the index has not taken yet can be
/// told (`fold::within`).
pub fn candles(market: u32, interval: u32, first: u32, cursor: &str, with_trades: bool) -> String {
    let trade = trade_fields();
    let TRADE = trade.as_str();
    let trades = if with_trades { format!(" trades(market: {market}, first: {TRADES_PAGE}) {{ edges {{ node {{ {TRADE} }} }} {PAGE_INFO} }}") } else { String::new() };
    format!("query {{ public {{ candles(market: {market}, interval: {interval}, first: {first}{}) {{ edges {{ node {{ {CANDLE} }} }} {PAGE_INFO} }}{trades} }} }}", after(cursor))
}

/// The smallest public question there is: whether the service answers at all.
pub fn probe(market: u32) -> String {
    format!("query {{ public {{ market(id: {market}) {{ id }} }} }}")
}

// ---- personal ----

/// Everything of the user's own that is kept: balances, pool shares and
/// the orders: of EVERY market (`market: 0`, Amendment 16, R1) where the
/// build has that, else of one market. With R1 the text also asks one
/// entry of `activity` (R3, of the same amendment): a build from before
/// refuses that field, which is how it is told from one that lists no
/// order under market 0 because there is none (asked again without).
pub fn own(user: &str, market: u32) -> String {
    let order = order_fields();
    let ORDER = order.as_str();
    let all = ALL_MARKETS.with(|a| a.get());
    let (market, probe) = if all { (0, " activity(first: 1) { edges { node { kind } } }") } else { (market, "") };
    format!(
        "query {{ me(user: \"{user}\") {{ balances(first: {OWN_PAGE}) {{ edges {{ node {{ token amount }} }} {PAGE_INFO} }} poolShares(first: {OWN_PAGE}) {{ edges {{ node {{ market shares }} }} {PAGE_INFO} }} orders(market: {market}, first: {OWN_PAGE}) {{ edges {{ node {{ {ORDER} }} }} {PAGE_INFO} }}{probe} }} }}"
    )
}

pub fn orders(user: &str, market: u32, cursor: &str) -> String {
    let order = order_fields();
    let ORDER = order.as_str();
    format!("query {{ me(user: \"{user}\") {{ orders(market: {market}, first: {OWN_PAGE}{}) {{ edges {{ node {{ {ORDER} }} }} {PAGE_INFO} }} }} }}", after(cursor))
}

/// The account's history over every market, newest first (Amendment 16, R3).
pub fn activity(user: &str, cursor: &str) -> String {
    let activity = activity_fields();
    let ACTIVITY = activity.as_str();
    format!("query {{ me(user: \"{user}\") {{ activity(first: {HISTORY_PAGE}{}) {{ edges {{ node {{ {ACTIVITY} }} }} {PAGE_INFO} }} }} }}", after(cursor))
}

pub fn history(user: &str, market: u32, cursor: &str) -> String {
    let activity = activity_fields();
    let ACTIVITY = activity.as_str();
    format!("query {{ me(user: \"{user}\") {{ history(market: {market}, first: {HISTORY_PAGE}{}) {{ edges {{ node {{ {ACTIVITY} }} }} {PAGE_INFO} }} }} }}", after(cursor))
}

// ---- answers ----

/// An answer's `data`, or the service's refusal in its words.
pub fn data(text: &[u8]) -> Result<Value> {
    let mut answer: Value = serde_json::from_slice(&keep_big(text)).map_err(|_| Error::new("the trade service did not answer a query"))?;
    if let Some(error) = answer["errors"].get(0) {
        return Err(Error::new(error["message"].as_str().unwrap_or("the trade service refused a query").to_string()));
    }
    Ok(answer["data"].take())
}

/// An answer's text with every BARE INTEGER OF MORE THAN 15 DIGITS put in
/// quotes, so that no reader makes a float of it (Amendment 5: the Rust
/// query service writes a u128 as a bare number of up to 39 digits, the
/// C++ one as a string; both are read as digits after this). Text inside
/// a JSON string is not touched; a number with a point or an exponent is
/// not an integer and is left.
pub fn keep_big(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 16);
    let mut at = 0;
    while at < text.len() {
        let c = text[at];
        if c == b'"' {
            // A string, to its closing quote.
            let from = at;
            at += 1;
            while at < text.len() && text[at] != b'"' {
                at += if text[at] == b'\\' { 2 } else { 1 };
            }
            at = (at + 1).min(text.len());
            out.extend_from_slice(&text[from..at]);
        } else if c.is_ascii_digit() || (c == b'-' && text.get(at + 1).is_some_and(|d| d.is_ascii_digit())) {
            let from = at;
            at += 1;
            while at < text.len() && (text[at].is_ascii_digit() || matches!(text[at], b'.' | b'e' | b'E' | b'+' | b'-')) {
                at += 1;
            }
            let token = &text[from..at];
            let integer = token.iter().skip(1).all(|d| d.is_ascii_digit());
            if integer && token.len() > 15 {
                out.push(b'"');
                out.extend_from_slice(token);
                out.push(b'"');
            } else {
                out.extend_from_slice(token);
            }
        } else {
            out.push(c);
            at += 1;
        }
    }
    out
}

/// An integer written as a number or as decimal digits (W4).
pub fn n64(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
}

pub fn n128(v: &Value) -> u128 {
    match v {
        Value::String(text) => wire::wide(text),
        other => other.as_u64().unwrap_or(0) as u128,
    }
}

fn signed(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
}

/// A side: the number, or its word.
pub fn side(v: &Value) -> u8 {
    match v {
        Value::String(word) => match word.to_ascii_lowercase().as_str() {
            "ask" | "sell" | "1" => 1,
            _ => 0,
        },
        Value::Bool(ask) => *ask as u8,
        other => (n64(other) & 1) as u8,
    }
}

/// An activity's kind: the number, or its word.
pub fn kind(v: &Value) -> u8 {
    // (Kind 9, a take that sold: Amendment 17, U1. A number is passed on as it is.)
    const WORDS: [&str; 10] = ["deposit", "withdraw", "create", "join", "leave", "place", "cancel", "claim", "take", "takesold"];
    match v {
        Value::String(word) => {
            let lower = word.to_ascii_lowercase();
            WORDS.iter().position(|w| *w == lower).map(|at| at as u8).or_else(|| lower.parse().ok()).unwrap_or(255)
        }
        other => n64(other) as u8,
    }
}

/// A connection's nodes, whether it has more, and the cursor to go on from.
pub fn connection(v: &Value) -> (Vec<&Value>, bool, String) {
    let nodes = v["edges"].as_array().map(|edges| edges.iter().map(|edge| &edge["node"]).collect()).unwrap_or_default();
    let info = &v["pageInfo"];
    (nodes, info["hasNextPage"].as_bool().unwrap_or(false), info["endCursor"].as_str().unwrap_or_default().to_string())
}

pub fn market_of(v: &Value) -> Option<crate::api::Market> {
    if !v.is_object() {
        return None;
    }
    Some(crate::fold::market_row(n64(&v["id"]) as u32, n64(&v["base"]) as u32, n64(&v["quote"]) as u32, [n64(&v["poolBase"]), n64(&v["poolQuote"]), n64(&v["shares"]), n64(&v["feeBase"]), n64(&v["feeQuote"])]))
}

/// A market's best price of a side as an answer has it (Amendment 16,
/// R4): `Price { m, x }`, or null for an empty side (then `m` is 0).
pub fn best_of(v: &Value) -> (u16, i8) {
    if v.is_object() {
        (n64(&v["m"]) as u16, signed(&v["x"]) as i8)
    } else {
        (0, 0)
    }
}

pub fn level_of(v: &Value) -> BookRow {
    BookRow {
        m: n64(&v["m"]) as u16,
        x: signed(&v["x"]) as i8,
        generation: n64(&v["generation"]) as u32,
        gen: Gen { r: n64(&v["remaining"]), s: n128(&v["shares"]), acc: n128(&v["acc"]), open: true },
    }
}

pub fn trade_of(v: &Value) -> crate::api::Trade {
    let text = |name: &str| n64(&v[name]).to_string();
    crate::api::Trade { market: n64(&v["market"]) as u32, side: side(&v["side"]), base: text("base"), quote: text("quote"), fee: text("fee"), pool_base: text("poolBase"), legs: n64(&v["legs"]) as u32, block: n64(&v["block"]).min(u32::MAX as u64) as u32, time: n64(&v["time"]).min(u32::MAX as u64) as u32 }
}

pub fn candle_of(v: &Value) -> crate::api::Candle {
    let text = |name: &str| n64(&v[name]).to_string();
    crate::api::Candle {
        start: n64(&v["start"]) as u32,
        open_quote: text("openQuote"),
        open_base: text("openBase"),
        high_quote: text("highQuote"),
        high_base: text("highBase"),
        low_quote: text("lowQuote"),
        low_base: text("lowBase"),
        close_quote: text("closeQuote"),
        close_base: text("closeBase"),
        volume_base: text("volumeBase"),
        volume_quote: text("volumeQuote"),
        trades: n64(&v["trades"]).min(u32::MAX as u64) as u32,
    }
}

pub fn order_of(v: &Value, market: u32) -> Held {
    let (taken, claimable) = (n64(&v["taken"]), n64(&v["claimable"]));
    Held {
        id: n64(&v["id"]),
        market: if v["market"].is_null() { market } else { n64(&v["market"]) as u32 },
        side: side(&v["side"]),
        m: n64(&v["m"]) as u16,
        x: signed(&v["x"]) as i8,
        generation: n64(&v["generation"]) as u32,
        s: n128(&v["shares"]),
        acc0: n128(&v["acc0"]),
        taken,
        remaining: n64(&v["remaining"]),
        earned: claimable.saturating_add(taken),
        // Amendment 7, G3: `open` is whether the order's generation is its level's open one.
        said_closed: v["open"].as_bool() == Some(false),
    }
}

pub fn activity_of(v: &Value) -> crate::api::Activity {
    let text = |name: &str| n64(&v[name]).to_string();
    crate::api::Activity { market: n64(&v["market"]) as u32, kind: kind(&v["kind"]), token: n64(&v["token"]) as u32, amount: text("amount"), base: text("base"), quote: text("quote"), fee: text("fee"), order: n64(&v["order"]), time: n64(&v["time"]).min(u32::MAX as u64) as u32, block: n64(&v["block"]).min(u32::MAX as u64) as u32 }
}
