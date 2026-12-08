//! The market's figures as a person reads them: what the query service
//! answered, in the plugin's views. No node here: tested natively.

use crate::api::{ClaimView, Entry, FundView, MarketView, Point, PositionView, QuoteView, SettlementView, WithdrawView, LONG_WORDS, SHORT_WORDS};
use serde_json::Value;

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn number(value: &Value) -> u64 {
    value.as_u64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(0)
}

/// `units` of something with `places` decimal places.
pub fn decimal(units: u64, places: u8) -> String {
    if places == 0 {
        return units.to_string();
    }
    let scale = 10u64.pow(places as u32);
    format!("{}.{:0width$}", units / scale, units % scale, width = places as usize)
}

/// An amount as typed ("1.5", ".5", "1,000") in whole units of its
/// smallest part. Refuses what is not a number, more places than the
/// amount has, and nothing at all.
pub fn typed(text: &str, places: u8) -> Result<u64, ()> {
    let clean: String = text.trim().chars().filter(|c| *c != ',' && *c != '_').collect();
    let (whole, part) = clean.split_once('.').unwrap_or((&clean, ""));
    if (whole.is_empty() && part.is_empty()) || part.len() > places as usize || !whole.chars().chain(part.chars()).all(|c| c.is_ascii_digit()) {
        return Err(());
    }
    let whole: u64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| ())? };
    let mut fraction: u64 = if part.is_empty() { 0 } else { part.parse().map_err(|_| ())? };
    for _ in part.len()..places as usize {
        fraction *= 10;
    }
    whole.checked_mul(10u64.pow(places as u32)).and_then(|w| w.checked_add(fraction)).ok_or(())
}

/// Parts per million as a percentage: "12.50%".
pub fn percent(ppm: u64) -> String {
    format!("{}.{:02}%", ppm / 10_000, ppm % 10_000 / 100)
}

/// A fee in ppm: "3%", "0.25%", "none".
pub fn fee(ppm: u64) -> String {
    if ppm == 0 {
        return "none".to_string();
    }
    let text = format!("{}.{:04}", ppm / 10_000, ppm % 10_000);
    format!("{}%", text.trim_end_matches('0').trim_end_matches('.'))
}

/// Blocks as a span of time (a block is a second): "12 days", "5 hours".
pub fn span(blocks: u64) -> String {
    let one = |n: u64, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match blocks {
        0 => "now".to_string(),
        b if b < 120 => one(b, "second"),
        b if b < 3_600 => one(b / 60, "minute"),
        b if b < 86_400 => one(b / 3_600, "hour"),
        b => one(b / 86_400, "day"),
    }
}

/// The billing token's name: its symbol in capitals, or its number.
pub fn token_name(token: &Value) -> String {
    match token["symbol"].as_str() {
        Some(symbol) if !symbol.is_empty() => symbol.to_uppercase(),
        _ => format!("#{}", number(&token["id"])),
    }
}

pub fn market(m: &Value) -> MarketView {
    let blocks_left = number(&m["blocksLeft"]) as u32;
    let due = m["settlementDue"].as_bool().unwrap_or(false);
    MarketView {
        started: m["started"].as_bool().unwrap_or(false),
        token: token_name(&m["token"]),
        token_id: number(&m["token"]["id"]) as u32,
        token_places: number(&m["token"]["precision"]) as u8,
        block: number(&m["block"]) as u32,
        index: text(&m["index"]),
        spot: text(&m["spot"]),
        index_window: span(number(&m["indexWindowBlocks"])),
        cap: text(&m["cap"]),
        period: number(&m["period"]) as u32,
        period_end: number(&m["periodEnd"]) as u32,
        blocks_left,
        ends_in: if due { "over: the next action settles it".to_string() } else { span(blocks_left as u64) },
        settlement_due: due,
        long_price: text(&m["longPrice"]),
        short_price: text(&m["shortPrice"]),
        pool_value: text(&m["poolValue"]),
        pool_tokens: text(&m["poolTokens"]),
        pool_long: text(&m["poolLong"]),
        pool_short: text(&m["poolShort"]),
        open_long: text(&m["openLong"]),
        open_short: text(&m["openShort"]),
        fees_earned: text(&m["feesEarned"]),
        fees_30d: text(&m["fees30d"]),
        fee: fee(number(&m["feePpm"])),
        pair_fee: fee(number(&m["pairFeePpm"])),
        index_units: number(&m["indexUnits"]),
        long_price_units: number(&m["longPriceUnits"]),
        cap_units: number(&m["capUnits"]),
    }
}

fn side_words(long: bool) -> &'static str {
    if long {
        LONG_WORDS
    } else {
        SHORT_WORDS
    }
}

pub fn quote(q: &Value, long: bool, buy: bool, units: u64, token: &str) -> QuoteView {
    let possible = q["possible"].as_bool().unwrap_or(false);
    let amount = decimal(units, 6);
    let sentence = if possible {
        format!(
            "{} {amount} MB of {} {} {} {token}, the pool's fee of {} {token} included: {} {token} a MB. The pool's price for it goes from {} to {}.",
            if buy { "Buying" } else { "Selling" },
            &side_words(long)[2..],
            if buy { "costs" } else { "pays" },
            text(&q["tokens"]),
            text(&q["fee"]),
            text(&q["averagePrice"]),
            text(if long { &q["priceBefore"] } else { &q["shortPriceBefore"] }),
            text(if long { &q["priceAfter"] } else { &q["shortPriceAfter"] }),
        )
    } else {
        text(&q["reason"])
    };
    QuoteView {
        possible,
        reason: text(&q["reason"]),
        amount,
        tokens: text(&q["tokens"]),
        fee: text(&q["fee"]),
        collateral: text(&q["collateral"]),
        average_price: text(&q["averagePrice"]),
        price_before: text(&q["priceBefore"]),
        price_after: text(&q["priceAfter"]),
        short_price_before: text(&q["shortPriceBefore"]),
        short_price_after: text(&q["shortPriceAfter"]),
        sentence,
        tokens_units: number(&q["tokensUnits"]),
    }
}

pub fn fund(q: &Value, amount: &str, token: &str) -> FundView {
    let possible = q["possible"].as_bool().unwrap_or(false);
    let (before, after) = (percent(number(&q["partBeforePpm"])), percent(number(&q["partAfterPpm"])));
    FundView {
        possible,
        reason: text(&q["reason"]),
        amount: amount.to_string(),
        sentence: if possible {
            format!(
                "Putting {amount} {token} into the pool takes your part of it from {before} to {after}, worth {} {token}. The pool makes {} MB of pairs from it, offers the claim that gains when disk gets dearer (LONG) and keeps the other.",
                text(&q["valueAfter"]),
                text(&q["pairsMade"]),
            )
        } else {
            text(&q["reason"])
        },
        part_before: before,
        part_after: after,
        value_before: text(&q["valueBefore"]),
        value_after: text(&q["valueAfter"]),
        pairs_made: text(&q["pairsMade"]),
    }
}

pub fn withdraw(q: &Value, token: &str) -> WithdrawView {
    let possible = q["possible"].as_bool().unwrap_or(false);
    let (long, short) = (number(&q["longInKindUnits"]), number(&q["shortInKindUnits"]));
    let in_kind = match (long, short) {
        (0, 0) => String::new(),
        (_, 0) => format!(" and {} MB of {}, worth {} {token} at the pool's price", text(&q["longInKind"]), &LONG_WORDS[2..], text(&q["inKindValue"])),
        _ => format!(" and {} MB of {}, worth {} {token} at the pool's price", text(&q["shortInKind"]), &SHORT_WORDS[2..], text(&q["inKindValue"])),
    };
    WithdrawView {
        possible,
        reason: text(&q["reason"]),
        tokens: text(&q["tokens"]),
        long_in_kind: text(&q["longInKind"]),
        short_in_kind: text(&q["shortInKind"]),
        in_kind_value: text(&q["inKindValue"]),
        part_after: percent(number(&q["partAfterPpm"])),
        value_after: text(&q["valueAfter"]),
        sentence: if possible { format!("Taking it out pays {} {token}{in_kind}.", text(&q["tokens"])) } else { text(&q["reason"]) },
    }
}

fn claim(c: &Value) -> ClaimView {
    let sign = if c["gainNegative"].as_bool().unwrap_or(false) { "-" } else { "+" };
    ClaimView {
        amount: text(&c["units"]),
        average_cost: text(&c["averageCost"]),
        cost: text(&c["cost"]),
        value: text(&c["value"]),
        value_at_index: text(&c["valueAtIndex"]),
        gain: format!("{sign}{}", text(&c["gain"])),
        held: number(&c["unitsUnits"]) > 0,
    }
}

pub fn position(p: &Value) -> PositionView {
    let (value, cost) = (number(&p["shareValueUnits"]), number(&p["shareCostUnits"]));
    // The gain so far in the token's places: the value's text says how many.
    let places = text(&p["shareValue"]).split_once('.').map_or(0, |(_, part)| part.len()) as u8;
    PositionView {
        signed_in: true,
        funds: text(&p["funds"]),
        long: claim(&p["long"]),
        short: claim(&p["short"]),
        part: percent(number(&p["partPpm"])),
        share_value: text(&p["shareValue"]),
        share_cost: text(&p["shareCost"]),
        share_gain: format!("{}{}", if value < cost { "-" } else { "+" }, decimal(value.abs_diff(cost), places)),
        funds_the_pool: number(&p["shares"]) > 0,
        unsettled: number(&p["unsettled"]) as u32,
        settlement_payment: text(&p["settlementPayment"]),
        cost_known: p["costKnown"].as_bool().unwrap_or(false),
        shares: number(&p["shares"]).to_string(),
    }
}

pub fn point(p: &Value) -> Point {
    Point {
        time: number(&p["time"]) as u32,
        block: number(&p["block"]) as u32,
        period: number(&p["period"]) as u32,
        index: text(&p["index"]),
        cap: text(&p["cap"]),
        long_price: text(&p["longPrice"]),
        short_price: text(&p["shortPrice"]),
        index_units: number(&p["indexUnits"]),
        cap_units: number(&p["capUnits"]),
        long_price_units: number(&p["longPriceUnits"]),
        pool_value_units: number(&p["poolValueUnits"]),
        fees_units: number(&p["feesUnits"]),
    }
}

pub fn settlement(s: &Value) -> SettlementView {
    let kept = percent(number(&s["keptPpm"]));
    SettlementView {
        period: number(&s["period"]) as u32,
        block: number(&s["block"]) as u32,
        time: number(&s["time"]) as u32,
        index: text(&s["index"]),
        cap: text(&s["cap"]),
        cap_next: text(&s["capNext"]),
        long_worth: text(&s["longWorth"]),
        short_worth: text(&s["shortWorth"]),
        sentence: format!(
            "Period {} ended with the price of disk at {} a MB (cap {}). {kept} of every claim was held on; the rest was paid: {} a MB to claims that gain when disk gets dearer (LONG), {} to those that gain when it gets cheaper (SHORT).",
            number(&s["period"]),
            text(&s["index"]),
            text(&s["cap"]),
            text(&s["longPaid"]),
            text(&s["shortPaid"]),
        ),
        kept,
        long_paid: text(&s["longPaid"]),
        short_paid: text(&s["shortPaid"]),
        index_units: number(&s["indexUnits"]),
    }
}

/// A movement as a sentence.
pub fn entry(e: &Value, token: &str) -> Entry {
    let kind = text(&e["kind"]);
    let units = number(&e["units"]);
    let mb = decimal(units, 6);
    let tokens = text(&e["tokens"]);
    let (long, short) = (&LONG_WORDS[2..], &SHORT_WORDS[2..]);
    let sentence = match kind.as_str() {
        "make" => format!("Made {mb} MB of pairs for {tokens} {token}"),
        "unmake" => format!("Unmade {mb} MB of pairs for {tokens} {token}"),
        "buyLong" => format!("Bought {mb} MB of {long} for {tokens} {token}"),
        "sellLong" => format!("Sold {mb} MB of {long} for {tokens} {token}"),
        "buyShort" => format!("Bought {mb} MB of {short} for {tokens} {token}"),
        "sellShort" => format!("Sold {mb} MB of {short} for {tokens} {token}"),
        "fund" => format!("Put {tokens} {token} into the pool"),
        "withdraw" => format!("Took {tokens} {token} out of the pool"),
        "longInKind" => format!("Received {mb} MB of {long} from the pool, worth {tokens} {token}"),
        "shortInKind" => format!("Received {mb} MB of {short} from the pool, worth {tokens} {token}"),
        "settledLong" => format!("Period {} settled: {mb} MB of {long} were paid {tokens} {token}", number(&e["period"])),
        "settledShort" => format!("Period {} settled: {mb} MB of {short} were paid {tokens} {token}", number(&e["period"])),
        "subsidy" => format!("Put {tokens} {token} of the network's fees into the pool"),
        other => other.to_string(),
    };
    Entry {
        id: text(&e["id"]),
        kind,
        sentence,
        tokens,
        fee: text(&e["fee"]),
        price: text(&e["price"]),
        period: number(&e["period"]) as u32,
        block: number(&e["block"]) as u32,
        time: number(&e["time"]) as u32,
    }
}
