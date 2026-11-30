//! The ledger in memory, with the neighbouring services reduced to what
//! the rules ask of them. The tests run the real rules against this.

use crate::actions::{execute, Action};
use crate::events::{Audience, Event};
use crate::ledger::{Config, HookCall, HookResult, IconType, Ledger, LedgerRead, Token};
use crate::{hook, Account, Amount, Hash, Nid, Result, Tid};
use std::collections::{BTreeMap, BTreeSet};

/// The token service's own account in the model.
pub const SERVICE: Account = 1;

/// What a model policy does when asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Policy {
    /// Refuses any hooked action that `blocked` sends or is the other
    /// party of. Asks to be told of `hooks`.
    Veto { hooks: u32, blocked: Account },
    /// Overrides credit: one part in `one_in` of the amount goes to
    /// `treasury`, the rest straight to the receiver.
    Fee { treasury: Account, one_in: Amount },
    /// Answers "skip" to credits without having the capability.
    BadSkip,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub config: Config,
    pub tokens: BTreeMap<Tid, Token>,
    pub icons: BTreeMap<Tid, Hash>,
    pub balances: BTreeMap<(Account, Tid), Amount>,
    pub pending: BTreeMap<(Account, Account, Tid), Amount>,
    pub user_flags: BTreeMap<Account, u8>,
    pub bal_flags: BTreeMap<(Account, Tid), u8>,
    pub agreed: BTreeSet<(Account, Tid)>,
    /// (custodian, account, token)
    pub held: BTreeMap<(Account, Account, Tid), Amount>,
    pub nfts: BTreeMap<Nid, Account>,
    pub links: BTreeMap<Tid, (IconType, Hash)>,
}

#[derive(Debug, Clone)]
pub struct MemLedger {
    /// The token service's own account: what `push` runs actions as the
    /// service of. `SERVICE` unless a test plays against a real chain.
    pub service: Account,
    pub state: State,
    pub accounts: BTreeSet<Account>,
    pub files: BTreeMap<Hash, u32>,
    pub policies: BTreeMap<Account, Policy>,
    /// Events of the block being built, in the order emitted.
    pub events: Vec<(Audience, Event)>,
}

impl Default for MemLedger {
    fn default() -> Self {
        MemLedger {
            service: SERVICE,
            state: State::default(),
            accounts: BTreeSet::new(),
            files: BTreeMap::new(),
            policies: BTreeMap::new(),
            events: Vec::new(),
        }
    }
}

impl MemLedger {
    /// One action as one transaction: if it fails, nothing it did or
    /// emitted is kept.
    pub fn push(&mut self, sender: Account, action: &Action) -> Result<Option<Tid>> {
        let before = self.state.clone();
        let emitted = self.events.len();
        let service = self.service;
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

    /// `issued - burned` and what every holder has, which must agree.
    pub fn circulation(&self, token: Tid) -> (Amount, Amount) {
        let t = &self.state.tokens[&token];
        let held: Amount = self
            .state
            .balances
            .iter()
            .filter(|(key, _)| key.1 == token)
            .map(|(_, amount)| *amount)
            .chain(self.state.pending.iter().filter(|(key, _)| key.2 == token).map(|(_, a)| *a))
            .chain(self.state.held.iter().filter(|(key, _)| key.2 == token).map(|(_, a)| *a))
            .sum();
        (t.issued - t.burned, held)
    }
}

impl Ledger for MemLedger {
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
    fn balance(&self, account: Account, token: Tid) -> Option<Amount> {
        self.state.balances.get(&(account, token)).copied()
    }
    fn set_balance(&mut self, account: Account, token: Tid, amount: Option<Amount>) {
        match amount {
            Some(amount) => self.state.balances.insert((account, token), amount),
            None => self.state.balances.remove(&(account, token)),
        };
    }
    fn pending(&self, creditor: Account, debitor: Account, token: Tid) -> Amount {
        self.state.pending.get(&(creditor, debitor, token)).copied().unwrap_or(0)
    }
    fn set_pending(&mut self, creditor: Account, debitor: Account, token: Tid, amount: Amount) {
        if amount == 0 {
            self.state.pending.remove(&(creditor, debitor, token));
        } else {
            self.state.pending.insert((creditor, debitor, token), amount);
        }
    }
    fn user_flags(&self, account: Account) -> u8 {
        self.state.user_flags.get(&account).copied().unwrap_or(0)
    }
    fn set_user_flags(&mut self, account: Account, flags: u8) {
        if flags == 0 {
            self.state.user_flags.remove(&account);
        } else {
            self.state.user_flags.insert(account, flags);
        }
    }
    fn bal_flags(&self, account: Account, token: Tid) -> Option<u8> {
        self.state.bal_flags.get(&(account, token)).copied()
    }
    fn set_bal_flags(&mut self, account: Account, token: Tid, flags: Option<u8>) {
        match flags {
            Some(flags) => self.state.bal_flags.insert((account, token), flags),
            None => self.state.bal_flags.remove(&(account, token)),
        };
    }
    fn agreed(&self, account: Account, token: Tid) -> bool {
        self.state.agreed.contains(&(account, token))
    }
    fn set_agreed(&mut self, account: Account, token: Tid) {
        self.state.agreed.insert((account, token));
    }
    fn held(&self, custodian: Account, account: Account, token: Tid) -> Amount {
        self.state.held.get(&(custodian, account, token)).copied().unwrap_or(0)
    }
    fn set_held(&mut self, custodian: Account, account: Account, token: Tid, amount: Amount) {
        if amount == 0 {
            self.state.held.remove(&(custodian, account, token));
        } else {
            self.state.held.insert((custodian, account, token), amount);
        }
    }

    fn account_exists(&self, account: Account) -> bool {
        self.accounts.contains(&account)
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        self.state.nfts.get(&nft).copied()
    }
    fn nft_mint(&mut self) -> Nid {
        let id = self.state.nfts.keys().next_back().copied().unwrap_or(0) + 1;
        self.state.nfts.insert(id, self.service);
        id
    }
    fn nft_credit(&mut self, nft: Nid, to: Account, _token: Tid) {
        // The real nft service waits for `to` to accept; the model hands
        // it over at once.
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
    fn policy_hooks(&mut self, policy: Account, _token: Tid) -> u32 {
        match self.policies.get(&policy) {
            Some(Policy::Veto { hooks, .. }) => *hooks,
            Some(Policy::Fee { .. }) => hook::CREDIT | hook::OVERRIDE,
            Some(Policy::BadSkip) => hook::CREDIT,
            None => 0,
        }
    }
    fn call_policy(&mut self, policy: Account, call: &HookCall) -> HookResult {
        match self.policies.get(&policy).cloned() {
            Some(Policy::Veto { blocked, .. }) => {
                if call.sender == blocked || call.other == blocked {
                    HookResult::Abort
                } else {
                    HookResult::Continue
                }
            }
            Some(Policy::Fee { treasury, one_in }) => {
                let fee = if call.sender == treasury || call.other == treasury {
                    0
                } else {
                    call.amount / one_in
                };
                let parts = [(treasury, fee), (call.other, call.amount - fee)];
                for (to, amount) in parts {
                    if amount == 0 {
                        continue;
                    }
                    let action = Action::PolicyMove {
                        token: call.token,
                        from: call.sender,
                        to,
                        amount,
                        memo: call.text.clone(),
                    };
                    if execute(self, self.service, policy, &action).is_err() {
                        return HookResult::Abort;
                    }
                }
                HookResult::Skip
            }
            Some(Policy::BadSkip) => HookResult::Skip,
            None => HookResult::Continue,
        }
    }

    fn emit(&mut self, audience: Audience, event: Event) {
        self.events.push((audience, event));
    }
}

impl LedgerRead for MemLedger {
    fn balances_of(&self, account: Account) -> Vec<(Tid, Amount)> {
        self.state
            .balances
            .range((account, 0)..=(account, Tid::MAX))
            .map(|(key, amount)| (key.1, *amount))
            .collect()
    }
    fn pending_of(&self, account: Account) -> Vec<(Account, Account, Tid, Amount)> {
        self.state
            .pending
            .iter()
            .filter(|(key, _)| key.0 == account || key.1 == account)
            .map(|(key, amount)| (key.0, key.1, key.2, *amount))
            .collect()
    }
    fn bal_flags_of(&self, account: Account) -> Vec<(Tid, u8)> {
        self.state
            .bal_flags
            .range((account, 0)..=(account, Tid::MAX))
            .map(|(key, flags)| (key.1, *flags))
            .collect()
    }
    fn agreed_of(&self, account: Account) -> Vec<Tid> {
        self.state.agreed.range((account, 0)..=(account, Tid::MAX)).map(|key| key.1).collect()
    }
    fn held_of(&self, account: Account) -> Vec<(Account, Account, Tid, Amount)> {
        self.state
            .held
            .iter()
            .filter(|(key, _)| key.0 == account || key.1 == account)
            .map(|(key, amount)| (key.0, key.1, key.2, *amount))
            .collect()
    }
}

/// Random sequences of actions, for tests that hold the rules to an
/// invariant or compare two ledgers.
pub mod fuzz {
    use super::MemLedger;
    use crate::actions::Action;
    use crate::events::Source;
    use crate::ledger::{IconType, Ledger};
    use crate::{Account, Amount, Tid};

    /// The accounts a sequence is played by.
    pub struct Cast {
        pub users: [Account; 4],
        pub service: Account,
        /// What `SetPolicy` is tried with; 0 is "none".
        pub policies: [Account; 5],
        /// A policy account that also sends policy-only actions.
        pub fee: Account,
        pub treasury: Account,
        /// An account that does not exist.
        pub nobody: Account,
    }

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

    pub fn random_action(r: &mut Rng, c: &Cast, tokens: &[Tid]) -> (Account, Action) {
        let [alice, bob, carol, dave] = c.users;
        let sender = r.pick(&[alice, bob, carol, dave, alice, bob, c.service, c.fee]);
        let other = r.pick(&[alice, bob, carol, dave, c.treasury, c.nobody]);
        let token = if r.below(20) == 0 { 99 } else { r.pick(tokens) };
        let amount = r.pick(&[0, 1, 1, 2, 3, 5, 8, 13, 40, 1000]);
        let memo = r.pick(&["", "rent", "thanks"]).to_string();
        let index = r.below(4) as u8;
        let third = r.pick(&c.users);
        let enabled = r.below(2) == 0;
        let action = match r.below(40) {
            0..=9 => Action::Credit { token, to: other, amount, memo },
            10..=13 => Action::Debit { token, from: other, amount, memo },
            14..=15 => Action::Uncredit { token, to: other, amount, memo },
            16..=17 => Action::Reject { token, from: other, memo },
            18..=19 => Action::Mint { token, amount: amount * 10, memo },
            20 => Action::Burn { token, amount, memo },
            21..=23 => Action::Recall {
                token,
                from: other,
                source: r.pick(&[Source::Balance, Source::Held(third), Source::Pending(third)]),
                amount,
                memo,
            },
            24..=26 => Action::Hold { token, account: other, amount },
            27..=29 => Action::Release { token, account: other, amount },
            30 => Action::SetKeepZero { token: 0, enabled },
            31 => Action::SetKeepZero { token, enabled },
            32 => Action::SetAutoAccept { token, enabled },
            33 => Action::DelBalConf { token },
            34 => Action::SetTokenConf { token, index, enabled: enabled || r.below(3) > 0 },
            35 => Action::SetIcon { token, hash: [r.below(4) as u8; 32], kind: IconType::Webp },
            36 => Action::RemoveIcon { token },
            37 => Action::SetSysToken { token },
            38 => Action::SetPolicy { token, policy: r.pick(&c.policies) },
            _ => r.pick(&[
                Action::PolicyMove { token, from: sender, to: other, amount, memo: String::new() },
                Action::PolicyMint { token, to: other, amount, memo: String::new() },
                Action::PolicyBurn { token, from: other, amount, memo: String::new() },
                Action::Create { precision: 2, max_issued: 500 },
            ]),
        };
        (sender, action)
    }

    /// An action chosen by looking at the ledger, so that it usually
    /// succeeds: random arguments alone are refused too often to reach the
    /// deeper states.
    pub fn likely_action(r: &mut Rng, c: &Cast, l: &MemLedger) -> Option<(Account, Action)> {
        let [alice, bob, carol, dave] = c.users;
        let memo = r.pick(&["", "ok"]).to_string();
        let small = |r: &mut Rng, most: Amount| 1 + r.below(most.min(9));
        match r.below(8) {
            0 | 1 => {
                let rows: Vec<_> = l.state.pending.iter().map(|(k, v)| (*k, *v)).collect();
                if rows.is_empty() {
                    return None;
                }
                let ((creditor, debitor, token), amount) = r.pick(&rows);
                let amount = small(r, amount);
                Some(match r.below(4) {
                    0 | 1 => (debitor, Action::Debit { token, from: creditor, amount, memo }),
                    2 => (creditor, Action::Uncredit { token, to: debitor, amount, memo }),
                    _ => {
                        let owner = l.nft_owner(l.token(token)?.nft)?;
                        (owner, Action::Recall { token, from: creditor, source: Source::Pending(debitor), amount, memo })
                    }
                })
            }
            2 | 3 => {
                let rows: Vec<_> = l.state.held.iter().map(|(k, v)| (*k, *v)).collect();
                if rows.is_empty() {
                    return None;
                }
                let ((custodian, account, token), amount) = r.pick(&rows);
                let amount = small(r, amount);
                Some(if r.below(3) > 0 {
                    (custodian, Action::Release { token, account, amount })
                } else {
                    let owner = l.nft_owner(l.token(token)?.nft)?;
                    (owner, Action::Recall { token, from: custodian, source: Source::Held(account), amount, memo })
                })
            }
            _ => {
                let rows: Vec<_> = l.state.balances.iter().filter(|(_, v)| **v > 0).map(|(k, v)| (*k, *v)).collect();
                if rows.is_empty() {
                    return None;
                }
                let ((account, token), amount) = r.pick(&rows);
                let amount = small(r, amount);
                let t = l.token(token)?;
                let to = r.pick(&[alice, bob, carol, dave]);
            // A token without a policy: the policy-only actions are
            // tried by an account that exists and is not its policy.
            let policy = if t.policy != 0 { t.policy } else { c.fee };
                Some(match r.below(6) {
                    0 | 1 => (account, Action::Credit { token, to, amount, memo }),
                    2 => (account, Action::Hold { token, account: to, amount }),
                    3 => (l.nft_owner(t.nft)?, Action::Recall { token, from: account, source: Source::Balance, amount, memo }),
                    4 => (policy, Action::PolicyMove { token, from: account, to, amount, memo }),
                    _ => (policy, r.pick(&[
                        Action::PolicyBurn { token, from: account, amount, memo: String::new() },
                        Action::PolicyMint { token, to, amount, memo: String::new() },
                    ])),
                })
            }
        }
    }
}
