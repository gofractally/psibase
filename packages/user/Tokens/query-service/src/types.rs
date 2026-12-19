//! What the queries return.
//!
//! Each type is a GraphQL object on psio's engine (`psio::GraphqlObject`),
//! answered as pql (`psibase::serve_pql`), its fields named in camelCase.

use psibase::services::token_types::Precision;
use psibase::services::tokens::{
    Amount, Day, Kind, KindName, Orders, Proxies, Tag, Terms, TokenId, TokenSettings, TransferData,
    TransferFlags, Volume,
};
use psibase::{AccountNumber, BlockTime};
use serde::Deserialize;
use serde_aux::field_attributes::deserialize_number_from_string;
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

/// A tag from a stored event's column: the tag's bits as a signed number
/// (`crate::stored_tag`), which the events reader gives bare or, beyond
/// 2^53, as its digits.
fn stored_tag<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Tag, D::Error> {
    deserialize_number_from_string::<i64, D>(deserializer)
        .map(|stored| Tag(crate::tag_of_stored(stored)))
}

/// A token's number from a stored event's column (a number, or its
/// digits).
fn stored_token<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<TokenId, D::Error> {
    deserialize_number_from_string::<u32, D>(deserializer).map(TokenId)
}

/// An amount from a stored event's column: a 64-bit number, which the
/// events reader gives bare or as its digits.
fn stored_amount<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Amount, D::Error> {
    deserialize_number_from_string::<u64, D>(deserializer).map(Amount::new)
}

/// A token's public details.
#[derive(psio::GraphqlObject)]
pub struct Token {
    /// The token's number (`TokenId`): given when it is created, never
    /// changed and never used again.
    pub id: TokenId,
    /// How many decimal places an amount of the token is shown with
    /// (`Precision`, 0 to 8): the amount 12345 of a token with precision
    /// 2 is shown as 123.45. It changes no stored number.
    pub precision: Precision,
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
    /// Null, or the issuance is cancelled and this is the time from
    /// which anyone may sweep what is left of it. The scalar
    /// `DateTime`: in text an RFC 3339 time, `"2027-01-31T12:00:00Z"`;
    /// in binary the whole seconds since 1970, 4 bytes.
    // (`DateTime` is psio's name for a time point; the Rust type is the
    // SDK's `BlockTime`, the 4-byte time in whole seconds that a block's
    // time is: the token record keeps these seconds in 32 bits.)
    pub cancelled: Option<BlockTime>,
    /// The token's issuer: the account that created it, for good. Its
    /// service and its site are the token's terms.
    pub issuer: AccountNumber,
    /// What has been issued (minted) so far, what was later retired
    /// included (`Amount`: a whole number of the token's smallest unit).
    /// What exists now is `issued` less `retired`.
    pub issued: Amount,
    /// What was destroyed: the amount at the retired address.
    pub retired: Amount,
    /// What is authorized: less `issued`, the amount at the unissued
    /// address.
    /// (The most that may ever be issued, fixed when the token is
    /// created.)
    pub max_issued: Amount,
    /// THE TOKEN'S ICON: the handle of its image in the content store
    /// (the Files app, `ipfs`), or null where the token has none. The
    /// scalar `ContentId`: the content id's text (59 characters) in a
    /// query sent as text, its 36 bytes in a query sent as pql. A page
    /// asks its own host for the image: `/proxy/ipfs/ipfs/<the text>`.
    /// The issuer may set another or take it away (`setIcon`,
    /// `removeIcon`).
    pub icon: Option<psibase::services::token_types::ContentId>,
    /// The name the token's issuer gave it ("usd-savings"). Null: its
    /// issuer has not named it (or named it with a number that is the
    /// code of no text).
    pub name: Option<psibase::services::token_types::TokenName>,
    /// WHAT THE TOKEN IS CALLED, which is
    /// what every page shows and what a person types for it: its name
    /// alone where that is its issuer's account name ("psi" for the
    /// token `psi` of the account `psi`); else `issuer.name`
    /// ("mybank.usd-savings"); and "alice.#7" while its issuer has not
    /// named it.
    ///
    /// THE ISSUER IN IT IS THE TEXT OF THE ISSUER'S NUMBER, as `issuer`
    /// is: for an issuer whose name is hashed that is `#` and 13
    /// characters ("#lahl5g6q6hxia.gold"), not its spelling, which only
    /// the Accounts service keeps. This service reads no other
    /// service's rows: a page that shows a token words the label itself
    /// from `issuer`, `name` and the spelling it asks its host for (the
    /// wallet's client plugin: `names::called`). The `#` form names the
    /// same token where it is typed.
    // (The rule is `tokens_core::name::label`.)
    pub label: String,
}

impl Token {
    pub fn new(id: u32, info: &TokenInfo) -> Token {
        let issuer = AccountNumber::new(info.issuer);
        Token {
            id: TokenId(id),
            // (A stored precision is one the service took: 0 to 8.)
            precision: Precision::new(info.precision)
                .unwrap_or_else(|_| Precision::new(0).unwrap()),
            flags: TokenSettings(info.flags),
            proxies: Proxies(info.proxies),
            may_proxy: Proxies(info.may_proxy),
            cancelled: (info.cancelled != 0).then(|| BlockTime::from_ticks(info.cancelled)),
            issuer,
            issued: Amount::new(info.issued),
            retired: Amount::new(info.retired),
            max_issued: Amount::new(info.max_issued),
            icon: info
                .icon
                .map(psibase::services::token_types::ContentId::new),
            name: info
                .name
                .filter(|n| n.text().is_some())
                .map(|n| psibase::services::token_types::TokenName::new(n.number())),
            label: tokens_core::name::label(&issuer.to_string(), info.name.as_ref(), id),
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
    pub token_id: TokenId,
    /// The account that holds the funds.
    pub trustee: AccountNumber,
    /// The account the funds are held for. The same account as
    /// `trustee` for an account's own balance and its own pockets.
    pub beneficiary: AccountNumber,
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
    /// THE TAG (`Tag`): 0 for none.
    ///
    /// A tag tells apart addresses of the same two accounts and kind.
    /// For a transfer that waits, the token service makes it from the
    /// transaction and the transfer's particulars. An address of kind 0
    /// has none.
    pub tag: Tag,
    /// What is at the address (`Amount`: a whole number of the token's
    /// smallest unit; the token's `precision` says where the decimal
    /// point is shown). 0 for a row kept while it is empty.
    pub amount: Amount,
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
            token_id: TokenId(token_id),
            trustee: AccountNumber::new(addr.trustee),
            beneficiary: AccountNumber::new(addr.beneficiary),
            kind: Kind(addr.kind),
            kind_name: Kind(addr.kind).name(),
            tag: Tag(addr.tag),
            amount: Amount::new(row.amount),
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
        token_details(self.token_id.0)
    }
}

/// A stored `transferred` event of the token service: one movement, with
/// the memo and data of that transfer. `a` and `b` are the trustee and
/// beneficiary of the address the funds left, `c` and `d` of the address
/// they are at, with the two addresses' kinds and tags (a tag 0 for
/// none). A mint has `from_kind` 2, a burn `to_kind` 3. A transfer that
/// waited is two entries: the one that sent it has the temporary escrow
/// as its destination (`to_kind` 1, `to_tag`), the one that ended it has
/// the same address as its source.
#[derive(Deserialize, psio::GraphqlObject)]
pub struct Activity {
    /// The number of the token that moved.
    #[serde(deserialize_with = "stored_token")]
    pub token_id: TokenId,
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
    /// The tag of the address the funds left: 0 for none.
    #[serde(deserialize_with = "stored_tag")]
    pub from_tag: Tag,
    /// The tag of the address the funds are at: 0 for none. The two
    /// events of one transfer that waited have the same tag: the first
    /// as its `to_tag`, the second as its `from_tag`.
    #[serde(deserialize_with = "stored_tag")]
    pub to_tag: Tag,
    /// What moved (`Amount`: a whole number of the token's smallest
    /// unit). Never a balance.
    #[serde(deserialize_with = "stored_amount")]
    pub amount: Amount,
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
    /// The pjson the transfer carried (`TransferData`: its bytes; in an
    /// answer written as text the list of their numbers); empty for
    /// none.
    ///
    /// At most 256 bytes. It is for the services and pages involved; the
    /// token service checks only that it is well formed.
    #[serde(deserialize_with = "stored_bytes")]
    pub data: TransferData,
    /// The account whose act it was.
    ///
    /// A party of the address the funds left, or the token's issuer
    /// acting by its own right (which is how a holder tells that the
    /// issuer took funds from it).
    pub by: AccountNumber,
}

/// A column of bytes as the events reader gives it: nothing for none, a
/// string of hex digits, or the bytes as numbers.
fn stored_bytes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<TransferData, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Null => Ok(TransferData::default()),
        serde_json::Value::String(hex) => psio::hex::from_hex(&hex)
            .map(TransferData)
            .map_err(|_| D::Error::custom("not bytes: not hex digits")),
        serde_json::Value::Array(bytes) => bytes
            .iter()
            .map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok()))
            .collect::<Option<Vec<u8>>>()
            .map(TransferData)
            .ok_or_else(|| D::Error::custom("not bytes")),
        other => Err(D::Error::custom(format!("not bytes: {other}"))),
    }
}

/// A TOKEN'S PUBLIC TOTALS: how much it is
/// used. Amounts and volumes are in the token's smallest unit.
// (gofractally/psibase#2470.)
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct TokenStats {
    /// Movements after which the funds were another account's, and how
    /// much they moved.
    ///
    /// The count: the movements in which the beneficiary changed. A
    /// transfer that waits is counted once, when it is sent.
    pub transfers: u64,
    /// The sum of the amounts of those movements (`Volume`: it can pass
    /// 64 bits).
    pub volume: Volume,
    /// Movements after which the same account's funds were in another's
    /// keeping (into an app's, or out of it), and how much.
    ///
    /// The count: the movements in which the beneficiary stayed and the
    /// trustee changed. Counted apart from `transfers`.
    pub custody_moves: u64,
    /// The sum of the amounts of those movements (`Volume`).
    pub custody_volume: Volume,
    /// The accounts whose own balance of the token is not zero.
    /// (What somebody else holds for an account is not counted.)
    pub holders: u32,
    /// What has been issued (`Amount`).
    pub issued: Amount,
    /// What has been retired (destroyed).
    pub retired: Amount,
    /// The day these are the totals of (`Day`: days since 1 January
    /// 1970).
    ///
    /// From `tokenStats`: the day of the last movement that was
    /// counted, 0 before the first. From `tokenDays`: the day whose
    /// close the point is.
    pub day: Day,
}

impl TokenStats {
    /// A token's totals as of now, from its record and its totals row.
    pub fn now(
        stats: &tokens_core::stats::Stats,
        totals: &tokens_core::ledger::Totals,
    ) -> TokenStats {
        TokenStats {
            transfers: stats.transfers,
            volume: Volume(stats.volume),
            custody_moves: stats.moves,
            custody_volume: Volume(stats.moved),
            holders: stats.holders,
            issued: Amount::new(totals.issued),
            retired: Amount::new(totals.retired),
            day: Day(u32::from(stats.day)),
        }
    }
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
    // (A stored number: its digits, bare or in a string.)
    fn number<T: std::str::FromStr>(text: Option<String>) -> Option<T> {
        text.filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))?
            .parse()
            .ok()
    }
    let mut points: Vec<TokenDay> = rows
        .iter()
        .filter_map(|row| {
            Some(TokenStats {
                transfers: number(text(row, "transfers"))?,
                volume: Volume(number(text(row, "volume"))?),
                custody_moves: number(text(row, "moves"))?,
                custody_volume: Volume(number(text(row, "moved"))?),
                holders: number(text(row, "holders"))?,
                issued: Amount::new(number(text(row, "issued"))?),
                retired: Amount::new(number(text(row, "retired"))?),
                day: Day(number(text(row, "day"))?),
            })
        })
        .collect();
    points.sort_by_key(|p| p.day);
    points
}

#[cfg(test)]
mod token_tests {
    use super::*;

    fn info(cancelled: u32) -> TokenInfo {
        TokenInfo {
            precision: 4,
            flags: 0,
            proxies: 0,
            may_proxy: 0,
            cancelled,
            issuer: psibase::account!("psi").value,
            issued: 0,
            retired: 0,
            max_issued: 0,
            icon: None,
            name: None,
        }
    }

    /// `cancelled` is answered as the token record keeps it: whole seconds
    /// in 4 bytes (a block's time), null while the token is not cancelled.
    #[test]
    fn cancelled_is_the_four_byte_time_in_whole_seconds_and_null_while_live() {
        assert!(Token::new(7, &info(0)).cancelled.is_none());
        let at = Token::new(7, &info(1_800_000_000)).cancelled.unwrap();
        assert_eq!(psio::to_pssz(&at), 1_800_000_000u32.to_le_bytes());
        assert_eq!(at.to_string(), "2027-01-15T08:00:00Z");
        // The last second the record can keep is answered, not cut.
        let last = Token::new(7, &info(u32::MAX)).cancelled.unwrap();
        assert_eq!(psio::to_pssz(&last), u32::MAX.to_le_bytes());
        assert_eq!(last.to_string(), "2106-02-07T06:28:15Z");
    }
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
            [Day(20000), Day(20002)]
        );
        // A volume keeps every digit: it is one 128-bit number.
        assert_eq!(points[1].volume, Volume(u128::MAX));
        assert_eq!(
            (
                points[0].transfers,
                points[0].custody_moves,
                points[0].holders,
                points[0].retired
            ),
            (3, 1, 2, Amount::new(0))
        );
        assert_eq!(
            (points[0].volume, points[0].custody_volume),
            (Volume(170), Volume(40))
        );
        assert!(days_from_rows("not json").is_empty());
    }
}
