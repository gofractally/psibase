//! The exchange's queries as GraphQL (`/graphql`, text) and pql (`/pql`).
//!
//! Every list is a connection, read a page at a time in the order of its
//! key: `first` rows after `after`, or `last` rows before `before`, at
//! most [`MAX_ROWS`] of them. No list has a count (a count is a read of
//! every row): `pageInfo.hasNextPage` / `hasPreviousPage` say there is
//! more. A cursor is the row's key in its list, as text; one that is not
//! a key of the list is refused.
//!
//! What is public: markets, a book's aggregate levels, executions,
//! candles, a token's details. What is an account's own (its trading
//! balance, its orders, loans, lending and liquidity positions, stops and
//! what it can claim) is answered to that account only: the field names
//! the account, and the request must be that account's, made on the
//! exchange's own host and not through another app's.
//!
//! NOTHING HERE READS TOKENS'S ROWS. (Executions and bars are the one
//! thing read from another service's rows: the events service's index of
//! this app's own events, INTERIM, see `trades`.) A token's details are the
//! token ledger's declared `getToken`; what the exchange holds for an
//! account (`funds`) and what the ledger holds for a book (`market`'s
//! `baseFunded`) are asked with the ledger's declared `getEscrow`, which
//! answers this service as it answers the exchange: the sub-account of an
//! address's trustee (`exchange+1`) reads as the trustee, and only an
//! account makes its own sub-accounts. Each is a call, so each is made
//! for what one query names (at most 16 tokens; one market), never for
//! the rows of a list.
//!
//! Amounts and ids that are 64 bits wide are decimal digits in a string:
//! a JSON number cannot hold them.

use async_graphql::connection::{Connection, Edge};
use async_graphql::{Object, OutputType, SimpleObject};
use core::ops::Bound;
use exchange::custody::{book_of, funds_of, STATE_CANCELLED, STATE_FIRM};
use exchange::tables::tables::*;
use exchange_core::claims;
use psibase::services::tokens::{Wrapper as Tokens, FROZEN};
use psibase::{AccountNumber, ServiceWrapper, Table};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The most rows one page has, whatever is asked for.
pub const MAX_ROWS: usize = 100;
/// The rows of a page of markets when no size is given.
pub const DEFAULT_MARKETS: i32 = 20;

/// A token's public details.
#[derive(SimpleObject, psio::GraphqlObject, Clone, Default)]
pub struct Token {
    pub id: u32,
    pub precision: u8,
    /// The symbol on the token; empty for none.
    pub symbol: String,
    /// The account that issues the token; its site has the token's terms.
    pub issuer: String,
    /// Nobody but the parties of an address can ever change what is at
    /// it: the issuer gave up taking, freezing and cancelling, and the
    /// token may proxy nothing.
    pub firm: bool,
    /// What its issuer may do, as the token ledger records it: the
    /// settings byte (1 it gave up taking, 2 freezing, 4 cancelling; 16 it
    /// reads everything), and the groups of actions its service answers
    /// for now and may come to (1 transfers, 2 who holds it, 4 set-up, 8
    /// reads). A client says it of every market; the exchange does not
    /// judge it.
    pub settings: u8,
    pub proxies: u8,
    pub may_proxy: u8,
    /// Why the exchange does not take this token up (it is cancelled);
    /// empty where it does.
    pub refused: String,
    /// The issuer cancelled the token: every action of it is refused.
    pub cancelled: bool,
}

/// What the exchange holds for an account in one token: its trading
/// balance (`{exchange, account, 16}` in the token ledger). Deposits and
/// withdrawals are the account's own transfers there; what the exchange
/// pays lands here and not in the account's wallet balance.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Funds {
    pub token: u32,
    pub held: String,
    /// There is a row at the address: the account deposited the token
    /// once, or was paid it here. (It stays when empty.)
    pub opened: bool,
    /// The token's issuer has frozen it: nothing goes in or comes out.
    pub frozen: bool,
    /// What books owe the account in this token and have not paid, over
    /// its first hundred such rows: `owed`, kept to be paid by `collect`
    /// (the token was frozen, or is paid in a transaction of its own);
    /// `short`, written down because a book's row held less than the book
    /// owed: a claim against the token's issuer, paid when the row is
    /// whole again.
    pub owed: String,
    pub short: String,
}

/// Something of an account's that an action of the exchange would pay
/// out: an order's proceeds (`settle`), a liquidated loan's surplus
/// (`claim`), a triggered stop's refund and output (`claimstop`), a
/// payout that was written down as owed (`collect`). The amounts are what
/// the action would pay NOW and may be nothing (an order nothing has
/// filled, a loan still active, a stop still armed, an owed payout whose
/// token is still short, frozen or cancelled).
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Claim {
    /// `settle`, `claim`, `claimstop` or `collect`: the action, whose
    /// arguments are the fields below.
    pub action: String,
    pub market: String,
    /// An order's `bid`, a loan's `long`, a stop's `sell_base`; for
    /// `collect`, whether the token owed is the market's base.
    pub side: bool,
    /// An order's or a loan's price in ticks; 0 for a stop and for `collect`.
    pub price: String,
    /// A stop's number; the level's or the cohort's for an order and a
    /// loan; the token's number for `collect`.
    pub generation: String,
    pub base: u32,
    pub base_amount: String,
    pub quote: u32,
    pub quote_amount: String,
}

/// One book: its relay, its lending vaults, its terms.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Market {
    pub id: String,
    pub base: u32,
    pub quote: u32,
    pub base_token: Token,
    pub quote_token: Token,
    /// The execution lot, in the base token's smallest unit.
    pub base_lot: String,
    /// What one price tick is worth per lot, in the quote token's smallest unit.
    pub quote_tick: String,
    /// The relay's reserves and protected product.
    pub x: String,
    pub y: String,
    pub k: String,
    pub lp_supply: String,
    pub vault_base: String,
    pub vault_quote: String,
    pub debt_base: String,
    pub debt_quote: String,
    pub lending_base: String,
    pub lending_quote: String,
    /// Seconds since 1970.
    pub maturity: String,
    pub margin_enabled: bool,
    /// A book from before per-book escrow: it takes no new funds.
    pub legacy_unsupported: bool,
    /// Whether what the book holds of each token is what it should hold.
    /// Answered by `market(id)` only; null in a list (`markets`), whose
    /// rows are made without reading the token service.
    pub base_funded: Option<bool>,
    pub quote_funded: Option<bool>,
}

/// One price of one side of a book: what all its makers offer together.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Level {
    pub market: String,
    pub bid: bool,
    /// In ticks.
    pub price: String,
    /// What is offered: quote for a bid, base for an ask.
    pub outgoing: String,
    pub active: bool,
}

/// One execution: a taker's trade, a liquidation or a stop batch, as a whole.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Trade {
    pub event_id: String,
    pub sell_base: bool,
    pub base_amount: String,
    pub quote_amount: String,
    /// Empty where the node no longer says.
    pub block_num: String,
    pub time: String,
    /// `trade`, `liquidation` or `stop`.
    pub kind: String,
}

/// One bar. Prices are quote units per base unit scaled by 10^18, exact
/// integers; their decimal places are the quote token's precision + 18
/// less the base token's.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Candle {
    /// The bar's start, seconds since 1970.
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub quote_volume: String,
    pub trades: String,
    /// False for the bar that is still open.
    pub complete: bool,
}

/// An account's limit order at one price of one side.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Order {
    pub market: String,
    pub bid: bool,
    pub price: String,
    pub generation: String,
    pub shares: String,
    /// What the order has been accounted of its level's index (scaled by
    /// 2^40), and the level's own figures at this block: what an owner
    /// folds the service's events into (`exchange_core::owner::Orders`),
    /// so that a fill it is never told of changes what it shows with no
    /// read.
    pub debt: String,
    pub level_outgoing: String,
    pub level_shares: String,
    pub level_index: String,
    /// What is still offered: quote for a bid, base for an ask.
    pub remaining: String,
    pub remaining_base: String,
    pub remaining_quote: String,
    /// What fills have earned and `settle` or `cancel` pays out.
    pub proceeds: String,
    pub active: bool,
    /// `open`, `filled` or `remainder`.
    pub status: String,
}

/// An account's units of a loan cohort.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LoanPosition {
    pub market: String,
    pub long: bool,
    pub price: String,
    pub generation: String,
    pub units: String,
    pub collateral_unit: String,
    pub face_unit: String,
    /// False once the cohort was liquidated: `claim` then pays the surplus.
    pub active: bool,
    pub claimable_surplus: String,
}

#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LenderPosition {
    pub market: String,
    pub base: bool,
    pub shares: String,
}

#[derive(SimpleObject, psio::GraphqlObject)]
pub struct LiquidityPosition {
    pub market: String,
    pub shares: String,
}

/// An account's stop order.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Stop {
    pub generation: String,
    pub market: String,
    pub sell_base: bool,
    pub trigger: String,
    /// `armed`, `filled`, `unfilled` or `partially_filled`.
    pub status: String,
    pub remaining: String,
    pub claimable_input: String,
    pub claimable_output: String,
    pub original_input: String,
}

fn digits(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

thread_local! {
    /// The tokens' details already asked for in this request: a list of
    /// markets names the same few tokens over and over.
    static TOKENS: RefCell<BTreeMap<u32, Option<Token>>> = RefCell::new(BTreeMap::new());
}

/// A token's details from the token ledger's declared read (one call a
/// token and request); none for a number that is no token.
fn token_lookup(id: u32) -> Option<Token> {
    if let Some(known) = TOKENS.with(|t| t.borrow().get(&id).cloned()) {
        return known;
    }
    let found = Tokens::call().getToken(id).map(|t| Token {
        id: t.id,
        precision: t.precision,
        symbol: if t.symbol.value == 0 {
            String::new()
        } else {
            t.symbol.to_string()
        },
        issuer: t.issuer.to_string(),
        firm: exchange::custody::is_firm(&t),
        settings: t.flags,
        proxies: t.proxies,
        may_proxy: t.may_proxy,
        refused: exchange::custody::not_held(&t).unwrap_or("").to_string(),
        cancelled: t.cancelled != 0,
    });
    TOKENS.with(|t| t.borrow_mut().insert(id, found.clone()));
    found
}

fn token_details(id: u32) -> Token {
    token_lookup(id).unwrap_or(Token {
        id,
        ..Token::default()
    })
}

/// A book's token as the service's `ledger::look` finds it: (what the
/// book owes, what of it is written down, its state, what the ledger's
/// row holds, whether the row is frozen). The book's own row (a point
/// read) and the ledger's `getEscrow` (a call).
fn looked(market: u64, token: u32) -> (u64, u64, u8, u64, bool) {
    let e = EscrowTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&(market, token));
    let (owed, short, state) = e.map_or((0, 0, 0), |e| (e.balance, e.short, e.state));
    let row = Tokens::call().getEscrow(token, book_of(market));
    (
        owed,
        short,
        state,
        row.amount.value,
        row.orders & FROZEN != 0,
    )
}

/// Whether the book's funds of one of its tokens are whole (the service's
/// rule): the row is not frozen and holds at least what the book owes, and
/// the token is not cancelled (as the book has it noted, or as the token's
/// details, asked once a request, say now).
fn funded(market: u64, token: u32) -> bool {
    let (owed, _, state, actual, frozen) = looked(market, token);
    state & STATE_CANCELLED == 0
        && !frozen
        && actual >= owed
        && token_lookup(token).is_some_and(|t| !t.cancelled)
}

/// What `collect` would pay `o`'s owner now (the service's
/// `ledger::collect`): nothing while the token is cancelled or the row or
/// the owner's trading balance is frozen; else what was kept, as any claim
/// is paid, and what was written down once the row holds everything.
fn collect_now(o: &Owed) -> u64 {
    let (owed, short, state, actual, frozen) = looked(o.market, o.token);
    if state & STATE_CANCELLED != 0 || frozen || token_lookup(o.token).map_or(true, |t| t.cancelled)
    {
        return 0;
    }
    if state & STATE_FIRM == 0
        && Tokens::call().getEscrow(o.token, funds_of(o.owner)).orders & FROZEN != 0
    {
        return 0;
    }
    let (now, _) = claims::part(o.amount, actual, owed, short);
    now + if claims::written_down_is_due(actual, owed) {
        o.short
    } else {
        0
    }
}

/// One market with its two tokens. THE READS OF ONE NODE: the market's
/// row, and its two tokens' details (a call to the token ledger for each
/// token not yet asked for in this request). With `backing`, also whether
/// the ledger holds for the book what its accounts say, for each token
/// (two point reads and two calls). A list's rows are made without it.
fn market_of(id: u64, backing: bool) -> Option<Market> {
    let m = MarketTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&id)?;
    Some(Market {
        id: id.to_string(),
        base: m.base,
        quote: m.quote,
        base_token: token_details(m.base),
        quote_token: token_details(m.quote),
        base_lot: m.base_lot.to_string(),
        quote_tick: m.quote_tick.to_string(),
        x: m.x.to_string(),
        y: m.y.to_string(),
        k: m.k.get().to_string(),
        lp_supply: m.lp_supply.to_string(),
        vault_base: m.vault_base.to_string(),
        vault_quote: m.vault_quote.to_string(),
        debt_base: m.debt_base.to_string(),
        debt_quote: m.debt_quote.to_string(),
        lending_base: m.lending_base.to_string(),
        lending_quote: m.lending_quote.to_string(),
        maturity: m.maturity.to_string(),
        margin_enabled: m.margin_enabled == Some(true),
        legacy_unsupported: m.margin_enabled.is_none(),
        base_funded: backing.then(|| funded(id, m.base)),
        quote_funded: backing.then(|| funded(id, m.quote)),
    })
}

fn order_of(p: &Maker) -> Option<Order> {
    let g = PoolTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&p.generation)?;
    let m = MarketTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&p.market)?;
    if g.shares == 0 {
        return None;
    }
    let remaining = claims::remaining(p.shares, g.outgoing, g.shares);
    let proceeds = claims::proceeds(p.shares, g.index.get(), p.debt.get())?;
    let (base, quote) = claims::remaining_both(p.bid, remaining, p.price, m.base_lot, m.quote_tick);
    Some(Order {
        market: p.market.to_string(),
        bid: p.bid,
        price: p.price.to_string(),
        generation: p.generation.to_string(),
        shares: p.shares.to_string(),
        debt: p.debt.get().to_string(),
        level_outgoing: g.outgoing.to_string(),
        level_shares: g.shares.to_string(),
        level_index: g.index.get().to_string(),
        remaining: remaining.to_string(),
        remaining_base: base.to_string(),
        remaining_quote: quote.to_string(),
        proceeds: proceeds.to_string(),
        active: g.active,
        status: if g.active {
            "open"
        } else if g.outgoing == 0 {
            "filled"
        } else {
            "remainder"
        }
        .to_string(),
    })
}

fn loan_of(p: &Borrower) -> Option<LoanPosition> {
    let g = LoanTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&p.generation)?;
    let claim = if g.active {
        0
    } else {
        claims::loan_claim(p.units, g.original_surplus, g.original_units)
    };
    Some(LoanPosition {
        market: p.market.to_string(),
        long: p.long,
        price: p.price.to_string(),
        generation: p.generation.to_string(),
        units: p.units.to_string(),
        collateral_unit: g.collateral_unit.to_string(),
        face_unit: g.face_unit.to_string(),
        active: g.active,
        claimable_surplus: claim.to_string(),
    })
}

fn stop_of(p: &StopPosition) -> Option<Stop> {
    let pool = StopPoolTable::with_service(exchange::SERVICE)
        .get_index_pk()
        .get(&p.generation)?;
    let batch = match pool.batch {
        Some(id) => Some(
            StopBatchTable::with_service(exchange::SERVICE)
                .get_index_pk()
                .get(&id)?,
        ),
        None => None,
    };
    let (remaining, refund, output, status) = match &batch {
        Some(b) if b.input_total > 0 => {
            let (refund, output) =
                claims::stop_claim(p.shares, b.refund_total, b.output_total, b.input_total);
            let status = if refund == 0 {
                "filled"
            } else if output == 0 {
                "unfilled"
            } else {
                "partially_filled"
            };
            (0, refund, output, status)
        }
        Some(_) => return None,
        None => (p.shares, 0, 0, "armed"),
    };
    Some(Stop {
        generation: p.generation.to_string(),
        market: pool.market.to_string(),
        sell_base: pool.sell_base,
        trigger: pool.trigger.to_string(),
        status: status.to_string(),
        remaining: remaining.to_string(),
        claimable_input: refund.to_string(),
        claimable_output: output.to_string(),
        original_input: p.shares.to_string(),
    })
}

/// How many rows were asked for, and from which end.
pub fn page_size(first: Option<i32>, last: Option<i32>) -> Result<(usize, bool), &'static str> {
    let rows = |asked: i32| (asked.max(0) as usize).min(MAX_ROWS);
    match (first, last) {
        (Some(_), Some(_)) => Err("give `first` or `last`, not both"),
        (_, Some(last)) => Ok((rows(last), true)),
        (Some(first), None) => Ok((rows(first), false)),
        (None, None) => Ok((MAX_ROWS, false)),
    }
}

/// A page of a stretch of a list, taken from either end, as a connection.
/// `rows` is the stretch in the list's order, already cut by the cursors.
/// A row whose node cannot be made (its generation is gone) is left out.
pub fn page<R, N: OutputType>(
    rows: impl DoubleEndedIterator<Item = R>,
    first: Option<i32>,
    last: Option<i32>,
    had_after: bool,
    had_before: bool,
    cursor: impl Fn(&R) -> String,
    node: impl Fn(&R) -> Option<N>,
) -> async_graphql::Result<Connection<String, N>> {
    let (limit, from_end) = page_size(first, last)?;
    let mut taken: Vec<R> = if from_end {
        rows.rev().take(limit + 1).collect()
    } else {
        rows.take(limit + 1).collect()
    };
    let more = taken.len() > limit;
    taken.truncate(limit);
    if from_end {
        taken.reverse();
    }
    let (previous, next) = if from_end {
        (more, had_before)
    } else {
        (had_after, more)
    };
    let mut connection = Connection::new(previous, next);
    connection.edges.extend(
        taken
            .iter()
            .filter_map(|row| Some(Edge::new(cursor(row), node(row)?))),
    );
    Ok(connection)
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A cursor a caller gave, read with `read`: one that is not a key of the
/// list is refused, not taken for the list's start.
pub fn cursor<K>(
    given: &Option<String>,
    read: impl Fn(&str) -> Option<K>,
) -> Result<Option<K>, &'static str> {
    match given {
        None => Ok(None),
        Some(text) => read(text).map(Some).ok_or("not a cursor of this list"),
    }
}

/// `market/side/price`: an order's or a loan's key in its owner's list.
fn side_cursor(market: u64, side: bool, price: u64) -> String {
    format!("{market}/{}/{price}", side as u8)
}

fn side_from_cursor(text: &str) -> Option<(u64, bool, u64)> {
    let mut parts = text.split('/');
    let key = (
        number(parts.next()?)?,
        match parts.next()? {
            "0" => false,
            "1" => true,
            _ => return None,
        },
        number(parts.next()?)?,
    );
    parts.next().is_none().then_some(key)
}

fn lender_from_cursor(text: &str) -> Option<(u64, bool)> {
    let (market, side) = text.split_once('/')?;
    Some((
        number(market)?,
        match side {
            "0" => false,
            "1" => true,
            _ => return None,
        },
    ))
}

fn lower<K>(after: Option<K>, start: K) -> Bound<K> {
    after.map_or(Bound::Included(start), Bound::Excluded)
}

fn upper<K>(before: Option<K>, end: K) -> Bound<K> {
    before.map_or(Bound::Included(end), Bound::Excluded)
}

/// What books owe `user` in a token: (kept to be paid, written down),
/// over the first hundred of the user's rows.
fn owed_in(user: AccountNumber, token: u32) -> (u64, u64) {
    let table = OwedTable::with_service(exchange::SERVICE);
    table
        .get_index_pk()
        .range((user, 0, 0)..=(user, u64::MAX, u32::MAX))
        .take(MAX_ROWS)
        .filter(|o| o.token == token)
        .fold((0, 0), |(owed, short), o| {
            (owed.saturating_add(o.amount), short.saturating_add(o.short))
        })
}

/// The most tokens one `funds` query names: each is a call.
pub const MAX_FUNDS: usize = 16;

/// A row's place in `claims`: which of the four lists, and its key there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaimKey {
    Order(u64, bool, u64),
    Loan(u64, bool, u64),
    Stop(u64),
    Owed(u64, u32),
}

/// `o:market/side/price`, `l:market/side/price`, `s:number` or
/// `w:market/token`.
fn claim_from_cursor(text: &str) -> Option<ClaimKey> {
    let (list, key) = text.split_once(':')?;
    match list {
        "o" => side_from_cursor(key).map(|(m, s, p)| ClaimKey::Order(m, s, p)),
        "l" => side_from_cursor(key).map(|(m, s, p)| ClaimKey::Loan(m, s, p)),
        "s" => number(key).map(ClaimKey::Stop),
        "w" => {
            let (market, token) = key.split_once('/')?;
            Some(ClaimKey::Owed(
                number(market)?,
                u32::try_from(number(token)?).ok()?,
            ))
        }
        _ => None,
    }
}

enum ClaimRow {
    Order(Maker),
    Loan(Borrower),
    Stop(StopPosition),
    Owed(Owed),
}

impl ClaimRow {
    fn cursor(&self) -> String {
        match self {
            ClaimRow::Order(p) => format!("o:{}", side_cursor(p.market, p.bid, p.price)),
            ClaimRow::Loan(p) => format!("l:{}", side_cursor(p.market, p.long, p.price)),
            ClaimRow::Stop(p) => format!("s:{}", p.generation),
            ClaimRow::Owed(o) => format!("w:{}/{}", o.market, o.token),
        }
    }

    /// What the row's action would pay now. `None` where its level, cohort
    /// or market cannot be read (the row is then left out).
    fn claim(&self) -> Option<Claim> {
        let markets = MarketTable::with_service(exchange::SERVICE);
        let market = |id: u64| markets.get_index_pk().get(&id);
        let made = |action: &str,
                    m: &exchange::tables::tables::Market,
                    side: bool,
                    price: u64,
                    generation: u64,
                    base: u64,
                    quote: u64| Claim {
            action: action.to_string(),
            market: m.id.to_string(),
            side,
            price: price.to_string(),
            generation: generation.to_string(),
            base: m.base,
            base_amount: base.to_string(),
            quote: m.quote,
            quote_amount: quote.to_string(),
        };
        match self {
            ClaimRow::Order(p) => {
                let m = market(p.market)?;
                let g = PoolTable::with_service(exchange::SERVICE)
                    .get_index_pk()
                    .get(&p.generation)?;
                let paid = claims::proceeds(p.shares, g.index.get(), p.debt.get())?;
                // A bid is paid in base, an ask in quote.
                let (base, quote) = if p.bid { (paid, 0) } else { (0, paid) };
                Some(made(
                    "settle",
                    &m,
                    p.bid,
                    p.price,
                    p.generation,
                    base,
                    quote,
                ))
            }
            ClaimRow::Loan(p) => {
                let m = market(p.market)?;
                let g = LoanTable::with_service(exchange::SERVICE)
                    .get_index_pk()
                    .get(&p.generation)?;
                let paid = if g.active {
                    0
                } else {
                    claims::loan_claim(p.units, g.original_surplus, g.original_units)
                };
                // A long's surplus is quote, a short's base.
                let (base, quote) = if p.long { (0, paid) } else { (paid, 0) };
                Some(made(
                    "claim",
                    &m,
                    p.long,
                    p.price,
                    p.generation,
                    base,
                    quote,
                ))
            }
            ClaimRow::Stop(p) => {
                let pool = StopPoolTable::with_service(exchange::SERVICE)
                    .get_index_pk()
                    .get(&p.generation)?;
                let m = market(pool.market)?;
                let (refund, output) = match pool.batch {
                    Some(id) => {
                        let b = StopBatchTable::with_service(exchange::SERVICE)
                            .get_index_pk()
                            .get(&id)?;
                        claims::stop_claim(p.shares, b.refund_total, b.output_total, b.input_total)
                    }
                    None => (0, 0),
                };
                // The refund is of its input, the output is the other token.
                let (base, quote) = if pool.sell_base {
                    (refund, output)
                } else {
                    (output, refund)
                };
                Some(made(
                    "claimstop",
                    &m,
                    pool.sell_base,
                    0,
                    p.generation,
                    base,
                    quote,
                ))
            }
            ClaimRow::Owed(o) => {
                let m = market(o.market)?;
                // Nothing where `collect` would be refused now: a client
                // that collects everything leaves the row for later.
                let paid = collect_now(o);
                let (base, quote) = if o.token == m.base {
                    (paid, 0)
                } else {
                    (0, paid)
                };
                Some(made(
                    "collect",
                    &m,
                    o.token == m.base,
                    0,
                    o.token as u64,
                    base,
                    quote,
                ))
            }
        }
    }
}

#[derive(Default)]
pub struct Query {
    /// Who asks, where the request is one the account's own queries are
    /// answered to; nobody otherwise.
    pub user: Option<AccountNumber>,
}

impl Query {
    fn own(&self, user: AccountNumber) -> async_graphql::Result<()> {
        if self.user != Some(user) {
            return Err(async_graphql::Error::new(format!(
                "permission denied: these are {user}'s own, answered to {user} on the exchange's own host"
            )));
        }
        Ok(())
    }
}

/// One row of an account's history at the exchange: a stored `activity`
/// event (see `exchange_core::events::activity` for what `kind` says the
/// figures are). Amounts and prices are digits.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Activity {
    /// The stored event's number: the row's cursor.
    pub event_id: String,
    pub market: u64,
    pub kind: u8,
    pub side: bool,
    pub price: String,
    pub amount: String,
    pub other: String,
    pub item: String,
    /// The block's time, seconds since 1970, and the block (0 where the
    /// node no longer says).
    pub time: String,
    pub block_num: u32,
}

/// The query that reads `limit + 1` of an account's `activity` rows, the
/// newest first: the rows the events reader finds by the `owner` column's
/// index (`any_account = ?`), or by the index over (owner, market) where a
/// market is named, and nothing else: no row of another account is come
/// to. Each row then gets its block from the node's own record of blocks.
pub fn history_sql(market: Option<u64>, limit: usize, after: Option<u64>) -> String {
    let mut filter = String::from("any_account = ?");
    if let Some(market) = market {
        filter.push_str(&format!(" AND market = {market}"));
    }
    if let Some(after) = after {
        filter.push_str(&format!(" AND ROWID < {after}"));
    }
    format!(
        "WITH recent AS (SELECT ROWID AS event_id,market,kind,side,price,amount,other,item,time \
         FROM \"history.exchange.activity\" WHERE {filter} ORDER BY ROWID DESC LIMIT {}) \
         SELECT r.*,b.blockNum FROM recent r \
         LEFT JOIN \"history.transact.blockStart\" b ON b.ROWID=(\
         SELECT ROWID FROM \"history.transact.blockStart\" \
         WHERE ROWID<=r.event_id ORDER BY ROWID DESC LIMIT 1) \
         ORDER BY r.event_id DESC",
        limit + 1
    )
}

fn truth(v: &Value) -> bool {
    *v == true || v.as_u64() == Some(1) || v.as_str() == Some("1") || v.as_str() == Some("true")
}

/// The market a number in a query names: markets are numbered from 1.
fn market_id(id: u64) -> async_graphql::Result<u64> {
    if id == 0 {
        return Err(async_graphql::Error::new("there is no market 0"));
    }
    Ok(id)
}

// Both engines read this one block: async-graphql for a query sent as
// text (`/graphql`), psio for one sent as pql (`/pql`). psio's attribute
// is outermost, since it reads the block as written.
#[psio::graphql_object]
#[Object]
impl Query {
    /// One market by its number; null if there is none.
    async fn market(&self, id: u64) -> async_graphql::Result<Option<Market>> {
        Ok(market_of(market_id(id)?, true))
    }

    /// The markets, by number. A cursor is a market's number. A page is
    /// 20 rows where no size is given and never more than 100; a row is
    /// five point reads (see `market_of`), so a full page is at most 500.
    async fn markets(
        &self,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Market>> {
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = MarketTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((lower(after, 0), upper(before, u64::MAX)));
        // A small page where no size is given.
        let first = if first.is_none() && last.is_none() {
            Some(DEFAULT_MARKETS)
        } else {
            first
        };
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |m| m.id.to_string(),
            |m| market_of(m.id, false),
        )
    }

    /// One side of a market's book, the best price first: what all makers
    /// at a price offer together, never whose it is.
    async fn book(
        &self,
        market: u64,
        bid: bool,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Level>> {
        let id = market_id(market)?;
        // A level's place in its side is its priority, which is its cursor.
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = BookTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|p| (id, bid, p)), (id, bid, 0)),
            upper(before.map(|p| (id, bid, p)), (id, bid, u64::MAX)),
        ));
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |b| b.priority.to_string(),
            |b| {
                let p = PoolTable::with_service(exchange::SERVICE)
                    .get_index_pk()
                    .get(&b.generation)?;
                Some(Level {
                    market: p.market.to_string(),
                    bid: p.bid,
                    price: p.price.to_string(),
                    outgoing: p.outgoing.to_string(),
                    active: p.active,
                })
            },
        )
    }

    /// INTERIM: this and `candles` read the node's history through
    /// r-events' `sqlQuery` and the events service's index rows
    /// (`exchange::trades`, `exchange::candles`), the path the REST
    /// endpoints used. It is replaced when the events' typed history can
    /// be read over pql. Until then the only paging promised is what any
    /// history reader can keep: newest first, older rows after a cursor.
    ///
    /// A market's executions, the newest first, from the node's history
    /// (which a node may prune). `first` rows after `after` are older
    /// ones; with `before`, only those newer than that cursor. This list
    /// is read from its newest end only: `last` is refused.
    async fn trades(
        &self,
        market: u64,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Trade>> {
        let id = market_id(market)?;
        if last.is_some() {
            return Err("executions are read from the newest: give `first`".into());
        }
        let (limit, _) = page_size(first, None)?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        // The service's read: newest first, strictly older than its
        // `before` and strictly newer than its `after`.
        let text = exchange::trades::read(id, limit as u32, after, before)
            .map_err(async_graphql::Error::new)?;
        let answer: Value =
            serde_json::from_str(&text).map_err(|_| "the history's answer is not JSON")?;
        connection.has_next_page = !answer["next_before"].is_null();
        for row in answer["trades"].as_array().into_iter().flatten() {
            let event_id = digits(&row["event_id"]);
            connection.edges.push(Edge::new(
                event_id.clone(),
                Trade {
                    event_id,
                    sell_base: row["sell_base"] == true,
                    base_amount: digits(&row["base_amount"]),
                    quote_amount: digits(&row["quote_amount"]),
                    block_num: digits(&row["block_num"]),
                    time: digits(&row["time"]),
                    kind: digits(&row["kind"]),
                },
            ));
        }
        Ok(connection)
    }

    /// A market's bars of `interval` seconds (5, 15, 60, 3600 or 86400),
    /// the newest first: the bar that is still open (cursor `open`), then
    /// completed ones from the node's history. `first` rows after `after`
    /// are older ones. Read from its newest end only: `last` and `before`
    /// are refused. No bar is made up for a time without trades.
    async fn candles(
        &self,
        market: u64,
        interval: u32,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Candle>> {
        let id = market_id(market)?;
        if last.is_some() || before.is_some() {
            return Err("bars are read from the newest: give `first` and `after`".into());
        }
        if !exchange::candles::INTERVALS.contains(&interval) {
            return Err("a bar is 5, 15, 60, 3600 or 86400 seconds".into());
        }
        let (limit, _) = page_size(first, None)?;
        // After the open bar: every completed one, from the newest.
        let after_open = after.as_deref() == Some("open");
        let older_than = if after_open {
            None
        } else {
            cursor(&after, number)?
        };
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        // The service's read puts the open bar first on its newest page
        // and counts it in the page: one more is asked for where it is
        // then left out.
        let asked = (limit as u32 + after_open as u32).min(exchange::candles::MAX_PAGE);
        let text = exchange::candles::read(id, interval, asked, older_than)
            .map_err(async_graphql::Error::new)?;
        let answer: Value =
            serde_json::from_str(&text).map_err(|_| "the history's answer is not JSON")?;
        connection.has_next_page = !answer["next_before"].is_null();
        for row in answer["candles"].as_array().into_iter().flatten() {
            let complete = row["complete"] == true;
            if !complete && after_open {
                continue;
            }
            if connection.edges.len() == limit {
                connection.has_next_page = true;
                break;
            }
            let at = if complete {
                digits(&row["event_id"])
            } else {
                "open".to_string()
            };
            connection.edges.push(Edge::new(
                at,
                Candle {
                    time: digits(&row["time"]),
                    open: digits(&row["open"]),
                    high: digits(&row["high"]),
                    low: digits(&row["low"]),
                    close: digits(&row["close"]),
                    volume: digits(&row["volume"]),
                    quote_volume: digits(&row["quote_volume"]),
                    trades: digits(&row["trades"]),
                    complete,
                },
            ));
        }
        Ok(connection)
    }

    /// A token's details by its number; null if there is none.
    async fn token(&self, id: u32) -> async_graphql::Result<Option<Token>> {
        Ok(token_lookup(id))
    }

    /// Whether the exchange takes deposits of a token: it has accepted it
    /// and offers trading balances in it in the token ledger
    /// (`offer(token)`, which anybody may call, and `create` calls). A
    /// deposit of a token not yet offered is refused by the ledger.
    async fn token_offered(&self, id: u32) -> async_graphql::Result<bool> {
        Ok(OfferedTable::with_service(exchange::SERVICE)
            .get_index_pk()
            .get(&id)
            .is_some())
    }

    /// What the exchange holds for `user` in each of the tokens named (at
    /// most 16): its trading balances. The user only. One call a token;
    /// the tokens of an account are not listed (the exchange keeps no list
    /// of them): a client names the tokens of the markets it shows.
    async fn funds(
        &self,
        user: AccountNumber,
        token_ids: Vec<u32>,
    ) -> async_graphql::Result<Vec<Funds>> {
        self.own(user)?;
        if token_ids.len() > MAX_FUNDS {
            return Err("at most 16 tokens a query".into());
        }
        let mut ids = token_ids;
        ids.sort_unstable();
        ids.dedup();
        Ok(ids
            .into_iter()
            .map(|token| {
                let row = Tokens::call().getEscrow(token, funds_of(user));
                let (owed, short) = owed_in(user, token);
                Funds {
                    token,
                    held: row.amount.value.to_string(),
                    opened: row.exists,
                    frozen: row.orders & FROZEN != 0,
                    owed: owed.to_string(),
                    short: short.to_string(),
                }
            })
            .collect())
    }

    /// What `user` did at the exchange, the newest first: executions as a
    /// taker, orders placed and taken back, the proceeds of resting
    /// orders' fills (a maker's record of them), stops, lending, loans,
    /// liquidity and markets made: the stored `activity` events of that
    /// account, optionally of one market. `first` rows (at most 100)
    /// after `after` are older ones; read from its newest end only.
    /// Deposits and withdrawals are the account's own transfers in the
    /// token ledger and are in ITS history, not here. From the node's
    /// history, which a node may prune. The user only.
    async fn history(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Activity>> {
        self.own(user)?;
        let market = market.map(market_id).transpose()?;
        let (limit, _) = page_size(first, None)?;
        let after = cursor(&after, number)?;
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        let reply = psibase::services::r_events::Wrapper::call().sqlQuery(
            history_sql(market, limit, after),
            vec![user.to_string().into()],
        );
        let rows: Vec<Value> =
            serde_json::from_slice(&reply).map_err(|_| "the history's answer is not JSON")?;
        connection.has_next_page = rows.len() > limit;
        for row in rows.iter().take(limit) {
            let event_id = digits(&row["event_id"]);
            let small = |field: &str| digits(&row[field]).parse::<u64>().unwrap_or(0);
            connection.edges.push(Edge::new(
                event_id.clone(),
                Activity {
                    event_id,
                    market: small("market"),
                    kind: small("kind") as u8,
                    side: truth(&row["side"]),
                    price: digits(&row["price"]),
                    amount: digits(&row["amount"]),
                    other: digits(&row["other"]),
                    item: digits(&row["item"]),
                    time: digits(&row["time"]),
                    block_num: small("blockNum") as u32,
                },
            ));
        }
        Ok(connection)
    }

    /// What actions of the exchange would pay `user` now: every order
    /// (`settle`), every loan (`claim`), every stop (`claimstop`) and
    /// every payout owed (`collect`) of
    /// theirs, in that order and each in the order of its own list, with
    /// the amounts in the market's two tokens, which may be nothing. Read
    /// from its start only: `first` rows after `after`. Each row is a few
    /// point reads; whether the ledger still holds the book's funds is not
    /// asked here (an action against a short book is refused in the
    /// service's words). The user only.
    async fn claims(
        &self,
        user: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Claim>> {
        self.own(user)?;
        if last.is_some() || before.is_some() {
            return Err("claims are read from the start: give `first` and `after`".into());
        }
        let after = cursor(&after, claim_from_cursor)?;
        // Where each of the three lists starts: after the cursor in its
        // own list, at the start of a later one, nowhere in an earlier one.
        let (orders_from, loans_from, stops_from, owed_from) = match after {
            None => (Some(None), Some(None), Some(None), Some(None)),
            Some(ClaimKey::Order(m, s, p)) => {
                (Some(Some((m, s, p))), Some(None), Some(None), Some(None))
            }
            Some(ClaimKey::Loan(m, s, p)) => (None, Some(Some((m, s, p))), Some(None), Some(None)),
            Some(ClaimKey::Stop(g)) => (None, None, Some(Some(g)), Some(None)),
            Some(ClaimKey::Owed(m, t)) => (None, None, None, Some(Some((m, t)))),
        };
        let owed_table = OwedTable::with_service(exchange::SERVICE);
        let owed_index = owed_table.get_index_pk();
        let makers = MakerTable::with_service(exchange::SERVICE);
        let borrowers = BorrowerTable::with_service(exchange::SERVICE);
        let stops = StopPositionTable::with_service(exchange::SERVICE);
        let (maker_index, borrower_index, stop_index) = (
            makers.get_index_pk(),
            borrowers.get_index_pk(),
            stops.get_index_pk(),
        );
        let end = (user, u64::MAX, true, u64::MAX);
        let orders = orders_from.into_iter().flat_map(|from| {
            maker_index
                .range((
                    lower(from.map(|(m, s, p)| (user, m, s, p)), (user, 0, false, 0)),
                    Bound::Included(end),
                ))
                .map(ClaimRow::Order)
        });
        let loans = loans_from.into_iter().flat_map(|from| {
            borrower_index
                .range((
                    lower(from.map(|(m, s, p)| (user, m, s, p)), (user, 0, false, 0)),
                    Bound::Included(end),
                ))
                .map(ClaimRow::Loan)
        });
        let stops = stops_from.into_iter().flat_map(|from| {
            stop_index
                .range((
                    lower(from.map(|g| (user, g)), (user, 0)),
                    Bound::Included((user, u64::MAX)),
                ))
                .map(ClaimRow::Stop)
        });
        let owed = owed_from.into_iter().flat_map(|from| {
            owed_index
                .range((
                    lower(from.map(|(m, t)| (user, m, t)), (user, 0, 0)),
                    Bound::Included((user, u64::MAX, u32::MAX)),
                ))
                .map(ClaimRow::Owed)
        });
        let (limit, _) = page_size(first, None)?;
        let mut taken: Vec<ClaimRow> = orders
            .chain(loans)
            .chain(stops)
            .chain(owed)
            .take(limit + 1)
            .collect();
        let more = taken.len() > limit;
        taken.truncate(limit);
        let mut connection = Connection::new(after.is_some(), more);
        connection.edges.extend(
            taken
                .iter()
                .filter_map(|row| Some(Edge::new(row.cursor(), row.claim()?))),
        );
        Ok(connection)
    }

    /// `user`'s limit orders, by market, side and price; with `market`,
    /// that market's only. The user only.
    async fn orders(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Order>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (
            cursor(&after, side_from_cursor)?,
            cursor(&before, side_from_cursor)?,
        );
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = MakerTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(
                after.map(|(m, s, p)| (user, m, s, p)),
                (user, low, false, 0),
            ),
            upper(
                before.map(|(m, s, p)| (user, m, s, p)),
                (user, high, true, u64::MAX),
            ),
        ));
        page(
            rows.filter(|r| within.map_or(true, |m| r.market == m)),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| side_cursor(r.market, r.bid, r.price),
            order_of,
        )
    }

    /// One of `user`'s orders by its key; null if there is none. The user only.
    async fn order(
        &self,
        user: AccountNumber,
        market: u64,
        bid: bool,
        price: u64,
    ) -> async_graphql::Result<Option<Order>> {
        self.own(user)?;
        let key = (user, market_id(market)?, bid, price);
        Ok(MakerTable::with_service(exchange::SERVICE)
            .get_index_pk()
            .get(&key)
            .and_then(|p| order_of(&p)))
    }

    /// `user`'s loans, by market, direction and price; with `market`,
    /// that market's only. The user only.
    async fn loans(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LoanPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (
            cursor(&after, side_from_cursor)?,
            cursor(&before, side_from_cursor)?,
        );
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = BorrowerTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(
                after.map(|(m, s, p)| (user, m, s, p)),
                (user, low, false, 0),
            ),
            upper(
                before.map(|(m, s, p)| (user, m, s, p)),
                (user, high, true, u64::MAX),
            ),
        ));
        page(
            rows.filter(|r| within.map_or(true, |m| r.market == m)),
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| side_cursor(r.market, r.long, r.price),
            loan_of,
        )
    }

    /// One of `user`'s loans by its key; null if there is none. The user only.
    async fn loan(
        &self,
        user: AccountNumber,
        market: u64,
        long: bool,
        price: u64,
    ) -> async_graphql::Result<Option<LoanPosition>> {
        self.own(user)?;
        let key = (user, market_id(market)?, long, price);
        Ok(BorrowerTable::with_service(exchange::SERVICE)
            .get_index_pk()
            .get(&key)
            .and_then(|p| loan_of(&p)))
    }

    /// What `user` lent, by market and token side; with `market`, that
    /// market's only. The user only.
    async fn lenders(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LenderPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (
            cursor(&after, lender_from_cursor)?,
            cursor(&before, lender_from_cursor)?,
        );
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = LenderTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|(m, s)| (user, m, s)), (user, low, false)),
            upper(before.map(|(m, s)| (user, m, s)), (user, high, true)),
        ));
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| format!("{}/{}", r.market, r.base as u8),
            |r| {
                Some(LenderPosition {
                    market: r.market.to_string(),
                    base: r.base,
                    shares: r.shares.to_string(),
                })
            },
        )
    }

    /// `user`'s shares of relays, by market; with `market`, that market's
    /// only. The user only.
    async fn liquidity(
        &self,
        user: AccountNumber,
        market: Option<u64>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, LiquidityPosition>> {
        self.own(user)?;
        let within = market.map(market_id).transpose()?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let (low, high) = within.map_or((0, u64::MAX), |m| (m, m));
        let table = LiquidityTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        let rows = index.range((
            lower(after.map(|m| (user, m)), (user, low)),
            upper(before.map(|m| (user, m)), (user, high)),
        ));
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| r.market.to_string(),
            |r| {
                Some(LiquidityPosition {
                    market: r.market.to_string(),
                    shares: r.shares.to_string(),
                })
            },
        )
    }

    /// `user`'s stop orders, the newest first, in every market (they are
    /// kept by the account, not by market). A cursor is a stop's number.
    /// The user only.
    async fn stops(
        &self,
        user: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Stop>> {
        self.own(user)?;
        let (after, before) = (cursor(&after, number)?, cursor(&before, number)?);
        let table = StopPositionTable::with_service(exchange::SERVICE);
        let index = table.get_index_pk();
        // The list runs from the highest number down: what is after a
        // cursor in it is below that number in the table.
        let rows = index
            .range((
                lower(before.map(|g| (user, g)), (user, 0)),
                upper(after.map(|g| (user, g)), (user, u64::MAX)),
            ))
            .rev();
        page(
            rows,
            first,
            last,
            after.is_some(),
            before.is_some(),
            |r| r.generation.to_string(),
            stop_of,
        )
    }

    /// One of `user`'s stops by its number; null if there is none. The user only.
    async fn stop(
        &self,
        user: AccountNumber,
        generation: u64,
    ) -> async_graphql::Result<Option<Stop>> {
        self.own(user)?;
        let key = (user, generation);
        Ok(StopPositionTable::with_service(exchange::SERVICE)
            .get_index_pk()
            .get(&key)
            .and_then(|p| stop_of(&p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(SimpleObject)]
    struct N {
        n: u32,
    }

    fn numbers(c: &Connection<String, N>) -> Vec<u32> {
        c.edges.iter().map(|e| e.node.n).collect()
    }

    fn of(
        rows: std::ops::Range<u32>,
        first: Option<i32>,
        last: Option<i32>,
        after: bool,
        before: bool,
    ) -> Connection<String, N> {
        page(
            rows,
            first,
            last,
            after,
            before,
            |n| n.to_string(),
            |n| Some(N { n: *n }),
        )
        .unwrap()
    }

    #[test]
    fn a_page_is_taken_from_either_end_in_the_lists_order_and_says_whether_there_is_more() {
        let c = of(0..7, Some(3), None, false, false);
        assert_eq!(numbers(&c), [0, 1, 2]);
        assert!(c.has_next_page && !c.has_previous_page);
        let c = of(3..7, Some(10), None, true, false);
        assert_eq!(numbers(&c), [3, 4, 5, 6]);
        assert!(!c.has_next_page && c.has_previous_page);
        let c = of(0..7, None, Some(2), false, false);
        assert_eq!(numbers(&c), [5, 6]);
        assert!(c.has_previous_page && !c.has_next_page);
        let c = of(0..5, None, Some(10), false, true);
        assert_eq!(numbers(&c), [0, 1, 2, 3, 4]);
        assert!(!c.has_previous_page && c.has_next_page);
        assert_eq!(c.edges[4].cursor, "4");
    }

    #[test]
    fn no_page_is_longer_than_the_cap_and_a_size_is_one_end() {
        assert_eq!(page_size(Some(100_000), None), Ok((MAX_ROWS, false)));
        assert_eq!(page_size(Some(-5), None), Ok((0, false)));
        assert_eq!(page_size(None, Some(7)), Ok((7, true)));
        assert_eq!(page_size(None, None), Ok((MAX_ROWS, false)));
        assert!(page_size(Some(1), Some(1)).is_err());
        assert_eq!(
            numbers(&of(0..500, Some(1000), None, false, false)).len(),
            MAX_ROWS
        );
    }

    #[test]
    fn a_cursor_is_the_rows_key_and_what_is_not_a_key_is_refused() {
        assert_eq!(
            side_from_cursor(&side_cursor(7, true, 99)),
            Some((7, true, 99))
        );
        assert_eq!(side_from_cursor("7/0/1"), Some((7, false, 1)));
        for bad in [
            "",
            "7",
            "7/2/1",
            "7/1",
            "7/1/1/1",
            "-7/1/1",
            "+7/1/1",
            "7/1/x",
            "999999999999999999999/1/1",
        ] {
            assert_eq!(side_from_cursor(bad), None, "{bad}");
        }
        assert_eq!(
            claim_from_cursor("o:7/1/99"),
            Some(ClaimKey::Order(7, true, 99))
        );
        assert_eq!(
            claim_from_cursor("l:7/0/99"),
            Some(ClaimKey::Loan(7, false, 99))
        );
        assert_eq!(claim_from_cursor("s:12"), Some(ClaimKey::Stop(12)));
        for bad in ["", "7/1/99", "x:7/1/99", "s:7/1/99", "o:12", "s:", "s:-1"] {
            assert_eq!(claim_from_cursor(bad), None, "{bad}");
        }
        assert_eq!(lender_from_cursor("3/1"), Some((3, true)));
        assert_eq!(lender_from_cursor("3/2"), None);
        assert_eq!(number("+1"), None);
        assert_eq!(
            cursor(&Some("nope".to_string()), number),
            Err("not a cursor of this list")
        );
        assert_eq!(cursor(&None, number), Ok(None));
    }
}
