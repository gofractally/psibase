//! THE HISTORY LOG (gofractally/psibase#2582): every movement of funds and
//! every change to a token is one ENTRY, kept under its NUMBER.
//!
//! THE NUMBER ([`Seq`]) is one value of the chain's sequence
//! (`Ledger::sequence`): unique for the life of the chain, larger for a
//! later entry, and its high 32 bits are the time of its block in whole
//! seconds ([`seconds`]). It is the entry's id, its place in history and
//! the cursor of every list of entries. A transfer that waits is kept at
//! an address whose tag is its number.
//!
//! WHO FINDS AN ENTRY ([`accounts`]): each account of a transfer's two
//! addresses has it in its own list, and in its list of that token; the
//! token's issuer has it in the token's list only where the token was
//! created to let its issuer see all AND the issuer turned the history on
//! (`Action::SetHistory`).
//!
//! HOW LONG ([`LOG_RETENTION_SECONDS`]): 18 months. Each new entry removes
//! up to [`PRUNE_PER_ENTRY`] expired ones, oldest first, and `CleanLog`
//! removes up to [`MAX_CLEAN`] more for whoever calls it.
//!
//! The rule is here, over a store ([`LogStore`]), so that the model, the
//! service and a later index service run the same code.

use crate::ledger::Addr;
use crate::{Account, Amount, Tid};

/// An entry's number: one value of the chain's sequence. Never 0.
pub type Seq = u64;

/// The time of the block an entry was made in, in whole seconds since
/// 1970: the number's high half.
pub const fn seconds(seq: Seq) -> u32 {
    (seq >> 32) as u32
}

/// HOW LONG THE LOG KEEPS AN ENTRY: 18 months, as 548 days of seconds,
/// counted from the entry's own number (its block's time) to the number
/// of the entry being written. An entry this old or older is expired: any
/// later entry, and `CleanLog`, may remove it.
pub const LOG_RETENTION_SECONDS: u32 = 548 * 86_400;
/// How many expired entries each new entry removes.
pub const PRUNE_PER_ENTRY: u32 = 2;
/// The most `CleanLog` removes in one call.
pub const MAX_CLEAN: u32 = 64;

/// WHAT THE QUERY SERVICE SAYS OF A TOKEN THAT KEEPS NO LIST OF ITS
/// TRANSFERS FOR ITS ISSUER (the setting `token_flag::KEEPS_HISTORY` is
/// off): the refusal of `tokenHistory`. One text, here, for the service
/// that says it and for the plugins, to which it is a state of the token
/// ("keeps no record yet"), not a failure.
pub const NO_HISTORY: &str =
    "this token keeps no history for its issuer: its issuer turns that on with setHistory";

/// What changed of a token ([`Entry::Change`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Change {
    /// The token was created. Value: `max_issued`.
    Created = 0,
    /// A setting was turned on (`SetTokenConf`). Value: the whole
    /// settings byte.
    Settings = 1,
    /// What the token proxies changed. Value: `proxies | may_proxy << 8`.
    Proxies = 2,
    /// The issuance was cancelled. Value: the deadline, in seconds.
    Cancelled = 3,
    /// The issuer named the token. Value: the name's code.
    Named = 4,
    /// The icon was set or replaced. Value: 0.
    IconSet = 5,
    /// The icon was removed. Value: 0.
    IconRemoved = 6,
    /// The issuer turned its history of the token on. Value: 0.
    HistoryOn = 7,
    /// The issuer turned its history of the token off. Value: 0.
    HistoryOff = 8,
    /// The record of the cancelled token was swept. Value: 0.
    Removed = 9,
    /// The issuer said what the token is, or took its words away
    /// (`Describe`). Value: 0.
    Described = 10,
    /// The issuer said which two tokens the token stands for, or took
    /// that away (`SetHalves`). Value: `a | b << 32`.
    HalvesSet = 11,
}

impl Change {
    pub const fn from_u8(v: u8) -> Option<Change> {
        Some(match v {
            0 => Change::Created,
            1 => Change::Settings,
            2 => Change::Proxies,
            3 => Change::Cancelled,
            4 => Change::Named,
            5 => Change::IconSet,
            6 => Change::IconRemoved,
            7 => Change::HistoryOn,
            8 => Change::HistoryOff,
            9 => Change::Removed,
            10 => Change::Described,
            11 => Change::HalvesSet,
            _ => return None,
        })
    }
}

/// ONE LINK OF A PAIR'S CHAIN, kept in a transfer's log entry: the pair
/// (`a` < `b`: one chain for the two accounts, whichever of them reads
/// it) and the number of the pair's transfer before this one (0: this is
/// the first of the chain, or the one before it has expired). A transfer
/// is on the chain of the pair (X, Y) where it touched a row whose terms
/// have `terms::LINKS` and whose trustee is X, and Y is another account
/// of the transfer. The pair's HEAD row holds the number of its newest
/// transfer (`LogStore::head`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Link {
    pub a: Account,
    pub b: Account,
    pub prev: Seq,
}

/// The pair of two accounts as a chain is kept under: the smaller first.
pub const fn pair(x: Account, y: Account) -> (Account, Account) {
    if x < y {
        (x, y)
    } else {
        (y, x)
    }
}

/// The most links one transfer has: two linked rows of two trustees, and
/// the accounts of the two addresses (four at most), give at most five
/// distinct pairs; six is the number of pairs of four accounts.
pub const MAX_LINKS: usize = 6;

/// ONE ENTRY OF THE LOG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A movement of funds: one transfer. `to` is where the funds are
    /// after it (the temporary escrow, where the transfer waits). The
    /// memo and the data of the transfer are here and in no other row.
    /// `flags` with `flag::BY_ISSUER`: the issuer's own account of a
    /// movement in books it keeps (`IssuerEvent`); no row changed.
    Transfer {
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
        flags: u8,
        by: Account,
        memo: String,
        data: Vec<u8>,
        /// The chains this transfer is on ([`Link`]): empty unless it
        /// touched a row whose trustee links its transfers.
        links: Vec<Link>,
    },
    /// A change to a token, by its issuer.
    Change {
        token: Tid,
        what: Change,
        value: u64,
        by: Account,
    },
    /// A row of a cancelled token that held funds was swept: the funds
    /// are gone (`issued` is lowered by `amount`).
    Swept {
        token: Tid,
        addr: Addr,
        amount: Amount,
        by: Account,
    },
}

impl Entry {
    /// The token the entry is of.
    pub const fn token(&self) -> Tid {
        match self {
            Entry::Transfer { token, .. }
            | Entry::Change { token, .. }
            | Entry::Swept { token, .. } => *token,
        }
    }
}

/// THE ACCOUNTS AN ENTRY IS LISTED FOR, each once, in ascending order:
/// - a transfer: every distinct account among the trustees and
///   beneficiaries of its two addresses (1 to 4). A mint's and a burn's
///   token-side address is `{issuer, issuer}`: the issuer is a party. `by`
///   is not listed for itself (an issuer taking by its right is no party);
/// - a change: `by`, the issuer;
/// - a sweep: the accounts of the swept address.
pub fn accounts(entry: &Entry) -> Vec<Account> {
    let mut accounts = match entry {
        Entry::Transfer { from, to, .. } => {
            vec![from.trustee, from.beneficiary, to.trustee, to.beneficiary]
        }
        Entry::Change { by, .. } => vec![*by],
        Entry::Swept { addr, .. } => vec![addr.trustee, addr.beneficiary],
    };
    accounts.sort_unstable();
    accounts.dedup();
    accounts
}

/// Whether `account` is a party of the entry: one of [`accounts`].
pub fn is_party(entry: &Entry, account: Account) -> bool {
    accounts(entry).contains(&account)
}

/// WHERE THE LOG IS KEPT: the rows of the entries and of their index
/// entries. The model keeps them in maps, the service in its tables.
pub trait LogStore {
    /// Writes the entry under its number, and its index entries: for
    /// each account of [`accounts`], `(account, seq)` and `(account,
    /// token, seq)`; and `(token, seq)` where `for_issuer`.
    fn put(&mut self, seq: Seq, entry: &Entry, for_issuer: bool);
    /// Up to `limit` of the OLDEST entries whose number is below `below`,
    /// oldest first.
    fn oldest(&self, below: Seq, limit: u32) -> Vec<(Seq, Entry)>;
    /// Removes the entry and every index entry it has (the token's list
    /// entry blind: whether it was listed for the issuer is not stored).
    fn remove(&mut self, seq: Seq, entry: &Entry);
    /// THE HEAD OF A PAIR'S CHAIN (`a` < `b`): the number of the newest
    /// transfer on it. `None`: the pair has no chain.
    fn head(&self, a: Account, b: Account) -> Option<Seq>;
    /// Writes a pair's head; `None` removes the row.
    fn set_head(&mut self, a: Account, b: Account, head: Option<Seq>);
}

/// The links of an entry: a transfer's, none for any other.
pub fn links(entry: &Entry) -> &[Link] {
    match entry {
        Entry::Transfer { links, .. } => links,
        _ => &[],
    }
}

/// The first number that is NOT expired at `now` (seconds): an entry is
/// expired when `seconds(seq) + retention <= now`. 0 while nothing can be.
pub const fn first_kept(now: u32, retention: u32) -> Seq {
    if now < retention {
        0
    } else {
        ((now - retention) as u64 + 1) << 32
    }
}

/// THE ONE WRITING FUNCTION: puts an entry, then removes up to
/// [`PRUNE_PER_ENTRY`] expired ones as of the new entry's own time.
pub fn record<S: LogStore + ?Sized>(
    s: &mut S,
    seq: Seq,
    entry: &Entry,
    for_issuer: bool,
    retention: u32,
) {
    s.put(seq, entry, for_issuer);
    prune(s, seconds(seq), PRUNE_PER_ENTRY, retention);
}

/// Removes up to `n` (at most [`MAX_CLEAN`]) entries that are expired at
/// `now`, oldest first; says how many went.
pub fn prune<S: LogStore + ?Sized>(s: &mut S, now: u32, n: u32, retention: u32) -> u32 {
    let n = if n > MAX_CLEAN { MAX_CLEAN } else { n };
    if n == 0 {
        return 0;
    }
    let gone = s.oldest(first_kept(now, retention), n);
    for (seq, entry) in &gone {
        // NO PAIR'S HEAD OUTLIVES ITS RECORDS: where the entry that goes
        // is the newest of a chain (its head points at it), the head row
        // goes with it. (Entries go oldest first, so the rest of that
        // chain is gone already.)
        for link in links(entry) {
            if s.head(link.a, link.b) == Some(*seq) {
                s.set_head(link.a, link.b, None);
            }
        }
        s.remove(*seq, entry);
    }
    gone.len() as u32
}
