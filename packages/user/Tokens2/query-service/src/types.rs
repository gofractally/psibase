//! What the queries return.
//!
//! Each type has async-graphql's derive, for a query sent as text, and
//! psio's, for one sent as pql (`psibase::serve_pql`): the same fields
//! under the same names from one declaration. A computed field's `impl`
//! block has both attributes, psio's outermost.

use async_graphql::{ComplexObject, SimpleObject};
use psibase::AccountNumber;
use serde::Deserialize;
use serde_aux::field_attributes::{deserialize_number_from_string, deserialize_string_from_number};
use tokens2::chain::Chain;
use tokens2_core::ledger::{Addr, Record, Row};
use tokens2_core::view::{self, TokenInfo};

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// A token's public details. Amounts are the stored integers as digits.
#[derive(SimpleObject, psio::GraphqlObject)]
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

/// A token's details as of this request, by its number.
pub fn token_details(id: u32) -> Option<Token> {
    view::read_token(&Chain::reader(tokens2::SERVICE), id).map(|info| Token::new(id, &info))
}

/// A token on its owner's page: the token's details, and whether the
/// account still has to accept its ownership.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct OwnedToken {
    pub token: Token,
    /// The token's NFT was sent to the account and is not yet accepted.
    pub ownership_pending: bool,
}

/// An escrow kept in its beneficiary's record for the token: one the
/// beneficiary may withdraw from and that has no tag.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct InlineEscrow {
    pub trustee: String,
    /// From 16 up, the trustee's own.
    pub kind: u8,
    pub amount: String,
    /// `tokens2_core::setting` bits.
    pub settings: u8,
}

/// The reader's record for one token: its own figures, and the escrows
/// kept in the record.
#[derive(SimpleObject, psio::GraphqlObject)]
#[graphql(complex)]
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
    pub claimable: Vec<InlineEscrow>,
}

impl Holding {
    pub fn new(token_id: u32, record: &Record) -> Holding {
        Holding {
            token_id,
            own: record.own.to_string(),
            held_for_others: record.held_for_others.to_string(),
            held_for_me: record.held_for_me.to_string(),
            state: record.state as u8,
            claimable: record
                .claimable
                .iter()
                .map(|e| InlineEscrow {
                    trustee: name(e.trustee),
                    kind: e.kind,
                    amount: e.amount.to_string(),
                    settings: e.settings,
                })
                .collect(),
        }
    }
}

#[psio::graphql_object(complex)]
#[ComplexObject]
impl Holding {
    /// The token's public details, looked up by its number.
    async fn token(&self) -> Option<Token> {
        token_details(self.token_id)
    }
}

/// An escrow with a row of its own that the reader is the beneficiary
/// of, or a transfer that waits which the reader sent or is to accept.
#[derive(SimpleObject, psio::GraphqlObject)]
#[graphql(complex)]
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

impl Escrow {
    pub fn new(token_id: u32, addr: &Addr, row: &Row) -> Escrow {
        Escrow {
            token_id,
            trustee: name(addr.trustee),
            beneficiary: name(addr.beneficiary),
            kind: addr.kind,
            tag: tokens2::tag_text(addr.tag),
            amount: row.amount.to_string(),
            settings: row.settings,
            memo: row.memo.clone(),
            data: psio::to_hex(&row.data),
        }
    }
}

#[psio::graphql_object(complex)]
#[ComplexObject]
impl Escrow {
    /// The token's public details, looked up by its number.
    async fn token(&self) -> Option<Token> {
        token_details(self.token_id)
    }
}

/// A stored `activity` event of the token service: one movement. `kind`
/// is the number of the event in `tokens2_core::events`. `a` and `b` are
/// the trustee and beneficiary of the address the funds left, `c` and `d`
/// of the address they are at, with the two addresses' types; an address
/// that does not apply is empty accounts. `from_tag` and `to_tag` are
/// the two addresses' tags (empty for none): a transfer that waited is
/// named by `to_tag` in the entry that made it and by `from_tag` in the
/// one that ended it.
#[derive(Deserialize, SimpleObject)]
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
    pub from_tag: String,
    pub to_tag: String,
    /// The stored integer, as digits.
    #[serde(deserialize_with = "deserialize_string_from_number")]
    pub amount: String,
    pub memo: String,
}
