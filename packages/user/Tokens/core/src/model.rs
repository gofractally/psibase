//! The ledger in memory, with the neighbouring services reduced to what
//! the rules ask of them. The tests run the real rules against this.

use crate::actions::{execute, Action, Done};
use crate::events::{Audience, Event};
use crate::ledger::{
    held_key, mine_key, take_rows, Addr, Ask, Config, Ledger, LedgerRead, Reply, Row, RowKey, Rows,
    Slice, Token, Totals, Words,
};
use crate::log::{self, Entry, LogStore, Seq, LOG_RETENTION_SECONDS};
use crate::name::TokenName;
use crate::stats::DayTotals;
use crate::{terms, Account, Amount, Handle, Holder, Result, Tid};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The token service's own account in the model.
pub const SERVICE: Account = 1;
/// The account of another service, which has no part in any token, in
/// the model.
pub const OTHER_SERVICE: Account = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub config: Config,
    pub tokens: BTreeMap<Tid, Token>,
    pub totals: BTreeMap<Tid, Totals>,
    /// Each token's icon: the handle of its image.
    pub icons: BTreeMap<Tid, Handle>,
    /// THE DISPLAY DATA: what each token's issuer says it is, each
    /// account's mark, each trustee's names for its kinds of account,
    /// and the two tokens a token stands for.
    pub words: BTreeMap<Tid, Words>,
    pub marks: BTreeMap<Account, Handle>,
    pub kind_names: BTreeMap<(Account, u8), String>,
    pub halves: BTreeMap<Tid, (Tid, Tid)>,
    /// The name each token's issuer gave it, and the same by issuer.
    pub names: BTreeMap<Tid, TokenName>,
    pub named: BTreeMap<(Account, TokenName), Tid>,
    /// Every address that has a row, own balances among them.
    pub rows: BTreeMap<(Tid, Addr), Row>,
    /// What each trustee offers: (trustee, token, kind) to terms.
    pub offers: BTreeMap<(Account, Tid, u8), u8>,
    /// The display index of what a trustee holds for somebody else: on
    /// chain it is outside objective state, written when a row is made
    /// or removed and never read by an action.
    pub by_trustee: BTreeSet<(Tid, Addr)>,
    /// What each token's issuer has recorded for an account in advance.
    pub holders: BTreeMap<(Tid, Account), Holder>,
    /// Display indexes, outside objective state on chain: the tokens each
    /// account issues, and who accepted a token whose issuer sees all.
    pub issued: BTreeSet<(Account, Tid)>,
    pub accepted: BTreeSet<(Tid, Account)>,
    /// THE HISTORY LOG (`crate::log`): the entries by their numbers.
    pub log: BTreeMap<Seq, Entry>,
    /// Its three indexes: an account's entries, an account's entries of
    /// one token, and a token's entries where they are listed for its
    /// issuer.
    pub by_account: BTreeSet<(Account, Seq)>,
    pub by_account_token: BTreeSet<(Account, Tid, Seq)>,
    pub by_token: BTreeSet<(Tid, Seq)>,
    /// A token's totals at the close of each day on which it moved.
    pub days: BTreeMap<(Tid, u16), DayTotals>,
    /// The heads of the pairs' chains: (a, b) with a < b, and the number
    /// of the pair's newest transfer.
    pub heads: BTreeMap<(Account, Account), Seq>,
}

/// A merkle event: (token, from, to, amount, memo, data).
impl State {
    /// The state without the history log, its indexes and the day rows:
    /// what the rules read back. For a test that says an action changed
    /// no row but the log's.
    pub fn without_log(&self) -> State {
        State {
            log: BTreeMap::new(),
            by_account: BTreeSet::new(),
            by_account_token: BTreeSet::new(),
            by_token: BTreeSet::new(),
            days: BTreeMap::new(),
            heads: BTreeMap::new(),
            ..self.clone()
        }
    }
}

pub type Proof = (Tid, Addr, Addr, Amount, String, Vec<u8>);

#[derive(Debug, Clone)]
pub struct MemLedger {
    /// The token service's own account: what `push` runs actions as the
    /// service of. `SERVICE` unless a test plays against a real chain.
    pub service: Account,
    pub state: State,
    pub accounts: BTreeSet<Account>,
    /// THE CONTENT STORE, in the model: the files it has, each with its
    /// stored bytes. By default the few of [`stored_files`]. A test that
    /// plays against a real chain puts the chain's files here.
    pub files: BTreeMap<Handle, u64>,
    /// Events of the block being built, in the order emitted.
    pub events: Vec<(Audience, Event)>,
    /// The merkle events, in the order emitted.
    pub proofs: Vec<Proof>,
    /// What counts as valid `data`. The chain asks psio whether it is
    /// pjson; this crate does not have psio, so by default anything that
    /// does not start with 0xff is taken to be. A test that plays against
    /// a real chain puts the real check here.
    pub valid_data: fn(&[u8]) -> bool,
    /// THE ISSUERS THAT ARE SERVICES, in the model: what each does when
    /// a proxied action of one of its tokens asks it. The handler is
    /// given the ledger itself: it may enter the token service again
    /// ([`MemLedger::reenter`]), as an issuer's service does on chain. An
    /// issuer that is not here is a plain account: the call to it fails.
    pub issuer_services: BTreeMap<Account, Handler>,
    /// Every call made to an issuer: (issuer, token, question).
    pub asked: Vec<(Account, Tid, Ask)>,
    /// The block's time, in seconds.
    pub time: u32,
    /// How many numbers of the sequence were given in this block
    /// (`Ledger::sequence`): the low half of the next number.
    pub count: u32,
    /// How long the log keeps an entry, in seconds. The chain's is
    /// `log::LOG_RETENTION_SECONDS`; a test sets it small.
    pub retention: u32,
    /// How many entries were removed from the log (expired): while none
    /// was, the log is the whole history and `check` replays it.
    pub pruned: u64,
    /// How many calls deep the action being run is, and the node's limit.
    pub depth: u32,
    /// How many writes there have been, and how many there had been
    /// when the action now running was entered: an issuer is asked
    /// before its action has written anything.
    pub writes: u64,
    pub entered_at: u64,
}

/// A well-formed handle for a test: the content id of a file of one
/// chunk whose hash is 32 bytes of `n`. Whether a file is behind it is
/// the model's store's to say ([`MemLedger::files`]).
pub const fn icon_handle(n: u8) -> Handle {
    let mut handle = [n; 36];
    (handle[0], handle[1], handle[2], handle[3]) = (1, 0x55, 0x12, 0x20);
    handle
}

/// The handle of a file of several chunks (the other codec) whose hash is
/// 32 bytes of `n`.
pub const fn several_handle(n: u8) -> Handle {
    let mut handle = icon_handle(n);
    handle[1] = 0x70;
    handle
}

/// WHAT THE MODEL'S CONTENT STORE HOLDS unless a test says otherwise:
/// `icon_handle(0)`, `(1)` and `(2)` (small; the second exactly the most
/// an icon may be), `several_handle(2)` (small) and `several_handle(1)`
/// (one byte more than an icon may be). Every other handle names nothing.
pub fn stored_files() -> [(Handle, u64); 5] {
    [
        (icon_handle(0), 1),
        (icon_handle(1), crate::MAX_ICON_BYTES),
        (icon_handle(2), 1_000),
        (several_handle(2), 20_000),
        (several_handle(1), crate::MAX_ICON_BYTES + 1),
    ]
}

/// The node's call depth, in the model.
pub const MAX_DEPTH: u32 = 6;

/// An issuer's service in the model.
#[derive(Clone)]
pub struct Handler(pub Rc<dyn Fn(&mut MemLedger, Tid, &Ask) -> Result<Reply>>);

impl Handler {
    pub fn new(f: impl Fn(&mut MemLedger, Tid, &Ask) -> Result<Reply> + 'static) -> Handler {
        Handler(Rc::new(f))
    }
}

impl core::fmt::Debug for Handler {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Handler")
    }
}

fn stand_in_for_pjson(data: &[u8]) -> bool {
    data.first() != Some(&0xff)
}

impl Default for MemLedger {
    fn default() -> Self {
        MemLedger {
            service: SERVICE,
            state: State::default(),
            accounts: BTreeSet::new(),
            files: stored_files().into_iter().collect(),
            events: Vec::new(),
            proofs: Vec::new(),
            valid_data: stand_in_for_pjson,
            issuer_services: BTreeMap::new(),
            asked: Vec::new(),
            time: 1_000_000,
            count: 0,
            retention: LOG_RETENTION_SECONDS,
            pruned: 0,
            depth: 0,
            writes: 0,
            entered_at: 0,
        }
    }
}

impl MemLedger {
    /// One action as one transaction: if it fails, nothing it did or
    /// emitted is kept.
    ///
    /// A TRANSACTION THAT IS NOT INCLUDED PUTS THE SEQUENCE BACK: the
    /// numbers a failed action took are given again, as on the chain.
    pub fn push(&mut self, sender: Account, action: &Action) -> Result<Done> {
        let before = self.state.clone();
        let (emitted, proven, count) = (self.events.len(), self.proofs.len(), self.count);
        let service = self.service;
        self.depth = 0;
        self.entered_at = self.writes;
        let result = execute(self, service, sender, action);
        if result.is_err() {
            self.state = before;
            self.events.truncate(emitted);
            self.proofs.truncate(proven);
            self.count = count;
        }
        result
    }

    /// A NEW BLOCK: its time in seconds, and the sequence's count from
    /// `already` (what the chain's own block-start calls took; 0 where
    /// none did).
    pub fn begin_block(&mut self, time: u32, already: u32) {
        self.time = time;
        self.count = already;
    }

    /// The number the next call of `Ledger::sequence` gives.
    pub fn next_seq(&self) -> Seq {
        (self.time as u64) << 32 | self.count as u64
    }

    /// The log's entries of one token, oldest first.
    pub fn log_of(&self, token: Tid) -> Vec<(Seq, Entry)> {
        self.state
            .log
            .iter()
            .filter(|(_, entry)| entry.token() == token)
            .map(|(seq, entry)| (*seq, entry.clone()))
            .collect()
    }

    /// AN ACTION FROM INSIDE THE ONE BEING RUN, as an issuer's service
    /// (or something it called) sends one while it is asked: the same
    /// transaction, nothing rolled back here (a failure fails the whole
    /// transaction unless the caller swallows it, which a chain service
    /// cannot: tests propagate it).
    pub fn reenter(&mut self, sender: Account, action: &Action) -> Result<Done> {
        let service = self.service;
        let outer = self.entered_at;
        self.entered_at = self.writes;
        let result = execute(self, service, sender, action);
        self.entered_at = outer;
        result
    }

    /// A read (`getBalance`, `getEscrow`) as `asker`.
    pub fn read(&mut self, asker: Account, token: Tid, addr: &Addr) -> Result<Amount> {
        self.depth = 0;
        self.entered_at = self.writes;
        self.read_row(asker, token, addr)
            .map(|row| row.map_or(0, |row| row.amount))
    }

    /// The same, with the row's terms and orders: `None` is no row.
    pub fn read_row(&mut self, asker: Account, token: Tid, addr: &Addr) -> Result<Option<Row>> {
        self.depth = 0;
        self.entered_at = self.writes;
        crate::actions::read(self, asker, token, addr, false)
    }

    /// Ends the block: its events, in order.
    pub fn take_events(&mut self) -> Vec<(Audience, Event)> {
        std::mem::take(&mut self.events)
    }

    pub fn own(&self, account: Account, token: Tid) -> Amount {
        self.at(token, &Addr::own(account))
    }

    /// What is at an address: a row's amount, or the token's own numbers
    /// for unissued and retired.
    pub fn at(&self, token: Tid, addr: &Addr) -> Amount {
        crate::ledger::at(self, token, addr).map_or(0, |row| row.amount)
    }

    /// Every row of a token that is not an own balance.
    pub fn escrows(&self, token: Tid) -> Vec<(Addr, Row)> {
        self.rows_of(token)
            .into_iter()
            .filter(|(addr, _)| !addr.is_own())
            .collect()
    }

    /// Every row of a token.
    pub fn rows_of(&self, token: Tid) -> Vec<(Addr, Row)> {
        self.state
            .rows
            .iter()
            .filter(|((t, _), _)| *t == token)
            .map(|((_, addr), row)| (*addr, *row))
            .collect()
    }

    /// THE INVARIANTS of a token, at every moment. Panics with what broke.
    ///
    /// - the sum of every row = issued - retired (nothing is made or lost
    ///   by moving it; unissued and retired are not rows);
    /// - issued <= authorized, so unissued = authorized - issued >= 0;
    ///   retired <= issued;
    /// - no row is stored that the removal rule says is empty;
    /// - an own balance has the own terms, a transfer that waits the
    ///   waiting terms and a tag; no row is unissued or retired;
    /// - the display index holds exactly the rows whose trustee is not
    ///   their beneficiary.
    /// THE LOG REPLAYED: what every address of a token holds, and what was
    /// issued and retired, from the token's log entries alone, oldest
    /// first. A transfer takes from its source and adds at where the
    /// funds are after it (out of unissued raises `issued`, into retired
    /// raises `retired`; an issuer's own account of a movement, flags
    /// 128, changed no row); a sweep empties its address and lowers
    /// `issued`.
    pub fn replay(&self, token: Tid) -> (BTreeMap<Addr, Amount>, Totals) {
        let mut rows: BTreeMap<Addr, Amount> = BTreeMap::new();
        let mut totals = Totals::default();
        for (_, entry) in self.log_of(token) {
            match entry {
                Entry::Transfer {
                    from,
                    to,
                    amount,
                    flags,
                    ..
                } if flags & crate::flag::BY_ISSUER == 0 => {
                    if from.kind == crate::kind::UNISSUED {
                        totals.issued += amount;
                    } else {
                        *rows.entry(from).or_default() -= amount;
                    }
                    if to.kind == crate::kind::RETIRED {
                        totals.retired += amount;
                    } else {
                        *rows.entry(to).or_default() += amount;
                    }
                }
                Entry::Swept { addr, amount, .. } => {
                    *rows.entry(addr).or_default() -= amount;
                    totals.issued -= amount;
                }
                _ => {}
            }
        }
        rows.retain(|_, amount| *amount != 0);
        (rows, totals)
    }

    pub fn check(&self, token: Tid) {
        // THE LOG REPLAYED GIVES EVERY BALANCE, while no entry of it has
        // expired: every movement of funds is in the log, with its
        // amount and its two addresses.
        if self.pruned == 0 {
            let (rows, totals) = self.replay(token);
            let stored: BTreeMap<Addr, Amount> = self
                .rows_of(token)
                .into_iter()
                .filter(|(_, row)| row.amount != 0)
                .map(|(addr, row)| (addr, row.amount))
                .collect();
            assert_eq!(rows, stored, "token {token}: the log replayed and the rows");
            if let Some(stored) = self.state.totals.get(&token) {
                assert_eq!(
                    totals, *stored,
                    "token {token}: the log replayed and the totals"
                );
            }
        }
        // HOLDERS (`crate::stats`): the accounts whose own balance of the
        // token is not zero, kept in the record with each movement. (A
        // cancelled token's rows are swept with no count kept.)
        if let Some(t) = self.state.tokens.get(&token).filter(|t| t.live()) {
            let holding = self
                .rows_of(token)
                .iter()
                .filter(|(addr, row)| addr.is_own() && row.amount > 0)
                .count();
            assert_eq!(
                t.stats.holders as usize, holding,
                "token {token}: the holders counted and the own balances that hold something"
            );
        }
        let Some(t) = self.state.tokens.get(&token) else {
            // A cancelled token whose record was swept: no funds are left.
            assert!(
                !self.state.totals.contains_key(&token),
                "token {token}: totals without a record"
            );
            assert!(
                self.rows_of(token).iter().all(|(_, row)| row.amount == 0),
                "token {token}: funds without a record"
            );
            return;
        };
        let totals = self.state.totals[&token];
        assert!(
            totals.issued <= t.max_issued && totals.retired <= totals.issued,
            "token {token}: {t:?} {totals:?}"
        );
        // What a token proxies it may proxy; and one that may be proxied
        // keeps its issuer's rights.
        assert!(t.proxies & !t.may_proxy == 0, "token {token}: {t:?}");
        assert!(
            t.may_proxy == 0
                || (t.flags & crate::token_flag::DENIED_TO_PROXIED == 0
                    && t.flags & crate::token_flag::ISSUER_SEES_ALL != 0),
            "token {token}: {t:?}"
        );
        let mut total: Amount = 0;
        for (addr, row) in self.rows_of(token) {
            total += row.amount;
            assert!(
                !row.is_empty(&addr),
                "token {token}: {addr:?} is stored empty: {row:?}"
            );
            // NO ROW HAS THE TERMS 0: that is what lets a transfer's
            // `terms` byte say "nothing stated" with 0.
            assert!(row.terms != 0, "token {token}: {addr:?} has no terms");
            assert!(!addr.is_of_token(), "token {token}: {addr:?} is a row");
            assert!(
                row.terms & !terms::OFFERABLE & !terms::REFUSES == 0,
                "{addr:?}: {row:?}"
            );
            if addr.is_own() {
                assert!(
                    row.terms & !terms::ARRIVAL == terms::OWN,
                    "{addr:?}: {row:?}"
                );
                assert!(
                    row.terms & terms::ARRIVAL != terms::ARRIVAL,
                    "{addr:?} accepts and rejects"
                );
            } else {
                assert!(
                    row.terms & terms::REFUSES == 0 && row.terms & terms::DEFAULT != 0,
                    "{addr:?}: {row:?}"
                );
            }
            if addr.is_pending() {
                assert!(
                    row.terms == terms::WAITING && addr.tag != 0,
                    "{addr:?}: a waiting transfer"
                );
            }
            assert_eq!(
                self.state.by_trustee.contains(&(token, addr)),
                addr.trustee != addr.beneficiary,
                "token {token}: the list of what {} holds, at {addr:?}",
                addr.trustee
            );
        }
        for (t, addr) in &self.state.by_trustee {
            assert!(
                self.state.rows.contains_key(&(*t, *addr)),
                "{addr:?} is listed and is no row"
            );
        }
        assert_eq!(
            total,
            totals.issued - totals.retired,
            "token {token}: supply"
        );
        if !t.live() {
            // (Being swept: its rows, its issuer's among them, are going.)
            return;
        }
        // The issuer is the account that created the token, and holds it.
        assert!(
            self.state.issued.contains(&(t.issuer, token)),
            "token {token}: not in its issuer's list"
        );
        assert!(
            self.state.rows.contains_key(&(token, Addr::own(t.issuer))),
            "token {token}: its issuer has no balance"
        );
        // The issuer of a token that sees all is given every holder.
        if t.flags & crate::token_flag::ISSUER_SEES_ALL != 0 {
            for (addr, _) in self
                .rows_of(token)
                .into_iter()
                .filter(|(addr, _)| addr.is_own())
            {
                assert!(
                    self.state.accepted.contains(&(token, addr.trustee)),
                    "token {token}: {addr:?} is not listed"
                );
            }
        }
    }
}

impl Ledger for MemLedger {
    fn config(&self) -> Config {
        self.state.config
    }
    fn set_config(&mut self, config: &Config) {
        self.writes += 1;
        self.state.config = *config;
    }
    fn token(&self, id: Tid) -> Option<Token> {
        self.state.tokens.get(&id).copied()
    }
    fn set_token(&mut self, token: &Token) {
        self.writes += 1;
        self.state.tokens.insert(token.id, *token);
    }
    fn remove_token(&mut self, token: Tid) {
        self.writes += 1;
        self.state.tokens.remove(&token);
    }
    fn totals(&self, token: Tid) -> Totals {
        self.state.totals.get(&token).copied().unwrap_or_default()
    }
    fn set_totals(&mut self, token: Tid, totals: Option<&Totals>) {
        self.writes += 1;
        match totals {
            Some(totals) => self.state.totals.insert(token, *totals),
            None => self.state.totals.remove(&token),
        };
    }
    fn icon(&self, token: Tid) -> Option<Handle> {
        self.state.icons.get(&token).copied()
    }
    fn set_icon(&mut self, token: Tid, handle: Option<Handle>) {
        self.writes += 1;
        match handle {
            Some(handle) => self.state.icons.insert(token, handle),
            None => self.state.icons.remove(&token),
        };
    }
    fn words(&self, token: Tid) -> Option<Words> {
        self.state.words.get(&token).cloned()
    }
    fn set_words(&mut self, token: Tid, words: Option<&Words>) {
        self.writes += 1;
        match words {
            Some(words) => self.state.words.insert(token, words.clone()),
            None => self.state.words.remove(&token),
        };
    }
    fn mark(&self, issuer: Account) -> Option<Handle> {
        self.state.marks.get(&issuer).copied()
    }
    fn set_mark(&mut self, issuer: Account, handle: Option<Handle>) {
        self.writes += 1;
        match handle {
            Some(handle) => self.state.marks.insert(issuer, handle),
            None => self.state.marks.remove(&issuer),
        };
    }
    fn kind_name(&self, trustee: Account, kind: u8) -> Option<String> {
        self.state.kind_names.get(&(trustee, kind)).cloned()
    }
    fn set_kind_name(&mut self, trustee: Account, kind: u8, name: Option<&str>) {
        self.writes += 1;
        match name {
            Some(name) => self.state.kind_names.insert((trustee, kind), name.into()),
            None => self.state.kind_names.remove(&(trustee, kind)),
        };
    }
    fn halves(&self, token: Tid) -> Option<(Tid, Tid)> {
        self.state.halves.get(&token).copied()
    }
    fn set_halves(&mut self, token: Tid, halves: Option<(Tid, Tid)>) {
        self.writes += 1;
        match halves {
            Some(halves) => self.state.halves.insert(token, halves),
            None => self.state.halves.remove(&token),
        };
    }
    fn file_size(&self, handle: &Handle) -> Option<u64> {
        self.files.get(handle).copied()
    }
    fn name(&self, token: Tid) -> Option<TokenName> {
        self.state.names.get(&token).copied()
    }
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid> {
        self.state.named.get(&(issuer, *name)).copied()
    }
    fn set_name(&mut self, token: Tid, issuer: Account, name: &TokenName) {
        self.writes += 1;
        self.state.names.insert(token, *name);
        self.state.named.insert((issuer, *name), token);
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        assert!(!addr.is_of_token(), "{addr:?} is not a row");
        self.state.rows.get(&(token, *addr)).copied()
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>, existed: bool) {
        assert_eq!(
            existed,
            self.state.rows.contains_key(&(token, *addr)),
            "{addr:?}: `existed`"
        );
        self.writes += 1;
        match row {
            Some(row) => self.state.rows.insert((token, *addr), *row),
            None => self.state.rows.remove(&(token, *addr)),
        };
        // As the chain keeps its display index: from `existed` and the
        // write alone.
        if addr.trustee != addr.beneficiary {
            match (existed, row.is_some()) {
                (false, true) => {
                    self.state.by_trustee.insert((token, *addr));
                }
                (true, false) => {
                    self.state.by_trustee.remove(&(token, *addr));
                }
                _ => {}
            }
        }
    }
    fn offer(&self, trustee: Account, token: Tid, kind: u8) -> Option<u8> {
        self.state.offers.get(&(trustee, token, kind)).copied()
    }
    fn set_offer(&mut self, trustee: Account, token: Tid, kind: u8, terms: Option<u8>) {
        self.writes += 1;
        match terms {
            Some(terms) => self.state.offers.insert((trustee, token, kind), terms),
            None => self.state.offers.remove(&(trustee, token, kind)),
        };
    }
    fn account_exists(&self, account: Account) -> bool {
        self.accounts.contains(&account)
    }
    fn holder(&self, token: Tid, account: Account) -> Option<Holder> {
        self.state.holders.get(&(token, account)).copied()
    }
    fn set_holder(&mut self, token: Tid, account: Account, holder: Option<Holder>) {
        self.writes += 1;
        match holder {
            Some(holder) => self.state.holders.insert((token, account), holder),
            None => self.state.holders.remove(&(token, account)),
        };
    }
    fn list_issued(&mut self, issuer: Account, token: Tid) {
        self.state.issued.insert((issuer, token));
    }
    fn list_holder(&mut self, token: Tid, account: Account) {
        self.state.accepted.insert((token, account));
    }
    fn unlist_issued(&mut self, issuer: Account, token: Tid) {
        self.state.issued.remove(&(issuer, token));
    }
    fn unlist_holder(&mut self, token: Tid, account: Account) {
        self.state.accepted.remove(&(token, account));
    }
    fn sequence(&mut self) -> Seq {
        // AS THE CHAIN MAKES IT: the block's seconds, then the count of
        // numbers given in the block so far.
        let seq = self.next_seq();
        self.count += 1;
        seq
    }
    fn log(&mut self, seq: Seq, entry: &Entry, for_issuer: bool) {
        let retention = self.retention;
        log::record(self, seq, entry, for_issuer, retention);
    }
    fn pair_head(&self, a: Account, b: Account) -> Option<Seq> {
        LogStore::head(self, a, b)
    }
    fn set_pair_head(&mut self, a: Account, b: Account, head: Option<Seq>) {
        LogStore::set_head(self, a, b, head)
    }
    fn clean_log(&mut self, now: u32, n: u32) -> u32 {
        let retention = self.retention;
        log::prune(self, now, n, retention)
    }
    fn close_day(&mut self, token: Tid, day: u16, totals: &DayTotals, now: u32) {
        self.state.days.insert((token, day), *totals);
        // (Up to two of the token's days that are older than the window.)
        let kept_from = crate::stats::day_of(now.saturating_sub(self.retention));
        let old: Vec<(Tid, u16)> = self
            .state
            .days
            .range((token, 0)..(token, kept_from))
            .map(|(key, _)| *key)
            .take(crate::stats::PRUNE_DAYS_PER_CLOSE as usize)
            .collect();
        for key in old {
            self.state.days.remove(&key);
        }
    }
    fn remove_days(&mut self, token: Tid) {
        self.state.days.retain(|(t, _), _| *t != token);
    }
    fn ask(&mut self, issuer: Account, token: Tid, question: &Ask) -> Result<Reply> {
        // THE INVARIANT: the action that asks has written nothing.
        assert_eq!(
            self.writes, self.entered_at,
            "an issuer was asked after its action had written: {question:?}"
        );
        self.asked.push((issuer, token, question.clone()));
        let Some(handler) = self.issuer_services.get(&issuer).cloned() else {
            // A plain account: there is no service to call.
            return Err(if matches!(question, Ask::Accept { .. }) {
                crate::Error::NotApproved
            } else {
                crate::Error::Refused
            });
        };
        // (The node's call depth: a handler that calls the action it is
        // asked about is asked again, and so on to here.)
        if self.depth >= MAX_DEPTH {
            return Err(crate::Error::Refused);
        }
        self.depth += 1;
        let (outer, writes) = (self.entered_at, self.writes);
        let reply = (handler.0)(self, token, question);
        self.depth -= 1;
        self.entered_at = outer;
        // The asking action goes on (or starts again) from what is there
        // now: for it, nothing of its own has been written yet.
        if reply.is_ok() {
            self.entered_at = self.writes;
        } else {
            let _ = writes;
        }
        reply
    }
    fn data_ok(&self, data: &[u8]) -> bool {
        (self.valid_data)(data)
    }
    fn emit(&mut self, audience: Audience, event: Event) {
        self.events.push((audience, event));
    }
    fn prove(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
    ) {
        self.proofs
            .push((token, *from, *to, amount, memo.into(), data.into()));
    }
}

impl LogStore for MemLedger {
    fn put(&mut self, seq: Seq, entry: &Entry, for_issuer: bool) {
        let token = entry.token();
        self.state.log.insert(seq, entry.clone());
        for account in log::accounts(entry) {
            self.state.by_account.insert((account, seq));
            self.state.by_account_token.insert((account, token, seq));
        }
        if for_issuer {
            self.state.by_token.insert((token, seq));
        }
    }
    fn oldest(&self, below: Seq, limit: u32) -> Vec<(Seq, Entry)> {
        self.state
            .log
            .range(..below)
            .take(limit as usize)
            .map(|(seq, entry)| (*seq, entry.clone()))
            .collect()
    }
    fn remove(&mut self, seq: Seq, entry: &Entry) {
        let token = entry.token();
        self.pruned += 1;
        self.state.log.remove(&seq);
        for account in log::accounts(entry) {
            self.state.by_account.remove(&(account, seq));
            self.state.by_account_token.remove(&(account, token, seq));
        }
        self.state.by_token.remove(&(token, seq));
    }
    fn head(&self, a: Account, b: Account) -> Option<Seq> {
        self.state.heads.get(&(a, b)).copied()
    }
    fn set_head(&mut self, a: Account, b: Account, head: Option<Seq>) {
        match head {
            Some(seq) => self.state.heads.insert((a, b), seq),
            None => self.state.heads.remove(&(a, b)),
        };
    }
}

impl LedgerRead for MemLedger {
    fn mine(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row> {
        // The model keeps every row in one map, by token and address:
        // sorted here into the order the chain's table has.
        let mut rows: Vec<(RowKey, Row)> = self
            .state
            .rows
            .iter()
            .filter(|(key, _)| key.1.beneficiary == account)
            .map(|(key, row)| (mine_key(key.0, &key.1), *row))
            .filter(|(key, _)| core::ops::RangeBounds::contains(&(slice.from, slice.to), key))
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        take_rows(rows.into_iter(), slice.limit, slice.from_end)
    }
    fn held_by(&self, account: Account, slice: &Slice<RowKey>) -> Rows<RowKey, Row> {
        let mut rows: Vec<(RowKey, Row)> = self
            .state
            .by_trustee
            .iter()
            .filter(|key| key.1.trustee == account)
            .map(|key| (held_key(key.0, &key.1), self.state.rows[key]))
            .filter(|(key, _)| core::ops::RangeBounds::contains(&(slice.from, slice.to), key))
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        take_rows(rows.into_iter(), slice.limit, slice.from_end)
    }
    fn issued_by(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, ()> {
        let stretch = self
            .state
            .issued
            .range((account, 0)..=(account, Tid::MAX))
            .map(|key| (key.1, ()))
            .filter(|(token, _)| core::ops::RangeBounds::contains(&(slice.from, slice.to), token));
        take_rows(stretch, slice.limit, slice.from_end)
    }
    fn holders_of(&self, token: Tid, slice: &Slice<Account>) -> Rows<Account, ()> {
        let stretch = self
            .state
            .accepted
            .range((token, 0)..=(token, Account::MAX))
            .map(|key| (key.1, ()))
            .filter(|(account, _)| {
                core::ops::RangeBounds::contains(&(slice.from, slice.to), account)
            });
        take_rows(stretch, slice.limit, slice.from_end)
    }
}

/// Random sequences of actions, for tests that hold the rules to an
/// invariant or compare two ledgers.
pub mod fuzz {
    use super::{Handler, MemLedger};
    use crate::actions::{Action, SweepItem};
    use crate::ledger::{Addr, Ask, Reply};
    use crate::{
        flag, kind, orders, proxy, terms, token_flag, Account, Amount, Error, Holder, State, Tid,
    };

    /// AN ISSUER'S SERVICE FOR RANDOM SEQUENCES: what it answers depends
    /// only on the question, so that a sequence is the same every time.
    /// A transfer: by its amount, continue / handled / refused, and now
    /// and then it first takes one unit to its treasury by `BaseTransfer`
    /// (a fee) from inside the call. An acceptance: every other account.
    /// A set-up: lets setting through, swallows clearing. A read:
    /// answers for escrows itself, lets a balance be read.
    pub fn handler() -> Handler {
        Handler::new(|l, token, ask| match ask {
            Ask::Transfer { from, amount, .. } => {
                if amount % 5 == 0 && !from.is_of_token() {
                    let issuer = l.state.tokens[&token].issuer;
                    l.reenter(
                        issuer,
                        &Action::BaseTransfer {
                            token,
                            from: *from,
                            to: Addr::own(issuer),
                            amount: 1,
                            memo: "fee".into(),
                            data: Vec::new(),
                            flags: 0,
                            terms: 0,
                        },
                    )?;
                }
                match amount % 3 {
                    0 => Ok(Reply::Continue),
                    1 => Ok(Reply::Handled(0)),
                    _ => Err(Error::Refused),
                }
            }
            Ask::Accept { account } if account % 2 == 0 => Ok(Reply::Continue),
            Ask::Accept { .. } => Err(Error::NotApproved),
            Ask::SetOrder { on: true, .. } | Ask::SetOffer { terms: Some(_), .. } => {
                Ok(Reply::Continue)
            }
            Ask::SetOrder { .. } | Ask::SetOffer { .. } => Ok(Reply::Handled(0)),
            Ask::Read { addr, .. } if addr.is_own() => Ok(Reply::Continue),
            Ask::Read { .. } => Ok(Reply::Handled(42)),
        })
    }

    /// The accounts a sequence is played by.
    pub struct Cast {
        pub users: [Account; 4],
        pub service: Account,
        /// Another service, with no part in any token.
        pub other: Account,
        /// Plays an exchange: offers two-way escrows of type `TRADING`.
        pub exchange: Account,
        /// Plays the resource service: offers fuel.
        pub vserver: Account,
        /// An account that does not exist.
        pub nobody: Account,
        /// Some `data` that is valid.
        pub data: &'static [u8],
        /// The handles an icon is set from: files the store has, or some
        /// of them (one too large for an icon, say).
        pub icons: [crate::Handle; 3],
    }

    /// The kind the model's exchange offers, and its terms: both
    /// parties withdraw, kept at zero.
    pub const TRADING: u8 = kind::FIRST_FREE;
    pub const EXCHANGE_TERMS: u8 = terms::DEFAULT | terms::KEEP_ZERO | terms::LINKS;
    /// The kind the model's resource service offers, and its terms: only
    /// the trustee withdraws, anyone deposits, kept at zero. (A caller's
    /// kind like any other: the rules know nothing of fuel.)
    pub const FUEL: u8 = kind::FIRST_FREE + 2;
    pub const FUEL_TERMS: u8 = terms::TRUSTEE_WITHDRAWS | terms::ANYONE_DEPOSITS | terms::KEEP_ZERO;
    /// A type nobody offers.
    pub const SAVINGS: u8 = kind::FIRST_FREE + 1;

    pub struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        pub fn pick<T: Clone>(&mut self, items: &[T]) -> T {
            items[self.below(items.len() as u64) as usize].clone()
        }
    }

    /// An icon's handle: one of the cast's few; now and then the same
    /// hash under the other codec (another file, which the store may not
    /// have), or 36 bytes that are no content id.
    fn icon(r: &mut Rng, c: &Cast) -> crate::Handle {
        let mut handle = r.pick(&c.icons);
        match r.below(8) {
            0 => handle[0] = 0,
            1 => handle[1] = 0x71,
            2 | 3 => handle[1] = 0x70,
            _ => {}
        }
        handle
    }

    fn memo(r: &mut Rng) -> String {
        match r.below(8) {
            0 => "x".repeat(81),
            1 => String::new(),
            2 => "für dich ☕".to_string(),
            n => format!("m{n}"),
        }
    }

    fn data(r: &mut Rng, c: &Cast) -> Vec<u8> {
        match r.below(12) {
            0 => vec![0xff, 1, 2],
            1 => vec![7; 257],
            2 | 3 => c.data.to_vec(),
            _ => Vec::new(),
        }
    }

    fn amount(r: &mut Rng) -> Amount {
        match r.below(10) {
            0 => 0,
            1 => 1_000_000_000,
            n => n * 3,
        }
    }

    fn account(r: &mut Rng, c: &Cast) -> Account {
        match r.below(12) {
            0 => c.nobody,
            1 => c.exchange,
            2 => c.vserver,
            _ => r.pick(&c.users),
        }
    }

    /// A transfer's flags: mostly none, sometimes ones that are refused.
    fn flags(r: &mut Rng) -> u8 {
        match r.below(12) {
            0 => flag::WAIT,
            1 => flag::PROVE,
            2 => r.below(8) as u8,
            _ => 0,
        }
    }

    /// Any address: mostly ones that mean something.
    fn address(r: &mut Rng, c: &Cast) -> Addr {
        let a = account(r, c);
        match r.below(10) {
            0..=3 => Addr::own(a),
            4 => Addr::escrow(c.exchange, a, TRADING),
            5 => Addr::escrow(c.vserver, a, FUEL),
            6 => Addr::escrow(a, account(r, c), SAVINGS),
            7 => Addr::tagged(
                a,
                account(r, c),
                r.pick(&[TRADING, SAVINGS, kind::WAITING]),
                7,
            ),
            8 => {
                let other = account(r, c);
                r.pick(&[
                    Addr::escrow(a, other, kind::NONE),
                    Addr::unissued(a),
                    Addr::retired(a),
                ])
            }
            _ => Addr {
                trustee: a,
                beneficiary: account(r, c),
                kind: r.below(20) as u8,
                tag: r.below(3) as u64,
            },
        }
    }

    /// An action that may well be refused.
    pub fn random_action(r: &mut Rng, c: &Cast, tokens: &[Tid]) -> (Account, Action) {
        let sender = if r.below(10) == 0 {
            r.pick(&[c.service, c.exchange, c.vserver, c.other])
        } else {
            r.pick(&c.users)
        };
        let token = if r.below(20) == 0 { 99 } else { r.pick(tokens) };
        let action = match r.below(32) {
            0 => {
                // Mostly plain; some that may be proxied (which must let
                // the issuer see all and keep its rights); some refused.
                let (flags, may_proxy) = match r.below(8) {
                    0 => (token_flag::ISSUER_SEES_ALL, 0),
                    1 => (r.below(64) as u8, 0),
                    2 | 3 => (token_flag::ISSUER_SEES_ALL, r.below(16) as u8),
                    4 => (r.below(32) as u8, r.below(20) as u8),
                    _ => (0, 0),
                };
                Action::Create {
                    precision: r.below(20) as u8,
                    max_issued: 1_000_000,
                    flags,
                    may_proxy,
                }
            }
            // THE DISPLAY DATA: each of its five actions, with texts and
            // handles at and past their bounds, by whoever the sender
            // happens to be (mostly not the issuer, who alone may say
            // what a token is).
            24 => match r.below(8) {
                0 | 1 => Action::Describe {
                    token,
                    display_name: r
                        .pick(&["", "Gold", "Psi bond", "a display name of 33 bytes: xxxxx"])
                        .into(),
                    description: r
                        .pick(&[
                            "",
                            "A bond that pays one psi at the full moon it is named for",
                            "sixty-one characters is one more than a description may be...",
                            "two\nlines",
                        ])
                        .into(),
                    rim: r.pick(&["", "2026-12-21", "seventeen bytes!!"]).into(),
                },
                2 | 3 => Action::SetMark { handle: icon(r, c) },
                4 => Action::RemoveMark,
                5 | 6 => Action::NameKind {
                    kind: r.pick(&[TRADING, SAVINGS, FUEL, kind::FIRST_FREE - 1, 255]),
                    name: r
                        .pick(&[
                            "Trading balance",
                            "Savings",
                            "",
                            "a name of twenty-five by.",
                        ])
                        .into(),
                },
                _ => {
                    let (a, b) = match r.below(4) {
                        0 => (0, 0),
                        1 => (token, r.pick(tokens)),
                        _ => (r.pick(tokens), r.pick(tokens)),
                    };
                    Action::SetHalves { token, a, b }
                }
            },
            25 => Action::SetProxies {
                token,
                proxies: r.below(17) as u8,
            },
            26 if r.below(4) == 0 => Action::GiveUpProxy {
                token,
                bits: r.below(17) as u8,
            },
            26 => Action::SetProxies {
                token,
                proxies: r.pick(&[proxy::TRANSFER, proxy::ALL, proxy::ACCEPT | proxy::READ, 0]),
            },
            27 => Action::BaseTransfer {
                token,
                from: address(r, c),
                to: address(r, c),
                amount: amount(r),
                memo: memo(r),
                data: data(r, c),
                flags: flags(r),
                terms: 0,
            },
            28 if r.below(2) == 0 => Action::BaseSetOrder {
                token,
                addr: address(r, c),
                on: r.below(2) == 0,
                terms: None,
            },
            28 => Action::BaseSetOffer {
                token,
                kind: r.pick(&[TRADING, SAVINGS, kind::WAITING]),
                terms: Some(EXCHANGE_TERMS),
            },
            29 => Action::IssuerEvent {
                token,
                from: address(r, c),
                to: address(r, c),
                amount: amount(r),
                memo: memo(r),
                data: data(r, c),
            },
            // Rarely: a cancelled token moves no more. 0 days: anyone
            // sweeps at once; 5: only the issuer, for longer than any
            // sequence runs; 31: refused.
            30 if r.below(6) == 0 => Action::Cancel {
                token,
                days: r.pick(&[0, 0, 5, 31]),
            },
            30 | 31 => {
                let mut items: Vec<SweepItem> = (0..r.below(4))
                    .map(|_| SweepItem::Row(address(r, c)))
                    .collect();
                match r.below(4) {
                    0 => items.push(SweepItem::Record),
                    1 => items.push(SweepItem::Offer {
                        trustee: account(r, c),
                        kind: r.pick(&[TRADING, SAVINGS, FUEL]),
                    }),
                    2 => items.push(SweepItem::Holder(account(r, c))),
                    _ => {}
                }
                Action::Sweep { token, items }
            }
            1 | 2 => Action::Mint {
                token,
                amount: amount(r),
                memo: memo(r),
            },
            3 => Action::Burn {
                token,
                amount: amount(r),
                memo: memo(r),
            },
            4 => Action::Freeze {
                token,
                addr: address(r, c),
                frozen: r.below(3) != 0,
            },
            5 => Action::SetOrder {
                token,
                addr: address(r, c),
                on: r.below(2) == 0,
                terms: (r.below(4) == 0).then(|| r.below(128) as u8),
            },
            6 if r.below(2) == 0 => Action::Accept { token },
            6 => Action::SetState {
                token,
                state: r.pick(&[State::Ask, State::Accept, State::Reject]),
            },
            7 => Action::SetOffer {
                token,
                kind: r.pick(&[TRADING, SAVINGS, FUEL, kind::WAITING, kind::NONE]),
                terms: match r.below(4) {
                    0 => None,
                    1 => Some(r.below(128) as u8),
                    2 => Some(EXCHANGE_TERMS),
                    _ => Some(FUEL_TERMS),
                },
            },
            8 => Action::SetTokenConf {
                token,
                // (A setting, several, the one fixed at creation, a bit
                // that is none, and no bit.)
                setting: r.pick(&[1, 2, 4, 1, 2, 4, 3, 6, 7, 16, 17, 8, 0]),
            },
            12 => Action::SetHolder {
                token,
                account: account(r, c),
                holder: r.pick(&[None, Some(Holder::Approved), Some(Holder::Rejected)]),
            },
            13 => Action::Accept { token },
            9 => Action::SetIcon {
                token,
                handle: icon(r, c),
            },
            11 if r.below(5) == 0 => Action::SetName {
                token,
                name: crate::name::TokenName::parse(r.pick(&[
                    "psi",
                    "gold",
                    "a1",
                    "open-psi",
                    "open-gold",
                    "open-a1",
                ]))
                .unwrap(),
            },
            10 | 11 => Action::RemoveIcon { token },
            _ => Action::Transfer {
                token,
                from: if r.below(3) == 0 {
                    address(r, c)
                } else {
                    Addr::own(sender)
                },
                to: address(r, c),
                amount: amount(r),
                memo: memo(r),
                data: data(r, c),
                flags: flags(r),
                // Mostly nothing stated.
                terms: if r.below(8) == 0 {
                    r.pick(&[EXCHANGE_TERMS, FUEL_TERMS, terms::DEFAULT, 0x7f])
                } else {
                    0
                },
            },
        };
        (sender, action)
    }

    /// An action chosen from what the ledger holds, so that it is likely
    /// to be accepted: a transfer out of something that has funds, by
    /// someone who may move them.
    pub fn likely_action(r: &mut Rng, c: &Cast, l: &MemLedger) -> Option<(Account, Action)> {
        // Only tokens there is some of: a sequence creates many that are
        // never minted.
        let tokens: Vec<Tid> = l
            .state
            .tokens
            .values()
            // (And a cancelled token for as long as it has a record: it
            // is to be swept, down to that.)
            .filter(|t| {
                !t.live()
                    || l.state
                        .totals
                        .get(&t.id)
                        .is_some_and(|totals| totals.issued > totals.retired)
            })
            .map(|t| t.id)
            .collect();
        if tokens.is_empty() {
            return None;
        }
        let token = r.pick(&tokens);
        let record = l.state.tokens[&token];
        let issuer = record.issuer;
        // A CANCELLED TOKEN is only swept: some of the rows it has, by
        // its issuer or by anybody (who may, once the deadline passed),
        // and now and then its record (refused while funds are left).
        if !record.live() {
            let rows = l.rows_of(token);
            let mut items: Vec<SweepItem> = (0..1 + r.below(3))
                .filter(|_| !rows.is_empty())
                .map(|_| SweepItem::Row(r.pick(&rows).0))
                .collect();
            items.dedup();
            if r.below(3) == 0 {
                items.push(SweepItem::Record);
            }
            let sender = if r.below(2) == 0 {
                issuer
            } else {
                r.pick(&c.users)
            };
            return Some((sender, Action::Sweep { token, items }));
        }
        let escrows: Vec<_> = l
            .rows_of(token)
            .into_iter()
            .filter(|(addr, row)| !addr.is_own() && row.amount > 0)
            .collect();
        let transfer = |from: Addr, to: Addr, amount: Amount, flags: u8| Action::Transfer {
            token,
            from,
            to,
            amount,
            memo: "likely".into(),
            data: Vec::new(),
            flags,
            terms: 0,
        };
        let choice = match r.below(14) {
            // The issuer of a token that may be proxied: what it proxies
            // now; and, where transfers are, a base transfer of its own
            // (it takes from any row) or its own account of a movement.
            12 | 13 if record.may_proxy == 0 => 5,
            // (Its own set-up in the built-in ledger, where set-up is
            // proxied.)
            12 if record.proxies & proxy::SET_UP != 0 && r.below(2) == 0 => {
                let action = if r.below(2) == 0 {
                    let on = l
                        .state
                        .rows
                        .get(&(token, Addr::own(issuer)))
                        .is_some_and(|row| row.orders & orders::PROVES == 0);
                    Action::BaseSetOrder {
                        token,
                        addr: Addr::own(issuer),
                        on,
                        terms: None,
                    }
                } else {
                    let offered = l.state.offers.contains_key(&(issuer, token, SAVINGS));
                    Action::BaseSetOffer {
                        token,
                        kind: SAVINGS,
                        terms: (!offered).then_some(terms::DEFAULT),
                    }
                };
                return Some((issuer, action));
            }
            12 => {
                let proxies = r.below(16) as u8 & record.may_proxy;
                return Some((issuer, Action::SetProxies { token, proxies }));
            }
            13 if record.proxies & proxy::TRANSFER == 0 => 6,
            13 => {
                let rows: Vec<_> = l
                    .rows_of(token)
                    .into_iter()
                    .filter(|(_, row)| row.amount > 0)
                    .collect();
                let (from, row) = r.pick(&rows);
                let to = Addr::own(issuer);
                let amount = 1 + r.below(row.amount);
                let (memo, data) = ("base".to_string(), Vec::new());
                return Some((
                    issuer,
                    if r.below(4) == 0 || from == to {
                        Action::IssuerEvent {
                            token,
                            from,
                            to: Addr::own(r.pick(&c.users)),
                            amount,
                            memo,
                            data,
                        }
                    } else {
                        Action::BaseTransfer {
                            token,
                            from,
                            to,
                            amount,
                            memo,
                            data,
                            flags: 0,
                            terms: 0,
                        }
                    },
                ));
            }
            // With nothing in any escrow yet, start by sending something.
            0..=3 | 9 | 10 if escrows.is_empty() => 4,
            n => n,
        };
        match choice {
            // Out of an escrow: accepted, sent back, withdrawn, released.
            0..=3 => {
                let (from, row) = r.pick(&escrows);
                // Mostly by someone who may.
                let sender = if row.terms & terms::BENEFICIARY_WITHDRAWS == 0 || r.below(3) == 0 {
                    from.trustee
                } else {
                    from.beneficiary
                };
                let whole = row.terms & terms::ALL_OR_NOTHING != 0 || r.below(2) == 0;
                let to = match r.below(4) {
                    0 => Addr::own(from.trustee),
                    1 => Addr::own(r.pick(&c.users)),
                    _ => Addr::own(sender),
                };
                let flags = r.pick(&[0, 0, 0, flag::PROVE]);
                Some((
                    sender,
                    transfer(
                        from,
                        to,
                        if whole {
                            row.amount
                        } else {
                            1 + r.below(row.amount)
                        },
                        flags,
                    ),
                ))
            }
            // Out of a balance.
            4..=8 => {
                let holders: Vec<_> = l
                    .rows_of(token)
                    .into_iter()
                    .filter(|(addr, row)| addr.is_own() && row.amount > 0)
                    .map(|(addr, row)| (addr.trustee, row.amount))
                    .collect();
                if holders.is_empty() {
                    return None;
                }
                let (sender, have) = r.pick(&holders);
                let others: Vec<Account> =
                    c.users.iter().copied().filter(|u| *u != sender).collect();
                let to = match r.below(9) {
                    0 => Addr::escrow(c.exchange, sender, TRADING),
                    1 => Addr::escrow(c.vserver, r.pick(&c.users), FUEL),
                    2 => Addr::escrow(sender, r.pick(&others), SAVINGS),
                    3 => Addr::retired(issuer),
                    _ => Addr::own(r.pick(&others)),
                };
                let flags = r.pick(&[
                    0,
                    0,
                    0,
                    0,
                    flag::WAIT,
                    flag::PROVE,
                    flag::WAIT | flag::PROVE,
                ]);
                let flags = if to.is_own() {
                    flags
                } else {
                    flags & !flag::WAIT
                };
                let mut action = transfer(Addr::own(sender), to, 1 + r.below(have.min(50)), flags);
                if let (Action::Transfer { data, .. }, 0) = (&mut action, r.below(4)) {
                    *data = c.data.to_vec();
                }
                // Now and then stating the terms expected: the right
                // ones for the model's two offers, or wrong ones.
                if let (Action::Transfer { terms, to, .. }, 0) = (&mut action, r.below(5)) {
                    *terms = match to.kind {
                        TRADING => r.pick(&[EXCHANGE_TERMS, EXCHANGE_TERMS, FUEL_TERMS]),
                        FUEL => r.pick(&[FUEL_TERMS, FUEL_TERMS, EXCHANGE_TERMS]),
                        _ => terms::DEFAULT,
                    };
                }
                Some((sender, action))
            }
            // The issuer, by its right: takes from wherever there is
            // something (what recall was), to retired or to somebody.
            9 => {
                let (from, row) = r.pick(&escrows);
                let to = if r.below(2) == 0 {
                    Addr::retired(issuer)
                } else {
                    Addr::own(from.trustee)
                };
                Some((issuer, transfer(from, to, 1 + r.below(row.amount), 0)))
            }
            // The issuer freezes or unfreezes a row there is.
            10 => {
                let rows = l.rows_of(token);
                let (addr, row) = r.pick(&rows);
                // Mostly unfreezes, so that the sequence keeps moving.
                let frozen = row.orders & orders::FROZEN == 0 && r.below(4) == 0;
                Some((
                    issuer,
                    Action::Freeze {
                        token,
                        addr,
                        frozen,
                    },
                ))
            }
            // A party sets a standing order on a row it is a party of, or
            // withdraws one it has.
            _ => {
                let rows = l.rows_of(token);
                if rows.is_empty() {
                    return None;
                }
                let (addr, row) = r.pick(&rows);
                let sender = if r.below(2) == 0 {
                    addr.trustee
                } else {
                    addr.beneficiary
                };
                let has = row.orders & orders::PROVES != 0;
                Some((
                    sender,
                    Action::SetOrder {
                        token,
                        addr,
                        on: !has || r.below(3) == 0,
                        terms: None,
                    },
                ))
            }
        }
    }
}
