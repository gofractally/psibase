//! What the queries return.
//!
//! Each type is described to both GraphQL layers: async-graphql
//! (`SimpleObject`) answers a query sent as text, `psio::graphql`
//! (`GraphqlObject`) one sent as pql. The two read the same `#[graphql(..)]`
//! options and name the fields the same way.

use async_graphql::SimpleObject;
use psibase::AccountNumber;
use psio::GraphqlObject;
use serde::Deserialize;
use serde_aux::field_attributes::{deserialize_number_from_string, deserialize_string_from_number};
use tokens2_core::view::{TokenInfo, View};

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// A token's public details. Amounts are the stored integers as digits.
#[derive(SimpleObject, GraphqlObject)]
pub struct Token {
    pub id: u32,
    pub precision: u8,
    /// `tokens2_core::token_flag` bits.
    pub flags: u8,
    /// Whoever holds this NFT owns the token.
    pub nft: u32,
    pub issued: String,
    pub burned: String,
    pub max_issued: String,
    /// Hex sha-256 of the icon, or null.
    pub icon_hash: Option<String>,
    /// The symbol the `symbol` service has put on this token; empty for
    /// none.
    pub symbol: String,
}

impl Token {
    pub fn new(id: u32, info: &TokenInfo) -> Token {
        Token {
            id,
            precision: info.precision,
            flags: info.flags,
            nft: info.nft,
            issued: info.issued.to_string(),
            burned: info.burned.to_string(),
            max_issued: info.max_issued.to_string(),
            icon_hash: info.icon.as_ref().map(|hash| psio::to_hex(hash)),
            symbol: if info.symbol == 0 { String::new() } else { name(info.symbol) },
        }
    }
}

/// A token on its owner's page: the token's details, and whether the
/// account still has to accept its ownership.
#[derive(SimpleObject, GraphqlObject)]
pub struct OwnedToken {
    #[graphql(flatten)]
    pub token: Token,
    /// The token's NFT was sent to the account and is not yet accepted.
    pub ownership_pending: bool,
}

/// The reader's own figures for one token.
#[derive(SimpleObject, GraphqlObject)]
pub struct Holding {
    pub token_id: u32,
    /// What the reader can spend itself.
    pub own: String,
    /// The total of every escrow the reader is the trustee of.
    pub held_for_others: String,
    /// The total of the escrows the reader may withdraw from.
    pub held_for_me: String,
    /// 0 ask, 1 accept, 2 reject.
    pub state: u8,
}

/// An escrow the reader is the beneficiary of, or a transfer it sent that
/// still waits.
#[derive(SimpleObject, GraphqlObject)]
pub struct Escrow {
    pub token_id: u32,
    pub trustee: String,
    pub beneficiary: String,
    /// 0 none, 1 a transfer that waits, 2 fuel; from 16 up, the trustee's.
    pub kind: u8,
    /// Empty, or 32 hex digits.
    pub tag: String,
    pub amount: String,
    /// `tokens2_core::setting` bits.
    pub settings: u8,
    pub memo: String,
    /// Hex of the pjson the opening transfer carried.
    pub data: String,
}

/// One reader's view of the ledger, as of the block the query was run at.
#[derive(SimpleObject, GraphqlObject)]
pub struct WalletSnapshot {
    pub tokens: Vec<Token>,
    pub holdings: Vec<Holding>,
    pub escrows: Vec<Escrow>,
}

impl WalletSnapshot {
    pub fn new(view: &View) -> WalletSnapshot {
        WalletSnapshot {
            tokens: view.tokens.iter().map(|(id, info)| Token::new(*id, info)).collect(),
            holdings: view
                .holdings
                .iter()
                .map(|(token, h)| Holding {
                    token_id: *token,
                    own: h.own.to_string(),
                    held_for_others: h.held_for_others.to_string(),
                    held_for_me: h.held_for_me.to_string(),
                    state: h.state as u8,
                })
                .collect(),
            escrows: view
                .escrows
                .iter()
                .map(|((token, addr), e)| Escrow {
                    token_id: *token,
                    trustee: name(addr.trustee),
                    beneficiary: name(addr.beneficiary),
                    kind: addr.kind,
                    tag: tokens2::tag_text(addr.tag),
                    amount: e.amount.to_string(),
                    settings: e.settings,
                    memo: e.memo.clone(),
                    data: psio::to_hex(&e.data),
                })
                .collect(),
        }
    }
}

/// A stored `activity` event of the token service: one movement. `kind`
/// is the number of the event in `tokens2_core::events`. `a` and `b` are
/// the trustee and beneficiary of the address the funds left, `c` and `d`
/// of the address they are at, with the two addresses' types; an address
/// that does not apply is empty accounts. `tag` names a transfer that
/// waited, in the entry that made it and the one that ended it.
#[derive(Deserialize, SimpleObject, GraphqlObject)]
pub struct Activity {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub kind: u8,
    pub a: AccountNumber,
    pub b: AccountNumber,
    pub c: AccountNumber,
    pub d: AccountNumber,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub from_kind: u8,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub to_kind: u8,
    pub tag: String,
    /// The stored integer, as digits.
    #[serde(deserialize_with = "deserialize_string_from_number")]
    pub amount: String,
    pub memo: String,
}
