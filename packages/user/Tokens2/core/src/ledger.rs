//! What the rules need: the service's own tables, a few questions to other
//! services, and somewhere to put events. On chain this is the database
//! and calls to `accounts`, `nft` and `sites`; in tests it is a few maps.
//!
//! Storage (gofractally/psibase#2325, section 10) is not fully normalized,
//! on purpose. An account has one **balance record** per token, which
//! holds what it can spend, the totals of what it holds for others and of
//! what is held for it, its state for the token, the escrows it may
//! withdraw from that have no tag, and the offers it makes as a trustee.
//! Escrows that do not belong in the beneficiary's record have a **row**
//! each: those the beneficiary may not withdraw from (their changes never
//! move the beneficiary's total) and those with a tag (there can be
//! thousands for one beneficiary).
//!
//! Absent means zero and default: a record or a row that is not stored is
//! empty, and one that becomes empty and default is removed. No query and
//! no event shows whether one exists.

use crate::events::{Audience, Event};
use crate::owned::Entry;
use crate::{kind, setting, Account, Amount, Hash, Nid, State, Tid};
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
    /// Whoever owns this NFT owns the token.
    pub nft: Nid,
    /// Ever minted, ever destroyed (burned or recalled), and the most
    /// that may ever be minted. In circulation: `issued - burned`.
    pub issued: Amount,
    pub burned: Amount,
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
    /// The accounts of the address: one, or two.
    pub fn parties(&self) -> Vec<Account> {
        if self.trustee == self.beneficiary {
            vec![self.trustee]
        } else {
            vec![self.trustee, self.beneficiary]
        }
    }
}

/// Whether the beneficiary of an escrow with these settings may withdraw:
/// such an escrow counts in what is held for the beneficiary.
pub const fn claimable(settings: u8) -> bool {
    settings & setting::ONE_WAY == 0
}

/// The escrow at `addr`, wherever it is stored: one with no tag that its
/// beneficiary may withdraw from is kept in the beneficiary's record
/// while that has room, and any other in a row of its own (`is_inline`).
/// `None` if there is none, and for an account's own balance, which is no
/// escrow. Two reads by key at most. What is kept in a record has no memo
/// and no data, so those are empty for it.
///
/// This is the one place that knows the two-place rule for a reader: the
/// service's `getEscrow` and its query service go through it.
pub fn escrow_at<L: Ledger + ?Sized>(l: &L, token: Tid, addr: &Addr) -> Option<Row> {
    if addr.is_own() {
        return None;
    }
    if addr.tag == 0 {
        if let Some(kept) = l.record(addr.beneficiary, token).and_then(|r| r.inline(addr.trustee, addr.kind).copied()) {
            return Some(Row { amount: kept.amount, settings: kept.settings, ..Default::default() });
        }
    }
    l.row(token, addr)
}

/// Whether an escrow lives in its beneficiary's balance record: it may be
/// withdrawn from and has no tag. Any other has a row of its own.
pub const fn is_inline(addr: &Addr, settings: u8) -> bool {
    addr.tag == 0 && claimable(settings)
}

/// An escrow kept in its beneficiary's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inline {
    pub trustee: Account,
    pub kind: u8,
    pub amount: Amount,
    pub settings: u8,
}

/// "Anyone may open an escrow of this type, in this token, for any
/// beneficiary, with these settings."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub kind: u8,
    pub settings: u8,
}

/// One account's record for one token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// What the account can spend itself.
    pub own: Amount,
    /// The total of every escrow it is the trustee of.
    pub held_for_others: Amount,
    /// The total of the escrows it is the beneficiary of and may withdraw
    /// from. With `own`, the most it could bring under its sole control.
    pub held_for_me: Amount,
    /// What it does with deposits of this token to its own balance.
    pub state: State,
    /// The escrows it may withdraw from that have no tag: at most one per
    /// trustee and type.
    pub claimable: Vec<Inline>,
    /// What it offers as a trustee for this token: at most one per type.
    pub offers: Vec<Offer>,
}

impl Record {
    /// Nothing in it: it need not be stored.
    pub fn is_empty(&self) -> bool {
        self.own == 0
            && self.held_for_others == 0
            && self.held_for_me == 0
            && self.state == State::Ask
            && self.claimable.is_empty()
            && self.offers.is_empty()
    }
    pub fn offer(&self, kind: u8) -> Option<u8> {
        self.offers.iter().find(|o| o.kind == kind).map(|o| o.settings)
    }
    pub fn inline(&self, trustee: Account, kind: u8) -> Option<&Inline> {
        self.claimable.iter().find(|e| e.trustee == trustee && e.kind == kind)
    }
}

/// An escrow with a row of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub amount: Amount,
    pub settings: u8,
    /// The memo and data of the transfer that opened it. For a transfer
    /// that waits, this is how the receiver sees what it is for.
    pub memo: String,
    pub data: Vec<u8>,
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
    /// `None`: no record, which is an empty one.
    fn record(&self, account: Account, token: Tid) -> Option<Record>;
    /// `None` removes it.
    fn set_record(&mut self, account: Account, token: Tid, record: Option<&Record>);
    /// An escrow that has a row of its own. `None`: no such row.
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row>;
    /// `None` removes it.
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>);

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

/// The key of an escrow with a row of its own in its beneficiary's list:
/// token, trustee, type, tag.
pub type HeldKey = (Tid, Account, u8, u128);
/// The key of a waiting transfer in the list of one of its two accounts:
/// token, the other account, tag.
pub type WaitKey = (Tid, Account, u128);

/// Where an escrow with a row of its own is in its beneficiary's list.
pub const fn held_key(token: Tid, addr: &Addr) -> HeldKey {
    (token, addr.trustee, addr.kind, addr.tag)
}

/// One account's rows, for the queries that start a view and page through
/// what an account has. Each list is one account's, is in the order of
/// its key, token first, and is read a [`Slice`] at a time.
pub trait LedgerRead: Ledger {
    /// The account's balance records, by token.
    fn records_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, Record>;
    /// The escrows with rows of their own that the account is the
    /// beneficiary of, other than transfers that wait.
    fn held_for(&self, beneficiary: Account, slice: &Slice<HeldKey>) -> Rows<HeldKey, Row>;
    /// The transfers that wait for the account to accept them; the key's
    /// account is the sender.
    fn waiting_for(&self, beneficiary: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row>;
    /// The transfers the account sent to others that still wait; the
    /// key's account is the receiver.
    fn waiting_from(&self, trustee: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row>;
    /// The tokens the account controls and those offered to it, by
    /// number; `true` for one that is only offered.
    fn owned_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, bool>;
}
