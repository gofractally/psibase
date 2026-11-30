//! One reader's picture of the ledger.
//!
//! A view is started by a query ([`snapshot`]) and kept current by
//! applying the events the reader is sent ([`View::apply`]). It holds the
//! same rows the service's tables hold, restricted to what this reader
//! may see: its own balances, pending amounts, amounts held and settings,
//! and the public details of every token those mention.
//!
//! Applying an event only adds, subtracts, replaces and removes. It never
//! decides anything the service decided: whether a credit arrived
//! directly is told by which event was emitted.
//!
//! The view holds a token's details only while something of the reader's
//! mentions the token. When an event mentions one the view does not hold,
//! `apply` says so ([`View::missing_tokens`]); the caller reads that
//! token as of the same block and hands it to [`View::supply_token`].

use crate::events::{Event, Source};
use crate::ledger::LedgerRead;
use crate::wire::{Reader, Writer};
use crate::{Account, Amount, Hash, Nid, Tid};
use std::collections::{BTreeMap, BTreeSet};

/// The public details of a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    pub precision: u8,
    pub flags: u8,
    pub nft: Nid,
    pub issued: Amount,
    pub burned: Amount,
    pub max_issued: Amount,
    pub policy: Account,
    pub hooks: u32,
    pub icon: Option<Hash>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    /// Whose view this is; 0 for a reader who is not signed in, who sees
    /// only what is public.
    pub me: Account,
    /// The view is as of the end of this block.
    pub block: u32,
    pub sys_token: Tid,
    /// The tokens something below mentions, the system token, and any
    /// the reader asked to watch.
    pub tokens: BTreeMap<Tid, TokenInfo>,
    /// Tokens kept in `tokens` whether or not anything mentions them: a
    /// page showing a token's details watches it.
    pub watched: BTreeSet<Tid>,
    /// Non-zero balances.
    pub balances: BTreeMap<Tid, Amount>,
    /// Non-zero pending amounts, by (creditor, debitor, token). The
    /// reader is one of the two.
    pub pending: BTreeMap<(Account, Account, Tid), Amount>,
    /// The reader's settings for all tokens, and for single tokens.
    pub user_flags: u8,
    pub bal_flags: BTreeMap<Tid, u8>,
    /// The tokens whose terms the reader has agreed to.
    pub agreed: BTreeSet<Tid>,
    /// Non-zero amounts held, by (custodian, account, token): what
    /// others hold for the reader, and what the reader holds for others.
    pub held: BTreeMap<(Account, Account, Tid), Amount>,
}

fn token_info<L: LedgerRead>(l: &L, id: Tid) -> Option<TokenInfo> {
    let t = l.token(id)?;
    Some(TokenInfo {
        precision: t.precision,
        flags: t.flags,
        nft: t.nft,
        issued: t.issued,
        burned: t.burned,
        max_issued: t.max_issued,
        policy: t.policy,
        hooks: t.hooks,
        icon: l.icon(id),
    })
}

/// The query: everything `me` may see, as of `block`. `watched` are
/// tokens the reader wants the details of regardless.
pub fn snapshot<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>) -> View {
    let mut view = View { me, block, watched: watched.clone(), ..View::default() };
    view.sys_token = l.config().sys_token;
    if me != 0 {
        view.user_flags = l.user_flags(me);
        view.balances = l.balances_of(me).into_iter().filter(|(_, amount)| *amount != 0).collect();
        view.pending = l
            .pending_of(me)
            .into_iter()
            .filter(|row| row.3 != 0)
            .map(|(creditor, debitor, token, amount)| ((creditor, debitor, token), amount))
            .collect();
        view.bal_flags = l.bal_flags_of(me).into_iter().collect();
        view.agreed = l.agreed_of(me).into_iter().collect();
        view.held = l
            .held_of(me)
            .into_iter()
            .filter(|row| row.3 != 0)
            .map(|(custodian, account, token, amount)| ((custodian, account, token), amount))
            .collect();
    }
    for id in view.mentioned() {
        if let Some(info) = token_info(l, id) {
            view.tokens.insert(id, info);
        }
    }
    view
}

/// One token's details as of now, for [`View::supply_token`].
pub fn read_token<L: LedgerRead>(l: &L, id: Tid) -> Option<TokenInfo> {
    token_info(l, id)
}

fn add<K: Ord>(map: &mut BTreeMap<K, Amount>, key: K, amount: Amount) {
    *map.entry(key).or_insert(0) += amount;
}

/// Takes `amount` off an entry, removing it at zero. An entry that is
/// missing or too small means the view missed something; it is left at
/// zero and reported, so the caller can start the view again.
fn sub<K: Ord>(map: &mut BTreeMap<K, Amount>, key: K, amount: Amount) -> bool {
    match map.get_mut(&key) {
        Some(have) if *have > amount => {
            *have -= amount;
            true
        }
        Some(have) if *have == amount => {
            map.remove(&key);
            true
        }
        _ => {
            map.remove(&key);
            false
        }
    }
}

impl View {
    /// The tokens the view must hold details of.
    pub fn mentioned(&self) -> BTreeSet<Tid> {
        let mut ids = self.watched.clone();
        if self.sys_token != 0 {
            ids.insert(self.sys_token);
        }
        ids.extend(self.balances.keys());
        ids.extend(self.pending.keys().map(|key| key.2));
        ids.extend(self.bal_flags.keys());
        ids.extend(self.held.keys().map(|key| key.2));
        ids
    }

    /// Tokens the view mentions and does not hold: to be read, as of the
    /// view's block, and given to [`View::supply_token`].
    pub fn missing_tokens(&self) -> Vec<Tid> {
        self.mentioned().into_iter().filter(|id| !self.tokens.contains_key(id)).collect()
    }

    pub fn supply_token(&mut self, id: Tid, info: TokenInfo) {
        self.tokens.insert(id, info);
    }

    pub fn watch(&mut self, id: Tid) {
        self.watched.insert(id);
    }

    pub fn unwatch(&mut self, id: Tid) {
        self.watched.remove(&id);
        self.forget_unmentioned();
    }

    fn forget_unmentioned(&mut self) {
        let keep = self.mentioned();
        self.tokens.retain(|id, _| keep.contains(id));
    }

    /// Applies the events of one block, in the order they were emitted.
    /// `false` means the view could not have been complete (an event
    /// took more than the view held): start it again from a query.
    pub fn apply_block(&mut self, block: u32, events: &[Event]) -> bool {
        let mut consistent = true;
        for event in events {
            consistent &= self.apply(event);
        }
        self.block = block;
        self.forget_unmentioned();
        consistent
    }

    /// Applies one event. Events about accounts other than `me` change
    /// nothing of mine; events about tokens the view does not hold are
    /// ignored (the token is read whole if the view comes to need it).
    pub fn apply(&mut self, event: &Event) -> bool {
        let me = self.me;
        let mut ok = true;
        match event {
            Event::TokenCreated { .. } => {}
            Event::TokenFlagsSet { token, flags } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.flags = *flags;
                }
            }
            Event::TokenPolicySet { token, policy, hooks } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.policy = *policy;
                    t.hooks = *hooks;
                }
            }
            Event::Supply { token, issued, burned } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.issued = *issued;
                    t.burned = *burned;
                }
            }
            Event::IconSet { token, hash } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = Some(*hash);
                }
            }
            Event::IconRemoved { token } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = None;
                }
            }
            Event::SysTokenSet { token } => self.sys_token = *token,

            Event::Minted { token, to, amount, .. } => {
                if *to == me {
                    add(&mut self.balances, *token, *amount);
                }
            }
            Event::Burned { token, account, amount, .. } => {
                if *account == me {
                    ok &= sub(&mut self.balances, *token, *amount);
                }
            }
            Event::Recalled { token, from, source, amount, .. } => match source {
                Source::Balance => {
                    if *from == me {
                        ok &= sub(&mut self.balances, *token, *amount);
                    }
                }
                Source::Held(account) => {
                    if *from == me || *account == me {
                        ok &= sub(&mut self.held, (*from, *account, *token), *amount);
                    }
                }
                Source::Pending(debitor) => {
                    if *from == me || *debitor == me {
                        ok &= sub(&mut self.pending, (*from, *debitor, *token), *amount);
                    }
                }
            },
            Event::Transferred { token, from, to, amount, .. } => {
                if *from == me {
                    ok &= sub(&mut self.balances, *token, *amount);
                }
                if *to == me {
                    add(&mut self.balances, *token, *amount);
                }
            }
            Event::Credited { token, creditor, debitor, amount, .. } => {
                if *creditor == me {
                    ok &= sub(&mut self.balances, *token, *amount);
                }
                if *creditor == me || *debitor == me {
                    add(&mut self.pending, (*creditor, *debitor, *token), *amount);
                }
            }
            Event::Debited { token, creditor, debitor, amount, .. } => {
                if *creditor == me || *debitor == me {
                    ok &= sub(&mut self.pending, (*creditor, *debitor, *token), *amount);
                }
                if *debitor == me {
                    add(&mut self.balances, *token, *amount);
                }
            }
            Event::Uncredited { token, creditor, debitor, amount, .. }
            | Event::Rejected { token, creditor, debitor, amount, .. } => {
                if *creditor == me || *debitor == me {
                    ok &= sub(&mut self.pending, (*creditor, *debitor, *token), *amount);
                }
                if *creditor == me {
                    add(&mut self.balances, *token, *amount);
                }
            }
            Event::Held { token, custodian, account, amount } => {
                if *custodian == me {
                    ok &= sub(&mut self.balances, *token, *amount);
                }
                if *custodian == me || *account == me {
                    add(&mut self.held, (*custodian, *account, *token), *amount);
                }
            }
            Event::Released { token, custodian, account, amount } => {
                if *custodian == me || *account == me {
                    ok &= sub(&mut self.held, (*custodian, *account, *token), *amount);
                }
                if *custodian == me {
                    add(&mut self.balances, *token, *amount);
                }
            }
            Event::UserConfSet { account, flags } => {
                if *account == me {
                    self.user_flags = *flags;
                }
            }
            Event::BalConfSet { account, token, flags } => {
                if *account == me {
                    self.bal_flags.insert(*token, *flags);
                }
            }
            Event::BalConfDeleted { account, token } => {
                if *account == me {
                    self.bal_flags.remove(token);
                }
            }
            Event::Agreed { account, token } => {
                if *account == me {
                    self.agreed.insert(*token);
                }
            }
        }
        ok
    }
}

/// The view as bytes, so that whoever holds it between two calls (a page,
/// the device's storage) need not understand it.
impl View {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(3).u64(self.me).u32(self.block).u32(self.sys_token).u8(self.user_flags);
        w.u32(self.tokens.len() as u32);
        for (id, t) in &self.tokens {
            w.u32(*id).u8(t.precision).u8(t.flags).u32(t.nft).u64(t.issued).u64(t.burned);
            w.u64(t.max_issued).u64(t.policy).u32(t.hooks);
            match &t.icon {
                Some(hash) => w.u8(1).hash(hash),
                None => w.u8(0),
            };
        }
        w.u32(self.watched.len() as u32);
        for id in &self.watched {
            w.u32(*id);
        }
        w.u32(self.balances.len() as u32);
        for (token, amount) in &self.balances {
            w.u32(*token).u64(*amount);
        }
        w.u32(self.pending.len() as u32);
        for ((creditor, debitor, token), amount) in &self.pending {
            w.u64(*creditor).u64(*debitor).u32(*token).u64(*amount);
        }
        w.u32(self.bal_flags.len() as u32);
        for (token, flags) in &self.bal_flags {
            w.u32(*token).u8(*flags);
        }
        w.u32(self.held.len() as u32);
        for ((custodian, account, token), amount) in &self.held {
            w.u64(*custodian).u64(*account).u32(*token).u64(*amount);
        }
        w.u32(self.agreed.len() as u32);
        for token in &self.agreed {
            w.u32(*token);
        }
        w.0
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<View> {
        let mut r = Reader(bytes);
        if r.u8()? != 3 {
            return None;
        }
        let mut v = View {
            me: r.u64()?,
            block: r.u32()?,
            sys_token: r.u32()?,
            user_flags: r.u8()?,
            ..View::default()
        };
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let info = TokenInfo {
                precision: r.u8()?,
                flags: r.u8()?,
                nft: r.u32()?,
                issued: r.u64()?,
                burned: r.u64()?,
                max_issued: r.u64()?,
                policy: r.u64()?,
                hooks: r.u32()?,
                icon: match r.u8()? {
                    0 => None,
                    1 => Some(r.hash()?),
                    _ => return None,
                },
            };
            v.tokens.insert(id, info);
        }
        for _ in 0..r.u32()? {
            v.watched.insert(r.u32()?);
        }
        for _ in 0..r.u32()? {
            v.balances.insert(r.u32()?, r.u64()?);
        }
        for _ in 0..r.u32()? {
            v.pending.insert((r.u64()?, r.u64()?, r.u32()?), r.u64()?);
        }
        for _ in 0..r.u32()? {
            v.bal_flags.insert(r.u32()?, r.u8()?);
        }
        for _ in 0..r.u32()? {
            v.held.insert((r.u64()?, r.u64()?, r.u32()?), r.u64()?);
        }
        for _ in 0..r.u32()? {
            v.agreed.insert(r.u32()?);
        }
        r.end()?;
        Some(v)
    }
}
