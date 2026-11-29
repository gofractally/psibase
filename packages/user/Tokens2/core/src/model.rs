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
    pub subs: BTreeSet<(Account, String)>,
    pub sub_balances: BTreeMap<(Account, String, Tid), Amount>,
    pub nfts: BTreeMap<Nid, Account>,
    pub links: BTreeMap<Tid, (IconType, Hash)>,
}

#[derive(Debug, Clone, Default)]
pub struct MemLedger {
    pub state: State,
    pub accounts: BTreeSet<Account>,
    pub files: BTreeMap<Hash, u32>,
    pub policies: BTreeMap<Account, Policy>,
    /// Events of the block being built, in the order emitted.
    pub events: Vec<(Audience, Event)>,
}

impl MemLedger {
    /// One action as one transaction: if it fails, nothing it did or
    /// emitted is kept.
    pub fn push(&mut self, sender: Account, action: &Action) -> Result<Option<Tid>> {
        let before = self.state.clone();
        let emitted = self.events.len();
        let result = execute(self, SERVICE, sender, action);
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
            .chain(self.state.sub_balances.iter().filter(|(key, _)| key.2 == token).map(|(_, a)| *a))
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
    fn sub_created(&self, account: Account, sub: &str) -> bool {
        self.state.subs.contains(&(account, sub.to_string()))
    }
    fn set_sub_created(&mut self, account: Account, sub: &str, created: bool) {
        if created {
            self.state.subs.insert((account, sub.to_string()));
        } else {
            self.state.subs.remove(&(account, sub.to_string()));
        }
    }
    fn sub_balance(&self, account: Account, sub: &str, token: Tid) -> Amount {
        self.state.sub_balances.get(&(account, sub.to_string(), token)).copied().unwrap_or(0)
    }
    fn set_sub_balance(&mut self, account: Account, sub: &str, token: Tid, amount: Amount) {
        let key = (account, sub.to_string(), token);
        if amount == 0 {
            self.state.sub_balances.remove(&key);
        } else {
            self.state.sub_balances.insert(key, amount);
        }
    }
    fn sub_holds_any(&self, account: Account, sub: &str) -> bool {
        self.state.sub_balances.keys().any(|key| key.0 == account && key.1 == sub)
    }

    fn account_exists(&self, account: Account) -> bool {
        self.accounts.contains(&account)
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        self.state.nfts.get(&nft).copied()
    }
    fn nft_mint(&mut self) -> Nid {
        let id = self.state.nfts.keys().next_back().copied().unwrap_or(0) + 1;
        self.state.nfts.insert(id, SERVICE);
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
                    if execute(self, SERVICE, policy, &action).is_err() {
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
    fn subs_created_of(&self, account: Account) -> Vec<String> {
        self.state.subs.iter().filter(|key| key.0 == account).map(|key| key.1.clone()).collect()
    }
    fn sub_balances_of(&self, account: Account) -> Vec<(String, Tid, Amount)> {
        self.state
            .sub_balances
            .iter()
            .filter(|(key, _)| key.0 == account)
            .map(|(key, amount)| (key.1.clone(), key.2, *amount))
            .collect()
    }
}
