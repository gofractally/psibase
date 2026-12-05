//! Each row is read at most once in an action (gofractally/psibase#2402),
//! and nothing else about an action changed for it.
//!
//! The rules run here against a ledger that counts every read by key and
//! keeps every write in order. Two things are held:
//!
//! - no key is read twice in one action, for each way funds move and over
//!   long random sequences of actions;
//! - the rules as they were before (`reference`) and the rules as they are
//!   do the same thing with every action of those sequences: the same
//!   writes in the same order, the same events, the same refusal, and the
//!   same ledger afterwards.

use crate::actions::{self, Action};
use crate::events::{Audience, Event};
use crate::ledger::{Addr, Config, IconType, Ledger, Record, Row, Token};
use crate::model::fuzz::{likely_action, random_action, Cast, Rng, SAVINGS, TRADING};
use crate::model::{MemLedger, SERVICE, SYMBOLS};
use crate::owned::Entry;
use crate::{kind, reference, setting, Account, Amount, Error, Hash, Nid, Result, State, Tid};
use std::cell::RefCell;
use std::collections::BTreeMap;

const ALICE: Account = 10;
const BOB: Account = 11;
const CAROL: Account = 12;
const DAVE: Account = 13;
const USERS: [Account; 4] = [ALICE, BOB, CAROL, DAVE];
const EXCHANGE: Account = 20;
const VSERVER: Account = 21;
const NOBODY: Account = 99;

const CAST: Cast = Cast {
    users: USERS,
    service: SERVICE,
    symbols: SYMBOLS,
    exchange: EXCHANGE,
    vserver: VSERVER,
    nobody: NOBODY,
    data: &[1, 2, 3],
};

/// What a read is of: a row of one of the service's tables by its key, or
/// a question to another service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Config,
    Token(Tid),
    Icon(Tid),
    Record(Account, Tid),
    Row(Tid, Addr),
    Owned(Account, Tid),
    TokenOfNft(Nid),
    // Other services.
    AccountExists(Account),
    NftOwner(Nid),
    FileSize(Hash),
}

impl Key {
    /// A row of the service's own tables.
    fn is_row(&self) -> bool {
        !matches!(self, Key::AccountExists(_) | Key::NftOwner(_) | Key::FileSize(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Write {
    Config(Config),
    Token(Token),
    Icon(Tid, Option<Hash>),
    Record(Account, Tid, Option<Record>),
    Row(Tid, Addr, Option<Row>),
    Owned(Account, Tid, Option<Vec<Entry>>),
}

/// A ledger that counts what is read from it and keeps what is written to
/// it, in order.
struct Counting<'a> {
    l: &'a mut MemLedger,
    reads: RefCell<BTreeMap<Key, usize>>,
    writes: Vec<Write>,
}

impl Counting<'_> {
    fn read(&self, key: Key) {
        *self.reads.borrow_mut().entry(key).or_default() += 1;
    }
}

impl Ledger for Counting<'_> {
    fn symbol_service(&self) -> Account {
        self.l.symbol_service()
    }
    fn config(&self) -> Config {
        self.read(Key::Config);
        self.l.config()
    }
    fn set_config(&mut self, config: &Config) {
        self.writes.push(Write::Config(*config));
        self.l.set_config(config)
    }
    fn token(&self, id: Tid) -> Option<Token> {
        self.read(Key::Token(id));
        self.l.token(id)
    }
    fn set_token(&mut self, token: &Token) {
        self.writes.push(Write::Token(*token));
        self.l.set_token(token)
    }
    fn icon(&self, token: Tid) -> Option<Hash> {
        self.read(Key::Icon(token));
        self.l.icon(token)
    }
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>) {
        self.writes.push(Write::Icon(token, hash));
        self.l.set_icon(token, hash)
    }
    fn record(&self, account: Account, token: Tid) -> Option<Record> {
        self.read(Key::Record(account, token));
        self.l.record(account, token)
    }
    fn set_record(&mut self, account: Account, token: Tid, record: Option<&Record>) {
        self.writes.push(Write::Record(account, token, record.cloned()));
        self.l.set_record(account, token, record)
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        self.read(Key::Row(token, *addr));
        self.l.row(token, addr)
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>) {
        self.writes.push(Write::Row(token, *addr, row.cloned()));
        self.l.set_row(token, addr, row)
    }
    fn owned_at(&self, account: Account, token: Tid) -> Option<(Tid, Vec<Entry>)> {
        self.read(Key::Owned(account, token));
        self.l.owned_at(account, token)
    }
    fn set_owned(&mut self, account: Account, start: Tid, entries: Option<Vec<Entry>>) {
        self.writes.push(Write::Owned(account, start, entries.clone()));
        self.l.set_owned(account, start, entries)
    }
    fn token_of_nft(&self, nft: Nid) -> Option<Tid> {
        self.read(Key::TokenOfNft(nft));
        self.l.token_of_nft(nft)
    }
    fn nft_service(&self) -> Account {
        self.l.nft_service()
    }
    fn account_exists(&self, account: Account) -> bool {
        self.read(Key::AccountExists(account));
        self.l.account_exists(account)
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        self.read(Key::NftOwner(nft));
        self.l.nft_owner(nft)
    }
    fn nft_mint(&mut self) -> Nid {
        self.l.nft_mint()
    }
    fn nft_credit(&mut self, nft: Nid, to: Account, token: Tid) {
        self.l.nft_credit(nft, to, token)
    }
    fn file_size(&self, hash: &Hash) -> Option<u32> {
        self.read(Key::FileSize(*hash));
        self.l.file_size(hash)
    }
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash) {
        self.l.link_icon(token, kind, hash)
    }
    fn unlink_icon(&mut self, token: Tid) {
        self.l.unlink_icon(token)
    }
    fn data_ok(&self, data: &[u8]) -> bool {
        self.l.data_ok(data)
    }
    fn pending_tag(&mut self, about: &[u8]) -> u128 {
        self.l.pending_tag(about)
    }
    fn emit(&mut self, audience: Audience, event: Event) {
        self.l.emit(audience, event)
    }
}

/// The rules: as they were, or as they are.
type Rules = fn(&mut Counting, Account, Account, &Action) -> Result<Option<Tid>>;

fn before(l: &mut Counting, service: Account, sender: Account, action: &Action) -> Result<Option<Tid>> {
    reference::execute(l, service, sender, action)
}

fn after(l: &mut Counting, service: Account, sender: Account, action: &Action) -> Result<Option<Tid>> {
    actions::execute(l, service, sender, action)
}

/// What an action did, as anything outside it can tell: a refused one
/// wrote and emitted nothing.
#[derive(Debug, PartialEq, Eq)]
struct Did {
    result: Result<Option<Tid>>,
    writes: Vec<Write>,
    events: Vec<(Audience, Event)>,
}

/// How often each key was read.
type Reads = BTreeMap<Key, usize>;

/// The reads of the service's own rows: how many, and the most of one key.
fn rows_read(reads: &Reads) -> (usize, usize) {
    let own = reads.iter().filter(|(key, _)| key.is_row()).map(|(_, n)| *n);
    (own.clone().sum(), own.max().unwrap_or(0))
}

/// One action as one transaction (`MemLedger::push`), under `rules`.
fn push(l: &mut MemLedger, rules: Rules, sender: Account, action: &Action) -> (Did, Reads) {
    let kept = l.state.clone();
    let emitted = l.events.len();
    let service = l.service;
    l.transaction += 1;
    let mut counting = Counting { l, reads: RefCell::new(BTreeMap::new()), writes: Vec::new() };
    let result = rules(&mut counting, service, sender, action);
    let (reads, mut writes) = (counting.reads.into_inner(), counting.writes);
    if result.is_err() {
        l.state = kept;
        l.events.truncate(emitted);
        writes.clear();
    }
    (Did { result, writes, events: l.events[emitted..].to_vec() }, reads)
}

/// Runs one action under both rules on two ledgers that are the same, and
/// holds them to the same outcome and the new rules to one read a key.
/// Gives the outcome and the two sets of reads, before and after.
fn both(old: &mut MemLedger, new: &mut MemLedger, sender: Account, action: &Action) -> (Did, Reads, Reads) {
    let (did_before, reads_before) = push(old, before, sender, action);
    let (did_after, reads_after) = push(new, after, sender, action);
    assert_eq!(did_before, did_after, "{sender} {action:?}");
    assert_eq!(old.state, new.state, "after {sender} {action:?}");
    for (key, n) in &reads_after {
        assert!(*n <= 1, "{key:?} was read {n} times by {sender} {action:?}");
    }
    (did_after, reads_before, reads_after)
}

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend(USERS);
    l.accounts.extend([SERVICE, SYMBOLS, EXCHANGE, VSERVER]);
    l.files.insert([1; 32], 1000);
    l.files.insert([2; 32], 32 * 1024);
    l.files.insert([3; 32], 32 * 1024 + 1);
    l
}

/// A token of `owner`'s with `amount` minted to the owner, and the offers
/// of an exchange (escrows kept in the beneficiary's record) and of the
/// resource service (fuel: rows).
fn token(l: &mut MemLedger, owner: Account, amount: Amount) -> Tid {
    let id = l.push(owner, &Action::Create { precision: 4, max_issued: 1_000_000 }).unwrap().unwrap();
    l.push(owner, &Action::Mint { token: id, amount, memo: "m".into() }).unwrap();
    l.push(EXCHANGE, &Action::SetOffer { token: id, kind: TRADING, settings: Some(setting::EXCHANGE) }).unwrap();
    l.push(VSERVER, &Action::SetOffer { token: id, kind: kind::FUEL, settings: Some(setting::FUEL) }).unwrap();
    id
}

fn transfer(token: Tid, from: Addr, to: Addr, amount: Amount) -> Action {
    Action::Transfer { token, from, to, amount, memo: "memo".into(), data: vec![1, 2], require_ack: false }
}

fn own(account: Account) -> Addr {
    Addr::own(account)
}

/// The one transfer that waits.
fn waiting(l: &MemLedger) -> Addr {
    let mut pending = l.state.rows.keys().filter(|(_, addr)| addr.is_pending());
    let (_, addr) = pending.next().expect("a transfer waits");
    assert!(pending.next().is_none());
    *addr
}

/// What an escrow is after the action that is measured.
#[derive(Debug, PartialEq, Eq)]
enum Left {
    /// Not an escrow, or not looked at.
    Any,
    /// A row of its own with this amount.
    Row(Amount),
    /// In its beneficiary's record with this amount.
    Kept(Amount),
    /// Nowhere.
    Gone,
}

fn left(l: &MemLedger, token: Tid, addr: &Addr) -> Left {
    let kept = l.record(addr.beneficiary, token).and_then(|r| r.inline(addr.trustee, addr.kind).copied());
    match (l.row(token, addr), kept) {
        (Some(row), None) => Left::Row(row.amount),
        (None, Some(e)) if addr.tag == 0 => Left::Kept(e.amount),
        (None, _) => Left::Gone,
        both => panic!("{addr:?} is stored twice: {both:?}"),
    }
}

/// One way funds move: the actions that set it up, the action measured (as
/// its sender, from the ledger so set up), what its source and its
/// destination are afterwards, and the reads of the service's own rows it
/// makes, before and after: each as how many, and the most of one key.
struct Shape {
    name: &'static str,
    setup: Vec<(Account, Action)>,
    measured: fn(&MemLedger, Tid) -> (Account, Action),
    source: Left,
    destination: Left,
    reads: [(usize, usize); 2],
}

const T: Tid = 1;
const FUEL_OF_ALICE: Addr = Addr::escrow(VSERVER, ALICE, kind::FUEL);
const FUEL_OF_BOB: Addr = Addr::escrow(VSERVER, BOB, kind::FUEL);
const TRADING_OF_ALICE: Addr = Addr::escrow(EXCHANGE, ALICE, TRADING);
/// No offer: opened by its trustee with the default settings (it goes
/// when it is empty and leaves only whole). In bob's record.
const SAVED_FOR_BOB: Addr = Addr::escrow(ALICE, BOB, SAVINGS);
/// The same with a tag: a row.
const POCKET_FOR_BOB: Addr = Addr::tagged(ALICE, BOB, SAVINGS, 7);

fn shapes() -> Vec<Shape> {
    let accepts = |who| (who, Action::SetState { token: T, state: State::Accept });
    let sends = |who, from, to, amount| (who, transfer(T, from, to, amount));
    vec![
        Shape {
            name: "own -> own, lands",
            setup: vec![accepts(BOB)],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), own(BOB), 10)),
            source: Left::Any,
            destination: Left::Any,
            reads: [(3, 1), (3, 1)],
        },
        Shape {
            name: "own -> own, waits (a new row)",
            setup: vec![],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), own(BOB), 10)),
            source: Left::Any,
            destination: Left::Row(10),
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "waiting -> own, accepted (the row removed)",
            setup: vec![sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |l, t| (BOB, transfer(t, waiting(l), own(BOB), 10)),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(4, 1), (4, 1)],
        },
        Shape {
            name: "waiting -> own, taken back by its sender",
            setup: vec![sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |l, t| (ALICE, transfer(t, waiting(l), own(ALICE), 10)),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(4, 1), (4, 1)],
        },
        Shape {
            name: "own -> escrow, new, a row (fuel)",
            setup: vec![],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), FUEL_OF_ALICE, 100)),
            source: Left::Any,
            destination: Left::Row(100),
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "own -> escrow, existing, a row (fuel)",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), FUEL_OF_ALICE, 5)),
            source: Left::Any,
            destination: Left::Row(105),
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "escrow in a row -> its trustee, part (settlement)",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (VSERVER, transfer(t, FUEL_OF_ALICE, own(VSERVER), 30)),
            source: Left::Row(70),
            destination: Left::Any,
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "escrow in a row -> its trustee, all, kept at zero",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (VSERVER, transfer(t, FUEL_OF_ALICE, own(VSERVER), 100)),
            source: Left::Row(0),
            destination: Left::Any,
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "escrow in a row -> own, all, the row removed",
            setup: vec![sends(ALICE, own(ALICE), POCKET_FOR_BOB, 40)],
            measured: |_, t| (BOB, transfer(t, POCKET_FOR_BOB, own(BOB), 40)),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(4, 1), (4, 1)],
        },
        Shape {
            name: "escrow in a row -> escrow in a row, new",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (VSERVER, transfer(t, FUEL_OF_ALICE, FUEL_OF_BOB, 30)),
            source: Left::Row(70),
            destination: Left::Row(30),
            reads: [(8, 2), (6, 1)],
        },
        Shape {
            name: "own -> escrow, new, in the record (exchange)",
            setup: vec![],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), TRADING_OF_ALICE, 50)),
            source: Left::Any,
            destination: Left::Kept(50),
            reads: [(4, 1), (4, 1)],
        },
        Shape {
            name: "own -> escrow, existing, in the record",
            setup: vec![sends(ALICE, own(ALICE), TRADING_OF_ALICE, 50)],
            measured: |_, t| (ALICE, transfer(t, own(ALICE), TRADING_OF_ALICE, 5)),
            source: Left::Any,
            destination: Left::Kept(55),
            reads: [(3, 1), (3, 1)],
        },
        Shape {
            name: "escrow in the record -> own, part",
            setup: vec![sends(ALICE, own(ALICE), TRADING_OF_ALICE, 50)],
            measured: |_, t| (ALICE, transfer(t, TRADING_OF_ALICE, own(ALICE), 20)),
            source: Left::Kept(30),
            destination: Left::Any,
            reads: [(3, 1), (3, 1)],
        },
        Shape {
            name: "escrow in the record -> own, all, kept at zero",
            setup: vec![sends(ALICE, own(ALICE), TRADING_OF_ALICE, 50)],
            measured: |_, t| (ALICE, transfer(t, TRADING_OF_ALICE, own(ALICE), 50)),
            source: Left::Kept(0),
            destination: Left::Any,
            reads: [(3, 1), (3, 1)],
        },
        Shape {
            name: "escrow in the record -> own, all, removed",
            setup: vec![sends(ALICE, own(ALICE), SAVED_FOR_BOB, 40)],
            measured: |_, t| (BOB, transfer(t, SAVED_FOR_BOB, own(BOB), 40)),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(3, 1), (3, 1)],
        },
        Shape {
            name: "recall from an escrow in a row, part",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (ALICE, Action::Recall { token: t, from: FUEL_OF_ALICE, amount: 30, memo: String::new() }),
            source: Left::Row(70),
            destination: Left::Any,
            reads: [(6, 2), (4, 1)],
        },
        Shape {
            name: "escrow in a row -> own, waits (a new row)",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (VSERVER, transfer(t, FUEL_OF_ALICE, own(BOB), 30)),
            source: Left::Row(70),
            destination: Left::Row(30),
            reads: [(8, 2), (6, 1)],
        },
        Shape {
            name: "waiting -> escrow in a row, new",
            setup: vec![sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |l, t| (BOB, transfer(t, waiting(l), FUEL_OF_BOB, 10)),
            source: Left::Gone,
            destination: Left::Row(10),
            reads: [(7, 2), (6, 1)],
        },
        Shape {
            name: "recall from a waiting transfer, part",
            setup: vec![sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |l, t| (ALICE, Action::Recall { token: t, from: waiting(l), amount: 4, memo: String::new() }),
            source: Left::Row(6),
            destination: Left::Any,
            reads: [(6, 2), (4, 1)],
        },
        Shape {
            name: "recall from a waiting transfer, all",
            setup: vec![sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |l, t| (ALICE, Action::Recall { token: t, from: waiting(l), amount: 10, memo: String::new() }),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "recall from an escrow in a row, all, the row removed",
            setup: vec![sends(ALICE, own(ALICE), POCKET_FOR_BOB, 40)],
            measured: |_, t| (ALICE, Action::Recall { token: t, from: POCKET_FOR_BOB, amount: 40, memo: String::new() }),
            source: Left::Gone,
            destination: Left::Any,
            reads: [(5, 2), (4, 1)],
        },
        Shape {
            name: "recall from an escrow in a row, all, kept at zero",
            setup: vec![sends(ALICE, own(ALICE), FUEL_OF_ALICE, 100)],
            measured: |_, t| (ALICE, Action::Recall { token: t, from: FUEL_OF_ALICE, amount: 100, memo: String::new() }),
            source: Left::Row(0),
            destination: Left::Any,
            reads: [(6, 2), (4, 1)],
        },
        Shape {
            name: "recall from a balance",
            setup: vec![accepts(BOB), sends(ALICE, own(ALICE), own(BOB), 10)],
            measured: |_, t| (ALICE, Action::Recall { token: t, from: own(BOB), amount: 4, memo: String::new() }),
            source: Left::Any,
            destination: Left::Any,
            reads: [(3, 2), (2, 1)],
        },
        Shape {
            name: "burn",
            setup: vec![],
            measured: |_, t| (ALICE, Action::Burn { token: t, amount: 4, memo: String::new() }),
            source: Left::Any,
            destination: Left::Any,
            reads: [(3, 2), (2, 1)],
        },
        Shape {
            name: "mint",
            setup: vec![],
            measured: |_, t| (ALICE, Action::Mint { token: t, amount: 4, memo: String::new() }),
            source: Left::Any,
            destination: Left::Any,
            reads: [(2, 1), (2, 1)],
        },
    ]
}

/// For each way funds move: the rules as they were and as they are write
/// the same rows in the same order and emit the same event, no key is read
/// twice, and the number of rows read is what is written down here.
#[test]
fn each_way_funds_move_reads_no_row_twice_and_does_what_it_did() {
    println!("rows of the service read in one action, before -> after (and the most of one key)");
    for shape in shapes() {
        let mut old = ledger();
        assert_eq!(token(&mut old, ALICE, 1000), T);
        for (sender, action) in &shape.setup {
            old.push(*sender, action).unwrap_or_else(|e| panic!("{}: setting up: {e:?}", shape.name));
        }
        let mut new = old.clone();
        let (sender, action) = (shape.measured)(&old, T);
        let (did, reads_before, reads_after) = both(&mut old, &mut new, sender, &action);
        assert_eq!(did.result, Ok(None), "{}", shape.name);
        assert_eq!(did.events.len(), if matches!(action, Action::Transfer { .. }) { 1 } else { 2 }, "{}", shape.name);
        let (from, to) = match (&action, &did.events[0].1) {
            (Action::Transfer { from, .. }, Event::Transferred { to, .. }) => (*from, *to),
            (Action::Recall { from, .. }, _) => (*from, *from),
            _ => (own(sender), own(sender)),
        };
        for (addr, expected) in [(from, &shape.source), (to, &shape.destination)] {
            if *expected != Left::Any {
                assert_eq!(left(&new, T, &addr), *expected, "{}: {addr:?}", shape.name);
            }
        }
        let measured = [rows_read(&reads_before), rows_read(&reads_after)];
        println!(
            "  {:<52} {} -> {}   ({} -> {})",
            shape.name, measured[0].0, measured[1].0, measured[0].1, measured[1].1
        );
        assert_eq!(measured, shape.reads, "{}: {reads_before:?} -> {reads_after:?}", shape.name);
        new.check(T);
    }
}

/// An escrow that is in a row only because its beneficiary's record was
/// full: opened, added to and taken from, each with one read of the row.
#[test]
fn an_escrow_in_a_row_because_its_record_was_full_is_read_once_too() {
    let mut old = ledger();
    assert_eq!(token(&mut old, ALICE, 1000), T);
    old.push(BOB, &Action::SetState { token: T, state: State::Accept }).unwrap();
    old.push(ALICE, &transfer(T, own(ALICE), own(BOB), 50)).unwrap();
    for k in 0..crate::MAX_INLINE as u8 {
        let kind = kind::FIRST_FREE + 2 + k;
        let hers = Addr::escrow(ALICE, BOB, kind);
        old.push(ALICE, &Action::SetOffer { token: T, kind, settings: Some(setting::KEEP_ZERO) }).unwrap();
        old.push(ALICE, &transfer(T, own(ALICE), hers, 1)).unwrap();
        old.push(ALICE, &transfer(T, hers, own(ALICE), 1)).unwrap();
    }
    let mut new = old.clone();
    let trading = Addr::escrow(EXCHANGE, BOB, TRADING);
    let mut measured = Vec::new();
    for (action, amount) in [
        (transfer(T, own(BOB), trading, 5), 5),
        (transfer(T, own(BOB), trading, 3), 8),
        (transfer(T, trading, own(BOB), 2), 6),
        (transfer(T, trading, own(BOB), 6), 0),
    ] {
        let (did, reads_before, reads_after) = both(&mut old, &mut new, BOB, &action);
        assert_eq!(did.result, Ok(None));
        let row = new.row(T, &trading).expect("the escrow has a row");
        assert_eq!((row.amount, row.memo.as_str(), row.data.len()), (amount, "", 0));
        measured.push((rows_read(&reads_before).0, rows_read(&reads_after).0));
    }
    assert_eq!(measured, [(5, 4), (5, 4), (5, 4), (5, 4)]);
    new.check(T);
}

/// A transfer that is refused where the funds arrive, after they were
/// taken from where they left: the destination's row cannot hold more.
/// (No ledger the rules made has such a row: the amounts of a token add
/// up to what was issued. This one is given it.) The rules as they were
/// had written the source's row by then and the rules as they are have
/// written nothing; a refused action keeps nothing either way, and the
/// refusal is the same.
#[test]
fn a_transfer_refused_on_arriving_after_it_left_is_refused_the_same() {
    let mut old = ledger();
    assert_eq!(token(&mut old, ALICE, 1000), T);
    old.push(ALICE, &transfer(T, own(ALICE), FUEL_OF_ALICE, 100)).unwrap();
    old.push(ALICE, &transfer(T, own(ALICE), FUEL_OF_BOB, 100)).unwrap();
    old.state.rows.get_mut(&(T, FUEL_OF_BOB)).unwrap().amount = Amount::MAX;
    let mut new = old.clone();
    let kept = new.state.clone();
    let action = transfer(T, FUEL_OF_ALICE, FUEL_OF_BOB, 30);
    // Under the old rules the source's row was written before the refusal.
    let mut counting = Counting { l: &mut old.clone(), reads: RefCell::new(BTreeMap::new()), writes: Vec::new() };
    assert_eq!(before(&mut counting, SERVICE, VSERVER, &action), Err(Error::Overflow));
    let taken = Row { amount: 70, ..kept.rows[&(T, FUEL_OF_ALICE)].clone() };
    assert_eq!(counting.writes, [Write::Row(T, FUEL_OF_ALICE, Some(taken))]);
    let mut counting = Counting { l: &mut new.clone(), reads: RefCell::new(BTreeMap::new()), writes: Vec::new() };
    assert_eq!(after(&mut counting, SERVICE, VSERVER, &action), Err(Error::Overflow));
    assert_eq!(counting.writes, []);

    let (did, reads_before, reads_after) = both(&mut old, &mut new, VSERVER, &action);
    assert_eq!(did, Did { result: Err(Error::Overflow), writes: Vec::new(), events: Vec::new() });
    assert_eq!(new.state, kept);
    assert_eq!((rows_read(&reads_before), rows_read(&reads_after)), ((8, 2), (6, 1)));
}

/// A transfer out of a transfer that waits, to the account it waits for,
/// that waits again under the very tag it had: the row it leaves and the
/// row it arrives at are one row. On chain a tag is a hash of what the
/// transfer is about, its source with it, so this takes a tag that is a
/// hash of itself; here the tag is given. It is the one case in which the
/// rules as they were read a row they had just written, and where they
/// wrote one row twice (removed, then made again) it is now written once.
/// This service's ledger and its event are the same. What the chain does
/// with each write is not: the old two writes were a row freed and a row
/// made, each told to the resource service, and the one write is told as
/// one row changing size. It cannot happen on chain (`Work::finish`).
#[test]
fn a_row_that_is_left_and_arrived_at_in_one_action_ends_the_same() {
    let mut old = ledger();
    assert_eq!(token(&mut old, ALICE, 1000), T);
    old.push(ALICE, &transfer(T, own(ALICE), own(BOB), 10)).unwrap();
    let it = waiting(&old);
    assert_eq!(old.row(T, &it).unwrap().memo, "memo");
    let mut new = old.clone();
    let again = Action::Transfer {
        token: T,
        from: it,
        to: own(BOB),
        amount: 10,
        memo: "again".into(),
        data: Vec::new(),
        require_ack: true,
    };
    old.tags = vec![it.tag];
    new.tags = vec![it.tag];
    let (did_before, _) = push(&mut old, before, ALICE, &again);
    let (did_after, reads_after) = push(&mut new, after, ALICE, &again);
    assert_eq!(did_before.result, Ok(None));
    assert_eq!((&did_before.result, &did_before.events), (&did_after.result, &did_after.events));
    assert_eq!(old.state, new.state);
    let row = Some(crate::ledger::Row { amount: 10, settings: 0, memo: "again".into(), data: Vec::new() });
    assert_eq!(new.row(T, &it), row);
    assert_eq!(did_before.writes.iter().filter(|w| matches!(w, Write::Row(..))).count(), 2);
    assert_eq!(did_after.writes.iter().filter(|w| matches!(w, Write::Row(..))).collect::<Vec<_>>(), [&Write::Row(T, it, row)]);
    assert!(reads_after.values().all(|n| *n == 1), "{reads_after:?}");
    new.check(T);
}

/// What the sequences must have done for the comparison to mean anything.
#[derive(Default)]
struct Seen {
    actions: usize,
    accepted: usize,
    /// Refusals, by error.
    refused: BTreeMap<String, usize>,
    /// Accepted actions, by what they did to an escrow's row.
    rows: BTreeMap<&'static str, usize>,
    /// Actions in which the rules as they were read some key twice.
    repeated: usize,
    /// Rows of the service read, before and after.
    reads: [usize; 2],
}

/// A transfer out of an escrow that holds something, by anyone and of any
/// amount: mostly one that the escrow's rules refuse (not its trustee, a
/// beneficiary who may not withdraw, a part of what leaves only whole,
/// more than is there), which the model's own choices rarely make.
fn contrary_action(r: &mut Rng, l: &MemLedger, tokens: &[Tid]) -> Option<(Account, Action)> {
    let token = r.pick(tokens);
    let escrows = l.escrows(token);
    if escrows.is_empty() {
        return None;
    }
    let (from, have, _) = r.pick(&escrows);
    let (somebody, anybody) = (r.pick(&USERS), r.pick(&USERS));
    let sender = r.pick(&[from.trustee, from.beneficiary, from.beneficiary, somebody]);
    let amount = r.pick(&[have, have, have / 2, have + 1, 1]);
    let to = r.pick(&[own(sender), own(from.trustee), own(from.beneficiary), own(anybody)]);
    Some((sender, transfer(token, from, to, amount)))
}

fn sequence(seed: u64, actions: usize, seen: &mut Seen) {
    let mut r = Rng(seed);
    let mut old = ledger();
    let mut tokens = vec![token(&mut old, ALICE, 500), token(&mut old, BOB, 500), token(&mut old, ALICE, 500)];
    let mut new = old.clone();
    for _ in 0..actions {
        let chosen = match r.below(6) {
            0 => contrary_action(&mut r, &new, &tokens),
            1 | 2 => None,
            _ => likely_action(&mut r, &CAST, &new),
        };
        let (sender, action) = chosen.unwrap_or_else(|| random_action(&mut r, &CAST, &tokens));
        let rows_before = new.state.rows.clone();
        let (did, reads_before, reads_after) = both(&mut old, &mut new, sender, &action);
        seen.actions += 1;
        seen.reads[0] += rows_read(&reads_before).0;
        seen.reads[1] += rows_read(&reads_after).0;
        seen.repeated += usize::from(reads_before.values().any(|n| *n > 1));
        match did.result {
            Ok(done) => {
                seen.accepted += 1;
                if let Some(id) = done {
                    if tokens.len() < 6 {
                        tokens.push(id);
                    }
                }
                for write in &did.writes {
                    if let Write::Row(token, addr, row) = write {
                        let what = match (rows_before.get(&(*token, *addr)), row) {
                            (None, Some(_)) => "opened",
                            (Some(_), None) => "removed",
                            (Some(_), Some(now)) if now.amount == 0 => "kept at zero",
                            (Some(was), Some(now)) if now.amount < was.amount => "taken from",
                            (Some(_), Some(_)) => "added to",
                            (None, None) => panic!("{addr:?} was removed and was not there"),
                        };
                        *seen.rows.entry(what).or_default() += 1;
                    }
                }
            }
            Err(error) => *seen.refused.entry(format!("{error:?}")).or_default() += 1,
        }
    }
    for id in tokens {
        new.check(id);
    }
}

/// The same random sequences of actions, the refused ones with them,
/// through the rules as they were and the rules as they are: every write
/// in order, every event, every refusal and the whole ledger after each
/// action are the same, and the rules as they are read no key twice.
#[test]
fn the_rules_do_what_they_did_over_random_sequences() {
    let mut seen = Seen::default();
    for seed in 1..=24u64 {
        sequence(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), 400, &mut seen);
    }
    println!(
        "{} actions, {} accepted; rows read {} -> {}; {} actions read a key twice before; rows {:?}; refused {:?}",
        seen.actions, seen.accepted, seen.reads[0], seen.reads[1], seen.repeated, seen.rows, seen.refused
    );
    assert_eq!(seen.actions, 9_600);
    assert!(seen.accepted >= 3_000, "only {} actions were accepted", seen.accepted);
    assert!(seen.repeated >= 1_000, "the old rules repeated a read in only {} actions", seen.repeated);
    assert!(seen.reads[1] < seen.reads[0]);
    for what in ["opened", "removed", "kept at zero", "taken from", "added to"] {
        let n = seen.rows.get(what).copied().unwrap_or(0);
        assert!(n >= 50, "a row was {what} only {n} times: {:?}", seen.rows);
    }
    for error in [
        Error::TokenNotFound,
        Error::Insufficient,
        Error::Unauthorized,
        Error::MayNotWithdraw,
        Error::WholeOnly,
        Error::NoSuchAccount,
        Error::Rejected,
        Error::NotOpen,
        Error::NoDeposits,
        Error::ZeroAmount,
        Error::SameAddress,
        Error::ReservedType,
    ] {
        let n = seen.refused.get(&format!("{error:?}")).copied().unwrap_or(0);
        assert!(n >= 5, "{error:?} refused only {n} actions: {:?}", seen.refused);
    }
}
