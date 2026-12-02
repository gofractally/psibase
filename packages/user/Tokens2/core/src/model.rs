//! The ledger in memory, with the neighbouring services reduced to what
//! the rules ask of them. The tests run the real rules against this.

use crate::actions::{execute, Action};
use crate::events::{Audience, Event};
use crate::ledger::{
    claimable, held_key, take_rows, Addr, Config, HeldKey, IconType, Ledger, LedgerRead, Record, Row, Rows, Slice,
    Token, WaitKey,
};
use crate::owned::{self, Entry};
use crate::{Account, Amount, Hash, Nid, Result, Tid};
use core::ops::RangeBounds;
use std::collections::{BTreeMap, BTreeSet};

/// The token service's own account in the model.
pub const SERVICE: Account = 1;
/// The account of the service that names tokens, in the model.
pub const SYMBOLS: Account = 2;
/// The account of the service that holds the NFTs, in the model.
pub const NFT_SERVICE: Account = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub config: Config,
    pub tokens: BTreeMap<Tid, Token>,
    pub icons: BTreeMap<Tid, Hash>,
    pub records: BTreeMap<(Account, Tid), Record>,
    /// Escrows with rows of their own.
    pub rows: BTreeMap<(Tid, Addr), Row>,
    pub nfts: BTreeMap<Nid, Account>,
    pub links: BTreeMap<Tid, (IconType, Hash)>,
    /// The records of each account's list of tokens: by account and the
    /// lowest token number the record may hold.
    pub owned: BTreeMap<(Account, Tid), Vec<Entry>>,
}

#[derive(Debug, Clone)]
pub struct MemLedger {
    /// The token service's own account: what `push` runs actions as the
    /// service of. `SERVICE` unless a test plays against a real chain.
    pub service: Account,
    /// The account of the service that says which symbol a token has.
    pub symbols: Account,
    pub state: State,
    pub accounts: BTreeSet<Account>,
    pub files: BTreeMap<Hash, u32>,
    /// Events of the block being built, in the order emitted.
    pub events: Vec<(Audience, Event)>,
    /// The id of the transaction being run: each `push` is one.
    pub transaction: u64,
    /// Where a waiting transfer's tag comes from. A test that plays
    /// against a real chain puts the chain's own tags here, in order.
    pub tags: Vec<u128>,
    /// What counts as valid `data`. The chain asks psio whether it is
    /// pjson; this crate does not have psio, so by default anything that
    /// does not start with 0xff is taken to be. A test that plays against
    /// a real chain puts the real check here.
    pub valid_data: fn(&[u8]) -> bool,
}

fn stand_in_for_pjson(data: &[u8]) -> bool {
    data.first() != Some(&0xff)
}

impl Default for MemLedger {
    fn default() -> Self {
        MemLedger {
            service: SERVICE,
            symbols: SYMBOLS,
            state: State::default(),
            accounts: BTreeSet::new(),
            files: BTreeMap::new(),
            events: Vec::new(),
            transaction: 0,
            tags: Vec::new(),
            valid_data: stand_in_for_pjson,
        }
    }
}

/// What a waiting transfer's tag is in the model: a hash of the
/// transaction and of what the transfer is about. Not the chain's.
pub fn model_tag(transaction: u64, about: &[u8]) -> u128 {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d ^ u128::from(transaction);
    for b in about {
        h ^= u128::from(*b);
        h = h.wrapping_mul(0x0000000001000000000000000000013b);
    }
    h | 1
}

impl MemLedger {
    /// One action as one transaction: if it fails, nothing it did or
    /// emitted is kept.
    pub fn push(&mut self, sender: Account, action: &Action) -> Result<Option<Tid>> {
        let before = self.state.clone();
        let emitted = self.events.len();
        let service = self.service;
        self.transaction += 1;
        let result = execute(self, service, sender, action);
        if result.is_err() {
            self.state = before;
            self.events.truncate(emitted);
        }
        result
    }

    /// Ends the block: its events, in order.
    pub fn take_events(&mut self) -> Vec<(Audience, Event)> {
        std::mem::take(&mut self.events)
    }

    pub fn own(&self, account: Account, token: Tid) -> Amount {
        self.state.records.get(&(account, token)).map_or(0, |r| r.own)
    }

    /// What is at an address: a balance, or an escrow wherever it lives.
    pub fn at(&self, token: Tid, addr: &Addr) -> Amount {
        if addr.is_own() {
            return self.own(addr.trustee, token);
        }
        self.escrows(token).into_iter().find(|(a, _, _)| a == addr).map_or(0, |(_, amount, _)| amount)
    }

    /// Every escrow of a token, from the records and from the rows:
    /// (address, amount, settings).
    pub fn escrows(&self, token: Tid) -> Vec<(Addr, Amount, u8)> {
        let mut all = Vec::new();
        for ((account, t), record) in &self.state.records {
            if *t == token {
                for e in &record.claimable {
                    all.push((Addr::escrow(e.trustee, *account, e.kind), e.amount, e.settings));
                }
            }
        }
        for ((t, addr), row) in &self.state.rows {
            if *t == token {
                all.push((*addr, row.amount, row.settings));
            }
        }
        all
    }

    /// What must hold of a token at every moment. Panics with what broke.
    pub fn check(&self, token: Tid) {
        let t = &self.state.tokens[&token];
        assert!(t.issued <= t.max_issued && t.burned <= t.issued, "token {token}: {t:?}");
        let escrows = self.escrows(token);
        let mut for_others: BTreeMap<Account, Amount> = BTreeMap::new();
        let mut for_me: BTreeMap<Account, Amount> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut total: Amount = 0;
        for (addr, amount, settings) in &escrows {
            assert!(seen.insert(*addr), "token {token}: {addr:?} is stored twice");
            assert!(!addr.is_own(), "token {token}: a balance is stored as an escrow");
            total += amount;
            *for_others.entry(addr.trustee).or_default() += amount;
            if claimable(*settings) {
                *for_me.entry(addr.beneficiary).or_default() += amount;
            }
            // An empty escrow is stored only if it is kept at zero.
            assert!(*amount > 0 || settings & crate::setting::KEEP_ZERO != 0, "{addr:?} is empty");
            // One with a tag, or one its beneficiary may not withdraw
            // from, has a row. Any other is in its beneficiary's record,
            // or, opened when that was full, in a row that keeps no memo
            // or data, as the record would have kept none. (It is in one
            // place only: `seen` above.)
            let row = self.state.rows.get(&(token, *addr));
            if crate::ledger::is_inline(addr, *settings) {
                if let Some(row) = row {
                    assert!(row.memo.is_empty() && row.data.is_empty(), "{addr:?} spilled with a memo");
                }
            } else {
                assert!(row.is_some(), "{addr:?} is in the wrong place");
            }
            if addr.is_pending() {
                assert!(*settings == 0 && addr.tag != 0, "{addr:?}: a waiting transfer");
            }
        }
        for ((account, tok), record) in &self.state.records {
            if *tok != token {
                continue;
            }
            assert!(!record.is_empty(), "an empty record of {account} is stored");
            total += record.own;
            assert_eq!(
                record.held_for_others,
                for_others.remove(account).unwrap_or(0),
                "token {token}: what {account} holds for others"
            );
            assert_eq!(
                record.held_for_me,
                for_me.remove(account).unwrap_or(0),
                "token {token}: what is held for {account}"
            );
        }
        // Whoever has an escrow, as either side, has a record.
        assert!(for_others.values().all(|a| *a == 0), "token {token}: trustees without records {for_others:?}");
        assert!(for_me.values().all(|a| *a == 0), "token {token}: beneficiaries without records {for_me:?}");
        // Nothing is made or lost by moving it.
        assert_eq!(total, t.issued - t.burned, "token {token}: supply");
    }
}

impl Ledger for MemLedger {
    fn symbol_service(&self) -> Account {
        self.symbols
    }
    fn config(&self) -> Config {
        self.state.config
    }
    fn set_config(&mut self, config: &Config) {
        self.state.config = *config;
    }
    fn token(&self, id: Tid) -> Option<Token> {
        self.state.tokens.get(&id).copied()
    }
    fn set_token(&mut self, token: &Token) {
        self.state.tokens.insert(token.id, *token);
    }
    fn icon(&self, token: Tid) -> Option<Hash> {
        self.state.icons.get(&token).copied()
    }
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>) {
        match hash {
            Some(hash) => self.state.icons.insert(token, hash),
            None => self.state.icons.remove(&token),
        };
    }
    fn record(&self, account: Account, token: Tid) -> Option<Record> {
        self.state.records.get(&(account, token)).cloned()
    }
    fn set_record(&mut self, account: Account, token: Tid, record: Option<&Record>) {
        match record {
            Some(record) => self.state.records.insert((account, token), record.clone()),
            None => self.state.records.remove(&(account, token)),
        };
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        self.state.rows.get(&(token, *addr)).cloned()
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>) {
        match row {
            Some(row) => self.state.rows.insert((token, *addr), row.clone()),
            None => self.state.rows.remove(&(token, *addr)),
        };
    }
    fn account_exists(&self, account: Account) -> bool {
        self.accounts.contains(&account)
    }
    fn owned_at(&self, account: Account, token: Tid) -> Option<(Tid, Vec<Entry>)> {
        self.state.owned.range((account, 0)..=(account, token)).next_back().map(|(key, entries)| (key.1, entries.clone()))
    }
    fn set_owned(&mut self, account: Account, start: Tid, entries: Option<Vec<Entry>>) {
        match entries {
            Some(entries) => self.state.owned.insert((account, start), entries),
            None => self.state.owned.remove(&(account, start)),
        };
    }
    fn token_of_nft(&self, nft: Nid) -> Option<Tid> {
        self.state.tokens.values().find(|token| token.nft == nft).map(|token| token.id)
    }
    fn nft_service(&self) -> Account {
        NFT_SERVICE
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        self.state.nfts.get(&nft).copied()
    }
    fn nft_mint(&mut self) -> Nid {
        let id = self.state.nfts.len() as Nid + 1;
        self.state.nfts.insert(id, self.service);
        id
    }
    fn nft_credit(&mut self, nft: Nid, to: Account, _token: Tid) {
        // The model's accounts accept an NFT at once.
        self.state.nfts.insert(nft, to);
    }
    fn file_size(&self, hash: &Hash) -> Option<u32> {
        self.files.get(hash).copied()
    }
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash) {
        self.state.links.insert(token, (kind, *hash));
    }
    fn unlink_icon(&mut self, token: Tid) {
        self.state.links.remove(&token);
    }
    fn data_ok(&self, data: &[u8]) -> bool {
        (self.valid_data)(data)
    }
    fn pending_tag(&mut self, about: &[u8]) -> u128 {
        if self.tags.is_empty() {
            model_tag(self.transaction, about)
        } else {
            self.tags.remove(0)
        }
    }
    fn emit(&mut self, audience: Audience, event: Event) {
        self.events.push((audience, event));
    }
}

impl LedgerRead for MemLedger {
    fn records_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, Record> {
        let stretch = self
            .state
            .records
            .range((account, 0)..=(account, Tid::MAX))
            .filter(|(key, _)| (slice.from, slice.to).contains(&key.1))
            .map(|(key, record)| (key.1, record.clone()));
        take_rows(stretch, slice.limit, slice.from_end)
    }
    fn held_for(&self, beneficiary: Account, slice: &Slice<HeldKey>) -> Rows<HeldKey, Row> {
        // The model keeps every row in one map, by token and address:
        // sorted here into the order the chain's table has.
        let mut rows: Vec<(HeldKey, Row)> = self
            .state
            .rows
            .iter()
            .filter(|(key, _)| key.1.beneficiary == beneficiary && !key.1.is_pending())
            .map(|(key, row)| (held_key(key.0, &key.1), row.clone()))
            .filter(|(key, _)| (slice.from, slice.to).contains(key))
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        take_rows(rows.into_iter(), slice.limit, slice.from_end)
    }
    fn waiting_for(&self, beneficiary: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row> {
        let mut rows: Vec<(WaitKey, Row)> = self
            .state
            .rows
            .iter()
            .filter(|(key, _)| key.1.is_pending() && key.1.beneficiary == beneficiary)
            .map(|(key, row)| ((key.0, key.1.trustee, key.1.tag), row.clone()))
            .filter(|(key, _)| (slice.from, slice.to).contains(key))
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        take_rows(rows.into_iter(), slice.limit, slice.from_end)
    }
    fn waiting_from(&self, trustee: Account, slice: &Slice<WaitKey>) -> Rows<WaitKey, Row> {
        let mut rows: Vec<(WaitKey, Row)> = self
            .state
            .rows
            .iter()
            .filter(|(key, _)| key.1.is_pending() && key.1.trustee == trustee && key.1.beneficiary != trustee)
            .map(|(key, row)| ((key.0, key.1.beneficiary, key.1.tag), row.clone()))
            .filter(|(key, _)| (slice.from, slice.to).contains(key))
            .collect();
        rows.sort_by_key(|(key, _)| *key);
        take_rows(rows.into_iter(), slice.limit, slice.from_end)
    }
    fn owned_of(&self, account: Account, slice: &Slice<Tid>) -> Rows<Tid, bool> {
        let stretch = self
            .state
            .owned
            .range((account, 0)..=(account, Tid::MAX))
            .flat_map(|(_, entries)| entries.iter().map(|e| (owned::token_of(*e), owned::is_offered(*e))))
            .filter(|(token, _)| (slice.from, slice.to).contains(token));
        take_rows(stretch, slice.limit, slice.from_end)
    }
}

/// Random sequences of actions, for tests that hold the rules to an
/// invariant or compare two ledgers.
pub mod fuzz {
    use super::MemLedger;
    use crate::actions::Action;
    use crate::ledger::{Addr, IconType};
    use crate::{kind, setting, Account, Amount, State, Tid};

    /// The accounts a sequence is played by.
    pub struct Cast {
        pub users: [Account; 4],
        pub service: Account,
        /// The service that names tokens.
        pub symbols: Account,
        /// Plays an exchange: offers two-way escrows of type `TRADING`.
        pub exchange: Account,
        /// Plays the resource service: offers fuel.
        pub vserver: Account,
        /// An account that does not exist.
        pub nobody: Account,
        /// Some `data` that is valid.
        pub data: &'static [u8],
    }

    /// The type the model's exchange offers.
    pub const TRADING: u8 = kind::FIRST_FREE;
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

    /// Any address: mostly ones that mean something.
    fn address(r: &mut Rng, c: &Cast) -> Addr {
        let a = account(r, c);
        match r.below(10) {
            0..=3 => Addr::own(a),
            4 => Addr::escrow(c.exchange, a, TRADING),
            5 => Addr::escrow(c.vserver, a, kind::FUEL),
            6 => Addr::escrow(a, account(r, c), SAVINGS),
            7 => Addr::tagged(a, account(r, c), r.pick(&[TRADING, SAVINGS, kind::PENDING]), 7),
            8 => Addr::escrow(a, account(r, c), kind::NONE),
            _ => Addr { trustee: a, beneficiary: account(r, c), kind: r.below(20) as u8, tag: r.below(3) as u128 },
        }
    }

    /// An action that may well be refused.
    pub fn random_action(r: &mut Rng, c: &Cast, tokens: &[Tid]) -> (Account, Action) {
        let mut sender = if r.below(10) == 0 {
            r.pick(&[c.service, c.exchange, c.vserver, c.symbols])
        } else {
            r.pick(&c.users)
        };
        let token = if r.below(20) == 0 { 99 } else { r.pick(tokens) };
        let action = match r.below(25) {
            0 => Action::Create { precision: r.below(20) as u8, max_issued: 1_000_000 },
            1 | 2 => Action::Mint { token, amount: amount(r), memo: memo(r) },
            3 => Action::Burn { token, amount: amount(r), memo: memo(r) },
            4 | 5 => Action::Recall { token, from: address(r, c), amount: amount(r), memo: memo(r) },
            6 => Action::SetState { token, state: r.pick(&[State::Ask, State::Accept, State::Reject]) },
            7 => Action::SetOffer {
                token,
                kind: r.pick(&[TRADING, SAVINGS, kind::FUEL, kind::PENDING, kind::NONE]),
                settings: match r.below(4) {
                    0 => None,
                    1 => Some(r.below(64) as u8),
                    2 => Some(setting::EXCHANGE),
                    _ => Some(setting::FUEL),
                },
            },
            8 => Action::SetTokenConf { token, index: r.below(3) as u8, enabled: r.below(2) == 0 },
            9 => Action::SetIcon {
                token,
                hash: [r.below(4) as u8; 32],
                kind: r.pick(&[IconType::Png, IconType::Jpeg, IconType::Webp]),
            },
            10 => Action::RemoveIcon { token },
            11 => {
                // Mostly by the one service that may; 0 takes it off.
                if r.below(4) != 0 {
                    sender = c.symbols;
                }
                Action::SetSymbol { token, symbol: if r.below(4) == 0 { 0 } else { 500 + r.below(4) } }
            }
            _ => Action::Transfer {
                token,
                from: if r.below(3) == 0 { address(r, c) } else { Addr::own(sender) },
                to: address(r, c),
                amount: amount(r),
                memo: memo(r),
                data: data(r, c),
                require_ack: r.below(6) == 0,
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
        let tokens: Vec<Tid> =
            l.state.tokens.values().filter(|t| t.issued > t.burned).map(|t| t.id).collect();
        if tokens.is_empty() {
            return None;
        }
        let token = r.pick(&tokens);
        let escrows: Vec<_> = l.escrows(token).into_iter().filter(|(_, amount, _)| *amount > 0).collect();
        let choice = match r.below(10) {
            // With nothing in any escrow yet, start by sending something.
            0..=3 if escrows.is_empty() => 4,
            n => n,
        };
        match choice {
            // Out of an escrow: accepted, sent back, withdrawn, released.
            0..=3 => {
                let (from, have, settings) = r.pick(&escrows);
                // Mostly by someone who may: the trustee, or the
                // beneficiary of an escrow that can be withdrawn from.
                let sender = if settings & setting::ONE_WAY != 0 || r.below(3) == 0 {
                    from.trustee
                } else {
                    from.beneficiary
                };
                let whole = settings & setting::PARTIAL == 0 || r.below(2) == 0;
                let to = match r.below(4) {
                    0 => Addr::own(from.trustee),
                    1 => Addr::own(r.pick(&c.users)),
                    _ => Addr::own(sender),
                };
                Some((
                    sender,
                    Action::Transfer {
                        token,
                        from,
                        to,
                        amount: if whole { have } else { 1 + r.below(have) },
                        memo: String::new(),
                        data: Vec::new(),
                        require_ack: false,
                    },
                ))
            }
            // Out of a balance.
            4..=8 => {
                let holders: Vec<_> = l
                    .state
                    .records
                    .iter()
                    .filter(|((_, t), record)| *t == token && record.own > 0)
                    .map(|((account, _), record)| (*account, record.own))
                    .collect();
                if holders.is_empty() {
                    return None;
                }
                let (sender, have) = r.pick(&holders);
                let others: Vec<Account> = c.users.iter().copied().filter(|u| *u != sender).collect();
                let to = match r.below(8) {
                    0 => Addr::escrow(c.exchange, sender, TRADING),
                    1 => Addr::escrow(c.vserver, r.pick(&c.users), kind::FUEL),
                    2 => Addr::escrow(sender, r.pick(&others), SAVINGS),
                    _ => Addr::own(r.pick(&others)),
                };
                Some((
                    sender,
                    Action::Transfer {
                        token,
                        from: Addr::own(sender),
                        to,
                        amount: 1 + r.below(have.min(50)),
                        memo: "likely".into(),
                        data: if r.below(4) == 0 { c.data.to_vec() } else { Vec::new() },
                        require_ack: r.below(8) == 0,
                    },
                ))
            }
            // The owner recalls from wherever there is something.
            _ => {
                let owner = l.state.nfts.get(&l.state.tokens[&token].nft).copied()?;
                if escrows.is_empty() {
                    return None;
                }
                let (from, have, _) = r.pick(&escrows);
                Some((owner, Action::Recall { token, from, amount: 1 + r.below(have), memo: String::new() }))
            }
        }
    }
}
