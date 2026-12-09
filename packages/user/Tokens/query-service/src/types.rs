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
use tokens::chain::Chain;
use tokens_core::ledger::{Addr, Row};
use tokens_core::view::{self, TokenInfo};

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// A token's public details. Amounts are the stored integers as digits.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Token {
    pub id: u32,
    pub precision: u8,
    /// `tokens_core::token_flag` bits.
    pub flags: u8,
    /// ISSUER OVERRIDES (`tokens_core::proxy` bits: 1 transfer, 2
    /// accept, 4 set-up, 8 read): the groups of actions this token
    /// routes to its issuer's service now, and those it may still come
    /// to route. A token with any of these is run by its issuer's
    /// contract: the network guarantees only its interface.
    pub proxies: u8,
    pub may_proxy: u8,
    /// 0, or the issuance is cancelled and this is the time (seconds
    /// since 1970) from which anyone may sweep what is left of it.
    pub cancelled: u32,
    /// The token's issuer: the account that created it, for good. Its
    /// service and its site are the token's terms.
    pub issuer: String,
    pub issued: String,
    /// What was destroyed: the amount at the retired address.
    pub retired: String,
    /// What is authorized: less `issued`, the amount at the unissued
    /// address.
    pub max_issued: String,
    /// Hex sha-256 of the icon, or null.
    pub icon_hash: Option<String>,
    /// The symbol the `symbol` service has put on this token; empty for
    /// none.
    pub symbol: String,
    /// The name the token's issuer gave it ("PSI"), and the group the
    /// issuer put it in ("open"); each empty for none.
    pub name: String,
    pub group: String,
    /// THE ISSUER'S NAME OF THE TOKEN, whole (`tokens_core::name`):
    /// "bridge.open.PSI", "alice.GOLD", or "alice.#7" while its issuer
    /// has not named it. What a token is called where no symbol of this
    /// chain is on it.
    pub issuer_name: String,
}

impl Token {
    pub fn new(id: u32, info: &TokenInfo) -> Token {
        Token {
            id,
            precision: info.precision,
            flags: info.flags,
            proxies: info.proxies,
            may_proxy: info.may_proxy,
            cancelled: info.cancelled,
            issuer: name(info.issuer),
            issued: info.issued.to_string(),
            retired: info.retired.to_string(),
            max_issued: info.max_issued.to_string(),
            icon_hash: info.icon.as_ref().map(|hash| psio::to_hex(hash)),
            symbol: if info.symbol == 0 { String::new() } else { name(info.symbol) },
            name: info.name.map(|n| n.name().to_string()).unwrap_or_default(),
            group: info.name.map(|n| n.group().to_string()).unwrap_or_default(),
            issuer_name: tokens_core::name::issuer_name(&name(info.issuer), info.name.as_ref(), id),
        }
    }
}

/// A token's details as of this request, by its number.
pub fn token_details(id: u32) -> Option<Token> {
    view::read_token(&Chain::reader(tokens::SERVICE), id).map(|info| Token::new(id, &info))
}

/// THE ROW OF AN ADDRESS, as its trustee and its beneficiary read it:
/// an own balance (trustee and beneficiary the same account, kind 0, no
/// tag), an escrow, or a transfer that waits (kind 1). There are no
/// totals: a reader sums the rows it has read.
#[derive(SimpleObject, psio::GraphqlObject)]
#[graphql(complex)]
pub struct AddressRow {
    pub token_id: u32,
    pub trustee: String,
    pub beneficiary: String,
    /// 0 none, 1 a transfer that waits; from 16 up, the trustee's.
    pub kind: u8,
    /// Empty, or 32 hex digits.
    pub tag: String,
    pub amount: String,
    /// `tokens_core::terms` bits.
    pub terms: u8,
    /// `tokens_core::orders` bits.
    pub orders: u8,
}

impl AddressRow {
    pub fn new(token_id: u32, addr: &Addr, row: &Row) -> AddressRow {
        AddressRow {
            token_id,
            trustee: name(addr.trustee),
            beneficiary: name(addr.beneficiary),
            kind: addr.kind,
            tag: tokens::tag_text(addr.tag),
            amount: row.amount.to_string(),
            terms: row.terms,
            orders: row.orders,
        }
    }
}

#[psio::graphql_object(complex)]
#[ComplexObject]
impl AddressRow {
    /// The token's public details, looked up by its number.
    async fn token(&self) -> Option<Token> {
        token_details(self.token_id)
    }
}

/// A stored `transferred` event of the token service: one movement, with
/// the memo and data of that transfer. `a` and `b` are the trustee and
/// beneficiary of the address the funds left, `c` and `d` of the address
/// they are at, with the two addresses' kinds and tags (a tag empty for
/// none). A mint has `from_kind` 2, a burn `to_kind` 3. A transfer that
/// waited is two entries: the one that sent it has the temporary escrow
/// as its destination (`to_kind` 1, `to_tag`), the one that ended it has
/// the same address as its source.
#[derive(Deserialize, SimpleObject)]
pub struct Activity {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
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
    /// The transfer's flags (`tokens_core::flag`).
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub flags: u8,
    pub memo: String,
    /// Hex of the pjson the transfer carried; empty for none.
    #[serde(deserialize_with = "bytes_as_hex")]
    pub data: String,
    /// The account whose act it was.
    pub by: AccountNumber,
}

/// A column of bytes as the events reader gives it (nothing for none, a
/// string of hex, or the bytes as numbers), as hex.
fn bytes_as_hex<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Null => Ok(String::new()),
        serde_json::Value::String(text) => Ok(text),
        serde_json::Value::Array(bytes) => bytes
            .iter()
            .map(|b| b.as_u64().filter(|b| *b < 256).map(|b| format!("{b:02x}")))
            .collect::<Option<String>>()
            .ok_or_else(|| D::Error::custom("not bytes")),
        other => Err(D::Error::custom(format!("not bytes: {other}"))),
    }
}

/// One acceptance, from the stored history: `account` accepted the
/// token, agreeing to its issuer's terms.
#[derive(Deserialize, SimpleObject)]
pub struct Acceptance {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
    pub account: AccountNumber,
}
