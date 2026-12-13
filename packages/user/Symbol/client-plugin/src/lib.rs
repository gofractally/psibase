//! The symbol service's client plugin: `symbol`'s `/client/client-plugin.wasm`.
//!
//! It keeps nothing: a price and who holds a symbol are asked of the node
//! when they are wanted. What it adds to a transaction are actions of the
//! symbol service only (the broker writes the service), and where a step
//! is another service's (accepting or offering the symbol's NFT) it hands
//! the transaction on to that service's plugin. A PAYMENT is asked of the
//! wallet's plugin (`request_payment`): the wallet decides whether the
//! person must be asked, asks in its own view, and adds its own transfer;
//! this plugin never builds or describes it.

pub use symbol_client_api as api;

use api::{ApiHandler, Done, FreeSymbol, MyTokens, Offer, Quote, TokenChoice, TokenLabel};
use psibase::services::symbol::Wrapper as Service;
use psibase::services::token_types::Quantity;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::{
    envelope, host, kind, Connection, Edge, Error, Page, PageInfo, Remote, Result,
};
use serde::Deserialize;

struct Symbol;

/// The nft and tokens plugins' methods this one calls, declared here so
/// that this crate does not link theirs: a method is its name and its
/// packed arguments.
mod others {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Nft = "nft" {
            fn accept(tx: u64, id: u32, memo: String);
            fn offer(tx: u64, id: u32, to: String, memo: String);
        }
    }
    interface! {
        pub trait Wallet = "tokens" {
            fn token(id: u32) -> Option<tokens_client_api::TokenInfo>;
            fn issued_by_user(page: psibase_client_plugin::Page) -> psibase_client_plugin::Connection<tokens_client_api::TokenInfo>;
            fn request_read() -> String;
            fn request_payment(tx: u64, token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, memo: String, standing: Option<tokens_client_api::Limits>, back: String) -> bool;
        }
    }
}

fn nft() -> others::nft::Proxy<Remote> {
    others::nft::Proxy(Remote::new("nft"))
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

/// The first error of an answer, in the service's own words.
fn refusal(errors: &serde_json::Value) -> Option<String> {
    let first = errors.as_array()?.first()?;
    Some(
        first
            .get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| first.to_string()),
    )
}

/// A query of the symbol service. An answer that carries an error is a
/// FAILURE with the service's own sentence, whatever else it carries:
/// never an empty list. (A chain whose symbol service was started before
/// it kept who holds which symbol says so this way.)
async fn ask<T: for<'a> Deserialize<'a>>(query: String) -> Result<T> {
    let text = host::query(query).await?;
    let answer: Answer<T> = serde_json::from_str(&text)
        .map_err(|e| Error::new(format!("the symbol service's answer: {e}")))?;
    if let Some(words) = answer.errors.as_ref().and_then(refusal) {
        return Err(Error::new(words));
    }
    answer
        .data
        .ok_or_else(|| Error::new("the symbol service answered nothing"))
}

/// A symbol as a person types it, as the chain names it. Only letters
/// reach a query or an action.
fn name(text: &str) -> Result<(String, AccountNumber)> {
    let lower = text.trim().to_ascii_lowercase();
    if lower.len() < 3 || lower.len() > 7 || !lower.chars().all(|c| c.is_ascii_lowercase()) {
        return Err(Error::new("a symbol is 3 to 7 letters"));
    }
    let number =
        AccountNumber::from_exact(&lower).map_err(|_| Error::new("a symbol is 3 to 7 letters"))?;
    Ok((lower, number))
}

fn units(text: &str) -> Result<u64> {
    text.trim().parse().map_err(|_| {
        Error::new("a price is digits: the smallest unit of the token symbols are sold for")
    })
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::new("not-signed-in: sign in first"));
    }
    Ok(user)
}

/// A method that adds to a transaction is another plugin's to call, never
/// a view's: a view of this app uses `buy`, and another app's view cannot
/// reach this plugin at all.
fn from_a_plugin() -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender) || sender == envelope::HOST {
        return Err(Error::new(
            "this adds to a transaction another plugin opened: it is called by a plugin",
        ));
    }
    Ok(sender)
}

/// This app's own view, and nobody else: the commands and what is shown
/// of the signed-in user.
fn own_view() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the symbol app's own view; another app's plugin uses buy_for, assign and unassign"))
}

/// The words every view shows: worked out here, once, so that the page
/// and the terminal cannot differ.
pub mod words {
    use super::api::{offer, Offer, Quote, TokenLabel};

    /// A token as the wallet calls it: `label` is the wallet's plugin's
    /// own (`TokenInfo::label`, its one rule for every view), `note` what
    /// stands beside it on request. Nothing of it is worked out here.
    pub fn label(id: u32, label: String, note: String) -> TokenLabel {
        TokenLabel { id, label, note }
    }

    /// Units as a decimal: "12.5", "3", "0.001".
    pub fn decimal(units: u64, precision: u8) -> String {
        let digits = format!("{units:0>width$}", width = precision as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - precision as usize);
        let part = part.trim_end_matches('0');
        if part.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{part}")
        }
    }

    /// Why `text` cannot be a symbol; `None` when it can.
    pub fn not_a_name(text: &str) -> Option<&'static str> {
        let text = text.trim();
        if text.is_empty() {
            return Some("A symbol is a short name for a token: 3 to 7 letters.");
        }
        if !text.chars().all(|c| c.is_ascii_alphabetic()) {
            return Some("A symbol has letters only: no digits, spaces or signs.");
        }
        if text.len() < 3 || text.len() > 7 {
            return Some("A symbol is 3 to 7 letters.");
        }
        None
    }

    /// What is shown of a name, from the service's quote of it and the
    /// token it is paid in.
    pub fn offer_of(quote: &Quote, paid_in: Option<(TokenLabel, u8)>) -> Offer {
        let symbol = quote.symbol.to_ascii_uppercase();
        let plain = |state: &str, says: String| Offer {
            symbol: symbol.clone(),
            state: state.to_string(),
            says,
            ..Offer::default()
        };
        if quote.taken {
            return plain(
                offer::TAKEN,
                format!("{symbol} is taken. Try another name."),
            );
        }
        if !quote.on_sale {
            return plain(
                offer::NOT_SOLD,
                format!(
                    "Names of {} letters are not sold on this network.",
                    quote.symbol.len()
                ),
            );
        }
        let Some((paid_in, precision)) = paid_in.filter(|_| quote.open && quote.token_id != 0)
        else {
            return plain(
                offer::NOT_SOLD,
                "Symbols are not sold on this network yet.".to_string(),
            );
        };
        let units: u64 = quote.price.parse().unwrap_or(0);
        let price = decimal(units, precision);
        Offer {
            says: format!("{symbol} is available for {price} {}.", paid_in.label),
            symbol,
            state: offer::FOR_SALE.to_string(),
            price,
            price_units: units.to_string(),
            paid_in,
        }
    }

    /// `on`: the token it went on, as the wallet called it BEFORE.
    pub fn bought(symbol: &str, on: Option<&TokenLabel>) -> String {
        match on {
            Some(token) => format!(
                "{} is yours. {} is now called {}.",
                symbol.to_ascii_uppercase(),
                token.label,
                symbol.to_ascii_uppercase()
            ),
            None => format!(
                "{} is yours. Put it on one of your tokens whenever you like.",
                symbol.to_ascii_uppercase()
            ),
        }
    }

    /// `token`: as the wallet called it BEFORE the symbol went on.
    pub fn put_on(symbol: &str, token: &TokenLabel) -> String {
        format!(
            "{} is now called {}.",
            token.label,
            symbol.to_ascii_uppercase()
        )
    }

    pub fn taken_off(symbol: &str) -> String {
        format!(
            "{} is off its token. It is still yours, to put on a token again.",
            symbol.to_ascii_uppercase()
        )
    }

    /// Why a token that has a symbol cannot take another.
    pub fn has_one(symbol: &str) -> String {
        format!("It is called {symbol} already. Take that off to give it another.")
    }

    pub const DECLINED: &str = "You declined the payment in your wallet. Nothing was bought.";
    pub const NOT_YOURS: &str = "Only the account that created a token gives it a symbol.";
    pub const SIGN_IN: &str = "Sign in to buy a symbol.";
    /// A symbol whose NFT the user took, or that somebody else offered
    /// them: putting it on a token needs a step of the NFT app's, which a
    /// browser does not sign for another app yet.
    pub const HELD_ELSEWHERE: &str = "This symbol is kept with your collectibles. Putting it on a token from this page is not possible yet; it can be done from the terminal.";
}

/// The wallet's app. Its plugin is the one other reader of what the user
/// holds and was offered: its `symbols` list is this plugin's answer.
const WALLET: &str = "tokens";

/// The wallet's plugin, serving a request the wallet's own view started.
/// The broker writes both words: the sender (`tokens` is that app's
/// plugin, `tokens/view` one of its views, and a view reaches only its
/// own app's plugin) and the origin (the app whose view started the chain
/// of requests).
fn the_wallet_for_its_own_view(sender: &str, origin: &str) -> bool {
    sender == WALLET && origin == WALLET
}

/// A refusal names who asked and whose view started the request.
fn refused(sender: String, origin: String, what: &str) -> Error {
    let who = if sender.is_empty() {
        "nobody".to_string()
    } else {
        sender
    };
    Error::new(format!(
        "{who} (on a request {} started) {what}",
        if origin.is_empty() {
            "no view"
        } else {
            &origin
        }
    ))
}

/// What the user holds, and above all what the user was OFFERED, is the
/// user's alone: it is answered to this app's own view, and to the
/// wallet's plugin while that serves a request the wallet's own view
/// started. Anybody else is refused, the host included.
fn may_read_the_users_symbols() -> Result<()> {
    let (sender, origin, service) = (host::sender(), host::origin(), host::service());
    let own_view = envelope::is_view(&sender) && origin == service;
    if own_view || the_wallet_for_its_own_view(&sender, &origin) {
        return Ok(());
    }
    Err(refused(sender, origin, "may not read the symbols you hold or were offered: they are shown in the symbol app and in the wallet only"))
}

/// `assign` looks a name up among the symbols the user holds or was
/// offered, so whether it goes on or fails says which of them it is: the
/// same knowledge as the list, one name at a time. It is the wallet's
/// plugin's to call, on a request the wallet's own view started, and
/// nobody else's. This is asked BEFORE anything is read or sent, and the
/// refusal is the same whatever the name.
fn may_assign_the_users_symbols() -> Result<()> {
    let (sender, origin) = (host::sender(), host::origin());
    if the_wallet_for_its_own_view(&sender, &origin) {
        return Ok(());
    }
    Err(refused(sender, origin, "may not put a symbol of yours on a token: which symbols you hold or were offered is yours alone, and a symbol is put on a token in the wallet only"))
}

/// A cursor is only what an earlier answer handed out; anything else
/// cannot end the query's text.
fn cursor(c: &Option<String>) -> Result<Option<String>> {
    match c {
        Some(c)
            if c.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '+' || ch == '/' || ch == '=') =>
        {
            Ok(Some(c.clone()))
        }
        Some(_) => Err(Error::new("not a cursor of this list")),
        None => Ok(None),
    }
}

/// The page asked for, as the arguments of the service's connection.
fn page_arguments(user: &AccountNumber, page: &Page) -> Result<String> {
    let mut arguments = format!("user: \"{user}\"");
    if let Some(n) = page.first {
        arguments.push_str(&format!(
            ", first: {}",
            n.min(psibase_client_plugin::page::MAX_PAGE)
        ));
    }
    if let Some(n) = page.last {
        arguments.push_str(&format!(
            ", last: {}",
            n.min(psibase_client_plugin::page::MAX_PAGE)
        ));
    }
    if let Some(c) = cursor(&page.after)? {
        arguments.push_str(&format!(", after: \"{c}\""));
    }
    if let Some(c) = cursor(&page.before)? {
        arguments.push_str(&format!(", before: \"{c}\""));
    }
    Ok(arguments)
}

/// The signed-in user's free symbols, a page of them: the page asked for
/// is the page asked of the service, in the service's order (what the
/// user OWNS first, then what they were OFFERED; each by the symbol's
/// number, whose order need not be the alphabet's). Nothing is cut or
/// sorted here. No caller is checked here: `free_symbols` and `card` do
/// that, each by its own rule.
async fn free_page(page: &Page) -> Result<Connection<FreeSymbol>> {
    page.size()?;
    let user = host::user();
    if user.is_empty() {
        return Ok(Connection::default());
    }
    #[derive(Deserialize)]
    struct RowEdge {
        node: HeldSymbol,
        cursor: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Info {
        has_next_page: bool,
        has_previous_page: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Rows {
        edges: Vec<RowEdge>,
        page_info: Info,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        free_symbols: Rows,
    }
    let user = AccountNumber::from_exact(&user).map_err(|_| Error::new("not an account"))?;
    let arguments = page_arguments(&user, page)?;
    let rows = ask::<Data>(format!(
        "query {{ freeSymbols({arguments}) {{ edges {{ node {{ symbol nft offered }} cursor }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"
    ))
    .await?
    .free_symbols;
    let edges: Vec<Edge<FreeSymbol>> = rows
        .edges
        .into_iter()
        .map(|e| Edge {
            cursor: e.cursor,
            node: FreeSymbol {
                symbol: e.node.symbol,
                nft: e.node.nft,
                offered: e.node.offered,
            },
        })
        .collect();
    Ok(Connection {
        page_info: PageInfo {
            has_next_page: rows.page_info.has_next_page,
            has_previous_page: rows.page_info.has_previous_page,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 0,
    })
}

#[derive(Deserialize)]
struct HeldSymbol {
    symbol: String,
    nft: u32,
    offered: bool,
}

/// The one free symbol `symbol` of `user`, held or offered, by its key:
/// not looked for in a list (a list is a page, and would miss it).
async fn free_symbol_of(user: &str, symbol: &str) -> Result<Option<HeldSymbol>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        free_symbol: Option<HeldSymbol>,
    }
    let user = AccountNumber::from_exact(user).map_err(|_| Error::new("not an account"))?;
    Ok(ask::<Data>(format!(
        r#"query {{ freeSymbol(user: "{user}", symbol: "{symbol}") {{ symbol nft offered }} }}"#
    ))
    .await?
    .free_symbol)
}

async fn assigned_of(token: u32) -> Result<Option<HeldSymbol>> {
    #[derive(Deserialize)]
    struct Data {
        assigned: Option<HeldSymbol>,
    }
    Ok(ask::<Data>(format!(
        r#"query {{ assigned(tokenId: {token}) {{ symbol nft offered }} }}"#
    ))
    .await?
    .assigned)
}

/// What is public of a token (precision, issuer, symbol on it), and HOW
/// IT IS CALLED, which is the wallet's word.
struct Facts {
    precision: u8,
    issuer: String,
    symbol: String,
    /// The wallet's plugin's label of the token, and what the wallet
    /// says stands beside it on request (its (i)).
    called: String,
    note: String,
    /// The wallet's record of it has no name of its issuer's.
    unnamed: bool,
}

impl Facts {
    fn label(&self, id: u32) -> TokenLabel {
        words::label(id, self.called.clone(), self.note.clone())
    }
}

/// How the wallet calls a token: its plugin's own label (the one rule for
/// every view), the note that stands beside it on request, and whether
/// its issuer has named it. Where the wallet cannot be asked, as this
/// service names the token: its symbol, or its number; no note, and
/// nothing said of a name.
async fn called(id: u32, symbol: &str) -> (String, String, bool) {
    match others::wallet::Proxy(Remote::new(WALLET)).token(id).await {
        Ok(Some(info)) => (
            info.label(),
            info.label_note().to_string(),
            info.name.is_empty(),
        ),
        _ if symbol.is_empty() => (format!("#{id}"), String::new(), false),
        _ => (symbol.to_ascii_uppercase(), String::new(), false),
    }
}

/// A token of the person's own, from the wallet's record of it.
fn choice_of(info: &tokens_client_api::TokenInfo) -> TokenChoice {
    let symbol = info.symbol.to_ascii_uppercase();
    TokenChoice {
        token: words::label(info.id, info.label(), info.label_note().to_string()),
        yours: true,
        problem: if symbol.is_empty() {
            String::new()
        } else {
            words::has_one(&symbol)
        },
        symbol,
        unnamed: info.name.is_empty(),
    }
}

async fn facts_of(token: u32) -> Result<Option<Facts>> {
    #[derive(Deserialize)]
    struct Raw {
        precision: u8,
        issuer: String,
        symbol: String,
    }
    #[derive(Deserialize)]
    struct Data {
        token: Option<Raw>,
    }
    let Some(raw) = ask::<Data>(format!(
        "query {{ token(id: {token}) {{ precision issuer symbol }} }}"
    ))
    .await?
    .token
    else {
        return Ok(None);
    };
    let (called, note, unnamed) = called(token, &raw.symbol).await;
    Ok(Some(Facts {
        precision: raw.precision,
        issuer: raw.issuer,
        symbol: raw.symbol,
        called,
        note,
        unnamed,
    }))
}

/// Where a buyer's payment goes: what this service holds for them.
fn paid_into(user: &str) -> tokens_client_api::Address {
    tokens_client_api::Address::held(host::service(), user, api::PAYMENT)
}

fn done(text: String, applied: host::Applied) -> Done {
    Done {
        text,
        block: applied.block.as_ref().map_or(0, |b| b.number),
    }
}

/// A refusal of the chain's, as a person reads it.
fn plain(error: Error) -> Error {
    let text = error.text();
    for (has, says) in [
        ("only the token's owner", words::NOT_YOURS),
        (
            "token already has a symbol",
            "That token has a symbol already. Take it off first.",
        ),
        (
            "Symbol already exists",
            "Somebody took that name a moment ago. Try another.",
        ),
        (
            "symbol is already in use",
            "That symbol is on another token.",
        ),
    ] {
        if text.contains(has) {
            return Error::of(error.kind(), says);
        }
    }
    error
}

async fn quote_of(text: &str) -> Result<Quote> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        taken: bool,
        on_sale: bool,
        price: String,
        token: u32,
        open: bool,
    }
    #[derive(Deserialize)]
    struct Data {
        quote: Raw,
    }
    let (symbol, _) = name(text)?;
    let raw = ask::<Data>(format!(
        r#"query {{ quote(symbol: "{symbol}") {{ taken onSale price token open }} }}"#
    ))
    .await?
    .quote;
    Ok(Quote {
        symbol,
        taken: raw.taken,
        on_sale: raw.on_sale,
        price: raw.price,
        token_id: raw.token,
        open: raw.open,
    })
}

impl ApiHandler for Symbol {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<psibase_client_plugin::card::Card> {
        use psibase_client_plugin::card::{self, Card};
        if !card::for_this_caller() {
            return Err(psibase_client_plugin::Error::new(
                "a card is for the landing page",
            ));
        }
        let mut card = Card {
            title: "Symbols".to_string(),
            lines: vec!["Names for tokens".to_string()],
            ..Card::default()
        };
        if !host::user().is_empty() {
            // The landing page gets a number, never the names.
            // (A service that cannot say leaves the line out: a card
            // is a summary, and the app's own view says why.)
            if let Ok(free) = free_page(&Page::first(10)).await {
                if !free.edges.is_empty() {
                    let more = if free.page_info.has_next_page {
                        "+"
                    } else {
                        ""
                    };
                    card.lines.push(format!(
                        "You hold {}{more} on no token yet",
                        free.edges.len()
                    ));
                }
            }
        }
        Ok(card)
    }

    async fn quote(&self, name: String) -> Result<Quote> {
        quote_of(&name).await
    }

    async fn free_symbols(&self, page: Page) -> Result<Connection<FreeSymbol>> {
        may_read_the_users_symbols()?;
        free_page(&page).await
    }

    async fn assigned(&self, token: u32) -> Result<Option<String>> {
        Ok(assigned_of(token).await?.map(|held| held.symbol))
    }

    async fn buy_for(
        &self,
        tx: u64,
        token: u32,
        name_text: String,
        max_price: String,
    ) -> Result<()> {
        from_a_plugin()?;
        signed_in()?;
        let (_, symbol) = name(&name_text)?;
        let action = Service::pack().buyFor(token, symbol, Quantity::new(units(&max_price)?));
        host::join_transaction(tx)
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }

    async fn assign(&self, tx: u64, token: u32, name_text: String) -> Result<()> {
        may_assign_the_users_symbols()?;
        let user = signed_in()?;
        let (lower, symbol) = name(&name_text)?;
        let held = free_symbol_of(&user, &lower).await?.ok_or_else(|| {
            Error::new(format!(
                "you do not hold the symbol {lower}, or it is on a token already"
            ))
        })?;
        // Offered and not yet accepted: accepting it is the user's own
        // act, and this is them doing it. Both steps are the nft
        // service's, so its plugin adds them.
        if held.offered {
            nft().accept(tx, held.nft, String::new()).await?;
        }
        nft()
            .offer(
                tx,
                held.nft,
                host::service(),
                "symbol for a token".to_string(),
            )
            .await?;
        let action = Service::pack().assign(token, symbol);
        host::join_transaction(tx)
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }

    async fn unassign(&self, tx: u64, token: u32) -> Result<()> {
        from_a_plugin()?;
        signed_in()?;
        let held = assigned_of(token)
            .await?
            .ok_or_else(|| Error::new(format!("token {token} has no symbol")))?;
        let action = Service::pack().unassign(token);
        host::join_transaction(tx)
            .add(action.method.to_string(), action.rawData.to_vec())
            .await?;
        // The symbol service offers the NFT back; the user takes it.
        nft().accept(tx, held.nft, String::new()).await
    }

    async fn offer(&self, name_text: String) -> Result<Offer> {
        if let Some(why) = words::not_a_name(&name_text) {
            return Ok(Offer {
                symbol: name_text.trim().to_ascii_uppercase(),
                state: api::offer::NOT_A_NAME.to_string(),
                says: why.to_string(),
                ..Offer::default()
            });
        }
        let quote = quote_of(&name_text).await?;
        let paid_in = match quote.token_id {
            0 => None,
            id => facts_of(id)
                .await?
                .map(|facts| (facts.label(id), facts.precision)),
        };
        Ok(words::offer_of(&quote, paid_in))
    }

    async fn token(&self, token: u32) -> Result<TokenChoice> {
        own_view()?;
        let Some(facts) = facts_of(token).await? else {
            return Err(Error::new("There is no such token."));
        };
        let yours = !host::user().is_empty() && facts.issuer == host::user();
        let problem = match (yours, facts.symbol.is_empty()) {
            (false, _) => words::NOT_YOURS.to_string(),
            (true, false) => words::has_one(&facts.symbol.to_ascii_uppercase()),
            (true, true) => String::new(),
        };
        Ok(TokenChoice {
            token: facts.label(token),
            yours,
            symbol: facts.symbol.to_ascii_uppercase(),
            problem,
            unnamed: yours && facts.unnamed,
        })
    }

    async fn my_tokens(&self, ask: bool) -> Result<MyTokens> {
        own_view()?;
        signed_in()?;
        let wallet = || others::wallet::Proxy(Remote::new(WALLET).timeout(0));
        let state = |state: &str| MyTokens {
            state: state.to_string(),
            ..MyTokens::default()
        };
        // The wallet's list, under the person's grant. Without the grant
        // the wallet refuses in its own word, and asks nobody.
        let listed = match wallet()
            .issued_by_user(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await
        {
            Ok(listed) => listed,
            // (`not-granted: …`, whether the person was never asked or said no.)
            Err(refused)
                if refused
                    .to_string()
                    .starts_with(&format!("{}: ", tokens_client_api::read::NOT_GRANTED)) =>
            {
                if !ask {
                    return Ok(state(api::mine::ASK));
                }
                // The person pressed for it: the wallet is asked, and asks
                // them in its own view. `needs-user` goes up as it is.
                if wallet().request_read().await? != tokens_client_api::read::GRANTED {
                    return Ok(state(api::mine::REFUSED));
                }
                wallet()
                    .issued_by_user(Page::first(psibase_client_plugin::page::MAX_PAGE))
                    .await?
            }
            Err(other) => return Err(other),
        };
        Ok(MyTokens {
            state: api::mine::SHOWN.to_string(),
            tokens: listed
                .edges
                .iter()
                .map(|edge| choice_of(&edge.node))
                .collect(),
            more: listed.page_info.has_next_page,
        })
    }

    async fn buy(
        &self,
        token: u32,
        name_text: String,
        max_price: String,
        back: String,
    ) -> Result<Done> {
        own_view()?;
        let user = signed_in()?;
        let (lower, symbol) = name(&name_text)?;
        let max = units(&max_price)?;
        let quote = quote_of(&lower).await?;
        let paid_in = match quote.token_id {
            0 => None,
            id => facts_of(id)
                .await?
                .map(|facts| (facts.label(id), facts.precision)),
        };
        let offer = words::offer_of(&quote, paid_in.clone());
        let Some((_, precision)) = paid_in.filter(|_| offer.state == api::offer::FOR_SALE) else {
            return Err(Error::new(offer.says));
        };
        if units(&quote.price)? > max {
            return Err(Error::new(format!(
                "The price went up to {} {} while you were deciding. Look at it again.",
                offer.price, offer.paid_in.label
            )));
        }
        // The token it goes on, if any: said before anything is asked of
        // the wallet, so that nobody approves a payment that cannot buy.
        let on = match token {
            0 => None,
            id => {
                let facts = facts_of(id)
                    .await?
                    .ok_or_else(|| Error::new("There is no such token."))?;
                if facts.issuer != user {
                    return Err(Error::new(words::NOT_YOURS));
                }
                if !facts.symbol.is_empty() {
                    return Err(Error::new(
                        "That token has a symbol already. Take it off first.",
                    ));
                }
                Some(facts.label(id))
            }
        };
        let tx = host::open_transaction().await?;
        // THE PAYMENT IS THE WALLET'S: asked for, never built here. The
        // wallet adds its own transfer when the person allowed it; until
        // then it refuses with `needs-user`, which goes up as it is.
        let asked = others::wallet::Proxy(Remote::new(WALLET).timeout(0))
            .request_payment(
                tx.handle(),
                quote.token_id,
                words::decimal(max, precision),
                tokens_client_api::Address::default(),
                paid_into(&user),
                format!("symbol {lower}"),
                None,
                back,
            )
            .await;
        match asked {
            Ok(true) => {}
            Ok(false) => {
                tx.drop().await?;
                return Err(Error::of(kind::DECLINED, words::DECLINED));
            }
            Err(error) => {
                tx.drop().await?;
                return Err(error);
            }
        }
        let action = match token {
            0 => Service::pack().create(symbol),
            id => Service::pack().buyFor(id, symbol, Quantity::new(max)),
        };
        tx.add(action.method.to_string(), action.rawData.to_vec())
            .await?;
        let applied = tx.submit().await.map_err(plain)?;
        Ok(done(words::bought(&lower, on.as_ref()), applied))
    }

    async fn put_on(&self, token: u32, name_text: String) -> Result<Done> {
        own_view()?;
        let user = signed_in()?;
        let (lower, symbol) = name(&name_text)?;
        let facts = facts_of(token)
            .await?
            .ok_or_else(|| Error::new("There is no such token."))?;
        if facts.issuer != user {
            return Err(Error::new(words::NOT_YOURS));
        }
        let held = free_symbol_of(&user, &lower).await?.ok_or_else(|| {
            Error::new(format!(
                "{} is not one of your symbols, or it is on a token already.",
                lower.to_ascii_uppercase()
            ))
        })?;
        let says = words::put_on(&lower, &facts.label(token));
        let assign = Service::pack().assign(token, symbol);
        // A symbol the service still has on offer to the user (bought and
        // kept, or taken off a token) goes on by this service's action
        // alone: a transaction of this app's own.
        if held.offered {
            let mut tx = host::transaction();
            tx.add(assign.method.to_string(), assign.rawData.to_vec());
            match tx.submit().await {
                Ok(applied) => return Ok(done(says, applied)),
                // Offered by somebody else: the steps below.
                Err(refused)
                    if refused
                        .text()
                        .contains("not on offer from the token's owner") => {}
                Err(refused) => return Err(plain(refused)),
            }
        }
        // The user took its NFT, or somebody else offers it: taking and
        // offering it are the NFT app's actions, which its plugin adds.
        // A terminal asks about such a transaction; a browser does not
        // sign it, and the person is told so in words.
        let tx = host::open_transaction().await?;
        if held.offered {
            nft().accept(tx.handle(), held.nft, String::new()).await?;
        }
        nft()
            .offer(
                tx.handle(),
                held.nft,
                host::service(),
                "symbol for a token".to_string(),
            )
            .await?;
        tx.add(assign.method.to_string(), assign.rawData.to_vec())
            .await?;
        match tx.submit().await {
            Ok(applied) => Ok(done(says, applied)),
            // (The host's own refusal: it signs no transaction with another
            // app's action that nobody said the person allowed.)
            Err(refused) if refused.kind() == kind::HOST => {
                Err(Error::of(kind::HOST, words::HELD_ELSEWHERE))
            }
            Err(refused) => Err(plain(refused)),
        }
    }

    async fn take_off(&self, token: u32) -> Result<Done> {
        own_view()?;
        let user = signed_in()?;
        let facts = facts_of(token)
            .await?
            .ok_or_else(|| Error::new("There is no such token."))?;
        if facts.issuer != user {
            return Err(Error::new(words::NOT_YOURS));
        }
        if facts.symbol.is_empty() {
            return Err(Error::new("That token has no symbol."));
        }
        // This service's action alone: the symbol stays on offer to the
        // user, who can put it on a token again without another step.
        let action = Service::pack().unassign(token);
        let mut tx = host::transaction();
        tx.add(action.method.to_string(), action.rawData.to_vec());
        let applied = tx.submit().await.map_err(plain)?;
        Ok(done(words::taken_off(&facts.symbol), applied))
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Symbol, &m.method, &m.body).await
    },
}
