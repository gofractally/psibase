//! The exchange's arithmetic for people: amounts and prices as text, a
//! book's running totals, a bar's label. Integers end to end; nothing
//! here is a float, and nothing here asks anybody anything.
//!
//! These are the web page's rules (`ui/src/amounts.js`, `order-book.js`,
//! `market-policy.js`), written once here so that every view shows the
//! same figures.

use exchange_client_api::{
    Candle, Draft, Level, Loan, Market, Order, RowAction, Share, Shown, Stop, Token, Trade,
};

/// An amount of `precision` decimal places as people read it: thousands
/// grouped, at most `places` decimals, trailing zeros dropped.
pub fn decimal(value: u128, precision: u8, places: u8) -> String {
    let scale = 10u128.pow(precision as u32);
    let whole = (value / scale).to_string();
    let mut grouped = String::with_capacity(whole.len() + whole.len() / 3);
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let fraction = format!("{:0>width$}", value % scale, width = precision as usize);
    let fraction = fraction[..(places.min(precision) as usize)].trim_end_matches('0');
    if fraction.is_empty() {
        grouped
    } else {
        format!("{grouped}.{fraction}")
    }
}

/// An amount of a token, with all its decimals.
pub fn amount(value: u128, token: &Token) -> String {
    decimal(value, token.precision, token.precision)
}

/// An amount of a token with its symbol; empty for nothing.
pub fn with_symbol(value: u128, token: &Token) -> String {
    if value == 0 {
        String::new()
    } else {
        format!("{} {}", amount(value, token), token.symbol)
    }
}

/// A price in ticks as quote per base, in the quote token's smallest
/// unit per whole base token.
pub fn price_atoms(ticks: u128, market: &Market) -> u128 {
    if market.base_lot == 0 {
        return 0;
    }
    ticks * market.quote_tick as u128 * 10u128.pow(market.base.precision as u32)
        / market.base_lot as u128
}

/// A price in ticks as people read it.
pub fn price_text(ticks: u128, market: &Market) -> String {
    decimal(
        price_atoms(ticks, market),
        market.quote.precision,
        market.quote.precision.min(6),
    )
}

/// The relay's price: quote per base.
pub fn relay_price(market: &Market) -> String {
    if market.x == 0 {
        return "—".to_string();
    }
    let p = market.y as u128 * 10u128.pow(market.base.precision as u32) / market.x as u128;
    decimal(p, market.quote.precision, market.quote.precision.min(4))
}

/// The relay's price in ticks, rounded down.
pub fn relay_ticks(market: &Market) -> u64 {
    let per = market.x as u128 * market.quote_tick as u128;
    if per == 0 {
        return 0;
    }
    (market.y as u128 * market.base_lot as u128 / per).min(u64::MAX as u128) as u64
}

/// An amount of a token with its symbol, zero too: `0 USD`.
pub fn held_text(value: u128, token: &Token) -> String {
    format!("{} {}", amount(value, token), token.symbol)
}

/// Why a market takes no new credit (a margin loan, lending); empty: it does.
pub fn no_credit(margin_enabled: bool, paused: bool) -> &'static str {
    if paused {
        "This market takes nothing new: the issuer of one of its tokens took from, froze or cancelled what the market holds. What is open can be closed; the other token is paid whole."
    } else if !margin_enabled {
        "This market takes no credit."
    } else {
        ""
    }
}

/// The token ledger's words where an account that has not accepted a
/// token would be paid it into its own balance.
pub const NOT_ACCEPTED: &str = "the account has not accepted this token";
/// The token ledger's words for a token its issuer cancelled.
pub const CANCELLED: &str = "this token is cancelled";

thread_local! {
    /// The address of this app's own site, where a view said it (`at`).
    static ORIGIN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// A view says where it is: `https://exchange.<network>[:port]`.
pub fn set_origin(origin: &str) {
    let fine = origin.split_once("//").is_some_and(|(scheme, rest)| {
        (scheme == "https:" || scheme == "http:") && rest.contains('.') && !rest.contains('/')
    });
    ORIGIN.with(|o| {
        *o.borrow_mut() = if fine {
            origin.to_string()
        } else {
            String::new()
        }
    });
}

/// THE ONE PLACE A TOKEN'S TERMS ADDRESS IS MADE: every issuer serves its
/// token's terms at `https://<issuer>.<network>/token/<symbol|number>/terms`
/// (the contract in words, with Accept and Reject). The network is this
/// app's own, taken from the address a view gave (`at`): the issuer's name
/// in place of this app's. Where no view said, the site and the path
/// (`btc-issuer /token/btc/terms`). Empty where the issuer is not known.
pub fn terms_url(issuer: &str, symbol: &str, id: u32) -> String {
    if issuer.is_empty() {
        return String::new();
    }
    let name = if symbol.is_empty() || symbol.starts_with('#') {
        id.to_string()
    } else {
        symbol.to_ascii_lowercase()
    };
    let path = format!("/token/{name}/terms");
    ORIGIN.with(|o| {
        match o.borrow().split_once("//").and_then(|(scheme, rest)| {
            rest.split_once('.')
                .map(|(_, network)| (scheme.to_string(), network.to_string()))
        }) {
            Some((scheme, network)) => format!("{scheme}//{issuer}.{network}{path}"),
            None => format!("{issuer} {path}"),
        }
    })
}

/// WHAT A TOKEN'S ISSUER HAS A SAY OVER, as a market says it of each of
/// its tokens: from the token ledger's record (`settings`: 1 it gave up
/// taking, 2 freezing, 4 cancelling, 16 it reads everything; `proxies` and
/// `may_proxy`: 1 transfers, 2 who holds it, 4 set-up, 8 reads). Stated,
/// not judged.
pub fn issuer_say(symbol: &str, issuer: &str, settings: u8, proxies: u8, may_proxy: u8) -> String {
    let mut can = Vec::new();
    for (bit, what) in [
        (1, "take it from any address"),
        (2, "freeze addresses"),
        (4, "cancel the token"),
    ] {
        if settings & bit == 0 {
            can.push(what);
        }
    }
    if settings & 16 != 0 {
        can.push("read every balance");
    }
    let groups = |mask: u8| -> Vec<&'static str> {
        [
            (1, "transfers"),
            (2, "who may hold it"),
            (4, "set-up"),
            (8, "balances"),
        ]
        .into_iter()
        .filter(|(bit, _)| mask & bit != 0)
        .map(|(_, what)| what)
        .collect()
    };
    let (now, later) = (groups(proxies), groups(may_proxy & !proxies));
    let who = if issuer.is_empty() {
        "its issuer".to_string()
    } else {
        format!("its issuer {issuer}")
    };
    let mut said = if can.is_empty() {
        format!("{symbol}: {who} has given up taking, freezing and cancelling")
    } else {
        format!("{symbol}: {who} can {}", list(&can))
    };
    if !now.is_empty() {
        said.push_str(&format!("; its contract answers for {}", list(&now)));
    }
    if !later.is_empty() {
        said.push_str(&format!(
            "; its contract may come to answer for {}",
            list(&later)
        ));
    }
    said
}

fn list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What a ticket says where the user has not accepted a token's terms, and
/// what its link says. `rejected`: the user rejected them.
pub fn accept_to_trade(token: &Token, rejected: bool) -> (String, String) {
    if rejected {
        (format!("You rejected {0}'s terms. A market of {0} is traded only by accounts that accepted them.", token.symbol), format!("{}'s terms", token.symbol))
    } else {
        (
            format!("Accept {0}'s terms to trade it.", token.symbol),
            format!("Read and accept {}'s terms", token.symbol),
        )
    }
}

/// What a withdrawal says that the token ledger refused because the user
/// has not accepted the token: where its terms are. Nothing was moved.
pub fn accept_to_withdraw(token: &Token) -> String {
    format!("{0} goes to your wallet once you have accepted its terms: {1}. Nothing was moved: it is still in your trading balance.", token.symbol, token.terms_url)
}

/// Why a ticket in a token the exchange does not take up cannot be sent.
pub fn not_held_text(token: &Token) -> String {
    format!(
        "{} was cancelled by its issuer: the exchange does not take it up.",
        token.symbol
    )
}

/// What a trading balance says beside its figure where something is not
/// as usual: frozen, owed, written down.
pub fn held_note(token: &Token, frozen: bool, owed: u64, short: u64) -> String {
    let mut said = String::new();
    if frozen {
        said.push_str(" · frozen by the token's issuer");
    }
    if owed > 0 {
        said.push_str(&format!(
            " · {} kept for you by a market (Collect proceeds)",
            with_symbol(owed as u128, token)
        ));
    }
    if short > 0 {
        said.push_str(&format!(
            " · {} taken from a market by the token's issuer: owed to you if it is paid back",
            with_symbol(short as u128, token)
        ));
    }
    said
}

/// The spread as a view shows it, and its two parts.
pub fn set_spread(market: &mut Market, spread: String, percent: String) {
    market.spread_text = if spread.is_empty() {
        "—".to_string()
    } else {
        format!("{spread} {} · {percent}", market.quote.symbol)
    };
    market.spread = spread;
    market.spread_percent = percent;
}

/// What a market takes: the web page's `creditStatus`.
pub fn mode(margin_enabled: bool, paused: bool) -> &'static str {
    if paused {
        "Funding paused"
    } else if margin_enabled {
        "Margin enabled"
    } else {
        "Spot only"
    }
}

/// Fills in what follows from a market's stored figures.
pub fn finish(mut market: Market) -> Market {
    market.pair = format!("{}/{}", market.base.symbol, market.quote.symbol);
    market.min_size = amount(market.base_lot as u128, &market.base);
    market.price_step = price_text(1, &market);
    market.base_liquidity = amount(market.x as u128, &market.base);
    market.quote_liquidity = amount(market.y as u128, &market.quote);
    market.price = relay_price(&market);
    market.price_ticks = relay_ticks(&market);
    market.mode = mode(market.margin_enabled, market.funding_paused).to_string();
    market.vault_base_text = format!(
        "{} {}",
        amount(market.vault_base as u128, &market.base),
        market.base.symbol
    );
    market.vault_quote_text = format!(
        "{} {}",
        amount(market.vault_quote as u128, &market.quote),
        market.quote.symbol
    );
    market.maturity_text = if market.maturity > 0 {
        bar_label(market.maturity, 86_400)
    } else {
        String::new()
    };
    market.price_precision =
        (market.quote.precision as i32 + 18 - market.base.precision as i32).clamp(0, 36) as u8;
    market.rules_text = format!(
        "Min {} {} · price step {} {}",
        market.min_size, market.base.symbol, market.price_step, market.quote.symbol
    );
    market.base_reserve_text = held_text(market.x as u128, &market.base);
    market.quote_reserve_text = held_text(market.y as u128, &market.quote);
    market.no_credit = no_credit(market.margin_enabled, market.funding_paused).to_string();
    let (spread, percent) = (
        std::mem::take(&mut market.spread),
        std::mem::take(&mut market.spread_percent),
    );
    set_spread(&mut market, spread, percent);
    market
}

/// One stored level of a book, as the node gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLevel {
    pub price: u64,
    pub outgoing: u64,
    pub active: bool,
}

/// A side of a book from its best price, with running totals: only what
/// can be executed (whole lots of levels that are active) is depth.
pub fn depth(levels: &[RawLevel], market: &Market, bid: bool) -> Vec<Level> {
    let lot = market.base_lot as u128;
    let (mut total_base, mut total_quote) = (0u128, 0u128);
    let mut rows = Vec::new();
    for level in levels.iter().filter(|l| l.active && l.outgoing > 0) {
        let per_lot = level.price as u128 * market.quote_tick as u128;
        if per_lot == 0 || lot == 0 {
            continue;
        }
        let lots = if bid {
            level.outgoing as u128 / per_lot
        } else {
            level.outgoing as u128 / lot
        };
        let size = lots * lot;
        total_base += size;
        total_quote += lots * per_lot;
        rows.push(Level {
            market: market.id,
            bid,
            price_ticks: level.price,
            price: price_text(level.price as u128, market),
            size: size.min(u64::MAX as u128) as u64,
            size_text: decimal(size, market.base.precision, market.base.precision.min(6)),
            total_base: total_base.min(u64::MAX as u128) as u64,
            total_base_text: decimal(
                total_base,
                market.base.precision,
                market.base.precision.min(6),
            ),
            total_quote_text: decimal(
                total_quote,
                market.quote.precision,
                market.quote.precision.min(2),
            ),
        });
    }
    rows
}

/// The best ask less the best bid, as a price and in percent of their
/// middle; empty where a side has nothing or the book is crossed.
pub fn spread(best_bid: Option<u64>, best_ask: Option<u64>, market: &Market) -> (String, String) {
    let (Some(bid), Some(ask)) = (best_bid, best_ask) else {
        return (String::new(), String::new());
    };
    if ask < bid || ask as u128 + bid as u128 == 0 {
        return (String::new(), String::new());
    }
    let difference = (ask - bid) as u128;
    let scaled = difference * 2 * 1_000_000 / (ask as u128 + bid as u128);
    (
        price_text(difference, market),
        format!("{}%", decimal(scaled, 4, 4)),
    )
}

/// `HH:MM:SS` of an ISO time (`2026-11-21T06:00:00.000000Z`).
pub fn clock(time: &str) -> String {
    time.get(11..19)
        .filter(|t| t.as_bytes().get(2) == Some(&b':'))
        .unwrap_or("")
        .to_string()
}

pub fn trade(
    id: u64,
    sell: bool,
    base: u128,
    quote: u128,
    time: &str,
    kind: &str,
    market: &Market,
) -> Trade {
    let price = if base == 0 {
        0
    } else {
        quote * 10u128.pow(market.base.precision as u32) / base
    };
    Trade {
        id,
        sell,
        price: decimal(price, market.quote.precision, market.quote.precision.min(6)),
        size: decimal(base, market.base.precision, market.base.precision.min(6)),
        time: Some(clock(time))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format!("#{id}")),
        kind: kind.to_string(),
    }
}

/// Days since 1970 as a date.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    (
        yoe + era * 400 + if m <= 2 { 1 } else { 0 },
        m as u32,
        d as u32,
    )
}

/// A bar's start as people read it, in UTC: a time for bars shorter than
/// an hour, a day and an hour for hourly ones, a date for daily ones.
pub fn bar_label(seconds: u64, interval: u32) -> String {
    let (y, m, d) = civil((seconds / 86_400) as i64);
    let (h, min, s) = (seconds % 86_400 / 3600, seconds % 3600 / 60, seconds % 60);
    if interval >= 86_400 {
        format!("{y:04}-{m:02}-{d:02}")
    } else if interval >= 3600 {
        format!("{m:02}-{d:02} {h:02}:{min:02}")
    } else {
        format!("{h:02}:{min:02}:{s:02}")
    }
}

/// A bar as the node gave it (prices are digits scaled by 10^18).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawCandle {
    pub time: u64,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub trades: u64,
    pub complete: bool,
}

/// Bars in the order of time, each marked where the time before it had
/// no trades. A bar whose figures are not what a bar's are is refused:
/// nothing is drawn from a page that does not hold together.
pub fn candles(
    mut raw: Vec<RawCandle>,
    interval: u32,
    market: &Market,
) -> Result<Vec<Candle>, String> {
    raw.sort_by_key(|c| c.time);
    let mut bars: Vec<Candle> = Vec::with_capacity(raw.len());
    for c in raw {
        let figure = |text: &str| text.parse::<u128>().ok().filter(|v| *v > 0);
        let (Some(open), Some(high), Some(low), Some(close)) = (
            figure(&c.open),
            figure(&c.high),
            figure(&c.low),
            figure(&c.close),
        ) else {
            return Err("a bar's price is not a number".to_string());
        };
        if high < open
            || high < close
            || low > open
            || low > close
            || interval == 0
            || c.time % interval as u64 != 0
        {
            return Err("a bar's prices or its time do not hold together".to_string());
        }
        if bars.last().is_some_and(|before| before.time == c.time) {
            return Err("two bars of one time".to_string());
        }
        let volume = c.volume.parse::<u128>().unwrap_or(0);
        let gap = bars
            .last()
            .is_some_and(|before| c.time - before.time > interval as u64);
        let price = |v: u128| decimal(v, market.price_precision, market.price_precision.min(8));
        bars.push(Candle {
            time: c.time,
            close_text: price(close),
            open_text: price(open),
            high_text: price(high),
            low_text: price(low),
            open: c.open,
            high: c.high,
            low: c.low,
            close: c.close,
            volume_text: decimal(volume, market.base.precision, market.base.precision.min(6)),
            volume: c.volume,
            trades: c.trades,
            complete: c.complete,
            gap,
            label: bar_label(c.time, interval),
        });
    }
    Ok(bars)
}

/// A draft about one row: its market, side, price and what is owned.
fn row_draft(kind: &str, market: u64, side: bool, ticks: u64, owned: u64) -> Draft {
    Draft {
        kind: kind.to_string(),
        market,
        side,
        ticks,
        owned,
        ..Draft::default()
    }
}

fn row_action(label: &str, primary: bool, form: bool, draft: Draft) -> RowAction {
    RowAction {
        label: label.to_string(),
        primary,
        form,
        draft,
    }
}

/// Texts joined by ` · `, the empty ones left out.
fn joined(parts: &[String]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `partially_filled` as a status reads: `Partially filled`.
pub fn status_text(status: &str) -> String {
    let words = status.replace('_', " ");
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

pub fn order(
    market: &Market,
    bid: bool,
    price: u64,
    remaining: u128,
    remaining_base: u128,
    proceeds: u128,
    status: &str,
) -> Order {
    let (offered, earned) = if bid {
        (&market.quote, &market.base)
    } else {
        (&market.base, &market.quote)
    };
    let mut order = order_figures(
        market,
        bid,
        price,
        remaining,
        remaining_base,
        proceeds,
        status,
        offered,
        earned,
    );
    let amount = joined(&[
        if order.remaining.is_empty() {
            String::new()
        } else {
            format!("{} remaining", order.remaining)
        },
        if order.proceeds.is_empty() {
            String::new()
        } else {
            format!("earned {}", order.proceeds)
        },
    ]);
    // A filled order has nothing left to cancel; its proceeds are put forward.
    let filled = status == "filled";
    let mut actions = Vec::new();
    if !filled {
        actions.push(row_action(
            "Cancel",
            false,
            false,
            row_draft("cancel", market.id, bid, price, 0),
        ));
    }
    actions.push(row_action(
        "Receive proceeds",
        filled,
        false,
        row_draft("settle", market.id, bid, price, 0),
    ));
    order.shown = Shown {
        what: format!(
            "{} {}",
            if bid { "Buy" } else { "Sell" },
            market.base.symbol
        ),
        detail: "Limit".to_string(),
        amount: if amount.is_empty() {
            status_text(status)
        } else {
            amount
        },
        status: status_text(status),
        actions,
    };
    order
}

#[allow(clippy::too_many_arguments)]
fn order_figures(
    market: &Market,
    bid: bool,
    price: u64,
    remaining: u128,
    remaining_base: u128,
    proceeds: u128,
    status: &str,
    offered: &Token,
    earned: &Token,
) -> Order {
    Order {
        market: market.id,
        pair: market.pair.clone(),
        bid,
        price_ticks: price,
        price: price_text(price as u128, market),
        remaining: if remaining_base > 0 {
            format!(
                "{} {}",
                amount(remaining_base, &market.base),
                market.base.symbol
            )
        } else {
            with_symbol(remaining, offered)
        },
        proceeds: with_symbol(proceeds, earned),
        status: status.to_string(),
        reserved: remaining.min(u64::MAX as u128) as u64,
        reserved_token: offered.id,
        shown: Shown::default(),
    }
}

pub fn stop(
    market: &Market,
    generation: u64,
    sell: bool,
    trigger: u64,
    status: &str,
    remaining: u128,
    refund: u128,
    output: u128,
) -> Stop {
    let (input, out) = if sell {
        (&market.base, &market.quote)
    } else {
        (&market.quote, &market.base)
    };
    let armed = status == "armed";
    let (received, returned) = (with_symbol(output, out), with_symbol(refund, input));
    let paid = joined(&[
        if received.is_empty() {
            String::new()
        } else {
            format!("{received} received")
        },
        if returned.is_empty() {
            String::new()
        } else {
            format!("{returned} returned")
        },
    ]);
    let shown = Shown {
        what: format!(
            "{} {}",
            if sell { "Sell" } else { "Buy" },
            market.base.symbol
        ),
        detail: format!(
            "Stop market · at or {}",
            if sell { "below" } else { "above" }
        ),
        amount: if armed {
            with_symbol(remaining, input)
        } else if paid.is_empty() {
            "—".to_string()
        } else {
            paid
        },
        status: status_text(status),
        // An armed stop can be cancelled; one that triggered pays what it
        // bought and what it did not spend.
        actions: vec![if armed {
            row_action(
                "Cancel",
                false,
                false,
                row_draft("cancel_stop", market.id, sell, trigger, generation),
            )
        } else {
            row_action(
                "Return to balance",
                true,
                false,
                row_draft("claim_stop", market.id, sell, trigger, generation),
            )
        }],
    };
    Stop {
        generation,
        market: market.id,
        pair: market.pair.clone(),
        sell,
        trigger_ticks: trigger,
        trigger: price_text(trigger as u128, market),
        status: status.to_string(),
        remaining: with_symbol(remaining, input),
        received,
        returned,
        reserved: remaining.min(u64::MAX as u128) as u64,
        reserved_token: input.id,
        shown,
    }
}

pub fn loan(
    market: &Market,
    long: bool,
    price: u64,
    units: u64,
    collateral_unit: u64,
    face_unit: u64,
    active: bool,
    surplus: u128,
) -> Loan {
    let (debt, pledge) = if long {
        (&market.quote, &market.base)
    } else {
        (&market.base, &market.quote)
    };
    let (owed, collateral) = (
        with_symbol(units as u128 * face_unit as u128, debt),
        with_symbol(units as u128 * collateral_unit as u128, pledge),
    );
    let left = with_symbol(surplus, debt);
    let shown = Shown {
        what: format!(
            "{} {}",
            if long { "Long" } else { "Short" },
            market.base.symbol
        ),
        detail: "Margin loan".to_string(),
        amount: if active {
            format!("{owed} owed · {collateral} pledged")
        } else if left.is_empty() {
            "nothing left to claim".to_string()
        } else {
            format!("{left} to claim")
        },
        status: if active { "Open" } else { "Liquidated" }.to_string(),
        actions: vec![if active {
            row_action(
                "Repay",
                false,
                true,
                row_draft("repay", market.id, long, price, units),
            )
        } else {
            row_action(
                "Close",
                true,
                false,
                row_draft("claim", market.id, long, price, 0),
            )
        }],
    };
    Loan {
        market: market.id,
        pair: market.pair.clone(),
        long,
        price_ticks: price,
        price: price_text(price as u128, market),
        units,
        owed: if active {
            with_symbol(units as u128 * face_unit as u128, debt)
        } else {
            String::new()
        },
        collateral: if active {
            with_symbol(units as u128 * collateral_unit as u128, pledge)
        } else {
            String::new()
        },
        surplus: if active {
            String::new()
        } else {
            with_symbol(surplus, debt)
        },
        active,
        reserved: if active {
            (units as u128 * collateral_unit as u128).min(u64::MAX as u128) as u64
        } else {
            0
        },
        reserved_token: pledge.id,
        shown,
    }
}

/// What rows keep committed in a market, added up for each of its two
/// tokens (`rows`: a token's number and units).
pub fn reserved(
    market: &Market,
    rows: impl Iterator<Item = (u32, u64)>,
    more: bool,
) -> Vec<crate::api::Reserved> {
    let mut sums = [0u128; 2];
    for (token, units) in rows {
        if token == market.base.id {
            sums[0] += units as u128;
        } else if token == market.quote.id {
            sums[1] += units as u128;
        }
    }
    [&market.base, &market.quote]
        .into_iter()
        .zip(sums)
        .map(|(token, sum)| crate::api::Reserved {
            token: token.clone(),
            units: sum.min(u64::MAX as u128) as u64,
            text: with_symbol(sum, token),
            more,
        })
        .collect()
}

pub fn lending(market: &Market, base: bool, shares: u64) -> Share {
    let (token, supply, vault, debt) = if base {
        (
            &market.base,
            market.lending_base,
            market.vault_base,
            market.debt_base,
        )
    } else {
        (
            &market.quote,
            market.lending_quote,
            market.vault_quote,
            market.debt_quote,
        )
    };
    let worth = shares as u128 * (vault as u128 + debt as u128) / (supply.max(1) as u128);
    let worth_text = format!("{} {}", amount(worth, token), token.symbol);
    Share {
        shown: Shown {
            what: format!("{} lending", token.symbol),
            detail: String::new(),
            amount: worth_text.clone(),
            status: String::new(),
            actions: vec![row_action(
                "Withdraw",
                false,
                true,
                row_draft("unlend", market.id, base, 0, shares),
            )],
        },
        market: market.id,
        pair: market.pair.clone(),
        kind: "lending".to_string(),
        base,
        shares,
        worth: worth_text,
    }
}

pub fn liquidity(market: &Market, shares: u64) -> Share {
    let supply = market.lp_supply.max(1) as u128;
    let worth = format!(
        "{} {} + {} {}",
        amount(shares as u128 * market.x as u128 / supply, &market.base),
        market.base.symbol,
        amount(shares as u128 * market.y as u128 / supply, &market.quote),
        market.quote.symbol
    );
    Share {
        shown: Shown {
            what: "Market making".to_string(),
            detail: String::new(),
            amount: worth.clone(),
            status: String::new(),
            actions: vec![row_action(
                "Remove",
                false,
                true,
                row_draft("remove_liquidity", market.id, false, 0, shares),
            )],
        },
        market: market.id,
        pair: market.pair.clone(),
        kind: "liquidity".to_string(),
        base: false,
        shares,
        worth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn btc_usd() -> Market {
        finish(Market {
            id: 7,
            base: Token {
                id: 2,
                symbol: "BTC".to_string(),
                precision: 8,
                ..Default::default()
            },
            quote: Token {
                id: 3,
                symbol: "USD".to_string(),
                precision: 4,
                ..Default::default()
            },
            base_lot: 10_000, // 0.0001 BTC
            quote_tick: 1,    // 0.0001 USD per lot = 1 USD per BTC
            x: 100_000_000,   // 1 BTC
            y: 650_000_000,   // 65,000 USD
            lp_supply: 1000,
            ..Market::default()
        })
    }

    #[test]
    fn an_amount_is_written_as_the_page_writes_it() {
        assert_eq!(decimal(123_456_789, 4, 4), "12,345.6789");
        assert_eq!(decimal(123_450_000, 4, 4), "12,345");
        assert_eq!(decimal(1_234_567, 4, 2), "123.45");
        assert_eq!(decimal(5, 4, 4), "0.0005");
        assert_eq!(decimal(0, 8, 8), "0");
        assert_eq!(decimal(1_000_000, 0, 0), "1,000,000");
        assert_eq!(
            decimal(u64::MAX as u128, 0, 0),
            "18,446,744,073,709,551,615"
        );
    }

    #[test]
    fn a_market_says_its_price_its_lot_and_its_step() {
        let m = btc_usd();
        assert_eq!(m.pair, "BTC/USD");
        assert_eq!(m.price, "65,000");
        assert_eq!(m.price_ticks, 65_000);
        assert_eq!(m.min_size, "0.0001");
        assert_eq!(m.price_step, "1");
        assert_eq!(price_text(64_990, &m), "64,990");
        assert_eq!(m.base_liquidity, "1");
        assert_eq!(m.quote_liquidity, "65,000");
        assert_eq!(m.price_precision, 14);
        assert_eq!(m.mode, "Spot only");
        assert_eq!(mode(true, false), "Margin enabled");
        assert_eq!(mode(true, true), "Funding paused");
    }

    #[test]
    fn a_books_depth_is_whole_lots_of_active_levels_with_running_totals() {
        let m = btc_usd();
        // Bids offer quote: 64,990 a BTC is 6.4990 USD a lot.
        let bids = [
            RawLevel {
                price: 64_990,
                outgoing: 64_990 * 3 + 5,
                active: true,
            }, // 3 lots and dust
            RawLevel {
                price: 64_980,
                outgoing: 64_980,
                active: false,
            }, // retired
            RawLevel {
                price: 64_900,
                outgoing: 64_900 * 10,
                active: true,
            },
        ];
        let rows = depth(&bids, &m, true);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[0].size,
                rows[0].size_text.as_str(),
                rows[0].price.as_str()
            ),
            (30_000, "0.0003", "64,990")
        );
        assert_eq!(rows[1].total_base, 130_000);
        assert_eq!(rows[1].total_base_text, "0.0013");
        // 3 * 6.4990 + 10 * 6.4900 = 84.397, shown to two places.
        assert_eq!(rows[1].total_quote_text, "84.39");
        // Asks offer base.
        let asks = [RawLevel {
            price: 65_010,
            outgoing: 25_000,
            active: true,
        }];
        let rows = depth(&asks, &m, false);
        assert_eq!(
            (rows[0].size, rows[0].total_quote_text.as_str()),
            (20_000, "13")
        );
    }

    #[test]
    fn the_spread_is_the_best_ask_less_the_best_bid() {
        let m = btc_usd();
        assert_eq!(
            spread(Some(64_990), Some(65_010), &m),
            ("20".to_string(), "0.0307%".to_string())
        );
        assert_eq!(
            spread(None, Some(65_010), &m),
            (String::new(), String::new())
        );
        assert_eq!(
            spread(Some(65_020), Some(65_010), &m),
            (String::new(), String::new())
        );
    }

    #[test]
    fn an_execution_says_what_it_averaged() {
        let m = btc_usd();
        // 0.5 BTC for 32,500 USD.
        let t = trade(
            9,
            true,
            50_000_000,
            325_000_000,
            "2026-11-21T06:00:07.000000Z",
            "trade",
            &m,
        );
        assert_eq!(
            (t.price.as_str(), t.size.as_str(), t.time.as_str()),
            ("65,000", "0.5", "06:00:07")
        );
        assert_eq!(trade(1, false, 0, 5, "", "stop", &m).price, "0");
        assert_eq!(clock("nonsense"), "");
    }

    #[test]
    fn bars_are_in_the_order_of_time_and_a_time_without_trades_is_a_gap() {
        let m = btc_usd();
        let bar = |time: u64, close: &str| RawCandle {
            time,
            open: "650000000000000000".to_string(),
            high: "660000000000000000".to_string(),
            low: "640000000000000000".to_string(),
            close: close.to_string(),
            volume: "50000000".to_string(),
            trades: 3,
            complete: true,
        };
        let bars = candles(
            vec![
                bar(180, "655000000000000000"),
                bar(60, "650000000000000000"),
                bar(120, "650000000000000000"),
            ],
            60,
            &m,
        )
        .unwrap();
        assert_eq!(
            bars.iter().map(|b| b.time).collect::<Vec<_>>(),
            [60, 120, 180]
        );
        assert!(bars.iter().all(|b| !b.gap));
        // 14 decimal places: 6,550 USD per... the scaled quote/base ratio.
        assert_eq!(bars[2].close_text, "6,550");
        assert_eq!(bars[2].volume_text, "0.5");
        assert_eq!(bars[0].label, "00:01:00");
        let bars = candles(
            vec![
                bar(60, "650000000000000000"),
                bar(300, "650000000000000000"),
            ],
            60,
            &m,
        )
        .unwrap();
        assert!(bars[1].gap && !bars[0].gap);
        // A bar that does not hold together is refused.
        assert!(candles(vec![bar(60, "670000000000000000")], 60, &m).is_err());
        assert!(candles(vec![bar(61, "650000000000000000")], 60, &m).is_err());
        assert!(candles(vec![bar(60, "x")], 60, &m).is_err());
    }

    #[test]
    fn a_bars_label_is_utc() {
        assert_eq!(bar_label(1_795_000_000, 5), "11:06:40");
        assert_eq!(bar_label(1_795_000_000 / 3600 * 3600, 3600), "11-18 11:00");
        assert_eq!(
            bar_label(1_795_000_000 / 86_400 * 86_400, 86_400),
            "2026-11-18"
        );
        assert_eq!(bar_label(0, 86_400), "1970-01-01");
    }

    #[test]
    fn positions_say_their_amounts_with_tokens() {
        let m = Market {
            lending_quote: 100,
            vault_quote: 150,
            debt_quote: 50,
            ..btc_usd()
        };
        let o = order(&m, true, 64_990, 194_970, 30_000, 10_000, "open");
        assert_eq!(
            (o.remaining.as_str(), o.proceeds.as_str(), o.price.as_str()),
            ("0.0003 BTC", "0.0001 BTC", "64,990")
        );
        let o = order(&m, false, 65_010, 0, 0, 0, "filled");
        assert_eq!((o.remaining.as_str(), o.proceeds.as_str()), ("", ""));
        let s = stop(
            &m,
            12,
            true,
            60_000,
            "partially_filled",
            0,
            10_000,
            6_000_000,
        );
        assert_eq!(
            (
                s.received.as_str(),
                s.returned.as_str(),
                s.remaining.as_str()
            ),
            ("600 USD", "0.0001 BTC", "")
        );
        let l = loan(&m, true, 50_000, 2, 20_000, 50_000, true, 0);
        assert_eq!(
            (l.owed.as_str(), l.collateral.as_str(), l.surplus.as_str()),
            ("10 USD", "0.0004 BTC", "")
        );
        let l = loan(&m, true, 50_000, 2, 20_000, 50_000, false, 12_345);
        assert_eq!((l.owed.as_str(), l.surplus.as_str()), ("", "1.2345 USD"));
        // 10 of 100 shares of a vault worth 200.
        assert_eq!(lending(&m, false, 10).worth, "0.002 USD");
        assert_eq!(liquidity(&m, 500).worth, "0.5 BTC + 32,500 USD");
    }

    #[test]
    fn what_is_reserved_is_added_up_for_each_token_of_the_market() {
        let m = btc_usd();
        // A bid keeps quote, an ask base; an armed sell stop base; an active
        // long loan its collateral in base; a liquidated one nothing.
        let rows = [
            order(&m, true, 64_990, 194_970, 30_000, 0, "open"),
            order(&m, false, 65_010, 20_000, 20_000, 0, "open"),
        ];
        let stops = [
            stop(&m, 12, true, 60_000, "armed", 10_000, 0, 0),
            stop(&m, 13, false, 70_000, "filled", 0, 0, 5),
        ];
        let loans = [
            loan(&m, true, 50_000, 2, 20_000, 50_000, true, 0),
            loan(&m, true, 50_000, 2, 20_000, 50_000, false, 9),
        ];
        assert_eq!((rows[0].reserved, rows[0].reserved_token), (194_970, 3));
        assert_eq!(
            (
                stops[0].reserved,
                stops[0].reserved_token,
                stops[1].reserved
            ),
            (10_000, 2, 0)
        );
        assert_eq!(
            (
                loans[0].reserved,
                loans[0].reserved_token,
                loans[1].reserved
            ),
            (40_000, 2, 0)
        );
        let all = rows
            .iter()
            .map(|o| (o.reserved_token, o.reserved))
            .chain(stops.iter().map(|s| (s.reserved_token, s.reserved)))
            .chain(loans.iter().map(|l| (l.reserved_token, l.reserved)))
            .chain([(99, 5)]);
        let sums = reserved(&m, all, true);
        assert_eq!(sums.len(), 2);
        assert_eq!(
            (
                sums[0].token.id,
                sums[0].units,
                sums[0].text.as_str(),
                sums[0].more
            ),
            (2, 70_000, "0.0007 BTC", true)
        );
        assert_eq!(
            (sums[1].token.id, sums[1].units, sums[1].text.as_str()),
            (3, 194_970, "19.497 USD")
        );
        assert_eq!(reserved(&m, [].into_iter(), false)[0].text, "");
    }
}

/// Seconds since 1970 as `YYYY-MM-DD HH:MM:SS` (UTC); empty for 0.
pub fn date_time(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let (y, m, d) = civil((seconds / 86_400) as i64);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        seconds % 86_400 / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// A stored `activity` row as the node gave it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawActivity {
    pub id: String,
    pub kind: u8,
    pub side: bool,
    pub price: u64,
    pub amount: u64,
    pub other: u64,
    pub item: u64,
    pub time: u64,
    pub block: u32,
}

fn both(a: String, b: String) -> String {
    match (a.is_empty(), b.is_empty()) {
        (false, false) => format!("{a} + {b}"),
        (false, true) => a,
        _ => b,
    }
}

/// An average price: quote per base, as people read it.
fn average(base: u128, quote: u128, market: &Market) -> String {
    if base == 0 {
        return String::new();
    }
    decimal(
        quote * 10u128.pow(market.base.precision as u32) / base,
        market.quote.precision,
        market.quote.precision.min(6),
    )
}

/// One row of the user's history: what the kind's figures are
/// (exchange-core's `events::activity`), as texts.
pub fn history_row(market: &Market, raw: &RawActivity) -> crate::api::HistoryRow {
    use exchange_core::events::activity as kind;
    let (base, quote) = (&market.base, &market.quote);
    let (b, q) = (
        |n: u64| with_symbol(n as u128, base),
        |n: u64| with_symbol(n as u128, quote),
    );
    let (amount, other) = (raw.amount, raw.other);
    let limit = if raw.price == 0 {
        String::new()
    } else {
        price_text(raw.price as u128, market)
    };
    // What `n` of one token is at the row's price in the other.
    let lot_value = raw.price as u128 * market.quote_tick as u128;
    let in_quote = |n: u64| {
        if market.base_lot == 0 {
            0
        } else {
            (n as u128 * lot_value / market.base_lot as u128) as u64
        }
    };
    let in_base = |n: u64| {
        if lot_value == 0 {
            0
        } else {
            (n as u128 * market.base_lot as u128 / lot_value) as u64
        }
    };
    let buy_sell = |sell: bool| if sell { "sell" } else { "buy" };
    let mut row = crate::api::HistoryRow {
        id: raw.id.clone(),
        market: market.id,
        pair: market.pair.clone(),
        kind: raw.kind,
        time: raw.time,
        when: date_time(raw.time),
        block: raw.block,
        ..Default::default()
    };
    let (title, price, paid, received, note, role): (String, String, String, String, String, &str) = match raw.kind {
        // `side`: base was sold.
        kind::TRADE if raw.side => ("Sold".into(), average(amount as u128, other as u128, market), b(amount), q(other), if limit.is_empty() { "market order".into() } else { format!("limit {limit}") }, "taker"),
        kind::TRADE => ("Bought".into(), average(other as u128, amount as u128, market), q(amount), b(other), if limit.is_empty() { "market order".into() } else { format!("limit {limit}") }, "taker"),
        // `side`: a bid. A bid offers quote and earns base.
        kind::ORDER_PLACED => (format!("Limit {} placed", buy_sell(!raw.side)), limit, if raw.side { q(amount) } else { b(amount) }, String::new(), format!("for {}", if raw.side { b(in_base(amount)) } else { q(in_quote(amount)) }), ""),
        kind::ORDER_CANCELLED => (
            format!("Limit {} cancelled", buy_sell(!raw.side)),
            limit,
            String::new(),
            if raw.side { both(q(amount), b(other)) } else { both(b(amount), q(other)) },
            if other == 0 { "nothing of it was filled since it was last collected".into() } else { format!("with the proceeds of its fills: {}", if raw.side { b(other) } else { q(other) }) },
            "",
        ),
        kind::ORDER_PROCEEDS => (
            format!("Limit {} filled", buy_sell(!raw.side)),
            limit,
            String::new(),
            if raw.side { b(other) } else { q(other) },
            format!("your resting order was filled for {}; proceeds collected now", if raw.side { q(in_quote(other)) } else { b(in_base(other)) }),
            "maker",
        ),
        // `side`: it sells base.
        kind::STOP_PLACED => (format!("Stop {} armed", buy_sell(raw.side)), limit, if raw.side { b(amount) } else { q(amount) }, String::new(), format!("stop #{}", raw.item), ""),
        kind::STOP_CANCELLED => (format!("Stop {} cancelled", buy_sell(raw.side)), limit, String::new(), if raw.side { b(amount) } else { q(amount) }, format!("stop #{}", raw.item), ""),
        kind::STOP_CLAIMED if raw.side => ("Stop sell executed".into(), average(amount as u128, other as u128, market), String::new(), q(other), format!("stop #{} sold {}; claimed now", raw.item, b(amount)), "taker"),
        kind::STOP_CLAIMED => ("Stop buy executed".into(), average(other as u128, amount as u128, market), String::new(), b(other), format!("stop #{} spent {}; claimed now", raw.item, q(amount)), "taker"),
        // `side`: the base token's vault.
        kind::LENT => ("Lent".into(), String::new(), if raw.side { b(amount) } else { q(amount) }, String::new(), String::new(), ""),
        kind::UNLENT => ("Lending taken back".into(), String::new(), String::new(), if raw.side { b(other) } else { q(other) }, String::new(), ""),
        // `side`: long. A long pledges base and is advanced quote.
        kind::BORROWED => (format!("Margin {} opened", if raw.side { "long" } else { "short" }), limit, if raw.side { b(amount) } else { q(amount) }, if raw.side { q(other) } else { b(other) }, "collateral pledged, loan advanced; liquidated at the price".into(), ""),
        kind::REPAID => ("Loan repaid".into(), limit, if raw.side { q(amount) } else { b(amount) }, if raw.side { b(other) } else { q(other) }, "debt paid, collateral returned".into(), ""),
        kind::LOAN_CLAIMED => ("Liquidated loan claimed".into(), limit, String::new(), if raw.side { q(other) } else { b(other) }, "the loan was liquidated; this is what was left of its collateral".into(), ""),
        kind::LIQUIDITY_ADDED => ("Liquidity added".into(), String::new(), both(b(amount), q(other)), String::new(), String::new(), ""),
        kind::LIQUIDITY_REMOVED => ("Liquidity removed".into(), String::new(), String::new(), both(b(amount), q(other)), String::new(), ""),
        kind::MARKET_CREATED => ("Market created".into(), String::new(), both(b(amount), q(other)), String::new(), String::new(), ""),
        // `side`: the token is the market's base.
        // `side`: the token is the market's base. `amount` kept to be
        // paid, `other` written down.
        kind::PAYOUT_HELD => (
            if amount > 0 { "Payout kept".into() } else { "Payout written down".into() },
            String::new(),
            String::new(),
            String::new(),
            match (amount, other) {
                (kept, 0) => format!("{} is kept for you: Collect proceeds pays it (its issuer froze it, or its contract is paid in a transaction of its own)", if raw.side { b(kept) } else { q(kept) }),
                (0, short) => format!("{} was taken from this market by the token's issuer: it is owed to you if the issuer pays it back", if raw.side { b(short) } else { q(short) }),
                (kept, short) => format!("{} kept for you; {} taken by the token's issuer", if raw.side { b(kept) } else { q(kept) }, if raw.side { b(short) } else { q(short) }),
            },
            "",
        ),
        kind::PAYOUT_COLLECTED => ("Kept payout collected".into(), String::new(), String::new(), if raw.side { b(other) } else { q(other) }, String::new(), ""),
        other => (format!("Activity of kind {other}"), limit, String::new(), String::new(), String::new(), ""),
    };
    row.title = title;
    row.price = price;
    row.paid = paid;
    row.received = received;
    row.note = note;
    row.role = role.to_string();
    row.trade = !role.is_empty();
    row
}

/// The escrow types the exchange holds funds under (the service's
/// `custody`: 16 and 17).
pub fn account_kinds() -> Vec<crate::api::AccountKind> {
    vec![
        crate::api::AccountKind {
            kind: 16,
            name: "Trading balance".to_string(),
            users: true,
            about: "What the exchange holds for you to trade with: you deposit into it and withdraw from it, and everything the exchange pays you lands here.".to_string(),
        },
        crate::api::AccountKind {
            kind: 17,
            name: "A book's funds".to_string(),
            users: false,
            about: "What one market has committed (resting orders, the relay, collateral, lending cash, stops), held by the exchange for the exchange, one for each market and token. Never a user's account.".to_string(),
        },
    ]
}

/// Nothing heard for this long is a stall.
pub const STALL_MS: u64 = 5_000;
/// What is held is behind when it is more than this many blocks below
/// the head heard of.
pub const BEHIND_BLOCKS: u32 = 3;

/// The state of the news: `off` where nothing is followed, `stalled`
/// where nothing was heard for longer than [`STALL_MS`], `behind` where
/// what is held is more than [`BEHIND_BLOCKS`] below the head, `fresh`
/// otherwise.
pub fn liveness_state(following: bool, head: u32, block: u32, quiet_ms: u64) -> &'static str {
    if !following || head == 0 {
        "off"
    } else if quiet_ms > STALL_MS {
        "stalled"
    } else if head > block.saturating_add(BEHIND_BLOCKS) {
        "behind"
    } else {
        "fresh"
    }
}

/// Milliseconds since 1970 as `HH:MM:SS` (UTC).
pub fn clock_of_ms(ms: u64) -> String {
    let s = ms / 1000;
    format!(
        "{:02}:{:02}:{:02}",
        s % 86_400 / 3600,
        s % 3600 / 60,
        s % 60
    )
}

/// The line a view shows of the news of the chain, as of when it is
/// asked: it says WHEN the node was last heard from and does not count.
pub fn liveness_text(state: &str, head: u32, block: u32, heard: &str, live: bool) -> String {
    match state {
        "stalled" => format!(
            "STALLED · no news from the node since {heard} UTC · last block heard {head} · {}",
            if live {
                "the stream is open and silent: the chain stopped or this connection hangs (which of the two cannot be told from here)"
            } else {
                "this connection's stream ended and is being asked for again"
            }
        ),
        "behind" => format!("BEHIND · data at block {block}, head {head} · heard {heard} UTC"),
        "fresh" => format!("Head block {head} · heard {heard} UTC · data at block {block}"),
        _ => "Not following the chain (no market is open, or nobody is signed in)".to_string(),
    }
}

/// What a view says of a transaction that was applied.
pub fn receipt_text(what: &str, block: u32) -> String {
    let applied = if block > 0 {
        format!("applied in block {block}")
    } else {
        "applied (the host did not say in which block)".to_string()
    };
    if what.is_empty() {
        let mut letters = applied.chars();
        letters.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(letters).collect()
        })
    } else {
        format!("{what}: {applied}")
    }
}

/// What a view says of a collecting: the rows looked at and claimed so
/// far, in how many transactions, and whether there is more to look at.
pub fn collected_text(looked: u32, claimed: u32, sent: u32, last_block: u32, more: bool) -> String {
    let what = if claimed == 0 {
        "nothing to claim there".to_string()
    } else {
        let applied = if last_block > 0 {
            format!(
                ",{} applied in block {last_block}",
                if sent > 1 { " the last" } else { "" }
            )
        } else {
            String::new()
        };
        format!(
            "{claimed} claimed in {sent} transaction{}{applied}",
            if sent == 1 { "" } else { "s" }
        )
    };
    format!(
        "Looked at {looked} of your positions: {what}.{}",
        if more {
            " There are more to look at."
        } else {
            ""
        }
    )
}

/// A number as it was typed: digits only, from 1 through `max`.
pub fn typed_number(text: &str, what: &str, max: u64) -> Result<u64, String> {
    let text = text.trim();
    let refused = || format!("A {what} is its number.");
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(refused());
    }
    text.parse::<u64>()
        .ok()
        .filter(|n| *n >= 1 && *n <= max)
        .ok_or_else(refused)
}
