//! What the rules need: the service's own tables, a few questions to other
//! services, and somewhere to put events. On chain this is the database
//! and calls to `accounts`, `nft` and `sites`; in tests it is a few maps.
//!
//! Storage (gofractally/psibase#2404, `ONE-TRANSFER-DESIGN.md` section
//! (f)) has one form for every address: a **row**, keyed by the token and
//! the address, holding an amount, the address's terms and its orders. An
//! account's own balance is the row of the address `{a, a}`. Two kinds of
//! address are not rows: unissued and retired are the token row's own
//! numbers. A trustee's offers have a row each.
//!
//! Absent means zero: a row that is not stored holds nothing, and one
//! that becomes empty is removed ([`Row::is_empty`]). Memo and data are
//! in no row.

use crate::events::{Audience, Event};
use crate::owned::Entry;
use crate::{kind, orders, terms, Account, Amount, Hash, Nid, Tid};
use core::ops::Bound;

/// The one row of service-wide settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config {
    /// The number of the newest token; 0 before any exists.
    pub last_token: Tid,
}

/// A token. Everything here is public.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub id: Tid,
    /// Decimal places shown; amounts are stored as integers.
    pub precision: u8,
    /// `token_flag` bits.
    pub flags: u8,
    /// Whoever owns this NFT is the token's issuer.
    pub nft: Nid,
    /// The issuer: the account that owns `nft`, kept here as the `nft`
    /// service tells of each move (`Action::NftMoved`), so that no action
    /// asks `nft`. 0: nobody (the NFT was burned): then nobody has the
    /// issuer's rights and nothing is minted or retired.
    pub issuer: Account,
    /// THE TOKEN'S TOTALS, the only totals in objective state. The rule
    /// reads them: `max_issued` is what is authorized, `max_issued -
    /// issued` is what is at the unissued address, `retired` what is at
    /// the retired address. In circulation, which is the sum of every
    /// row of the token: `issued - retired`.
    pub issued: Amount,
    pub retired: Amount,
    pub max_issued: Amount,
    /// The symbol the symbol service has put on the token, as an account
    /// number; 0 for none. This service keeps what it is told and decides
    /// nothing about symbols.
    pub symbol: Account,
}

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary. With trustee and beneficiary the same
/// account, no type and no tag, it is that account's own balance. An
/// address names an escrow of whichever token the action is about: one
/// escrow holds one token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Addr {
    pub trustee: Account,
    pub beneficiary: Account,
    /// `kind`: the escrow's type; 0 for none.
    pub kind: u8,
    /// 16 bytes that tell escrows of one trustee, beneficiary and type
    /// apart; 0 for none.
    pub tag: u128,
}

impl Addr {
    /// An account's own balance.
    pub const fn own(account: Account) -> Addr {
        Addr { trustee: account, beneficiary: account, kind: kind::NONE, tag: 0 }
    }
    pub const fn escrow(trustee: Account, beneficiary: Account, kind: u8) -> Addr {
        Addr { trustee, beneficiary, kind, tag: 0 }
    }
    pub const fn tagged(trustee: Account, beneficiary: Account, kind: u8, tag: u128) -> Addr {
        Addr { trustee, beneficiary, kind, tag }
    }
    pub const fn is_own(&self) -> bool {
        self.trustee == self.beneficiary && self.kind == kind::NONE && self.tag == 0
    }
    pub const fn is_pending(&self) -> bool {
        self.kind == kind::PENDING
    }
    /// Unissued or retired: an address of the token itself, which is no
    /// row but the token row's numbers.
    pub const fn is_of_token(&self) -> bool {
        self.kind == kind::UNISSUED || self.kind == kind::RETIRED
    }
    pub const fn unissued(issuer: Account) -> Addr {
        Addr { trustee: issuer, beneficiary: issuer, kind: kind::UNISSUED, tag: 0 }
    }
    pub const fn retired(issuer: Account) -> Addr {
        Addr { trustee: issuer, beneficiary: issuer, kind: kind::RETIRED, tag: 0 }
    }
    pub const fn has(&self, account: Account) -> bool {
        self.trustee == account || self.beneficiary == account
    }
    /// The accounts of the address: one, or two.
    pub fn parties(&self) -> Vec<Account> {
        if self.trustee == self.beneficiary {
            vec![self.trustee]
        } else {
            vec![self.trustee, self.beneficiary]
        }
    }
}

/// Whether the beneficiary of an escrow with these terms may withdraw:
/// such an escrow counts in what is held for the beneficiary.
pub const fn claimable(terms: u8) -> bool {
    terms & terms::BENEFICIARY_WITHDRAWS != 0
}

/// The row of an address: all that objective state holds of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Row {
    pub amount: Amount,
    /// `terms` bits.
    pub terms: u8,
    /// `orders` bits.
    pub orders: u8,
}

impl Row {
    /// THE REMOVAL RULE. Whether a row at `addr` like this one need not
    /// be stored: nothing in it, not kept at zero, not frozen, no
    /// standing order on it. AN OWN BALANCE IS NEVER REMOVED: its row's
    /// existence is the record that its account accepted the token
    /// (`Action::Accept`), which no transfer then has to look up
    /// anywhere else. One exception: the temporary escrow of a transfer
    /// that waits goes when it is empty whatever standing order it had
    /// (it is taken whole, once, and nobody reads it again).
    pub const fn is_empty(&self, addr: &Addr) -> bool {
        self.amount == 0
            && self.terms & terms::KEEP_ZERO == 0
            && self.orders & orders::FROZEN == 0
            && (self.orders & orders::PROVES == 0 || addr.is_pending())
            && !addr.is_own()
    }
    /// The row an own balance starts as: nothing, and ask.
    pub const fn own() -> Row {
        Row { amount: 0, terms: terms::OWN, orders: 0 }
    }
}

/// What is at an address, for a reader: its row, or for unissued and
/// retired the token's numbers under their fixed terms (only where the
/// address names the token's issuer). `None`: nothing is stored there.
pub fn at<L: Ledger + ?Sized>(l: &L, token: Tid, addr: &Addr) -> Option<Row> {
    if addr.is_of_token() {
        let t = l.token(token)?;
        if t.issuer == 0 || addr.trustee != t.issuer || addr.beneficiary != t.issuer || addr.tag != 0 {
            return None;
        }
        return Some(if addr.kind == kind::UNISSUED {
            Row { amount: t.max_issued - t.issued, terms: terms::UNISSUED, orders: 0 }
        } else {
            Row { amount: t.retired, terms: terms::RETIRED, orders: 0 }
        });
    }
    l.row(token, addr)
}

/// The kinds of image an icon may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconType {
    Png = 0,
    Jpeg = 1,
    Webp = 2,
}

impl IconType {
    pub fn from_u8(v: u8) -> Option<IconType> {
        match v {
            0 => Some(IconType::Png),
            1 => Some(IconType::Jpeg),
            2 => Some(IconType::Webp),
            _ => None,
        }
    }
    pub const fn mime(self) -> &'static str {
        match self {
            IconType::Png => "image/png",
            IconType::Jpeg => "image/jpeg",
            IconType::Webp => "image/webp",
        }
    }
}

pub trait Ledger {
    // The service's tables.
    /// The account of the service that says which symbol a token has.
    fn symbol_service(&self) -> Account;
    fn config(&self) -> Config;
    fn set_config(&mut self, config: &Config);
    fn token(&self, id: Tid) -> Option<Token>;
    fn set_token(&mut self, token: &Token);
    fn icon(&self, token: Tid) -> Option<Hash>;
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>);
    /// The row of an address. `None`: no such row. Never asked for
    /// unissued or retired, which are the token's.
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row>;
    /// Writes the row of an address; `None` removes it. `existed` says
    /// whether a row was stored there before this write: the caller has
    /// read it. (On chain the list of what a trustee holds is a display
    /// index outside objective state, written only when a row is made
    /// or removed; this is how it knows without reading.)
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>, existed: bool);
    /// The terms `trustee` offers for escrows of `kind` in `token`.
    fn offer(&self, trustee: Account, token: Tid, kind: u8) -> Option<u8>;
    /// `None` withdraws the offer.
    fn set_offer(&mut self, trustee: Account, token: Tid, kind: u8, terms: Option<u8>);

    /// The record of `account`'s list of tokens (see `owned`) that holds
    /// `token` if any does: the one with the greatest lowest-number not
    /// above `token`, as that number and the record's entries in order.
    fn owned_at(&self, account: Account, token: Tid) -> Option<(Tid, Vec<Entry>)>;
    /// Writes the record of `account`'s list whose lowest number is
    /// `start`; `None` removes it. The entries are given up to it: it
    /// stores them as they are.
    fn set_owned(&mut self, account: Account, start: Tid, entries: Option<Vec<Entry>>);
    /// The token whose control `nft` carries, if it is a token's.
    fn token_of_nft(&self, nft: Nid) -> Option<Tid>;

    // Other services, and the transaction.
    /// The account of the service that holds the NFTs: the only one that
    /// may say an NFT moved.
    fn nft_service(&self) -> Account;
    fn account_exists(&self, account: Account) -> bool;
    fn nft_owner(&self, nft: Nid) -> Option<Account>;
    /// A new NFT, held by this service.
    fn nft_mint(&mut self) -> Nid;
    /// Offers an NFT this service holds to `to`.
    fn nft_credit(&mut self, nft: Nid, to: Account, token: Tid);
    /// The size of the stored file with this hash, if there is one.
    fn file_size(&self, hash: &Hash) -> Option<u32>;
    /// Names the file `/icon/<token>` on this service's own site, which
    /// keeps it stored whatever its uploader does.
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash);
    fn unlink_icon(&mut self, token: Tid);
    /// Whether `data` is valid pjson.
    fn data_ok(&self, data: &[u8]) -> bool;
    /// The tag of a transfer that waits: 16 bytes of a hash of the id of
    /// the transaction being run and `about`, never 0. The same for the
    /// same transaction and the same `about`, different otherwise.
    fn pending_tag(&mut self, about: &[u8]) -> u128;

    /// Emits an event to its readers.
    fn emit(&mut self, audience: Audience, event: Event);
    /// Emits the merkle event of a transfer: consensus, provable to
    /// another chain.
    fn prove(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, data: &[u8]);
}

/// A stretch of one of an account's lists, in the order of the list's
/// key, and how much of it to read: at most `limit` rows from its start,
/// or from its end. Every read of a list is one of these: nothing reads a
/// whole list, however long an account's is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice<K> {
    pub from: Bound<K>,
    pub to: Bound<K>,
    pub limit: usize,
    pub from_end: bool,
}

impl<K> Slice<K> {
    /// The first `limit` rows of the whole list.
    pub fn first(limit: usize) -> Slice<K> {
        Slice { from: Bound::Unbounded, to: Bound::Unbounded, limit, from_end: false }
    }
    /// The first `limit` rows after `key`.
    pub fn after(key: K, limit: usize) -> Slice<K> {
        Slice { from: Bound::Excluded(key), to: Bound::Unbounded, limit, from_end: false }
    }
    /// The rows up to and with `key`, at most `limit` of them.
    pub fn through(key: K, limit: usize) -> Slice<K> {
        Slice { from: Bound::Unbounded, to: Bound::Included(key), limit, from_end: false }
    }
}

/// The rows a [`Slice`] gave, in key order, and whether its stretch has
/// more of them than were taken (after them, or before them for a slice
/// read from its end).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows<K, T> {
    pub rows: Vec<(K, T)>,
    pub more: bool,
}

/// Takes a slice's rows from the rows of its stretch, which are read only
/// as far as needed: one more than `limit`, to know whether there are more.
pub fn take_rows<K, T>(stretch: impl DoubleEndedIterator<Item = (K, T)>, limit: usize, from_end: bool) -> Rows<K, T> {
    let wanted = limit.saturating_add(1);
    let mut rows: Vec<(K, T)> =
        if from_end { stretch.rev().take(wanted).collect() } else { stretch.take(wanted).collect() };
    let more = rows.len() > limit;
    rows.truncate(limit);
    if from_end {
        rows.reverse();
    }
    Rows { rows, more }
}

/// The key of a row in one of its two accounts' lists: token, the OTHER
/// account of the address, kind, tag.
pub type RowKey = (Tid, Account, u8, u128);

/// Where a row is in its beneficiary's list.
pub const fn mine_key(token: Tid, addr: &Addr) -> RowKey {
    (token, addr.trustee, addr.kind, addr.tag)
}
/// Where a row is in its trustee's list.
pub const fn held_key(token: Tid, addr: &Addr) -> RowKey {
    (token, addr.beneficiary, addr.kind, addr.tag)
}

/// One account's rows, for the queries that start a view and page through
/// what an account has. Each list is one account's, is in the order of
/// its key, token first, and is read a [`Slice`] at a time. No action
/// reads these.
pub trait LedgerRead: Ledger {
    /// The rows the account is the beneficiary of: its own balance, what
    /// is held for it, what waits for it. The key's account is the
    /// trustee.
    fn mine(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row>;
    /// The rows the account is the trustee of for somebody else: what it
    /// holds for others, what it sent that waits. The key's account is
    /// the beneficiary.
    fn held_by(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row>;
    /// The tokens the account controls and those offered to it, by
    /// number; `true` for one that is only offered.
    fn owned_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, bool>;
}
