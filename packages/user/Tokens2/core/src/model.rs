//! The ledger in memory, with the neighbouring services reduced to what
//! the rules ask of them. The tests run the real rules against this.

use crate::actions::{execute, Action};
use crate::events::{Audience, Event};
use crate::ledger::{held_key, mine_key, take_rows, Addr, Config, IconType, Ledger, LedgerRead, Row, RowKey, Rows, Slice, Token};
use crate::{terms, Account, Amount, Hash, Holder, Result, Tid};
use std::collections::{BTreeMap, BTreeSet};

/// The token service's own account in the model.
pub const SERVICE: Account = 1;
/// The account of the service that names tokens, in the model.
pub const SYMBOLS: Account = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub config: Config,
    pub tokens: BTreeMap<Tid, Token>,
    pub icons: BTreeMap<Tid, Hash>,
    /// Every address that has a row, own balances among them.
    pub rows: BTreeMap<(Tid, Addr), Row>,
    /// What each trustee offers: (trustee, token, kind) to terms.
    pub offers: BTreeMap<(Account, Tid, u8), u8>,
    /// The display index of what a trustee holds for somebody else: on
    /// chain it is outside objective state, written when a row is made
    /// or removed and never read by an action.
    pub by_trustee: BTreeSet<(Tid, Addr)>,
    pub links: BTreeMap<Tid, (IconType, Hash)>,
    /// What each token's issuer has recorded for an account in advance.
    pub holders: BTreeMap<(Tid, Account), Holder>,
    /// Display indexes, outside objective state on chain: the tokens each
    /// account issues, and who accepted a token whose issuer sees all.
    pub issued: BTreeSet<(Account, Tid)>,
    pub accepted: BTreeSet<(Tid, Account)>,
}

/// A merkle event: (token, from, to, amount, memo, data).
pub type Proof = (Tid, Addr, Addr, Amount, String, Vec<u8>);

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
    /// The merkle events, in the order emitted.
    pub proofs: Vec<Proof>,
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
    /// THE ISSUERS THAT ARE SERVICES, in the model: what each answers
    /// when an account asks to hold one of its tokens (`holderAsks`). An
    /// issuer that is not here is a plain account: the call to it fails.
    pub issuer_services: BTreeMap<Account, fn(Tid, Account) -> bool>,
    /// Every call made to an issuer: (issuer, token, account).
    pub asked: Vec<(Account, Tid, Account)>,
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
            proofs: Vec::new(),
            transaction: 0,
            tags: Vec::new(),
            valid_data: stand_in_for_pjson,
            issuer_services: BTreeMap::new(),
            asked: Vec::new(),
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
        let (emitted, proven) = (self.events.len(), self.proofs.len());
        let service = self.service;
        self.transaction += 1;
        let result = execute(self, service, sender, action);
        if result.is_err() {
            self.state = before;
            self.events.truncate(emitted);
            self.proofs.truncate(proven);
        }
        result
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
        self.rows_of(token).into_iter().filter(|(addr, _)| !addr.is_own()).collect()
    }

    /// Every row of a token.
    pub fn rows_of(&self, token: Tid) -> Vec<(Addr, Row)> {
        self.state.rows.iter().filter(|((t, _), _)| *t == token).map(|((_, addr), row)| (*addr, *row)).collect()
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
    pub fn check(&self, token: Tid) {
        let t = &self.state.tokens[&token];
        assert!(t.issued <= t.max_issued && t.retired <= t.issued, "token {token}: {t:?}");
        let mut total: Amount = 0;
        for (addr, row) in self.rows_of(token) {
            total += row.amount;
            assert!(!row.is_empty(&addr), "token {token}: {addr:?} is stored empty: {row:?}");
            assert!(!addr.is_of_token(), "token {token}: {addr:?} is a row");
            assert!(row.terms & !terms::OFFERABLE & !terms::REFUSES == 0, "{addr:?}: {row:?}");
            if addr.is_own() {
                assert!(row.terms & !terms::ARRIVAL == terms::OWN, "{addr:?}: {row:?}");
                assert!(row.terms & terms::ARRIVAL != terms::ARRIVAL, "{addr:?} accepts and rejects");
            } else {
                assert!(row.terms & terms::REFUSES == 0 && row.terms & terms::DEFAULT != 0, "{addr:?}: {row:?}");
            }
            if addr.is_pending() {
                assert!(row.terms == terms::WAITING && addr.tag != 0, "{addr:?}: a waiting transfer");
            }
            assert_eq!(
                self.state.by_trustee.contains(&(token, addr)),
                addr.trustee != addr.beneficiary,
                "token {token}: the list of what {} holds, at {addr:?}",
                addr.trustee
            );
        }
        for (t, addr) in &self.state.by_trustee {
            assert!(self.state.rows.contains_key(&(*t, *addr)), "{addr:?} is listed and is no row");
        }
        assert_eq!(total, t.issued - t.retired, "token {token}: supply");
        // The issuer is the account that created the token, and holds it.
        assert!(self.state.issued.contains(&(t.issuer, token)), "token {token}: not in its issuer's list");
        assert!(self.state.rows.contains_key(&(token, Addr::own(t.issuer))), "token {token}: its issuer has no balance");
        // Open to all and choosing holders exclude each other.
        let both = crate::token_flag::OPEN_TO_ALL | crate::token_flag::APPROVES_HOLDERS;
        assert!(t.flags & both != both, "token {token}: {t:?}");
        // The issuer of a token that sees all is given every holder.
        if t.flags & crate::token_flag::ISSUER_SEES_ALL != 0 {
            for (addr, _) in self.rows_of(token).into_iter().filter(|(addr, _)| addr.is_own()) {
                assert!(self.state.accepted.contains(&(token, addr.trustee)), "token {token}: {addr:?} is not listed");
            }
        }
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
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        assert!(!addr.is_of_token(), "{addr:?} is not a row");
        self.state.rows.get(&(token, *addr)).copied()
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>, existed: bool) {
        assert_eq!(existed, self.state.rows.contains_key(&(token, *addr)), "{addr:?}: `existed`");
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
    fn holder_asks(&mut self, issuer: Account, token: Tid, account: Account) -> bool {
        self.asked.push((issuer, token, account));
        // (While its service is asked, the account holds nothing yet.)
        assert!(!self.state.rows.contains_key(&(token, Addr::own(account))), "the row was written before the issuer was asked");
        self.issuer_services.get(&issuer).is_some_and(|answer| answer(token, account))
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
    fn prove(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, data: &[u8]) {
        self.proofs.push((token, *from, *to, amount, memo.into(), data.into()));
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
            .filter(|(account, _)| core::ops::RangeBounds::contains(&(slice.from, slice.to), account));
        take_rows(stretch, slice.limit, slice.from_end)
    }
}

/// Random sequences of actions, for tests that hold the rules to an
/// invariant or compare two ledgers.
pub mod fuzz {
    use super::MemLedger;
    use crate::actions::Action;
    use crate::ledger::{Addr, IconType};
    use crate::{flag, kind, orders, terms, token_flag, Account, Amount, Holder, State, Tid};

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

    /// The kind the model's exchange offers, and its terms: both
    /// parties withdraw, kept at zero.
    pub const TRADING: u8 = kind::FIRST_FREE;
    pub const EXCHANGE_TERMS: u8 = terms::DEFAULT | terms::KEEP_ZERO;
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
            7 => Addr::tagged(a, account(r, c), r.pick(&[TRADING, SAVINGS, kind::PENDING]), 7),
            8 => {
                let other = account(r, c);
                r.pick(&[Addr::escrow(a, other, kind::NONE), Addr::unissued(a), Addr::retired(a)])
            }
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
            0 => Action::Create {
                precision: r.below(20) as u8,
                max_issued: 1_000_000,
                flags: match r.below(6) {
                    0 => token_flag::ISSUER_SEES_ALL,
                    1 => r.below(64) as u8,
                    _ => 0,
                },
            },
            1 | 2 => Action::Mint { token, amount: amount(r), memo: memo(r) },
            3 => Action::Burn { token, amount: amount(r), memo: memo(r) },
            4 => Action::Freeze { token, addr: address(r, c), frozen: r.below(3) != 0 },
            5 => Action::SetOrder {
                token,
                addr: address(r, c),
                on: r.below(2) == 0,
                terms: (r.below(4) == 0).then(|| r.below(128) as u8),
            },
            6 if r.below(2) == 0 => Action::Accept { token },
            6 => Action::SetState { token, state: r.pick(&[State::Ask, State::Accept, State::Reject]) },
            7 => Action::SetOffer {
                token,
                kind: r.pick(&[TRADING, SAVINGS, FUEL, kind::PENDING, kind::NONE]),
                terms: match r.below(4) {
                    0 => None,
                    1 => Some(r.below(128) as u8),
                    2 => Some(EXCHANGE_TERMS),
                    _ => Some(FUEL_TERMS),
                },
            },
            8 => Action::SetTokenConf { token, index: r.below(6) as u8, enabled: r.below(2) == 0 },
            12 => Action::SetHolder {
                token,
                account: account(r, c),
                holder: r.pick(&[None, Some(Holder::Approved), Some(Holder::Rejected)]),
            },
            13 => Action::Accept { token },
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
                flags: flags(r),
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
        let tokens: Vec<Tid> = l.state.tokens.values().filter(|t| t.issued > t.retired).map(|t| t.id).collect();
        if tokens.is_empty() {
            return None;
        }
        let token = r.pick(&tokens);
        let issuer = l.state.tokens[&token].issuer;
        let escrows: Vec<_> = l.escrows(token).into_iter().filter(|(_, row)| row.amount > 0).collect();
        let transfer = |from: Addr, to: Addr, amount: Amount, flags: u8| Action::Transfer {
            token,
            from,
            to,
            amount,
            memo: "likely".into(),
            data: Vec::new(),
            flags,
        };
        let choice = match r.below(12) {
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
                Some((sender, transfer(from, to, if whole { row.amount } else { 1 + r.below(row.amount) }, flags)))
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
                let others: Vec<Account> = c.users.iter().copied().filter(|u| *u != sender).collect();
                let to = match r.below(9) {
                    0 => Addr::escrow(c.exchange, sender, TRADING),
                    1 => Addr::escrow(c.vserver, r.pick(&c.users), FUEL),
                    2 => Addr::escrow(sender, r.pick(&others), SAVINGS),
                    3 => Addr::retired(issuer),
                    _ => Addr::own(r.pick(&others)),
                };
                let flags = r.pick(&[0, 0, 0, 0, flag::WAIT, flag::PROVE, flag::WAIT | flag::PROVE]);
                let flags = if to.is_own() { flags } else { flags & !flag::WAIT };
                let mut action = transfer(Addr::own(sender), to, 1 + r.below(have.min(50)), flags);
                if let (Action::Transfer { data, .. }, 0) = (&mut action, r.below(4)) {
                    *data = c.data.to_vec();
                }
                Some((sender, action))
            }
            // The issuer, by its right: takes from wherever there is
            // something (what recall was), to retired or to somebody.
            9 => {
                let (from, row) = r.pick(&escrows);
                let to = if r.below(2) == 0 { Addr::retired(issuer) } else { Addr::own(from.trustee) };
                Some((issuer, transfer(from, to, 1 + r.below(row.amount), 0)))
            }
            // The issuer freezes or unfreezes a row there is.
            10 => {
                let rows = l.rows_of(token);
                let (addr, row) = r.pick(&rows);
                // Mostly unfreezes, so that the sequence keeps moving.
                let frozen = row.orders & orders::FROZEN == 0 && r.below(4) == 0;
                Some((issuer, Action::Freeze { token, addr, frozen }))
            }
            // A party sets a standing order on a row it is a party of, or
            // withdraws one it has.
            _ => {
                let rows = l.rows_of(token);
                if rows.is_empty() {
                    return None;
                }
                let (addr, row) = r.pick(&rows);
                let sender = if r.below(2) == 0 { addr.trustee } else { addr.beneficiary };
                let has = row.orders & orders::PROVES != 0;
                Some((sender, Action::SetOrder { token, addr, on: !has || r.below(3) == 0, terms: None }))
            }
        }
    }
}
