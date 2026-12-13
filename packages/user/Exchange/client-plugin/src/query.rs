//! What the plugin asks its service, and how the answers read: the one
//! module that knows the query text and the shape of an answer. Nothing
//! else in the plugin, and nothing in a view, depends on either.

use crate::logic::{self, RawCandle, RawLevel};
use exchange_client_api::{Market, Token};
use serde_json::Value;

/// A token's details, as every query asks for them.
const TOKEN: &str = "id precision symbol issuer firm settings proxies mayProxy refused";
const MARKET: &str = "id baseLot quoteTick x y k lpSupply vaultBase vaultQuote debtBase debtQuote lendingBase lendingQuote maturity marginEnabled legacyUnsupported baseFunded quoteFunded baseToken{id precision symbol issuer firm settings proxies mayProxy refused} quoteToken{id precision symbol issuer firm settings proxies mayProxy refused}";
const PAGE_INFO: &str = "pageInfo{hasNextPage hasPreviousPage startCursor endCursor}";

/// A cursor in a query: only what a cursor may be made of gets there.
pub fn safe(cursor: &str) -> Result<&str, String> {
    if cursor.len() <= 64
        && cursor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/')
    {
        Ok(cursor)
    } else {
        Err("not a cursor".to_string())
    }
}

fn after(cursor: Option<&str>) -> Result<String, String> {
    Ok(match cursor.filter(|c| !c.is_empty()) {
        Some(c) => format!(r#", after:"{}""#, safe(c)?),
        None => String::new(),
    })
}

/// How far a list is read from one end: the page's size and the cursor.
pub struct Reach<'a> {
    pub first: u32,
    pub after: Option<&'a str>,
}

fn book_field(alias: &str, market: u64, bid: bool, reach: &Reach) -> Result<String, String> {
    Ok(format!(
        r#"{alias}: book(market:{market}, bid:{bid}, first:{}{}){{edges{{cursor node{{price outgoing active}}}} {PAGE_INFO}}}"#,
        reach.first,
        after(reach.after)?
    ))
}

/// A market and the first rows of both sides of its book: one query, so
/// that they are of one block.
pub fn open(market: u64, rows: u32) -> String {
    let reach = Reach {
        first: rows,
        after: None,
    };
    format!(
        r#"query{{market(id:{market}){{{MARKET}}} {} {}}}"#,
        book_field("bids", market, true, &reach).unwrap_or_default(),
        book_field("asks", market, false, &reach).unwrap_or_default()
    )
}

/// The user's history at the exchange, the newest first; `market` 0: of
/// every market.
pub fn history(user: &str, market: u64, reach: &Reach) -> Result<String, String> {
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("not an account".to_string());
    }
    let of = if market == 0 {
        String::new()
    } else {
        format!(", market:{market}")
    };
    Ok(format!(
        r#"query{{history(user:"{user}"{of}, first:{}{}){{edges{{cursor node{{eventId market kind side price amount other item time blockNum}}}} {PAGE_INFO}}}}}"#,
        reach.first,
        after(reach.after)?
    ))
}

/// A history row of an answer.
pub fn activity_of(v: &Value) -> logic::RawActivity {
    logic::RawActivity {
        id: v["eventId"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| n64(&v["eventId"]).to_string()),
        kind: n64(&v["kind"]) as u8,
        side: v["side"] == true,
        price: n64(&v["price"]),
        amount: n64(&v["amount"]),
        other: n64(&v["other"]),
        item: n64(&v["item"]),
        time: n64(&v["time"]),
        block: n64(&v["blockNum"]) as u32,
    }
}

/// The first rows of the list of markets, and `open`'s fields for one
/// market: one query, one block.
pub fn enter(market: u64, rows: u32, first: u32) -> String {
    let reach = Reach {
        first: rows,
        after: None,
    };
    format!(
        r#"query{{markets(first:{first}){{edges{{cursor node{{{MARKET}}}}} {PAGE_INFO}}} market(id:{market}){{{MARKET}}} {} {}}}"#,
        book_field("bids", market, true, &reach).unwrap_or_default(),
        book_field("asks", market, false, &reach).unwrap_or_default()
    )
}

pub fn book(market: u64, bid: bool, reach: &Reach) -> Result<String, String> {
    Ok(format!(
        "query{{{}}}",
        book_field("book", market, bid, reach)?
    ))
}

pub fn markets(reach: &Reach) -> Result<String, String> {
    Ok(format!(
        "query{{markets(first:{}{}){{edges{{cursor node{{{MARKET}}}}} {PAGE_INFO}}}}}",
        reach.first,
        after(reach.after)?
    ))
}

/// Several markets by their numbers, in one query (at most 100).
pub fn markets_by_id(ids: &[u64]) -> String {
    let fields: Vec<String> = ids
        .iter()
        .take(100)
        .map(|id| format!(r#"m{id}: market(id:{id}){{{MARKET}}}"#))
        .collect();
    format!("query{{{}}}", fields.join(" "))
}

pub fn trades(market: u64, reach: &Reach) -> Result<String, String> {
    Ok(format!(
        r#"query{{trades(market:{market}, first:{}{}){{edges{{cursor node{{eventId sellBase baseAmount quoteAmount time kind}}}} {PAGE_INFO}}}}}"#,
        reach.first,
        after(reach.after)?
    ))
}

pub fn candles(market: u64, interval: u32, reach: &Reach) -> Result<String, String> {
    Ok(format!(
        r#"query{{candles(market:{market}, interval:{interval}, first:{}{}){{edges{{cursor node{{time open high low close volume trades complete}}}} {PAGE_INFO}}}}}"#,
        reach.first,
        after(reach.after)?
    ))
}

/// The user's trading balances in some tokens, with each token's details.
pub fn funds(user: &str, tokens: &[u32]) -> Result<String, String> {
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("not an account".to_string());
    }
    let ids: Vec<String> = tokens.iter().map(u32::to_string).collect();
    let details: Vec<String> = tokens
        .iter()
        .map(|id| format!("t{id}: token(id:{id}){{{TOKEN}}}"))
        .collect();
    Ok(format!(
        r#"query{{funds(user:"{user}", tokenIds:[{}]){{token held opened frozen owed short}} {}}}"#,
        ids.join(","),
        details.join(" ")
    ))
}

/// Whether the exchange takes deposits of a token yet.
pub fn token_offered(id: u32) -> String {
    format!("query{{tokenOffered(id:{id}) token(id:{id}){{{TOKEN}}}}}")
}

/// A stretch of what the user's positions would pay.
pub fn claims(user: &str, first: u32, cursor: &str) -> Result<String, String> {
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("not an account".to_string());
    }
    // A claim's cursor has a colon in it: `o:7/1/90`.
    let after = if cursor.is_empty() {
        String::new()
    } else if cursor.len() <= 64
        && cursor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b':')
    {
        format!(r#", after:"{cursor}""#)
    } else {
        return Err("not a cursor".to_string());
    };
    Ok(format!(
        r#"query{{claims(user:"{user}", first:{first}{after}){{edges{{cursor node{{action market side price generation baseAmount quoteAmount}}}} {PAGE_INFO}}}}}"#
    ))
}

pub fn token(id: u32) -> String {
    format!("query{{token(id:{id}){{{TOKEN}}}}}")
}

/// One of the user's own lists. `user` is the host's word for who is
/// signed in (letters, digits and dashes).
pub fn own(list: &str, user: &str, market: u64, reach: &Reach) -> Result<String, String> {
    let fields = match list {
        "orders" => "market bid price remaining remainingBase proceeds status",
        "loans" => "market long price units collateralUnit faceUnit active claimableSurplus",
        "lenders" => "market base shares",
        "liquidity" => "market shares",
        "stops" => {
            "generation market sellBase trigger status remaining claimableInput claimableOutput"
        }
        _ => return Err("no such list".to_string()),
    };
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("not an account".to_string());
    }
    let within = if market > 0 && list != "stops" {
        format!(", market:{market}")
    } else {
        String::new()
    };
    Ok(format!(
        r#"query{{{list}(user:"{user}"{within}, first:{}{}){{edges{{cursor node{{{fields}}}}} {PAGE_INFO}}}}}"#,
        reach.first,
        after(reach.after)?
    ))
}

/// The first rows of all five of the user's lists, in one query (so that
/// they are of one block), with the figures the events are folded into.
pub fn own_all(user: &str, first: u32) -> Result<String, String> {
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("not an account".to_string());
    }
    let list = |name: &str, fields: &str| {
        format!(
            r#"{name}(user:"{user}", first:{first}){{edges{{node{{{fields}}}}} pageInfo{{hasNextPage}}}}"#
        )
    };
    Ok(format!(
        "query{{{} {} {} {} {}}}",
        list("orders", "market bid price generation shares debt levelOutgoing levelShares levelIndex active"),
        list("stops", "generation market sellBase trigger status claimableInput claimableOutput originalInput"),
        list("loans", "market long price generation units collateralUnit faceUnit active claimableSurplus"),
        list("lenders", "market base shares"),
        list("liquidity", "market shares"),
    ))
}

// ---- answers ----

/// An answer's `data`, or the service's word for why there is none.
pub fn data(answer: &str) -> Result<Value, String> {
    let mut value: Value =
        serde_json::from_str(answer).map_err(|e| format!("the exchange's answer: {e}"))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(error["message"]
            .as_str()
            .unwrap_or("the exchange refused the query")
            .to_string());
    }
    Ok(value["data"].take())
}

/// A number the service writes as digits in a string (or as a number).
pub fn num(v: &Value) -> u128 {
    match v {
        Value::String(s) => s.parse().unwrap_or(0),
        Value::Number(n) => n.as_u64().unwrap_or(0) as u128,
        _ => 0,
    }
}

pub fn n64(v: &Value) -> u64 {
    num(v).min(u64::MAX as u128) as u64
}

pub fn token_of(v: &Value) -> Token {
    let id = n64(&v["id"]) as u32;
    let symbol = v["symbol"].as_str().unwrap_or("");
    let issuer = v["issuer"].as_str().unwrap_or("").to_string();
    let (settings, proxies, may_proxy) = (
        n64(&v["settings"]) as u8,
        n64(&v["proxies"]) as u8,
        n64(&v["mayProxy"]) as u8,
    );
    // HOW A TOKEN IS CALLED IS THE WALLET'S WORD (`names`): its plugin's
    // label where it was learned. Until then, and where the wallet cannot
    // be asked, as this service names it: its symbol, or its number.
    let shown = crate::names::known(id).unwrap_or_else(|| {
        if symbol.is_empty() {
            format!("#{id}")
        } else {
            symbol.to_ascii_uppercase()
        }
    });
    Token {
        id,
        precision: n64(&v["precision"]).min(18) as u8,
        firm: v["firm"] == true,
        refused: v["refused"].as_str().unwrap_or("").to_string(),
        say: logic::issuer_say(&shown, &issuer, settings, proxies, may_proxy),
        terms_url: logic::terms_url(&issuer, symbol, id),
        proxied: may_proxy & 1 != 0,
        symbol: shown,
        issuer,
        note: crate::names::note(id),
    }
}

pub fn market_of(v: &Value, block: u32) -> Option<Market> {
    if !v.is_object() {
        return None;
    }
    let paused =
        v["legacyUnsupported"] == true || v["baseFunded"] == false || v["quoteFunded"] == false;
    Some(logic::finish(Market {
        id: n64(&v["id"]),
        base: token_of(&v["baseToken"]),
        quote: token_of(&v["quoteToken"]),
        base_lot: n64(&v["baseLot"]),
        quote_tick: n64(&v["quoteTick"]),
        x: n64(&v["x"]),
        y: n64(&v["y"]),
        k: num(&v["k"]).to_string(),
        lp_supply: n64(&v["lpSupply"]),
        vault_base: n64(&v["vaultBase"]),
        vault_quote: n64(&v["vaultQuote"]),
        debt_base: n64(&v["debtBase"]),
        debt_quote: n64(&v["debtQuote"]),
        lending_base: n64(&v["lendingBase"]),
        lending_quote: n64(&v["lendingQuote"]),
        maturity: n64(&v["maturity"]),
        margin_enabled: v["marginEnabled"] == true,
        funding_paused: paused,
        block,
        ..Market::default()
    }))
}

/// A connection's rows with their cursors, and its two "more" flags
/// (toward the list's end, toward its start).
pub struct Rows<'a> {
    pub rows: Vec<(&'a str, &'a Value)>,
    pub more: bool,
    pub more_before: bool,
}

pub fn rows(connection: &Value) -> Rows<'_> {
    Rows {
        rows: connection["edges"]
            .as_array()
            .map(|edges| {
                edges
                    .iter()
                    .map(|e| (e["cursor"].as_str().unwrap_or(""), &e["node"]))
                    .collect()
            })
            .unwrap_or_default(),
        more: connection["pageInfo"]["hasNextPage"] == true,
        more_before: connection["pageInfo"]["hasPreviousPage"] == true,
    }
}

pub fn level_of(v: &Value) -> RawLevel {
    RawLevel {
        price: n64(&v["price"]),
        outgoing: n64(&v["outgoing"]),
        active: v["active"] == true,
    }
}

pub fn candle_of(v: &Value) -> RawCandle {
    let text = |name: &str| num(&v[name]).to_string();
    RawCandle {
        time: n64(&v["time"]),
        open: text("open"),
        high: text("high"),
        low: text("low"),
        close: text("close"),
        volume: text("volume"),
        trades: n64(&v["trades"]),
        complete: v["complete"] == true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_names_what_it_asks_and_takes_only_a_cursor_for_a_cursor() {
        let q = open(7, 50);
        assert!(
            q.contains(r#"market(id:7)"#)
                && q.contains(r#"bids: book(market:7, bid:true, first:50)"#)
                && q.contains("asks: book")
        );
        let reach = Reach {
            first: 20,
            after: Some("64990"),
        };
        assert!(book(7, false, &reach)
            .unwrap()
            .contains(r#"bid:false, first:20, after:"64990""#));
        assert!(book(
            7,
            false,
            &Reach {
                first: 20,
                after: Some("\"){x}")
            }
        )
        .is_err());
        assert!(own(
            "orders",
            "alice",
            7,
            &Reach {
                first: 10,
                after: Some("7/1/64990")
            }
        )
        .unwrap()
        .contains(r#"orders(user:"alice", market:7, first:10, after:"7/1/64990")"#));
        assert!(own(
            "stops",
            "alice",
            7,
            &Reach {
                first: 10,
                after: None
            }
        )
        .unwrap()
        .contains(r#"stops(user:"alice", first:10)"#));
        assert!(own(
            "orders",
            "ali\"ce",
            0,
            &Reach {
                first: 10,
                after: None
            }
        )
        .is_err());
        assert!(own(
            "everything",
            "alice",
            0,
            &Reach {
                first: 10,
                after: None
            }
        )
        .is_err());
        assert!(markets_by_id(&[3, 9]).contains(r#"m3: market(id:3)"#));
    }

    #[test]
    fn an_answer_is_its_data_or_the_services_word() {
        assert_eq!(
            data(r#"{"errors":[{"message":"a market is its number"}]}"#),
            Err("a market is its number".to_string())
        );
        assert!(data("<html>").is_err());
        let d = data(r#"{"data":{"market":{"id":"7","baseLot":"10000","quoteTick":"1","x":"100000000","y":"650000000","k":"65000000000000000","lpSupply":"1000","marginEnabled":true,"legacyUnsupported":false,"baseFunded":true,"quoteFunded":false,"baseToken":{"id":2,"precision":8,"symbol":"btc"},"quoteToken":{"id":3,"precision":4,"symbol":""}}}}"#).unwrap();
        let m = market_of(&d["market"], 42).unwrap();
        assert_eq!(
            (m.id, m.pair.as_str(), m.price.as_str(), m.block),
            (7, "BTC/#3", "65,000", 42)
        );
        // One side's backing is not what it should be: no new funds.
        assert!(m.funding_paused && m.mode == "Funding paused");
        assert_eq!(m.k, "65000000000000000");
        assert!(market_of(&Value::Null, 1).is_none());
    }

    #[test]
    fn a_connections_rows_come_with_their_cursors() {
        let d: Value = serde_json::from_str(r#"{"edges":[{"cursor":"5","node":{"price":"64990","outgoing":"194970","active":true}}],"pageInfo":{"hasNextPage":true,"hasPreviousPage":false}}"#).unwrap();
        let r = rows(&d);
        assert!(r.more && !r.more_before);
        assert_eq!(r.rows[0].0, "5");
        assert_eq!(
            level_of(r.rows[0].1),
            RawLevel {
                price: 64990,
                outgoing: 194970,
                active: true
            }
        );
        assert!(rows(&Value::Null).rows.is_empty());
    }
}
