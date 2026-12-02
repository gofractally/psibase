//! The commands: every action of the exchange as one transaction.
//!
//! An action of the exchange's own is added by this plugin and signed with
//! no question (the user's own view asked for it). A deposit and a
//! withdrawal move funds between the user's wallet and what the exchange
//! holds for them: that transfer is the token service's action, so the
//! WALLET's plugin adds it to a transaction this plugin opened, and the
//! user is shown the transaction before it is signed.
//!
//! Nothing is changed in the plugin's tables from a transaction's reply:
//! what it changed arrives as the service's events, and a read made after
//! it is of at least its block.

use crate::api::{Funds, Receipt, Settled, WalletBalance};
use crate::{logic, own_view, query, read, Balance, STATE};
use psibase_client_plugin::{host, interface, Error, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The escrow type of a trading balance at the exchange (`exchange.<user>.16`).
pub const KIND_FUNDS: u8 = 16;
/// How many of the user's rows one `settle_all` looks at.
pub const CLAIM_ROWS: u32 = 16;
/// The most tokens one `funds` names: each is a call at the node.
pub const MAX_FUNDS: usize = 16;

/// One of the user's balances, as the wallet's plugin answers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OneBalance {
    pub units: u64,
    pub text: String,
}

// The wallet's plugin's methods this one calls, declared here so that
// this crate needs only their shapes (tokens2-client-api has them).
interface! {
    pub trait Wallet = "tokens2" {
        fn deposit_into(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        fn withdraw_from(tx: u64, token: u32, kind: u8, amount_units: String, memo: String);
        fn balance_of_user(token: u32) -> OneBalance;
    }
}

fn wallet() -> wallet::Proxy<Remote> {
    // (A decision of the user's may be awaited: no limit of this plugin's.)
    wallet::Proxy(Remote::new("tokens2").timeout(0))
}

fn receipt(applied: host::Applied) -> Receipt {
    let block = applied.block.as_ref().map_or(0, |b| b.number);
    // What this transaction changed is seen by reads from its block on.
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.floor = s.floor.max(block);
    });
    Receipt { id: applied.id, block }
}

/// One action of the exchange's own, as one transaction.
pub async fn one(method: &str, args: Vec<u8>) -> Result<Receipt> {
    own_view()?;
    let mut tx = host::transaction();
    tx.add(method, args);
    Ok(receipt(tx.submit().await?))
}

pub async fn deposit(token: u32, amount: u64, memo: String) -> Result<Receipt> {
    own_view()?;
    if amount == 0 {
        return Err(Error::new("an amount to deposit"));
    }
    let (data, _) = read(query::token_offered(token)).await?;
    if !data["token"].is_object() {
        return Err(Error::new(format!("there is no token {token}")));
    }
    let tx = host::open_transaction().await?;
    // The exchange takes deposits of a token once it has offered it: its
    // own action, first in the same transaction where it has not.
    if data["tokenOffered"] != true {
        tx.add("offer", psio::to_pssz(&(token,))).await?;
    }
    wallet().deposit_into(tx.handle(), token, KIND_FUNDS, amount.to_string(), memo).await?;
    let receipt = receipt(tx.submit().await?);
    moved(token).await;
    Ok(receipt)
}

pub async fn withdraw(token: u32, amount: u64, memo: String) -> Result<Receipt> {
    own_view()?;
    if amount == 0 {
        return Err(Error::new("an amount to withdraw"));
    }
    let tx = host::open_transaction().await?;
    wallet().withdraw_from(tx.handle(), token, KIND_FUNDS, amount.to_string(), memo).await?;
    let receipt = receipt(tx.submit().await?);
    moved(token).await;
    Ok(receipt)
}

/// A deposit or a withdrawal is the user's own transfer in the token
/// service: the exchange emits nothing for it. This plugin made it, so it
/// reads the trading balance again, at the block the transfer is in or
/// later (never from the reply), and tells its views.
async fn moved(token: u32) {
    if funds(vec![token]).await.is_ok() {
        crate::emit().funds_changed(token);
    }
}

pub async fn wallet_balance(token: u32) -> Result<WalletBalance> {
    own_view()?;
    let balance = wallet().balance_of_user(token).await?;
    Ok(WalletBalance { units: balance.units, text: balance.text })
}

/// The user's trading balances, read and then kept.
pub async fn funds(tokens: Vec<u32>) -> Result<Vec<Funds>> {
    let user = own_view()?;
    if tokens.len() > MAX_FUNDS {
        return Err(Error::new("at most 16 tokens a call"));
    }
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let (data, block) = read(query::funds(&user, &tokens).map_err(Error::new)?).await?;
    let block = crate::number(&block);
    let mut found = Vec::new();
    for row in data["funds"].as_array().into_iter().flatten() {
        let id = query::num(&row["token"]) as u32;
        let details = &data[format!("t{id}")];
        if !details.is_object() {
            continue;
        }
        let token = query::token_of(details);
        let held = query::num(&row["held"]) as u64;
        let table = Table::<Balance>::new();
        // What an event already brought to a later block stands.
        let kept = match table.get(&id).await? {
            Some(known) if known.block > block => known,
            _ => {
                let fresh = Balance { token: token.clone(), held, block };
                table.put(&fresh).await?;
                fresh
            }
        };
        found.push(Funds { held_text: logic::with_symbol(kept.held as u128, &kept.token), token: kept.token, held: kept.held, block: kept.block });
    }
    Ok(found)
}

/// One bounded stretch of the user's claims, claimed in one transaction.
pub async fn settle_all(cursor: String) -> Result<Settled> {
    let user = own_view()?;
    let (data, _) = read(query::claims(&user, CLAIM_ROWS, &cursor).map_err(Error::new)?).await?;
    let rows = query::rows(&data["claims"]);
    let mut tx = host::transaction();
    let mut claimed = 0;
    for (_, node) in &rows.rows {
        if query::num(&node["baseAmount"]) == 0 && query::num(&node["quoteAmount"]) == 0 {
            continue;
        }
        let market = query::num(&node["market"]) as u64;
        let side = node["side"] == true;
        let price = query::num(&node["price"]) as u64;
        match node["action"].as_str().unwrap_or("") {
            "settle" => tx.add("settle", psio::to_pssz(&(market, side, price))),
            "claim" => tx.add("claim", psio::to_pssz(&(market, side, price))),
            "claimstop" => tx.add("claimstop", psio::to_pssz(&(query::num(&node["generation"]) as u64,))),
            _ => continue,
        };
        claimed += 1;
    }
    let receipt = if claimed > 0 { Some(receipt(tx.submit().await?)) } else { None };
    Ok(Settled {
        looked_at: rows.rows.len() as u32,
        claimed,
        next: if rows.more { rows.rows.last().map_or(String::new(), |(cursor, _)| cursor.to_string()) } else { String::new() },
        receipt,
    })
}
