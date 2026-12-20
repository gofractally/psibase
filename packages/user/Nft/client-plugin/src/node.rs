//! What the picture reads of the nft service's queries: THE ONE PLACE of
//! its query text and of reading an answer (GraphQL text, answered as
//! JSON: the form a host takes from a plugin today). Nothing else of the
//! picture depends on what an answer looks like.
//!
//! - the START: `accountView(user)`, the account's NFTs, the offers either
//!   way and its setting, at most [`MOST`] of each. It is the query of the
//!   plugin's one subscription ([`start_text`], [`start`]).
//! - the ISSUERS ([`issuers`]): `accountView` does not say who made an NFT
//!   and neither do the service's events, so they are looked up, once for
//!   each NFT. This lookup goes when the events carry the issuer.

use crate::api::live::MOST;
use psibase_client_plugin::names::AccountNumber;
use psibase_client_plugin::{host, Error, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// What the service says an account has, as of one block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// The NFTs the account owns, including those it has on offer.
    pub owned: BTreeSet<u32>,
    /// The offers the account is either side of: NFT to (creditor, debitor).
    pub offers: BTreeMap<u32, (u64, u64)>,
    /// The account's stored choice; none: the service's default applies.
    pub auto_accept: Option<bool>,
    /// One of the lists came back full: the account may have more.
    pub more: bool,
}

/// The query whose answer is the start.
pub fn start_text(user: &str) -> String {
    format!(
        r#"query {{ accountView(user: "{user}") {{ owned offers {{ nftId creditor debitor }} autoAccept }} }}"#
    )
}

fn unreadable(e: impl std::fmt::Display) -> Error {
    Error::new(format!("the nft service's answer: {e}"))
}

fn refused(errors: Option<serde_json::Value>) -> Error {
    Error::new(format!(
        "the nft service refused the query: {}",
        errors.unwrap_or_default()
    ))
}

fn account(text: &str) -> Result<u64> {
    AccountNumber::from_text(text)
        .map(|number| number.value)
        .ok_or_else(|| unreadable(format!("{text} is no account")))
}

/// The start in the answer to [`start_text`], for the account `me`.
pub fn start(answer: &[u8], me: u64) -> Result<Start> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct OfferRow {
        nft_id: u32,
        creditor: String,
        debitor: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct View {
        owned: Vec<u32>,
        offers: Vec<OfferRow>,
        auto_accept: Option<bool>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        account_view: Option<View>,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        errors: Option<serde_json::Value>,
    }
    let answer: Answer = serde_json::from_slice(answer).map_err(unreadable)?;
    let Some(view) = answer.data.and_then(|data| data.account_view) else {
        return Err(refused(answer.errors));
    };
    let mut start = Start {
        more: view.owned.len() >= MOST,
        owned: view.owned.into_iter().collect(),
        auto_accept: view.auto_accept,
        ..Start::default()
    };
    let (mut by_me, mut to_me) = (0, 0);
    for row in view.offers {
        let (creditor, debitor) = (account(&row.creditor)?, account(&row.debitor)?);
        by_me += usize::from(creditor == me);
        to_me += usize::from(debitor == me);
        start.offers.insert(row.nft_id, (creditor, debitor));
    }
    start.more |= by_me >= MOST || to_me >= MOST;
    Ok(start)
}

async fn ask(text: String) -> Result<serde_json::Value> {
    let answer: serde_json::Value =
        serde_json::from_str(&host::query(text).await?).map_err(unreadable)?;
    match answer.get("data") {
        Some(data) if data.is_object() => Ok(data.clone()),
        _ => Err(refused(answer.get("errors").cloned())),
    }
}

/// The NFTs of one page of an account's own, and the most pages read to
/// find the issuers of those it owns (twice [`MOST`] rows).
const PAGE: usize = 100;
const PAGES: usize = 2 * MOST / PAGE;
/// The most NFTs one query asks the details of.
const DETAILS_AT_ONCE: usize = 50;

/// WHO MADE EACH OF THESE NFTs: THE ONE LOOKUP OF ISSUERS. `owned`: NFTs
/// `user` owns, found in the list of the account's own (`nfts(user)`), a
/// page at a time and no further than the last of them: no read for each.
/// `offered`: NFTs on offer to `user` that it does not own, each by its id
/// (`nftDetails`), all of them in one query. An NFT that is not found
/// (it is gone, or no longer the account's) is not in the answer.
pub async fn issuers(
    user: &str,
    owned: &BTreeSet<u32>,
    offered: &BTreeSet<u32>,
) -> Result<BTreeMap<u32, u64>> {
    let mut found = BTreeMap::new();
    let mut after = String::new();
    let mut missing = owned.len();
    for _ in 0..PAGES {
        if missing == 0 {
            break;
        }
        let data = ask(format!(
            r#"query {{ nfts(user: "{user}", first: {PAGE}{after}) {{ edges {{ node {{ id issuer }} }} pageInfo {{ hasNextPage endCursor }} }} }}"#
        ))
        .await?;
        let page = &data["nfts"];
        for edge in page["edges"].as_array().into_iter().flatten() {
            let node = &edge["node"];
            let id = node["id"].as_u64().unwrap_or(0) as u32;
            if owned.contains(&id) && !found.contains_key(&id) {
                found.insert(id, account(node["issuer"].as_str().unwrap_or_default())?);
                missing -= 1;
            }
        }
        // (A cursor is a row's key in hex; anything else cannot end the
        // query's text.)
        match page["pageInfo"]["endCursor"].as_str() {
            Some(cursor)
                if page["pageInfo"]["hasNextPage"] == true
                    && !cursor.is_empty()
                    && cursor.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                after = format!(r#", after: "{cursor}""#)
            }
            _ => break,
        }
    }
    let offered: Vec<u32> = offered.iter().copied().collect();
    for ids in offered.chunks(DETAILS_AT_ONCE) {
        let mut text = String::from("query {");
        for id in ids {
            text.push_str(&format!(
                " n{id}: nftDetails(nftId: {id}) {{ issuer {{ account }} }}"
            ));
        }
        text.push_str(" }");
        let data = ask(text).await?;
        for id in ids {
            if let Some(issuer) = data[format!("n{id}")]["issuer"]["account"].as_str() {
                found.insert(*id, account(issuer)?);
            }
        }
    }
    Ok(found)
}
