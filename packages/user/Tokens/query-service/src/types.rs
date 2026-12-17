//! What the queries return.
//!
//! Each type is a GraphQL object on psio's engine (`psio::GraphqlObject`),
//! answered as pql (`psibase::serve_pql`), its fields named in camelCase.

use psibase::services::tokens::{
    Kind, KindName, Orders, Proxies, Terms, TokenSettings, TransferFlags,
};
use psibase::AccountNumber;
use serde::Deserialize;
use serde_aux::field_attributes::{deserialize_number_from_string, deserialize_string_from_number};
use tokens::chain::Chain;
use tokens_core::ledger::{Addr, Row};
use tokens_core::view::{self, TokenInfo};

/// A named byte (`Kind`, `TransferFlags`) from a stored event's column,
/// which the events reader gives as a number or as its digits.
fn named_byte<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: From<u8>,
{
    deserialize_number_from_string::<u8, D>(deserializer).map(T::from)
}

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// A token's public details. Amounts are the stored integers as digits.
#[derive(psio::GraphqlObject)]
pub struct Token {
    /// The token's number: given when it is created, never changed and
    /// never used again.
    pub id: u32,
    /// How many decimal places an amount of the token is shown with, 0
    /// to 8: the amount "12345" of a token with precision 2 is shown as
    /// 123.45. It changes no stored number.
    pub precision: u8,
    /// The token's settings (`TokenSettings`, one byte; a number in an
    /// answer written as text): 1 unrecallable (the issuer moves funds only
    /// as any other party does), 2 unfreezable (the issuer no longer
    /// freezes an address), 4 uncancellable (the issuer may not cancel
    /// the issuance), 16 the issuer may read every balance and every
    /// transfer of the token. The first three can be turned on and never
    /// off; the last is given when the token is created or never.
    pub flags: TokenSettings,
    /// ISSUER OVERRIDES (`Proxies`, one byte; bits: 1 transfer, 2
    /// accept, 4 set-up, 8 read): the groups of actions this token
    /// routes to its issuer's service now, and those it may still come
    /// to route. A token with any of these is run by its issuer's
    /// contract: the network guarantees only its interface.
    pub proxies: Proxies,
    /// The groups the token may still come to route to its issuer's
    /// service (the same bits as `proxies`). Given when the token is
    /// created; it only ever loses bits. 0: the token can never be
    /// routed to its issuer, and anyone may accept it.
    pub may_proxy: Proxies,
    /// 0, or the issuance is cancelled and this is the time (seconds
    /// since 1970) from which anyone may sweep what is left of it.
    pub cancelled: u32,
    /// The token's issuer: the account that created it, for good. Its
    /// service and its site are the token's terms.
    pub issuer: String,
    /// What has been issued (minted) so far, what was later retired
    /// included: a whole number of the token's smallest unit, as decimal
    /// digits. What exists now is `issued` less `retired`.
    pub issued: String,
    /// What was destroyed: the amount at the retired address.
    /// (The same unit and form as `issued`.)
    pub retired: String,
    /// What is authorized: less `issued`, the amount at the unissued
    /// address.
    /// (The most that may ever be issued, fixed when the token is
    /// created; the same unit and form as `issued`.)
    pub max_issued: String,
    /// THE TOKEN'S ICON: the handle of its image in the content store
    /// (the Files app, `ipfs`), or null where the token has none. The
    /// scalar `ContentId`: the content id's text (59 characters) in a
    /// query sent as text, its 36 bytes in a query sent as pql. A page
    /// loads the image from `https://ipfs.<network>/ipfs/<the text>`.
    /// The issuer may set another or take it away (`setIcon`,
    /// `removeIcon`).
    pub icon: Option<psibase::services::token_types::ContentId>,
    /// The name the token's issuer gave it ("usd-savings"). Null: its
    /// issuer has not named it (or named it with a number that is the
    /// code of no text).
    pub name: Option<psibase::services::token_types::TokenName>,
    /// WHAT THE TOKEN IS CALLED (`tokens_core::name::label`), which is
    /// what every page shows and what a person types for it: its name
    /// alone where that is its issuer's account name ("psi" for the
    /// token `psi` of the account `psi`); else `issuer.name`
    /// ("mybank.usd-savings"); and "alice.#7" while its issuer has not
    /// named it.
    pub label: String,
}

impl Token {
    pub fn new(id: u32, info: &TokenInfo) -> Token {
        Token {
            id,
            precision: info.precision,
            flags: TokenSettings(info.flags),
            proxies: Proxies(info.proxies),
            may_proxy: Proxies(info.may_proxy),
            cancelled: info.cancelled,
            issuer: name(info.issuer),
            issued: info.issued.to_string(),
            retired: info.retired.to_string(),
            max_issued: info.max_issued.to_string(),
            icon: info
                .icon
                .map(psibase::services::token_types::ContentId::new),
            name: info
                .name
                .filter(|n| n.text().is_some())
                .map(|n| psibase::services::token_types::TokenName::new(n.number())),
            label: tokens_core::name::label(&name(info.issuer), info.name.as_ref(), id),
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
#[derive(psio::GraphqlObject)]
#[graphql(complex)]
pub struct AddressRow {
    /// The number of the token the amount is of.
    pub token_id: u32,
    /// The account that holds the funds, by name.
    pub trustee: String,
    /// The account the funds are held for, by name. The same account as
    /// `trustee` for an account's own balance and its own pockets.
    pub beneficiary: String,
    /// THE ADDRESS TYPE (`Kind`, one byte; a number in an answer written
    /// as text): 0 none, 1 a transfer that waits; from 16 up, the
    /// trustee's own number.
    ///
    /// The query `address` also answers kind 2 (unissued: what may still
    /// be issued) and kind 3 (retired: what was destroyed), which are
    /// the token's own numbers and not stored rows; no list has them.
    pub kind: Kind,
    /// THE NAME OF THE ADDRESS TYPE, where it is one of the four the
    /// token service owns (`KindName`: "none", "waiting", "unissued",
    /// "retired"); null for a trustee's own kind (16 to 255), whose
    /// meaning is the trustee's to say.
    pub kind_name: Option<KindName>,
    /// Empty, or 32 hex digits.
    ///
    /// A tag tells apart addresses of the same two accounts and kind.
    /// For a transfer that waits, the token service makes it from the
    /// transaction and the transfer's particulars. An address of kind 0
    /// has none.
    pub tag: String,
    /// What is at the address: a whole number of the token's smallest
    /// unit, as decimal digits ("12345"; the token's `precision` says
    /// where the decimal point is shown). "0" for a row kept while it
    /// is empty.
    pub amount: String,
    /// THE ROW'S TERMS (`Terms`, one byte; a number in an answer written
    /// as text): what the address is: 1 the trustee may withdraw, 2 the
    /// beneficiary may withdraw, 4 somebody other than the two may
    /// deposit (on an own balance: deposits land, "accept"), 16 own
    /// balance only: a deposit by anybody else is refused ("reject"),
    /// 32 the row stays when it is empty, 64 funds leave only as the
    /// whole amount. An own balance with neither 4 nor 16 asks: what is
    /// sent to it waits. Fixed when the row opens, but for the bits 4
    /// and 16 of an own balance, which its account sets.
    pub terms: Terms,
    /// THE ROW'S ORDERS (`Orders`, one byte; a number in an answer
    /// written as text): what changes during the row's life: 1 the trustee's standing
    /// order (every transfer out of the address emits a merkle event),
    /// 2 the beneficiary's, 4 frozen by the token's issuer (nothing
    /// arrives and nothing leaves, for everybody but the issuer).
    pub orders: Orders,
}

impl AddressRow {
    pub fn new(token_id: u32, addr: &Addr, row: &Row) -> AddressRow {
        AddressRow {
            token_id,
            trustee: name(addr.trustee),
            beneficiary: name(addr.beneficiary),
            kind: Kind(addr.kind),
            kind_name: Kind(addr.kind).name(),
            tag: tokens::tag_text(addr.tag),
            amount: row.amount.to_string(),
            terms: Terms(row.terms),
            orders: Orders(row.orders),
        }
    }
}

#[psio::graphql_object(complex)]
impl AddressRow {
    /// The token's public details, looked up by its number.
    ///
    /// Read for each row that asks for it, as of the same request. Null
    /// only where the token's record is gone.
    fn token(&self) -> Option<Token> {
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
#[derive(Deserialize, psio::GraphqlObject)]
pub struct Activity {
    /// The number of the token that moved.
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
    /// The TRUSTEE of the address the funds LEFT.
    pub a: AccountNumber,
    /// The BENEFICIARY of the address the funds LEFT. (`a` and `b` are
    /// the same account where the funds left an own balance.)
    pub b: AccountNumber,
    /// The TRUSTEE of the address the funds are AT after the movement.
    pub c: AccountNumber,
    /// The BENEFICIARY of the address the funds are AT after the
    /// movement. For a transfer that waits this is the receiver, and
    /// `c` is the sender, who holds the funds until they are taken.
    pub d: AccountNumber,
    /// The kind of the address the funds left (`{a, b, from_kind,
    /// from_tag}`): 0 none, 1 a transfer that waited, 2 unissued (the
    /// movement is a mint); from 16 up, the trustee's own.
    #[serde(deserialize_with = "named_byte")]
    pub from_kind: Kind,
    /// The kind of the address the funds are at (`{c, d, to_kind,
    /// to_tag}`): 0 none, 1 a transfer that waits, 3 retired (the
    /// movement is a burn); from 16 up, the trustee's own.
    #[serde(deserialize_with = "named_byte")]
    pub to_kind: Kind,
    /// The tag of the address the funds left: empty for none, else 32
    /// hex digits.
    pub from_tag: String,
    /// The tag of the address the funds are at: empty for none, else 32
    /// hex digits. The two events of one transfer that waited have the
    /// same tag: the first as its `to_tag`, the second as its
    /// `from_tag`.
    pub to_tag: String,
    /// The stored integer, as digits.
    ///
    /// What moved: a whole number of the token's smallest unit. Never a
    /// balance.
    #[serde(deserialize_with = "deserialize_string_from_number")]
    pub amount: String,
    /// The transfer's flags (`TransferFlags`, one byte).
    ///
    /// 1: the sender asked for a merkle event for this transfer. 2: the
    /// sender asked that it wait for the receiver's acknowledgement.
    /// 128: the movement is the token's issuer's own account of it
    /// (`issuerEvent`, for a token whose transfers are routed to its
    /// issuer's service), not one the token service made.
    #[serde(deserialize_with = "named_byte")]
    pub flags: TransferFlags,
    /// The memo of this transfer: text for people, at most 80 bytes;
    /// empty for none. It is kept here and in no row.
    pub memo: String,
    /// Hex of the pjson the transfer carried; empty for none.
    ///
    /// At most 256 bytes before it is written as hex. It is for the
    /// services and pages involved; the token service checks only that
    /// it is well formed.
    #[serde(deserialize_with = "bytes_as_hex")]
    pub data: String,
    /// The account whose act it was.
    ///
    /// A party of the address the funds left, or the token's issuer
    /// acting by its own right (which is how a holder tells that the
    /// issuer took funds from it).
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
#[derive(Deserialize, psio::GraphqlObject)]
pub struct Acceptance {
    /// The number of the token that was accepted.
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
    /// The account that accepted it. A token's issuer is among them:
    /// creating a token is its issuer's acceptance of it.
    pub account: AccountNumber,
}

/// A TOKEN'S PUBLIC TOTALS (gofractally/psibase#2470): how much it is
/// used. Counts and amounts are the stored integers as digits (a volume
/// outgrows 64 bits); amounts are in the token's smallest unit.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct TokenStats {
    /// Movements after which the funds were another account's, and how
    /// much they moved.
    ///
    /// The count: the movements in which the beneficiary changed. A
    /// transfer that waits is counted once, when it is sent.
    pub transfers: String,
    /// The sum of the amounts of those movements, in the token's
    /// smallest unit (it can pass 64 bits).
    pub volume: String,
    /// Movements after which the same account's funds were in another's
    /// keeping (into an app's, or out of it), and how much.
    ///
    /// The count: the movements in which the beneficiary stayed and the
    /// trustee changed. Counted apart from `transfers`.
    pub custody_moves: String,
    /// The sum of the amounts of those movements, in the token's
    /// smallest unit.
    pub custody_volume: String,
    /// The accounts whose own balance of the token is not zero.
    /// (What somebody else holds for an account is not counted.)
    pub holders: u32,
    /// What has been issued and what has been retired.
    pub issued: String,
    /// What has been retired (destroyed), in the token's smallest unit.
    pub retired: String,
    /// The day these are the totals of: days since 1 January 1970.
    ///
    /// From `tokenStats`: the day of the last movement that was
    /// counted, 0 before the first. From `tokenDays`: the day whose
    /// close the point is.
    pub day: u32,
}

/// One point of a token's series: its totals at the close of `day`
/// (cumulative, as [`TokenStats`]). A period's own figures are the
/// difference between two consecutive points.
pub type TokenDay = TokenStats;

/// The points of a series from the rows the stored history answered
/// (each a day's event, newest first), oldest first. A row that is not
/// a day's event is left out.
pub fn days_from_rows(json: &str) -> Vec<TokenDay> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    let text = |row: &serde_json::Value, name: &str| match &row[name] {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    let digits = |row: &serde_json::Value, name: &str| {
        text(row, name).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut points: Vec<TokenDay> = rows
        .iter()
        .filter_map(|row| {
            Some(TokenStats {
                transfers: digits(row, "transfers")?,
                volume: digits(row, "volume")?,
                custody_moves: digits(row, "moves")?,
                custody_volume: digits(row, "moved")?,
                holders: digits(row, "holders")?.parse().ok()?,
                issued: digits(row, "issued")?,
                retired: digits(row, "retired")?,
                day: digits(row, "day")?.parse().ok()?,
            })
        })
        .collect();
    points.sort_by_key(|p| p.day);
    points
}

#[cfg(test)]
mod stats_tests {
    use super::*;

    #[test]
    fn a_series_is_read_from_the_stored_rows_oldest_first_and_only_what_is_a_days_event() {
        let rows = r#"[
            {"token_id":"3","day":"20002","transfers":"5","volume":"340282366920938463463374607431768211455","moves":1,"moved":"40","holders":2,"issued":"1000","retired":"5"},
            {"token_id":"3","day":20000,"transfers":"3","volume":"170","moves":"1","moved":"40","holders":"2","issued":"1000","retired":"0"},
            {"token_id":"3","day":"x"},
            {"something":"else"}
        ]"#;
        let points = days_from_rows(rows);
        assert_eq!(
            points.iter().map(|p| p.day).collect::<Vec<_>>(),
            [20000, 20002]
        );
        assert_eq!(points[1].volume, "340282366920938463463374607431768211455");
        assert_eq!(
            (
                points[0].transfers.as_str(),
                points[0].custody_moves.as_str(),
                points[0].holders,
                points[0].retired.as_str()
            ),
            ("3", "1", 2, "0")
        );
        assert!(days_from_rows("not json").is_empty());
    }
}
