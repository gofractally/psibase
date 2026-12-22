//! What the queries return.
//!
//! Each type is a GraphQL object on psio's engine (`psio::GraphqlObject`),
//! answered as pql (`psibase::serve_pql`), its fields named in camelCase.

use psibase::services::token_types::Precision;
use psibase::services::tokens::{
    Address, Amount, Day, Kind, KindName, Orders, Proxies, Seq, Tag, Terms, TokenId, TokenSettings,
    TransferData, TransferFlags, Volume,
};
use psibase::{AccountNumber, BlockTime};
use tokens::chain::Chain;
use tokens::history::Reader;
use tokens_core::ledger::{Addr, Row};
use tokens_core::log::Entry;
use tokens_core::view::{self, TokenInfo};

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

/// WHAT A TOKEN'S ISSUER SAYS OF IT, for a wallet to show beside the
/// token's unique name (`tokensDisplay`): three short texts (`describe`)
/// and the two tokens it stands for (`setHalves`). NONE OF IT IS UNIQUE
/// AND NONE OF IT IS THE TOKEN'S IDENTITY: it is shown as text beside
/// `Token.label`, never in its place and never as an account.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct TokenDisplay {
    /// The token this is said of.
    pub token_id: TokenId,
    /// What the issuer calls the token: at most 32 bytes, one line.
    /// Empty: it said none.
    pub display_name: String,
    /// What the token is: at most 60 characters, one line. Empty: none.
    pub description: String,
    /// The words on its coin's rim: at most 16 bytes, one line. Empty:
    /// none.
    pub rim: String,
    /// The two tokens the token stands for (a pool's share), or null. It
    /// is the issuer's word: nothing here holds it true.
    pub halves: Option<Halves>,
}

/// The two tokens a token stands for (`setHalves`). Each was a token
/// when the issuer said so; one whose record was swept since is still
/// named, and `token` then answers null for it.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct Halves {
    /// The first half's token.
    pub a: TokenId,
    /// The second half's token.
    pub b: TokenId,
}

/// A TRUSTEE'S NAME FOR A KIND OF ACCOUNT IT KEEPS (`nameKind`,
/// `kindNames`): "Trading balance" for an exchange's kind 16. It is the
/// trustee's word about its own accounts: shown as text beside the
/// trustee's account name, never as an account.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct NamedKind {
    /// The account that keeps accounts of this kind, and named it.
    pub trustee: AccountNumber,
    /// The kind named: 16 to 255.
    pub kind: Kind,
    /// The name: 1 to 24 bytes, one line.
    pub name: String,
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
    /// For a transfer that waits it is the transfer's own number (`Seq`):
    /// `transfer` of this row is that transfer. An address of kind 0 has
    /// none.
    pub tag: Tag,
    /// What is at the address (`Amount`: a whole number of the token's
    /// smallest unit; the token's `precision` says where the decimal
    /// point is shown). 0 for a row kept while it is empty.
    pub amount: Amount,
    /// THE ROW'S TERMS (`Terms`, one byte; a number in an answer written
    /// as text): what the address is: 1 the trustee may withdraw, 2 the
    /// beneficiary may withdraw, 4 somebody other than the two may
    /// deposit (on an own balance: deposits land, "accept"), 8 the
    /// trustee links the row's transfers by counterparty, 16 own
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

    /// THE TRANSFER THAT WAITS HERE, with its sender's memo and data: for
    /// a row of kind 1 (waiting), the log entry whose number is the row's
    /// tag. Null for a row of any other kind (whose tag is its trustee's
    /// own choice and names no transfer, whatever number it is), and
    /// where the entry has expired (the log keeps an entry 18 months; the
    /// row and its funds stay).
    ///
    /// Whoever may read the row may read this: the row's two accounts
    /// are the accounts of the transfer's destination.
    fn transfer(&self) -> Option<Transfer> {
        if self.kind.0 != tokens_core::kind::WAITING {
            return None;
        }
        let seq = self.tag.0;
        let entry = Reader::of(tokens::SERVICE).entry(seq)?;
        // (The entry must be the transfer that made THIS row wait.)
        match &entry {
            Entry::Transfer { token, to, .. }
                if *token == self.token_id.0
                    && to.trustee == self.trustee.value
                    && to.beneficiary == self.beneficiary.value
                    && to.kind == self.kind.0
                    && to.tag == seq =>
            {
                Transfer::of(seq, &entry)
            }
            _ => None,
        }
    }
}

/// The time of the block an entry was made in: its number's high half.
fn time_of(seq: u64) -> BlockTime {
    BlockTime::from_ticks(tokens_core::log::seconds(seq))
}

/// ONE MOVEMENT OF FUNDS: a transfer's entry in the history log, with the
/// memo and the data of that transfer. Answered only to a party of it
/// (the accounts of its two addresses) and to the issuer of a token
/// created to let its issuer see all. A mint has `from.kind` 2
/// (unissued), a burn `to.kind` 3 (retired). A transfer that waited is
/// two entries: the one that sent it has the temporary escrow as its
/// `to` (kind 1, the tag its own number), the one that ended it has that
/// address as its `from` (and `waited` is the first).
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
#[graphql(complex)]
pub struct Transfer {
    /// THE TRANSFER'S NUMBER (`Seq`): its id, its place in history and
    /// its cursor. Larger for a later transfer.
    pub seq: Seq,
    /// The time of the block it was made in (`DateTime`: in text an RFC
    /// 3339 time, in binary the whole seconds since 1970, 4 bytes): the
    /// number's high half.
    pub time: BlockTime,
    /// The number of the token that moved.
    pub token_id: TokenId,
    /// The address the funds left (`Address`). Kind 2 (unissued): a mint.
    pub from: Address,
    /// The address the funds are at after the movement. Kind 1: the
    /// transfer waits there (its trustee is the sender, its beneficiary
    /// the receiver, its tag this transfer's number). Kind 3 (retired): a
    /// burn.
    pub to: Address,
    /// What moved (`Amount`: a whole number of the token's smallest
    /// unit). Never a balance.
    pub amount: Amount,
    /// The transfer's flags (`TransferFlags`, one byte). 1: the sender
    /// asked for a merkle event for this transfer. 2: the sender asked
    /// that it wait for the receiver's acknowledgement. 128: the movement
    /// is the token's issuer's own account of it (`issuerEvent`), not one
    /// the token service made.
    pub flags: TransferFlags,
    /// The account whose act it was: a party of the address the funds
    /// left, or the token's issuer acting by its own right.
    pub by: AccountNumber,
    /// The memo of this transfer: text for people, at most 80 bytes;
    /// empty for none. Kept in this entry and in no other row.
    pub memo: String,
    /// The pjson the transfer carried (`TransferData`: its bytes), at
    /// most 256 bytes; empty for none.
    pub data: TransferData,
}

impl Transfer {
    /// The transfer an entry is. `None`: the entry is a token's change or
    /// a sweep.
    pub fn of(seq: u64, entry: &Entry) -> Option<Transfer> {
        let Entry::Transfer {
            token,
            from,
            to,
            amount,
            flags,
            by,
            memo,
            data,
            ..
        } = entry
        else {
            return None;
        };
        Some(Transfer {
            seq: Seq(seq),
            time: time_of(seq),
            token_id: TokenId(*token),
            from: tokens::Address::of(from).into(),
            to: tokens::Address::of(to).into(),
            amount: Amount::new(*amount),
            flags: TransferFlags(*flags),
            by: AccountNumber::new(*by),
            memo: memo.clone(),
            data: TransferData(data.clone()),
        })
    }
}

#[psio::graphql_object(complex)]
impl Transfer {
    /// The token's public details, looked up by its number. Null only
    /// where the token's record is gone.
    fn token(&self) -> Option<Token> {
        token_details(self.token_id.0)
    }

    /// Where `from` is a waiting transfer's address (kind 1): THE
    /// TRANSFER THAT MADE IT WAIT, the entry whose number is `from.tag`,
    /// with its sender's memo. Null otherwise, and when that entry has
    /// expired. (Its reader is a party of it: the address is in both.)
    fn waited(&self) -> Option<Transfer> {
        if self.from.kind.0 != tokens_core::kind::WAITING {
            return None;
        }
        let seq = self.from.tag.0;
        let entry = Reader::of(tokens::SERVICE).entry(seq)?;
        let sent = Transfer::of(seq, &entry)?;
        (sent.to == self.from && sent.token_id == self.token_id).then_some(sent)
    }
}

/// A CHANGE TO A TOKEN, by its issuer: an entry of the history log.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct TokenChange {
    /// The entry's number (`Seq`).
    pub seq: Seq,
    /// The time of the block it was made in.
    pub time: BlockTime,
    /// The token that changed.
    pub token_id: TokenId,
    /// WHAT CHANGED, as a number: 0 created, 1 a setting turned on, 2
    /// what it proxies, 3 cancelled, 4 named, 5 icon set, 6 icon removed,
    /// 7 the issuer's history turned on, 8 turned off, 9 the record of
    /// the cancelled token removed, 10 described (`describe`), 11 its
    /// halves said (`setHalves`).
    pub what: u8,
    /// `what`, as a word: "created", "settings", "proxies", "cancelled",
    /// "named", "iconSet", "iconRemoved", "historyOn", "historyOff",
    /// "removed", "described", "halvesSet".
    pub what_name: String,
    /// The change's value: created, `max_issued`; settings, the whole
    /// settings byte; proxies, `proxies | may_proxy << 8`; cancelled, the
    /// deadline in seconds; named, the name's code; halvesSet,
    /// `a | b << 32` (0: taken away); otherwise 0.
    pub value: Amount,
    /// The token's issuer.
    pub by: AccountNumber,
}

/// A ROW OF A CANCELLED TOKEN THAT HELD FUNDS WAS SWEPT: an entry of the
/// history log. The funds are gone.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct Swept {
    /// The entry's number (`Seq`).
    pub seq: Seq,
    /// The time of the block it was made in.
    pub time: BlockTime,
    /// The cancelled token.
    pub token_id: TokenId,
    /// The address whose row was removed.
    pub address: Address,
    /// What the row held (`Amount`).
    pub amount: Amount,
    /// The account that swept it.
    pub by: AccountNumber,
}

/// ONE ENTRY OF A HISTORY (`history`, `tokenHistory`): exactly one of
/// `transfer`, `change` and `swept` is not null.
#[derive(psio::GraphqlObject, Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// The entry's number (`Seq`): the list's order and its cursor.
    pub seq: Seq,
    /// The entry, where it is a movement of funds.
    pub transfer: Option<Transfer>,
    /// The entry, where it is a change to a token.
    pub change: Option<TokenChange>,
    /// The entry, where it is a swept row.
    pub swept: Option<Swept>,
}

impl Activity {
    pub fn of(seq: u64, entry: &Entry) -> Activity {
        let mut activity = Activity {
            seq: Seq(seq),
            transfer: Transfer::of(seq, entry),
            change: None,
            swept: None,
        };
        match entry {
            Entry::Transfer { .. } => {}
            Entry::Change {
                token,
                what,
                value,
                by,
            } => {
                use tokens_core::log::Change;
                activity.change = Some(TokenChange {
                    seq: Seq(seq),
                    time: time_of(seq),
                    token_id: TokenId(*token),
                    what: *what as u8,
                    what_name: match what {
                        Change::Created => "created",
                        Change::Settings => "settings",
                        Change::Proxies => "proxies",
                        Change::Cancelled => "cancelled",
                        Change::Named => "named",
                        Change::IconSet => "iconSet",
                        Change::IconRemoved => "iconRemoved",
                        Change::HistoryOn => "historyOn",
                        Change::HistoryOff => "historyOff",
                        Change::Removed => "removed",
                        Change::Described => "described",
                        Change::HalvesSet => "halvesSet",
                    }
                    .to_string(),
                    value: Amount::new(*value),
                    by: AccountNumber::new(*by),
                });
            }
            Entry::Swept {
                token,
                addr,
                amount,
                by,
            } => {
                activity.swept = Some(Swept {
                    seq: Seq(seq),
                    time: time_of(seq),
                    token_id: TokenId(*token),
                    address: tokens::Address::of(addr).into(),
                    amount: Amount::new(*amount),
                    by: AccountNumber::new(*by),
                });
            }
        }
        activity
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

impl TokenStats {
    /// One point of a series: a token's totals at the close of `day`.
    pub fn at_close(day: u16, totals: &tokens_core::stats::DayTotals) -> TokenDay {
        TokenStats {
            transfers: totals.transfers,
            volume: Volume(totals.volume),
            custody_moves: totals.moves,
            custody_volume: Volume(totals.moved),
            holders: totals.holders,
            issued: Amount::new(totals.issued),
            retired: Amount::new(totals.retired),
            day: Day(u32::from(day)),
        }
    }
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
