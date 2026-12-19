//! THE HISTORY LOG ON CHAIN (gofractally/psibase#2582, phase 1): the rows
//! of `tokens_core::log`, in this service's MAIN STATE, written by the
//! transfer itself. This module is the only code that names the log's
//! four tables.
//!
//! THE ROWS, under this service's own prefix with the layout every table
//! has (the service's number, 8 bytes; the table's number, 2; the index's
//! number, 1; then the key's members big-endian), so that the SDK's table
//! form can declare them later with no change to what is stored:
//!
//! | Table | # | Key members | Key bytes | Value |
//! |---|---|---|---|---|
//! | `Log` | 100 | `seq` | 19 | the packed entry ([`Stored`]) |
//! | `ByAccount` | 101 | `account, seq` | 27 | empty |
//! | `ByAccountToken` | 102 | `account, token, seq` | 31 | empty |
//! | `ByToken` | 103 | `token, seq` | 23 | empty |
//! | `PairHead` | 104 | `a, b` (a < b) | 27 | the number of the pair's newest transfer, 8 bytes |
//!
//! (The numbers start at 100 because the tables declared with `#[table]`
//! are numbered from 0 with no gap: 100 to 104 leave them room.)
//!
//! `PairHead` is the head of a pair's chain (`tokens_core::log::Link`):
//! written only by a transfer that touches a row whose terms have
//! `terms::LINKS`, and removed with the record it points at.
//!
//! They are written raw and not through `#[table]`: a table's row is its
//! value and repeats its key, and a value does not repeat its key here
//! (every byte of a row is billed).
//!
//! WHO PAYS, AND WHO IS CREDITED ([`INDEX_DB`], the one place): all four
//! tables are in the main state, so the rows of a transfer's entry are
//! billed to the transaction that makes the transfer (its payer), and the
//! bytes of an expired entry are credited to the transaction that removes
//! it: the next transfer's, or `cleanLog`'s caller's; not the original
//! sender's. A plain transfer between two own balances (two parties, no
//! memo, no data) writes 5 rows of 211 bytes, billed as 316.
//!
//! PHASE 2 replaces three bodies and nothing else: `record`, `clean` and
//! `close_day` become messages to an index service, which runs the same
//! `tokens_core::log` functions over its own root.

use crate::Address;
use psibase::services::tokens::TransferFlags;
use psibase::{native_raw, AccountNumber, DbId, KvHandle, KvMode};
use psio::pssz::{BoundedBytes, BoundedList, BoundedString};
use tokens_core::ledger::Addr;
use tokens_core::log::{self, Change, Entry, Link, LogStore, LOG_RETENTION_SECONDS};
use tokens_core::{MAX_DATA, MAX_MEMO};

/// The log's entries, by their numbers.
const LOG: u16 = 100;
/// An account's entries: `(account, seq)`.
const BY_ACCOUNT: u16 = 101;
/// An account's entries of one token: `(account, token, seq)`.
const BY_ACCOUNT_TOKEN: u16 = 102;
/// A token's entries, where they are listed for its issuer: `(token, seq)`.
const BY_TOKEN: u16 = 103;

/// The heads of the pairs' chains: `(a, b)`, a < b.
const PAIR_HEAD: u16 = 104;

/// The five table numbers this module owns: no `#[table]` may use one.
pub const TABLES: [u16; 5] = [LOG, BY_ACCOUNT, BY_ACCOUNT_TOKEN, BY_TOKEN, PAIR_HEAD];

/// WHERE THE THREE KEY-ONLY INDEXES ARE KEPT, and so who pays for them:
/// the main state (`DbId::Service`): billed to the transfer's payer and
/// credited to whoever's transaction removes them. The one switch: with
/// `DbId::WriteOnly` they would be unbilled display indexes (removed
/// blind, never read by an action), leaving only the log row billed.
pub const INDEX_DB: DbId = DbId::Service;

/// A TRANSFER'S LOG ENTRY as it is stored: fixed and final.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct StoredTransfer {
    pub token: u32,
    pub from: Address,
    pub to: Address,
    pub amount: u64,
    pub flags: TransferFlags,
    pub by: AccountNumber,
    pub memo: BoundedString<MAX_MEMO>,
    pub data: BoundedBytes<MAX_DATA>,
}

/// A token change's log entry as it is stored: fixed and final.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct StoredChange {
    pub token: u32,
    pub what: u8,
    pub value: u64,
    pub by: AccountNumber,
}

/// A swept row's log entry as it is stored: fixed and final.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct StoredSwept {
    pub token: u32,
    pub addr: Address,
    pub amount: u64,
    pub by: AccountNumber,
}

/// ONE LINK OF A PAIR'S CHAIN as it is stored (`tokens_core::log::Link`):
/// WHICH pair of the transfer's accounts, and the number of the pair's
/// transfer before this one. The pair is not written out: `pair` is its
/// place among the pairs of the transfer's distinct accounts in
/// ascending order ([`pair_number`]: of accounts w < x < y < z, 0 is
/// (w, x), 1 (w, y), 2 (w, z), 3 (x, y), 4 (x, z), 5 (y, z)), which the
/// record's two addresses give. Fixed and final: 9 bytes.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct StoredLink {
    pub pair: u8,
    pub prev: u64,
}

/// The pairs of a transfer's distinct accounts (`all`, ascending), in the
/// order their numbers count them.
fn pairs_of(all: &[u64]) -> Vec<(u64, u64)> {
    let mut pairs = Vec::new();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            pairs.push((*a, *b));
        }
    }
    pairs
}

/// The number of the pair (a, b) among the pairs of `all`.
fn pair_number(all: &[u64], a: u64, b: u64) -> u8 {
    pairs_of(all)
        .iter()
        .position(|pair| *pair == (a, b))
        .unwrap_or(usize::from(u8::MAX)) as u8
}

/// A transfer that is on pairs' chains, as it is stored: the transfer's
/// record and its links (one to six).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct StoredLinked {
    pub transfer: StoredTransfer,
    pub links: BoundedList<StoredLink, { tokens_core::log::MAX_LINKS }>,
}

/// THE VALUE OF A LOG ROW: one of four fixed records. A new shape is a
/// new alternative, so the records need no room to grow. A transfer with
/// no links is `Transfer`, exactly as it was before links existed.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub enum Stored {
    Transfer(StoredTransfer),
    Change(StoredChange),
    Swept(StoredSwept),
    Linked(StoredLinked),
}

impl Stored {
    /// The entry as it is stored. (Core has refused a memo over 80 bytes
    /// and data over 256 before an entry is made.)
    pub fn of(entry: &Entry) -> Stored {
        let n = AccountNumber::new;
        match entry {
            Entry::Transfer {
                token,
                from,
                to,
                amount,
                flags,
                by,
                memo,
                data,
                links,
            } => {
                let transfer = StoredTransfer {
                    token: *token,
                    from: Address::of(from),
                    to: Address::of(to),
                    amount: *amount,
                    flags: TransferFlags(*flags),
                    by: n(*by),
                    memo: BoundedString(memo.clone()),
                    data: BoundedList(data.clone()),
                };
                if links.is_empty() {
                    Stored::Transfer(transfer)
                } else {
                    Stored::Linked(StoredLinked {
                        transfer,
                        links: BoundedList(
                            links
                                .iter()
                                .map(|link| StoredLink {
                                    pair: pair_number(&log::accounts(entry), link.a, link.b),
                                    prev: link.prev,
                                })
                                .collect(),
                        ),
                    })
                }
            }
            Entry::Change {
                token,
                what,
                value,
                by,
            } => Stored::Change(StoredChange {
                token: *token,
                what: *what as u8,
                value: *value,
                by: n(*by),
            }),
            Entry::Swept {
                token,
                addr,
                amount,
                by,
            } => Stored::Swept(StoredSwept {
                token: *token,
                addr: Address::of(addr),
                amount: *amount,
                by: n(*by),
            }),
        }
    }
    /// The entry of a stored value. `None`: a change of a kind this code
    /// does not know.
    pub fn entry(self) -> Option<Entry> {
        let transfer = |t: StoredTransfer, links: Vec<Link>| Entry::Transfer {
            token: t.token,
            from: t.from.addr(),
            to: t.to.addr(),
            amount: t.amount,
            flags: t.flags.0,
            by: t.by.value,
            memo: t.memo.0,
            data: t.data.0,
            links,
        };
        Some(match self {
            Stored::Transfer(t) => transfer(t, Vec::new()),
            Stored::Linked(linked) => {
                // (The pairs are those of the record's own accounts.)
                let (from, to) = (linked.transfer.from, linked.transfer.to);
                let mut all = vec![
                    from.trustee.value,
                    from.beneficiary.value,
                    to.trustee.value,
                    to.beneficiary.value,
                ];
                all.sort_unstable();
                all.dedup();
                let pairs = pairs_of(&all);
                let links = linked
                    .links
                    .0
                    .iter()
                    .map(|link| {
                        let (a, b) = *pairs.get(usize::from(link.pair))?;
                        Some(Link {
                            a,
                            b,
                            prev: link.prev,
                        })
                    })
                    .collect::<Option<Vec<Link>>>()?;
                transfer(linked.transfer, links)
            }
            Stored::Change(c) => Entry::Change {
                token: c.token,
                what: Change::from_u8(c.what)?,
                value: c.value,
                by: c.by.value,
            },
            Stored::Swept(s) => Entry::Swept {
                token: s.token,
                addr: s.addr.addr(),
                amount: s.amount,
                by: s.by.value,
            },
        })
    }
}

/// The handle of one of the tables, of `service`.
fn handle(db: DbId, service: AccountNumber, table: u16, mode: KvMode) -> KvHandle {
    KvHandle::new(db, &psio::to_key(&(service, table)), mode)
}

// ---- keys, relative to a table's handle: the index's number, then the
// key's members big-endian ----

fn log_key(seq: u64) -> Vec<u8> {
    psio::to_key(&(0u8, seq))
}
fn account_key(account: u64, seq: u64) -> Vec<u8> {
    psio::to_key(&(0u8, account, seq))
}
fn account_token_key(account: u64, token: u32, seq: u64) -> Vec<u8> {
    psio::to_key(&(0u8, account, token, seq))
}
fn token_key(token: u32, seq: u64) -> Vec<u8> {
    psio::to_key(&(0u8, token, seq))
}
fn head_key(a: u64, b: u64) -> Vec<u8> {
    psio::to_key(&(0u8, a, b))
}

/// A pair's head as its row has it: 8 bytes, little-endian.
fn head_of(value: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(value.try_into().ok()?))
}

/// The number a key ends with: its last 8 bytes, big-endian.
fn seq_of(key: &[u8]) -> Option<u64> {
    let tail: [u8; 8] = key.get(key.len().checked_sub(8)?..)?.try_into().ok()?;
    Some(u64::from_be_bytes(tail))
}

/// The log's rows as the rule's store (`tokens_core::log::LogStore`),
/// opened for an action.
struct Rows {
    log: KvHandle,
    by_account: KvHandle,
    by_account_token: KvHandle,
    by_token: KvHandle,
}

/// The table of the pairs' heads, of this service, for an action. (Opened
/// only where a head is read or written: a transfer that links nothing
/// opens nothing.)
fn heads() -> KvHandle {
    handle(
        DbId::Service,
        psibase::get_service(),
        PAIR_HEAD,
        KvMode::ReadWrite,
    )
}

/// The head of a pair's chain (`a` < `b`), inside an action.
pub(crate) fn pair_head(a: u64, b: u64) -> Option<u64> {
    head_of(&psibase::kv_get_bytes(&heads(), &head_key(a, b))?)
}

/// Writes a pair's head; `None` removes the row.
pub(crate) fn set_pair_head(a: u64, b: u64, head: Option<u64>) {
    match head {
        Some(seq) => {
            psibase::kv_put_bytes(&heads(), &head_key(a, b), &seq.to_le_bytes());
        }
        None => psibase::kv_remove_bytes(&heads(), &head_key(a, b)),
    }
}

impl Rows {
    fn own() -> Rows {
        let service = psibase::get_service();
        // (A write-only database is opened for writing only: an action
        // may not read it, and the indexes are never read by one.)
        let index_mode = if matches!(INDEX_DB, DbId::Service) {
            KvMode::ReadWrite
        } else {
            KvMode::Write
        };
        Rows {
            log: handle(DbId::Service, service, LOG, KvMode::ReadWrite),
            by_account: handle(INDEX_DB, service, BY_ACCOUNT, index_mode),
            by_account_token: handle(INDEX_DB, service, BY_ACCOUNT_TOKEN, index_mode),
            by_token: handle(INDEX_DB, service, BY_TOKEN, index_mode),
        }
    }
}

impl LogStore for Rows {
    fn put(&mut self, seq: u64, entry: &Entry, for_issuer: bool) {
        let token = entry.token();
        psibase::kv_put_bytes(&self.log, &log_key(seq), &psio::to_pssz(&Stored::of(entry)));
        for account in log::accounts(entry) {
            psibase::kv_put_bytes(&self.by_account, &account_key(account, seq), &[]);
            psibase::kv_put_bytes(
                &self.by_account_token,
                &account_token_key(account, token, seq),
                &[],
            );
        }
        if for_issuer {
            psibase::kv_put_bytes(&self.by_token, &token_key(token, seq), &[]);
        }
    }
    fn oldest(&self, below: u64, limit: u32) -> Vec<(u64, Entry)> {
        if below == 0 || limit == 0 {
            return Vec::new();
        }
        // ONE BOUNDED SCAN of the log from its start to the first number
        // that is kept: no row comes back while nothing is expired.
        let found = psibase::kv_scan(
            &self.log,
            &psio::to_key(&0u8),
            &log_key(below),
            0,
            limit,
            u32::MAX,
        );
        found
            .keys
            .0
            .iter()
            .zip(found.values.0)
            .filter_map(|(key, value)| {
                let stored = psio::from_pssz::<Stored>(&value.0).ok()?;
                Some((seq_of(&key.0)?, stored.entry()?))
            })
            .collect()
    }
    fn remove(&mut self, seq: u64, entry: &Entry) {
        let token = entry.token();
        psibase::kv_remove_bytes(&self.log, &log_key(seq));
        for account in log::accounts(entry) {
            psibase::kv_remove_bytes(&self.by_account, &account_key(account, seq));
            psibase::kv_remove_bytes(
                &self.by_account_token,
                &account_token_key(account, token, seq),
            );
        }
        // (Blind: whether it was listed for the issuer is not stored.)
        psibase::kv_remove_bytes(&self.by_token, &token_key(token, seq));
    }
    fn head(&self, a: u64, b: u64) -> Option<u64> {
        pair_head(a, b)
    }
    fn set_head(&mut self, a: u64, b: u64, head: Option<u64>) {
        set_pair_head(a, b, head)
    }
}

/// Puts one entry in the log and removes up to two expired ones.
pub(crate) fn record(seq: u64, entry: &Entry, for_issuer: bool) {
    log::record(
        &mut Rows::own(),
        seq,
        entry,
        for_issuer,
        LOG_RETENTION_SECONDS,
    );
}

/// `cleanLog`: removes up to `n` entries that are expired at `now`.
pub(crate) fn clean(now: u32, n: u32) -> u32 {
    log::prune(&mut Rows::own(), now, n, LOG_RETENTION_SECONDS)
}

/// THE LOG, TO READ: what this service's query service uses. Reads only.
pub struct Reader {
    log: KvHandle,
    by_account: KvHandle,
    by_account_token: KvHandle,
    by_token: KvHandle,
    heads: KvHandle,
}

impl Reader {
    /// The log of the token service `service`.
    pub fn of(service: AccountNumber) -> Reader {
        Reader {
            log: handle(DbId::Service, service, LOG, KvMode::Read),
            by_account: handle(INDEX_DB, service, BY_ACCOUNT, KvMode::Read),
            by_account_token: handle(INDEX_DB, service, BY_ACCOUNT_TOKEN, KvMode::Read),
            by_token: handle(INDEX_DB, service, BY_TOKEN, KvMode::Read),
            heads: handle(DbId::Service, service, PAIR_HEAD, KvMode::Read),
        }
    }

    /// The head of the chain of two accounts (in either order): the
    /// number of their newest linked transfer. `None`: they have none.
    pub fn head(&self, x: u64, y: u64) -> Option<u64> {
        let (a, b) = log::pair(x, y);
        head_of(&psibase::kv_get_bytes(&self.heads, &head_key(a, b))?)
    }

    /// The entry of a number. `None`: no entry has it (never made, or
    /// expired and removed).
    pub fn entry(&self, seq: u64) -> Option<Entry> {
        let value = psibase::kv_get_bytes(&self.log, &log_key(seq))?;
        psio::from_pssz::<Stored>(&value).ok()?.entry()
    }

    /// The numbers of `account`'s entries, or with a token of its entries
    /// of that token, between the bounds (both exclusive), newest first
    /// or oldest first, at most `limit`.
    pub fn of_account(
        &self,
        account: u64,
        token: Option<u32>,
        after: Option<u64>,
        before: Option<u64>,
        newest_first: bool,
        limit: usize,
    ) -> Vec<u64> {
        match token {
            Some(token) => scan(
                &self.by_account_token,
                &psio::to_key(&(0u8, account, token)),
                after,
                before,
                newest_first,
                limit,
            ),
            None => scan(
                &self.by_account,
                &psio::to_key(&(0u8, account)),
                after,
                before,
                newest_first,
                limit,
            ),
        }
    }

    /// The numbers of a token's entries that are listed for its issuer.
    pub fn of_token(
        &self,
        token: u32,
        after: Option<u64>,
        before: Option<u64>,
        newest_first: bool,
        limit: usize,
    ) -> Vec<u64> {
        scan(
            &self.by_token,
            &psio::to_key(&(0u8, token)),
            after,
            before,
            newest_first,
            limit,
        )
    }
}

/// The numbers at the end of the keys of one index that start with
/// `prefix`, between `after` and `before` (both exclusive), at most
/// `limit`, in the order asked. (Whoever wants to know whether there are
/// more asks for one more than it uses.)
fn scan(
    index: &KvHandle,
    prefix: &[u8],
    after: Option<u64>,
    before: Option<u64>,
    newest_first: bool,
    limit: usize,
) -> Vec<u64> {
    let with = |seq: u64| {
        let mut key = prefix.to_vec();
        key.extend_from_slice(&seq.to_be_bytes());
        key
    };
    // [lower, upper): `after` is left out by starting past it; `before`
    // is the upper end itself.
    let mut lower = match after {
        Some(u64::MAX) => return Vec::new(),
        Some(after) => with(after + 1),
        None => prefix.to_vec(),
    };
    let mut upper = match before {
        Some(before) => with(before),
        None => psibase::prefix_end(prefix),
    };
    let mut seqs = Vec::new();
    let mut lower_excluded = 0;
    while seqs.len() < limit {
        // (At most 64 rows a call; keys only.)
        let want = (limit - seqs.len()).min(64) as u32;
        let flags = if newest_first {
            native_raw::SCAN_REVERSE
        } else {
            lower_excluded
        };
        let found = psibase::kv_scan(index, &lower, &upper, flags, want, 0);
        let Some(last) = found.keys.0.last() else {
            break;
        };
        // To go on: forward from after the last key, back from before it.
        if newest_first {
            upper = last.0.clone();
        } else {
            lower = last.0.clone();
            lower_excluded = native_raw::SCAN_LOWER_EXCLUDED;
        }
        seqs.extend(found.keys.0.iter().filter_map(|key| seq_of(&key.0)));
        if !found.more {
            break;
        }
    }
    seqs
}

/// The address as the rules have it (for a reader of stored entries).
pub fn addr(address: &Address) -> Addr {
    address.addr()
}
