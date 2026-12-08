//! The disk price market's client plugin: `diskmarket`'s
//! `/client-plugin.wasm`.
//!
//! It keeps nothing: the market, a quote and an account's holdings are
//! asked of the market's query service when they are wanted, and turned
//! into values ready to show (`show`). What it adds to a transaction
//! are the market's own actions; a deposit into the account's funds at
//! the market, and taking them out, are the wallet's plugin's to add.

pub use diskmarket_client_api as api;

pub mod show;

use api::{ApiHandler, Entry, FundView, MarketView, Point, PositionView, QuoteView, Receipt, SettlementView, WithdrawView, KIND_FUNDS, STATUS_APP, UNIT};
use psibase_client_plugin::{envelope, host, Connection, Edge, Error, Page, PageInfo, Remote, Result};
use serde_json::Value;

struct Market;

/// The wallet's plugin's methods this one calls, declared here so that
/// this crate does not link the wallet's.
mod others {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Wallet = "tokens" {
            fn deposit_into(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
            fn withdraw_from(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        }
    }
}

fn wallet() -> others::wallet::Proxy<Remote> {
    others::wallet::Proxy(Remote::new("tokens"))
}

/// A query of the market's query service: its `data`, or its first
/// error in the service's own words.
async fn ask(query: String) -> Result<Value> {
    let text = host::query(query).await?;
    let answer: Value = serde_json::from_str(&text).map_err(|e| Error::new(format!("the market's answer: {e}")))?;
    if let Some(first) = answer["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(Error::new(first["message"].as_str().map(str::to_string).unwrap_or_else(|| first.to_string())));
    }
    match &answer["data"] {
        Value::Null => Err(Error::new("the market answered nothing")),
        data => Ok(data.clone()),
    }
}

/// Who may read the signed-in account's holdings and send transactions
/// for it: this app's own view, and `vserver`'s plugin while it serves a
/// request `vserver`'s own view started (the status page is
/// `vserver`'s). The broker writes both words: the sender and the app
/// whose view started the chain of requests. Asked BEFORE the node is.
fn for_the_account() -> Result<()> {
    let (sender, origin, service) = (host::sender(), host::origin(), host::service());
    let own_view = envelope::is_view(&sender) && origin == service;
    let status_page = sender == STATUS_APP && origin == STATUS_APP;
    if own_view || status_page {
        return Ok(());
    }
    let who = if sender.is_empty() { "nobody".to_string() } else { sender };
    let started = if origin.is_empty() { "no view".to_string() } else { origin };
    Err(Error::new(format!(
        "{who} (on a request {started} started) may not read or move what you hold in the market in the price of disk: that is for the market's own app and the network's status page"
    )))
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::new("not-signed-in: sign in first"));
    }
    Ok(user)
}

const MARKET_FIELDS: &str = "started token{id precision symbol} block index indexUnits spot indexWindowBlocks cap capUnits period periodEnd blocksLeft settlementDue longPrice longPriceUnits shortPrice poolValue poolTokens poolLong poolShort openLong openShort feesEarned fees30d feePpm pairFeePpm";
const QUOTE_FIELDS: &str = "possible reason tokens tokensUnits fee collateral averagePrice priceBefore priceAfter shortPriceBefore shortPriceAfter";
const POSITION_FIELDS: &str = "funds fundsUnits long{units unitsUnits averageCost cost value valueAtIndex gain gainNegative} short{units unitsUnits averageCost cost value valueAtIndex gain gainNegative} shares partPpm shareValue shareValueUnits shareCost shareCostUnits unsettled settlementPayment costKnown";

async fn market_now() -> Result<(MarketView, Value)> {
    let data = ask(format!("query {{ market {{ {MARKET_FIELDS} }} }}")).await?;
    Ok((show::market(&data["market"]), data["market"].clone()))
}

fn side_of(side: &str) -> Result<bool> {
    match side.trim().to_ascii_lowercase().as_str() {
        "long" => Ok(true),
        "short" => Ok(false),
        _ => Err(Error::new("which claim: `long` (gains when disk gets dearer) or `short` (gains when disk gets cheaper)")),
    }
}

async fn quote_of(long: bool, buy: bool, units: u64, token: &str) -> Result<QuoteView> {
    let side = if long { "long" } else { "short" };
    let data = ask(format!("query {{ quote(side: \"{side}\", buy: {buy}, units: \"{units}\") {{ {QUOTE_FIELDS} }} }}")).await?;
    Ok(show::quote(&data["quote"], long, buy, units, token))
}

async fn position_of(user: &str) -> Result<Value> {
    Ok(ask(format!("query {{ position(account: \"{user}\") {{ {POSITION_FIELDS} }} }}")).await?["position"].clone())
}

fn number(value: &Value) -> u64 {
    value.as_u64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(0)
}

/// `part` of `shares`: percent as typed, or "all".
fn part_of(part: &str, shares: u64) -> Result<u64> {
    let text = part.trim().trim_end_matches('%').trim();
    if text.eq_ignore_ascii_case("all") {
        return Ok(shares);
    }
    // Hundredths of a percent.
    let hundredths = show::typed(text, 2).map_err(|_| Error::new("how much of your share: a percentage (\"50\"), or \"all\""))?;
    if hundredths == 0 || hundredths > 10_000 {
        return Err(Error::new("how much of your share: more than 0 and at most 100 percent"));
    }
    Ok((shares as u128 * hundredths as u128 / 10_000) as u64)
}

/// A transaction of the market's actions, with a deposit of what they
/// need and the account's funds here lack, and with the market's start
/// where it has not started (a first deposit needs it).
async fn send(market: &MarketView, user: &str, need: u64, memo: &str, actions: Vec<(&str, Vec<u8>)>) -> Result<String> {
    let funds = if need > 0 && market.started { number(&position_of(user).await?["fundsUnits"]) } else { 0 };
    let deposit = need.saturating_sub(funds);
    let tx = host::open_transaction().await?;
    if !market.started {
        tx.add("start", psio::to_pssz(&())).await?;
    }
    if deposit > 0 {
        wallet().deposit_into(tx.handle(), market.token_id, KIND_FUNDS, deposit.to_string(), memo.to_string()).await?;
    }
    for (method, data) in actions {
        tx.add(method, data).await?;
    }
    Ok(tx.submit().await?.id)
}

impl ApiHandler for Market {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn market(&self) -> Result<MarketView> {
        Ok(market_now().await?.0)
    }

    async fn quote(&self, side: String, buy: bool, amount: String) -> Result<QuoteView> {
        let long = side_of(&side)?;
        let units = show::typed(&amount, 6).map_err(|_| Error::new("how much: MB of disk the claim is on, as a number (\"1.5\")"))?;
        let (market, _) = market_now().await?;
        quote_of(long, buy, units, &market.token).await
    }

    async fn series(&self, seconds: u32, first: u32) -> Result<Vec<Point>> {
        let data = ask(format!(
            "query {{ series(seconds: {seconds}, first: {first}) {{ time block period index indexUnits cap capUnits longPrice longPriceUnits shortPrice poolValueUnits feesUnits }} }}"
        ))
        .await?;
        Ok(data["series"].as_array().into_iter().flatten().map(show::point).collect())
    }

    async fn settlements(&self, first: u32) -> Result<Vec<SettlementView>> {
        let data = ask(format!(
            "query {{ settlements(first: {first}) {{ period block time index indexUnits cap capNext longWorth shortWorth keptPpm longPaid shortPaid }} }}"
        ))
        .await?;
        Ok(data["settlements"].as_array().into_iter().flatten().map(show::settlement).collect())
    }

    async fn position(&self) -> Result<PositionView> {
        for_the_account()?;
        let user = host::user();
        if user.is_empty() {
            return Ok(PositionView::default());
        }
        Ok(show::position(&position_of(&user).await?))
    }

    async fn history(&self, page: Page) -> Result<Connection<Entry>> {
        for_the_account()?;
        let (size, forward) = page.size()?;
        if !forward {
            return Err(Error::new("the history is read from its newest: `first`, and `after` for the next page"));
        }
        let user = signed_in()?;
        let after = match &page.after {
            Some(c) if c.chars().all(|ch| ch.is_ascii_digit()) => format!(", after: \"{c}\""),
            Some(_) => return Err(Error::new("not a place in the history")),
            None => String::new(),
        };
        let (market, _) = market_now().await?;
        let data = ask(format!(
            "query {{ history(account: \"{user}\", first: {size}{after}) {{ edges {{ cursor node {{ id kind units tokens fee price period block time }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"
        ))
        .await?;
        let rows = &data["history"];
        let edges: Vec<Edge<Entry>> = rows["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| Edge { cursor: e["cursor"].as_str().unwrap_or_default().to_string(), node: show::entry(&e["node"], &market.token) })
            .collect();
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: rows["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false),
                has_previous_page: rows["pageInfo"]["hasPreviousPage"].as_bool().unwrap_or(false),
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: 0,
        })
    }

    async fn fund_quote(&self, amount: String) -> Result<FundView> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let units = show::typed(&amount, market.token_places).map_err(|_| Error::new(format!("how much: an amount of {}, as a number", market.token)))?;
        let data = ask(format!(
            "query {{ fundQuote(amount: \"{units}\", account: \"{user}\") {{ possible reason shares pairsMade partBeforePpm partAfterPpm valueBefore valueAfter }} }}"
        ))
        .await?;
        Ok(show::fund(&data["fundQuote"], &show::decimal(units, market.token_places), &market.token))
    }

    async fn withdraw_quote(&self, part: String) -> Result<WithdrawView> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let shares = part_of(&part, number(&position_of(&user).await?["shares"]))?;
        let data = ask(format!(
            "query {{ withdrawQuote(shares: \"{shares}\", account: \"{user}\") {{ possible reason tokens longInKind longInKindUnits shortInKind shortInKindUnits inKindValue partAfterPpm valueAfter }} }}"
        ))
        .await?;
        Ok(show::withdraw(&data["withdrawQuote"], &market.token))
    }

    async fn trade(&self, side: String, buy: bool, amount: String, limit: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let long = side_of(&side)?;
        let units = show::typed(&amount, 6).map_err(|_| Error::new("how much: MB of disk the claim is on, as a number (\"1.5\")"))?;
        let (market, _) = market_now().await?;
        let quote = quote_of(long, buy, units, &market.token).await?;
        if !quote.possible {
            return Err(Error::new(quote.reason));
        }
        // The most to pay or the least to receive: as typed, or the
        // quote's figure with 1% of room for a trade that comes first.
        let limit = if limit.trim().is_empty() {
            if buy {
                quote.tokens_units + quote.tokens_units.div_ceil(100)
            } else {
                quote.tokens_units - quote.tokens_units.div_ceil(100).min(quote.tokens_units)
            }
        } else {
            show::typed(&limit, market.token_places).map_err(|_| Error::new(format!("the limit: an amount of {}, as a number", market.token)))?
        };
        let method = match (long, buy) {
            (true, true) => "buy_long",
            (true, false) => "sell_long",
            (false, true) => "buy_short",
            (false, false) => "sell_short",
        };
        let need = if buy { limit } else { 0 };
        let id = send(&market, &user, need, "the market in the price of disk", vec![(method, psio::to_pssz(&(units, limit)))]).await?;
        Ok(Receipt { id, sentence: quote.sentence })
    }

    async fn make(&self, amount: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let units = show::typed(&amount, 6).map_err(|_| Error::new("how many pairs: MB, as a number"))?;
        let (market, _) = market_now().await?;
        let need = number(&ask(format!("query {{ pairQuote(units: \"{units}\") {{ tokensUnits }} }}")).await?["pairQuote"]["tokensUnits"]);
        let id = send(&market, &user, need, "the market in the price of disk: a pair", vec![("make", psio::to_pssz(&(units,)))]).await?;
        Ok(Receipt {
            id,
            sentence: format!(
                "Made {} MB of pairs for {} {}: {} and {} of each.",
                show::decimal(units, 6),
                show::decimal(need, market.token_places),
                market.token,
                api::LONG_WORDS,
                api::SHORT_WORDS
            ),
        })
    }

    async fn unmake(&self, amount: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let units = show::typed(&amount, 6).map_err(|_| Error::new("how many pairs: MB, as a number"))?;
        let (market, _) = market_now().await?;
        let id = send(&market, &user, 0, "", vec![("unmake", psio::to_pssz(&(units,)))]).await?;
        Ok(Receipt { id, sentence: format!("Unmade {} MB of pairs for the cap, {} {} a MB.", show::decimal(units, 6), market.cap, market.token) })
    }

    async fn fund(&self, amount: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let units = show::typed(&amount, market.token_places).map_err(|_| Error::new(format!("how much: an amount of {}, as a number", market.token)))?;
        let id = send(&market, &user, units, "the market in the price of disk: funding the pool", vec![("fund", psio::to_pssz(&(units, 0u64)))]).await?;
        Ok(Receipt { id, sentence: format!("Put {} {} into the pool.", show::decimal(units, market.token_places), market.token) })
    }

    async fn withdraw(&self, part: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let shares = part_of(&part, number(&position_of(&user).await?["shares"]))?;
        if shares == 0 {
            return Err(Error::new("you hold no part of the pool"));
        }
        let id = send(&market, &user, 0, "", vec![("withdraw", psio::to_pssz(&(shares,)))]).await?;
        Ok(Receipt { id, sentence: "Took that part of your share out of the pool.".to_string() })
    }

    async fn collect(&self) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let account = psibase_names::account_number_from_str(&user);
        let id = send(&market, &user, 0, "", vec![("roll", psio::to_pssz(&(account,)))]).await?;
        Ok(Receipt { id, sentence: "Collected what settlements paid you.".to_string() })
    }

    async fn take_out(&self, amount: String) -> Result<Receipt> {
        for_the_account()?;
        let user = signed_in()?;
        let (market, _) = market_now().await?;
        let funds = number(&position_of(&user).await?["fundsUnits"]);
        let units = if amount.trim().is_empty() {
            funds
        } else {
            show::typed(&amount, market.token_places).map_err(|_| Error::new(format!("how much: an amount of {}, as a number", market.token)))?
        };
        if units == 0 || units > funds {
            return Err(Error::new(format!("the market holds {} {} for you", show::decimal(funds, market.token_places), market.token)));
        }
        let tx = host::open_transaction().await?;
        wallet().withdraw_from(tx.handle(), market.token_id, KIND_FUNDS, units.to_string(), "from the market in the price of disk".to_string()).await?;
        let id = tx.submit().await?.id;
        Ok(Receipt { id, sentence: format!("Took {} {} out of the market, back to your balance.", show::decimal(units, market.token_places), market.token) })
    }
}

/// One MB of claim, in claim units: what a view scales an amount by.
pub const MB: u64 = UNIT;

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Market, &m.method, &m.body).await
    },
}
