//! What the rules need: the service's own tables, a few questions to other
//! services, and somewhere to put events. On chain this is the database
//! and calls to `accounts` and (one, when an account accepts a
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
//! in no row of an address: they are in the transfer's log entry
//! (`crate::log`) and nowhere else.

use crate::events::{Audience, Event};
use crate::log::{Entry, Seq};
use crate::name::TokenName;
use crate::stats::{DayTotals, Stats};
use crate::{kind, orders, terms, Account, Amount, Handle, Holder, Tid};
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

/// WHAT A TOKEN IS, IN ITS ISSUER'S WORDS (`Describe`): three texts, in a
/// row of their own that no transfer reads. An empty text is none. Shown
/// beside the token's unique name, never in its place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    /// What the issuer calls the token: at most `MAX_DISPLAY_NAME` bytes.
    pub display_name: String,
    /// What the token is: at most `MAX_DESCRIPTION_CHARS` characters.
    pub description: String,
    /// The words on its coin's rim: at most `MAX_RIM` bytes.
    pub rim: String,
}

impl Words {
    /// No text at all: such a row is not kept.
    pub fn is_empty(&self) -> bool {
        self.display_name.is_empty() && self.description.is_empty() && self.rim.is_empty()
    }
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
    /// One 64-bit number that tells escrows of one trustee, beneficiary
    /// and type apart; 0 for none (there is no other "none").
    pub tag: u64,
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
    pub const fn tagged(trustee: Account, beneficiary: Account, kind: u8, tag: u64) -> Addr {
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
        self.kind == kind::WAITING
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

pub trait Ledger {
    // The service's tables.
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
    /// The token's icon: the handle of its image in the content store. A
    /// row of its own: read by `SetIcon`, `RemoveIcon`, by sweeping the
    /// token's record and by queries; by no transfer.
    fn icon(&self, token: Tid) -> Option<Handle>;
    /// `None` removes the row.
    fn set_icon(&mut self, token: Tid, handle: Option<Handle>);
    /// A QUESTION TO THE CONTENT STORE: the stored bytes of the file this
    /// handle names. `None`: the store does not have that file (nothing
    /// is stored under the handle, or what is there is a folder). Asked
    /// once by `SetIcon` and once by `SetMark`, where the handle changes;
    /// by nothing else.
    fn file_size(&self, handle: &Handle) -> Option<u64>;
    /// THE DISPLAY DATA (gofractally/psibase#2987): four kinds of row,
    /// each in a table of its own, each read and written by its own
    /// action, by sweeping a token's record (the two that are a token's)
    /// and by queries. BY NO TRANSFER, and by no other action.
    ///
    /// What the token's issuer says it is (`Describe`).
    fn words(&self, token: Tid) -> Option<Words>;
    /// `None` removes the row.
    fn set_words(&mut self, token: Tid, words: Option<&Words>);
    /// An account's mark: the handle of its image in the content store,
    /// shown as the back of the coins of the tokens it issues
    /// (`SetMark`, `RemoveMark`).
    fn mark(&self, issuer: Account) -> Option<Handle>;
    /// `None` removes the row.
    fn set_mark(&mut self, issuer: Account, handle: Option<Handle>);
    /// What `trustee` calls the accounts of `kind` it keeps (`NameKind`).
    fn kind_name(&self, trustee: Account, kind: u8) -> Option<String>;
    /// `None` removes the row.
    fn set_kind_name(&mut self, trustee: Account, kind: u8, name: Option<&str>);
    /// The two tokens a token stands for, where it is a pool's share
    /// (`SetHalves`).
    fn halves(&self, token: Tid) -> Option<(Tid, Tid)>;
    /// `None` removes the row.
    fn set_halves(&mut self, token: Tid, halves: Option<(Tid, Tid)>);
    /// The name the token's issuer gave it. Read by `SetName` and by
    /// queries; by no transfer. THE NAME OUTLIVES THE TOKEN: it is
    /// answered for a token whose record was swept too, so whoever asks
    /// for a token's name asks for the token first.
    fn name(&self, token: Tid) -> Option<TokenName>;
    /// The token `issuer` gave this name to: for good, also once that
    /// token's record is swept (a name is never given again). Whoever
    /// looks for A TOKEN by its name checks that the token is there.
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid>;
    /// Writes the token's name, with its issuer (the name is unique for
    /// the issuer). There is no removing it.
    fn set_name(&mut self, token: Tid, issuer: Account, name: &TokenName);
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
    /// its accepting the token. Read by `Accept`, and by `SetHolder` (the
    /// service's `allowHolder`, `denyHolder`, `forgetHolder`) and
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
    /// ONE NUMBER OF THE CHAIN'S SEQUENCE. Each call gives a larger
    /// number than the one before in this transaction; none is given
    /// twice on the chain. Its high 32 bits are the block's time in
    /// seconds (`log::seconds`). Not a write. An action takes one for
    /// each log entry it makes, and nowhere else but `Sweep` and
    /// `CleanLog` (for the time).
    fn sequence(&mut self) -> Seq;
    /// Puts one entry in the history log and removes up to two expired
    /// ones (`log::record`). `for_issuer`: also list it for the token's
    /// issuer (the token lets its issuer see all and keeps a history).
    fn log(&mut self, seq: Seq, entry: &Entry, for_issuer: bool);
    /// THE HEAD OF A PAIR'S CHAIN (`a` < `b`, `log::pair`): the number of
    /// the newest transfer on it. Read only by a transfer that touches a
    /// row whose terms have `terms::LINKS`, once for each pair.
    fn pair_head(&self, a: Account, b: Account) -> Option<Seq>;
    /// Writes a pair's head; `None` removes the row.
    fn set_pair_head(&mut self, a: Account, b: Account, head: Option<Seq>);
    /// `CleanLog`: removes up to `n` entries that are expired as of `now`
    /// (seconds); how many went.
    fn clean_log(&mut self, now: u32, n: u32) -> u32;
    /// A TOKEN'S DAY CLOSED: writes its totals at the close of `day`, and
    /// removes up to `stats::PRUNE_DAYS_PER_CLOSE` of that token's day
    /// rows that are older than the log's retention as of `now` (seconds).
    fn close_day(&mut self, token: Tid, day: u16, totals: &DayTotals, now: u32);
    /// Removes every day row of a token (its record is being swept).
    fn remove_days(&mut self, token: Tid);
    /// THE CALL TO A TOKEN'S ISSUER: a proxied action asks the issuer's
    /// service what to do. `Err`: the issuer refused (on chain the
    /// issuer's service aborts with its own message and this does not
    /// return; an issuer account with no service cannot be called, which
    /// is a refusal too). WHILE IT IS ASKED THE ISSUER MAY ENTER THIS
    /// SERVICE AGAIN and change anything it has the right to: the caller
    /// has written nothing yet, and uses nothing it read before.
    fn ask(&mut self, issuer: Account, token: Tid, question: &Ask) -> crate::Result<Reply>;
    /// Whether `data` is valid pjson.
    fn data_ok(&self, data: &[u8]) -> bool;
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
pub type RowKey = (Tid, Account, u8, u64);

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
