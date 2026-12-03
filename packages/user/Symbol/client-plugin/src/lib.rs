//! The symbol service's client plugin: `symbol`'s `/client-plugin.wasm`.
//!
//! It keeps nothing: a price and who holds a symbol are asked of the node
//! when they are wanted. What it adds to a transaction are actions of the
//! symbol service only (the broker writes the service), and where a step
//! is another service's (accepting or offering the symbol's NFT, paying
//! in) it hands the transaction on to that service's plugin.

pub use symbol_client_api as api;

use api::{ApiHandler, FreeSymbol, Quote};
use psibase::services::symbol::Wrapper as Service;
use psibase::services::token_types::Quantity;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::page::page_of;
use psibase_client_plugin::{envelope, host, Connection, Error, Page, Remote, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

struct Symbol;

/// The nft and tokens2 plugins' methods this one calls, declared here so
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
        pub trait Wallet = "tokens2" {
            fn deposit_into(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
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

async fn ask<T: for<'a> Deserialize<'a>>(query: String) -> Result<T> {
    let text = host::query(query).await?;
    let answer: Answer<T> = serde_json::from_str(&text).map_err(|e| Error::new(format!("the symbol service's answer: {e}")))?;
    match (answer.data, answer.errors) {
        (Some(data), _) => Ok(data),
        (None, errors) => Err(Error::new(format!("the symbol service refused the query: {}", errors.unwrap_or_default()))),
    }
}

/// A symbol as a person types it, as the chain names it. Only letters
/// reach a query or an action.
fn name(text: &str) -> Result<(String, AccountNumber)> {
    let lower = text.trim().to_ascii_lowercase();
    if lower.len() < 3 || lower.len() > 7 || !lower.chars().all(|c| c.is_ascii_lowercase()) {
        return Err(Error::new("a symbol is 3 to 7 letters"));
    }
    let number = AccountNumber::from_exact(&lower).map_err(|_| Error::new("a symbol is 3 to 7 letters"))?;
    Ok((lower, number))
}

fn units(text: &str) -> Result<u64> {
    text.trim().parse().map_err(|_| Error::new("a price is digits: the smallest unit of the token symbols are sold for"))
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
        return Err(Error::new("this adds to a transaction another plugin opened: it is called by a plugin"));
    }
    Ok(sender)
}

/// The wallet's app. Its plugin is the one other reader of what the user
/// holds and was offered: its `symbols` list is this plugin's answer.
const WALLET: &str = "tokens2";

/// The wallet's plugin, serving a request the wallet's own view started.
/// The broker writes both words: the sender (`tokens2` is that app's
/// plugin, `tokens2/view` one of its views, and a view reaches only its
/// own app's plugin) and the origin (the app whose view started the chain
/// of requests).
fn the_wallet_for_its_own_view(sender: &str, origin: &str) -> bool {
    sender == WALLET && origin == WALLET
}

/// A refusal names who asked and whose view started the request.
fn refused(sender: String, origin: String, what: &str) -> Error {
    let who = if sender.is_empty() { "nobody".to_string() } else { sender };
    Error::new(format!("{who} (on a request {} started) {what}", if origin.is_empty() { "no view" } else { &origin }))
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

/// The signed-in user's free symbols, a page of them. No caller is
/// checked here: `free_symbols` and `card` do that, each by its own rule.
async fn free_page(page: &Page) -> Result<Connection<FreeSymbol>> {
    page.size()?;
    let user = host::user();
    if user.is_empty() {
        return Ok(Connection::default());
    }
    // The service lists at most 100; the page is cut here.
    let keyed: BTreeMap<Vec<u8>, FreeSymbol> = free_symbols_of(&user)
        .await?
        .into_iter()
        .map(|h| (h.symbol.clone().into_bytes(), FreeSymbol { symbol: h.symbol, nft: h.nft, offered: h.offered }))
        .collect();
    page_of(&keyed, page, |_, row| row.clone())
}

#[derive(Deserialize)]
struct HeldSymbol {
    symbol: String,
    nft: u32,
    offered: bool,
}

async fn free_symbols_of(user: &str) -> Result<Vec<HeldSymbol>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        free_symbols: Vec<HeldSymbol>,
    }
    let user = AccountNumber::from_exact(user).map_err(|_| Error::new("not an account"))?;
    Ok(ask::<Data>(format!(r#"query {{ freeSymbols(user: "{user}") {{ symbol nft offered }} }}"#)).await?.free_symbols)
}

async fn assigned_of(token: u32) -> Result<Option<HeldSymbol>> {
    #[derive(Deserialize)]
    struct Data {
        assigned: Option<HeldSymbol>,
    }
    Ok(ask::<Data>(format!(r#"query {{ assigned(tokenId: {token}) {{ symbol nft offered }} }}"#)).await?.assigned)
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
    let raw = ask::<Data>(format!(r#"query {{ quote(symbol: "{symbol}") {{ taken onSale price token open }} }}"#)).await?.quote;
    Ok(Quote { symbol, taken: raw.taken, on_sale: raw.on_sale, price: raw.price, token_id: raw.token, open: raw.open })
}

impl ApiHandler for Symbol {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<psibase_client_plugin::card::Card> {
        use psibase_client_plugin::card::{self, Card};
        if !card::for_this_caller() {
            return Err(psibase_client_plugin::Error::new("a card is for the landing page"));
        }
        let mut card = Card { title: "Symbols".to_string(), lines: vec!["Names for tokens".to_string()], ..Card::default() };
        if !host::user().is_empty() {
            // The landing page gets a number, never the names.
            let free = free_page(&Page::first(10)).await?;
            if !free.edges.is_empty() {
                let more = if free.page_info.has_next_page { "+" } else { "" };
                card.lines.push(format!("You hold {}{more} on no token yet", free.edges.len()));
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

    async fn buy_for(&self, tx: u64, token: u32, name_text: String, max_price: String) -> Result<()> {
        from_a_plugin()?;
        signed_in()?;
        let (_, symbol) = name(&name_text)?;
        let action = Service::pack().buyFor(token, symbol, Quantity::new(units(&max_price)?));
        host::join_transaction(tx).add(action.method.to_string(), action.rawData.to_vec()).await
    }

    async fn assign(&self, tx: u64, token: u32, name_text: String) -> Result<()> {
        may_assign_the_users_symbols()?;
        let user = signed_in()?;
        let (lower, symbol) = name(&name_text)?;
        let held = free_symbols_of(&user)
            .await?
            .into_iter()
            .find(|held| held.symbol == lower)
            .ok_or_else(|| Error::new(format!("you do not hold the symbol {lower}, or it is on a token already")))?;
        // Offered and not yet accepted: accepting it is the user's own
        // act, and this is them doing it. Both steps are the nft
        // service's, so its plugin adds them.
        if held.offered {
            nft().accept(tx, held.nft, String::new()).await?;
        }
        nft().offer(tx, held.nft, host::service(), "symbol for a token".to_string()).await?;
        let action = Service::pack().assign(token, symbol);
        host::join_transaction(tx).add(action.method.to_string(), action.rawData.to_vec()).await
    }

    async fn unassign(&self, tx: u64, token: u32) -> Result<()> {
        from_a_plugin()?;
        signed_in()?;
        let held = assigned_of(token).await?.ok_or_else(|| Error::new(format!("token {token} has no symbol")))?;
        let action = Service::pack().unassign(token);
        host::join_transaction(tx).add(action.method.to_string(), action.rawData.to_vec()).await?;
        // The symbol service offers the NFT back; the user takes it.
        nft().accept(tx, held.nft, String::new()).await
    }

    async fn buy(&self, token: u32, name_text: String, max_price: String) -> Result<String> {
        // This app's own view only: it starts a payment.
        if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
            return Err(Error::new("only the symbol app's own view buys here; another app's plugin uses buy_for"));
        }
        signed_in()?;
        let (lower, symbol) = name(&name_text)?;
        let max = units(&max_price)?;
        let quote = quote_of(&lower).await?;
        if quote.taken {
            return Err(Error::new(format!("{lower} is taken")));
        }
        if !quote.on_sale || !quote.open {
            return Err(Error::new(format!("symbols of {} letters are not for sale now", lower.len())));
        }
        if units(&quote.price)? > max {
            return Err(Error::new(format!("{lower} costs {} now, more than the {max} you allowed", quote.price)));
        }
        let tx = host::open_transaction().await?;
        // The payment is the wallet's to add: a deposit from the user's
        // balance into what this service holds for them.
        others::wallet::Proxy(Remote::new("tokens2"))
            .deposit_into(tx.handle(), quote.token_id, api::PAYMENT, max.to_string(), format!("symbol {lower}"))
            .await?;
        let action = Service::pack().buyFor(token, symbol, Quantity::new(max));
        tx.add(action.method.to_string(), action.rawData.to_vec()).await?;
        Ok(tx.submit().await?.id)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Symbol, &m.method, &m.body).await
    },
}
