//! What the picture reads of the nft service's queries: THE ONE PLACE of
//! its query text and of reading an answer (GraphQL text, answered as
//! JSON: the form a host takes from a plugin today). Nothing else of the
//! picture depends on what an answer looks like.
//!
//! There is ONE query, the START: `accountView(user)`, the account's NFTs
//! and the offers either way, each with the NFT's issuer, the issuers whose
//! NFTs the account accepts at once, and whether the service cut any of
//! those lists (it gives at most `api::live::MOST` of each). It is the
//! query of the plugin's one subscription ([`start_text`], [`start`]).
//! Everything after it is in the service's events, each of which names its
//! NFT's issuer: nothing is looked up because an event came.

use crate::names;
use crate::picture::Offer;
use psibase::AccountNumber;
use psibase_client_plugin::{Error, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// What the service says an account has, as of one block. An account is
/// held as its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// The NFTs the account owns, including those it has on offer: each
    /// with the account that made it.
    pub owned: BTreeMap<u32, AccountNumber>,
    /// The offers the account is either side of, by NFT.
    pub offers: BTreeMap<u32, Offer>,
    /// The issuers whose NFTs the account accepts at once.
    pub auto_accept: BTreeSet<AccountNumber>,
    /// The service cut one of the lists: the account has more.
    pub more: bool,
}

/// The query whose answer is the start. (`user`: the account's name as the
/// host says it. The service takes a name for an account as it takes the
/// text of a number.)
pub fn start_text(user: &str) -> String {
    format!(
        r#"query {{ accountView(user: "{user}") {{ owned {{ nftId issuer }} offers {{ nftId issuer creditor debitor }} autoAccept more }} }}"#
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

/// The account the service's answer says by `text`: the text of its number.
fn account(text: &str) -> Result<AccountNumber> {
    names::number_of(text).ok_or_else(|| unreadable(format!("{text} is no account")))
}

/// The start in the answer to [`start_text`].
pub fn start(answer: &[u8]) -> Result<Start> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct OwnedRow {
        nft_id: u32,
        issuer: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct OfferRow {
        nft_id: u32,
        issuer: String,
        creditor: String,
        debitor: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct View {
        owned: Vec<OwnedRow>,
        offers: Vec<OfferRow>,
        auto_accept: Vec<String>,
        more: bool,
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
        more: view.more,
        ..Start::default()
    };
    for row in view.owned {
        start.owned.insert(row.nft_id, account(&row.issuer)?);
    }
    for row in view.offers {
        start.offers.insert(
            row.nft_id,
            Offer {
                issuer: account(&row.issuer)?,
                creditor: account(&row.creditor)?,
                debitor: account(&row.debitor)?,
            },
        );
    }
    for issuer in view.auto_accept {
        start.auto_accept.insert(account(&issuer)?);
    }
    Ok(start)
}
