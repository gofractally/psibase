//! What the rules need: the service's own tables, a few questions to other
//! services, and somewhere to put events. On chain this is the database
//! and calls to `accounts`, `sites` and (one, when an account accepts a
//! token whose issuer chooses its holders) the issuer; in tests a few maps.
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
use crate::name::TokenName;
use crate::stats::Stats;
use crate::{kind, orders, terms, Account, Amount, Hash, Holder, Tid};
use core::ops::Bound;

/// The one row of service-wide settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config {
    /// The number of the newest token; 0 before any exists.
    pub last_token: Tid,
}

/// A token's record. Everything here is public. EVERY ACTION OF A TOKEN
/// READS IT, once, first. It is written when a setting changes and when
/// a movement changes the public totals kept in it (`stats`); what is
/// issued and retired is a row of its own ([`Totals`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    /// The token's number.
    pub id: Tid,
    /// Decimal places shown; amounts are stored as integers.
    pub precision: u8,
    /// `token_flag` bits.
    pub flags: u8,
    /// `proxy` bits: the groups of actions routed to the issuer's
    /// service now.
    pub proxies: u8,
    /// `proxy` bits: the groups the issuer may still route. Given at
    /// creation; only ever loses bits.
    pub may_proxy: u8,
    /// THE ISSUER: the account that created the token, FOR GOOD. Written
    /// once, at creation, and never changed: the token's terms are that
    /// account's service (it is what a proxied action asks) and its site
    /// (where they are explained). Who controls that account is its own
    /// auth service's business and none of this one's. The unissued and
    /// retired addresses are `{issuer, issuer, kind}`.
    pub issuer: Account,
    /// What is authorized: the most that may ever be issued.
    pub max_issued: Amount,
    /// The symbol the symbol service has put on the token, as an account
    /// number; 0 for none. This service keeps what it is told and decides
    /// nothing about symbols.
    pub symbol: Account,
    /// 0: the token is live. Otherwise THE ISSUANCE IS CANCELLED, for
    /// good, and this is the time (seconds) from which anyone may sweep
    /// what is left of it; until then only its issuer.
    pub cancelled: u32,
    /// THE TOKEN'S PUBLIC TOTALS (`crate::stats`): written here, in the
    /// record every transfer has read already, with each movement that
    /// counts.
    pub stats: Stats,
}

impl Token {
    pub const fn live(&self) -> bool {
        self.cancelled == 0
    }
}

/// THE TOKEN'S TOTALS, the only totals in objective state, in a row of
/// their own so that a mint or a burn does not rewrite the record every
/// transfer reads. `max_issued - issued` is what is at the unissued
/// address, `retired` what is at the retired address. In circulation,
/// which is the sum of every row of the token: `issued - retired`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    /// Everything ever minted, in the smallest unit. Lowered only when a
    /// cancelled token's rows are swept.
    pub issued: Amount,
    /// Everything ever burned. It only grows.
    pub retired: Amount,
}

/// WHAT A PROXIED ACTION ASKS THE TOKEN'S ISSUER (`Ledger::ask`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// `sender` transfers (or deposits, or burns).
    Transfer {
        sender: Account,
        from: Addr,
        to: Addr,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    },
    /// `account` asks to hold the token.
    Accept { account: Account },
    /// `sender` sets or clears its standing order on `addr`, or sets an
    /// escrow up there (the arguments of `Action::SetOrder`).
    SetOrder {
        sender: Account,
        addr: Addr,
        on: bool,
        terms: Option<u8>,
    },
    /// `sender` offers escrows of `kind` on `terms`, or withdraws the
    /// offer (the arguments of `Action::SetOffer`).
    SetOffer {
        sender: Account,
        kind: u8,
        terms: Option<u8>,
    },
    /// `asker` asks what is at `addr`.
    Read { asker: Account, addr: Addr },
}

/// What the issuer's handler chose. (Its third choice is to abort: the
/// action is refused with the issuer's message.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// The built-in runs, for the original sender, from its first read.
    Continue,
    /// The issuer did it: the built-in does not run. The amount is the
    /// answer of a read and nothing otherwise.
    Handled(Amount),
    /// The issuer's answer to a READ in full: the row it says is at the
    /// address (amount, terms, orders), or `None` for "nothing there".
    /// (`Handled(amount)` answers a read with that amount and no terms.)
    Answered(Option<Row>),
}

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary. With trustee and beneficiary the same
/// account, no type and no tag, it is that account's own balance. An
/// address names an escrow of whichever token the action is about: one
/// escrow holds one token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Addr {
    /// The account that keeps the funds; only it opens the address.
    pub trustee: Account,
    /// The account the funds are kept for.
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
        Addr {
            trustee: account,
            beneficiary: account,
            kind: kind::NONE,
            tag: 0,
        }
    }
    pub const fn escrow(trustee: Account, beneficiary: Account, kind: u8) -> Addr {
        Addr {
            trustee,
            beneficiary,
            kind,
            tag: 0,
        }
    }
    pub const fn tagged(trustee: Account, beneficiary: Account, kind: u8, tag: u128) -> Addr {
        Addr {
            trustee,
            beneficiary,
            kind,
            tag,
        }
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
        Addr {
            trustee: issuer,
            beneficiary: issuer,
            kind: kind::UNISSUED,
            tag: 0,
        }
    }
    pub const fn retired(issuer: Account) -> Addr {
        Addr {
            trustee: issuer,
            beneficiary: issuer,
            kind: kind::RETIRED,
            tag: 0,
        }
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
    /// What is at the address, in the token's smallest unit.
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
        Row {
            amount: 0,
            terms: terms::OWN,
            orders: 0,
        }
    }
}

/// What is at an address, for a reader: its row, or for unissued and
/// retired the token's numbers under their fixed terms (only where the
/// address names the token's issuer). `None`: nothing is stored there.
pub fn at<L: Ledger + ?Sized>(l: &L, token: Tid, addr: &Addr) -> Option<Row> {
    if addr.is_of_token() {
        let t = l.token(token)?;
        if addr.trustee != t.issuer || addr.beneficiary != t.issuer || addr.tag != 0 {
            return None;
        }
        let totals = l.totals(token);
        return Some(if addr.kind == kind::UNISSUED {
            Row {
                amount: t.max_issued.saturating_sub(totals.issued),
                terms: terms::UNISSUED,
                orders: 0,
            }
        } else {
            Row {
                amount: totals.retired,
                terms: terms::RETIRED,
                orders: 0,
            }
        });
    }
    l.row(token, addr)
}

/// The kinds of image an icon may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconType {
    /// Served as `image/png`.
    Png = 0,
    /// Served as `image/jpeg`.
    Jpeg = 1,
    /// Served as `image/webp`.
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
    /// Removes a token's record (the last act of sweeping a cancelled
    /// token).
    fn remove_token(&mut self, token: Tid);
    /// The token's totals; zeros where no row is stored.
    fn totals(&self, token: Tid) -> Totals;
    /// `None` removes the row.
    fn set_totals(&mut self, token: Tid, totals: Option<&Totals>);
    fn icon(&self, token: Tid) -> Option<Hash>;
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>);
    /// The name the token's issuer gave it. Read by `SetName`, by
    /// sweeping the token's record and by queries; by no transfer.
    fn name(&self, token: Tid) -> Option<TokenName>;
    /// The token `issuer` gave this name to.
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid>;
    /// Writes the token's name, with its issuer (the name is unique for
    /// the issuer); `None` removes it.
    fn set_name(&mut self, token: Tid, issuer: Account, name: Option<&TokenName>);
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

    /// What the token's issuer has recorded for `account` in advance of
    /// its accepting the token. Read by `Accept`, and by `SetHolder` and
    /// `Sweep` to know what to change.
    fn holder(&self, token: Tid, account: Account) -> Option<Holder>;
    /// `None` removes the record.
    fn set_holder(&mut self, token: Tid, account: Account, holder: Option<Holder>);
    /// A DISPLAY INDEX, written and never read by an action: `token` is
    /// one of the tokens `issuer` issues. Written once, at creation.
    fn list_issued(&mut self, issuer: Account, token: Tid);
    /// A DISPLAY INDEX, written and never read by an action: `account`
    /// accepted `token`. Written only for a token whose issuer sees all
    /// (`token_flag::ISSUER_SEES_ALL`), which is whom the list is for.
    fn list_holder(&mut self, token: Tid, account: Account);
    /// Takes the entries of those two display indexes away again, when a
    /// cancelled token is swept. Never read; an entry that is not there
    /// is nothing.
    fn unlist_issued(&mut self, issuer: Account, token: Tid);
    fn unlist_holder(&mut self, token: Tid, account: Account);

    // Other services, and the transaction.
    fn account_exists(&self, account: Account) -> bool;
    /// The time of the block being built, in seconds.
    fn now(&self) -> u32;
    /// The day of the block being built (`stats::day_of`): asked once by
    /// each movement that counts toward a token's totals.
    fn day(&self) -> u16;
    /// THE CALL TO A TOKEN'S ISSUER: a proxied action asks the issuer's
    /// service what to do. `Err`: the issuer refused (on chain the
    /// issuer's service aborts with its own message and this does not
    /// return; an issuer account with no service cannot be called, which
    /// is a refusal too). WHILE IT IS ASKED THE ISSUER MAY ENTER THIS
    /// SERVICE AGAIN and change anything it has the right to: the caller
    /// has written nothing yet, and uses nothing it read before.
    fn ask(&mut self, issuer: Account, token: Tid, question: &Ask) -> crate::Result<Reply>;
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
    fn prove(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
    );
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
        Slice {
            from: Bound::Unbounded,
            to: Bound::Unbounded,
            limit,
            from_end: false,
        }
    }
    /// The first `limit` rows after `key`.
    pub fn after(key: K, limit: usize) -> Slice<K> {
        Slice {
            from: Bound::Excluded(key),
            to: Bound::Unbounded,
            limit,
            from_end: false,
        }
    }
    /// The rows up to and with `key`, at most `limit` of them.
    pub fn through(key: K, limit: usize) -> Slice<K> {
        Slice {
            from: Bound::Unbounded,
            to: Bound::Included(key),
            limit,
            from_end: false,
        }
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
pub fn take_rows<K, T>(
    stretch: impl DoubleEndedIterator<Item = (K, T)>,
    limit: usize,
    from_end: bool,
) -> Rows<K, T> {
    let wanted = limit.saturating_add(1);
    let mut rows: Vec<(K, T)> = if from_end {
        stretch.rev().take(wanted).collect()
    } else {
        stretch.take(wanted).collect()
    };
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
    /// The tokens the account issues, by number.
    fn issued_by(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, ()>;
    /// The accounts that accepted a token whose issuer sees all, by
    /// number.
    fn holders_of(&self, token: Tid, slice: &Slice<Account>) -> Rows<Account, ()>;
}
