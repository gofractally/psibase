//! Several chains in memory, each with THE REAL TOKEN RULE
//! (`tokens-core`'s ledger), the bridge's rows, and a relay reduced to
//! what the bridge asks of it: numbered messages, channels of which the
//! producers endorse at most one a chain, once, and a mark for each
//! message delivered ON EACH CHANNEL.

use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use tokens_core::actions::Action as T;
use tokens_core::model::MemLedger;

pub const BRIDGE: Account = 50;
pub const RELAY: Account = 51;
pub const ISSUER: Account = 20;
pub const USERS: [Account; 4] = [10, 11, 12, 13];
/// An account no chain has.
pub const NOBODY: Account = 99;

/// A relay message, as it lies in the sending chain's event log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    pub from_chain: ChainId,
    pub to_chain: ChainId,
    pub seq: u64,
    pub from_service: Account,
    pub to_service: Account,
    pub payload: Vec<u8>,
}

/// What became of a delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    /// Already delivered: skipped, not an error.
    Skipped,
    /// The relay refused it (not for this chain, no such channel).
    Refused,
    /// The bridge refused it: nothing is kept, the mark included.
    Failed(Error),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: ChainId,
    pub l: MemLedger,
    pub wrapped: BTreeMap<(ChainId, Tid), Tid>,
    pub homes: BTreeMap<Tid, Wrapped>,
    pub vaults: BTreeMap<u128, ChainId>,
    pub events: Vec<Event>,
    // The relay.
    /// Each channel, the chain it is a registration of, and whether endorsed.
    pub channels: BTreeMap<ChannelId, (ChainId, bool)>,
    pub next_seq: BTreeMap<ChainId, u64>,
    pub outbox: Vec<Msg>,
    /// A DELIVERY IS MARKED PER CHANNEL, as the relay does: a message
    /// proven on two channels of one chain id reaches `onMessage` once
    /// on each.
    pub delivered: BTreeSet<(ChannelId, u64)>,
}

fn token_err<V>(r: tokens_core::Result<V>) -> Result<V> {
    r.map_err(Error::Token)
}

impl Chain for Node {
    fn bridge(&self) -> Account {
        BRIDGE
    }
    fn relay(&self) -> Account {
        RELAY
    }
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid> {
        self.wrapped.get(&(*home_chain, home_token)).copied()
    }
    fn home(&self, local: Tid) -> Option<Wrapped> {
        self.homes.get(&local).copied()
    }
    fn put_wrapped(&mut self, w: &Wrapped) {
        assert!(self.wrapped.insert((w.home_chain, w.home_token), w.local).is_none(), "one wrapped form per chain");
        assert!(self.homes.insert(w.local, *w).is_none());
    }
    fn vault_chain(&self, tag: u128) -> Option<ChainId> {
        self.vaults.get(&tag).copied()
    }
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId) {
        assert!(self.vaults.insert(tag, *chain).is_none(), "a vault's chain is recorded once");
    }
    fn emit(&mut self, event: Event) {
        self.events.push(event);
    }
    fn chain_id(&mut self) -> ChainId {
        self.id
    }
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId> {
        self.endorsed_for(chain)
    }
    fn relay_send(&mut self, to_chain: &ChainId, payload: &[u8], _days: u16) -> Result<u64> {
        let next = self.next_seq.entry(*to_chain).or_insert(0);
        let seq = *next;
        *next += 1;
        // `from_service` is the relay's caller, never the caller's word.
        self.outbox.push(Msg { from_chain: self.id, to_chain: *to_chain, seq, from_service: BRIDGE, to_service: BRIDGE, payload: payload.to_vec() });
        Ok(seq)
    }
    fn token(&mut self, token: Tid) -> Option<TokenInfo> {
        use tokens_core::ledger::Ledger;
        self.l.token(token).map(|t| TokenInfo {
            precision: t.precision,
            flags: t.flags,
            max_issued: t.max_issued,
            cancelled: t.cancelled != 0,
        })
    }
    fn accept(&mut self, token: Tid) -> Result<()> {
        token_err(self.l.push(BRIDGE, &T::Accept { token })).map(drop)
    }
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()> {
        token_err(self.l.push(BRIDGE, &T::SetOffer { token, kind, terms: Some(terms) })).map(drop)
    }
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid> {
        token_err(self.l.push(BRIDGE, &T::Create { precision, max_issued, flags, may_proxy: 0 })).map(|id| id.unwrap())
    }
    fn mint(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()> {
        token_err(self.l.push(BRIDGE, &T::Mint { token, amount, memo: memo.into() })).map(drop)
    }
    fn burn(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()> {
        token_err(self.l.push(BRIDGE, &T::Burn { token, amount, memo: memo.into() })).map(drop)
    }
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount> {
        token_err(self.l.read(BRIDGE, token, addr))
    }
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, terms: u8) -> Result<()> {
        let action = T::Transfer { token, from: *from, to: *to, amount, memo: memo.into(), data: vec![], flags: 0, terms };
        token_err(self.l.push(BRIDGE, &action)).map(drop)
    }
}

impl Node {
    pub fn new(id: ChainId) -> Node {
        let mut l = MemLedger::default();
        for account in USERS.into_iter().chain([ISSUER, BRIDGE, RELAY]) {
            l.accounts.insert(account);
        }
        Node {
            id,
            l,
            wrapped: BTreeMap::new(),
            homes: BTreeMap::new(),
            vaults: BTreeMap::new(),
            events: Vec::new(),
            channels: BTreeMap::new(),
            next_seq: BTreeMap::new(),
            outbox: Vec::new(),
            delivered: BTreeSet::new(),
        }
    }

    /// ONE TRANSACTION: on a refusal nothing it did is kept, as on chain.
    pub fn tx<V>(&mut self, f: impl FnOnce(&mut Node) -> Result<V>) -> Result<V> {
        let before = self.clone();
        let done = f(self);
        if done.is_err() {
            *self = before;
        }
        done
    }

    /// A token of this chain, created by `ISSUER` with `flags`, 1000.00
    /// to each user (who accepts it and lets it land).
    pub fn new_token(&mut self, flags: u8) -> Tid {
        let token = self.l.push(ISSUER, &T::Create { precision: 2, max_issued: 1_000_000_000, flags, may_proxy: 0 }).unwrap().unwrap();
        self.l.push(ISSUER, &T::Mint { token, amount: 400_000, memo: String::new() }).unwrap();
        for user in USERS {
            self.l.push(user, &T::Accept { token }).unwrap();
            self.l.push(user, &T::SetState { token, state: tokens_core::State::Accept }).unwrap();
            self.pay(ISSUER, token, Addr::own(ISSUER), Addr::own(user), 100_000).unwrap();
        }
        token
    }

    pub fn pay(&mut self, by: Account, token: Tid, from: Addr, to: Addr, amount: Amount) -> Result<()> {
        token_err(self.l.push(by, &T::Transfer { token, from, to, amount, memo: String::new(), data: vec![], flags: 0, terms: 0 })).map(drop)
    }

    /// The user's one transaction on the sending chain: into the deposit, and `send`.
    pub fn deposit_and_send(&mut self, user: Account, token: Tid, amount: Amount, to_chain: &ChainId, receiver: Account) -> Result<u64> {
        self.tx(|n| {
            n.pay(user, token, Addr::own(user), deposit(BRIDGE, user), amount)?;
            send(n, user, token, amount, to_chain, receiver, 1)
        })
    }

    /// A user takes what arrived for it out of its deposit, accepting the token.
    pub fn take_out(&mut self, user: Account, token: Tid) -> Result<Amount> {
        self.tx(|n| {
            let amount = n.l.at(token, &deposit(BRIDGE, user));
            token_err(n.l.push(user, &T::Accept { token }))?;
            n.pay(user, token, deposit(BRIDGE, user), Addr::own(user), amount)?;
            Ok(amount)
        })
    }

    /// THE RELAY'S `deliver` of one message, proven over `channel`: for
    /// this chain, not delivered before, marked, then handed to its
    /// service; if the service fails, the mark is undone with the rest.
    pub fn deliver(&mut self, msg: &Msg, channel: &ChannelId) -> Outcome {
        if msg.to_chain != self.id || self.channels.get(channel).map(|c| c.0) != Some(msg.from_chain) {
            return Outcome::Refused;
        }
        if self.delivered.contains(&(*channel, msg.seq)) {
            return Outcome::Skipped;
        }
        let done = self.tx(|n| {
            n.delivered.insert((*channel, msg.seq));
            // (Only `bridge` is installed in the model.)
            assert_eq!(msg.to_service, BRIDGE);
            on_message(n, RELAY, channel, &msg.from_chain, msg.from_service, &msg.payload)
        });
        match done {
            Ok(()) => Outcome::Delivered,
            Err(e) => Outcome::Failed(e),
        }
    }

    pub fn supply(&self, token: Tid) -> Amount {
        self.l.state.totals.get(&token).map_or(0, |t| t.issued - t.retired)
    }

    /// What is locked of a token of this chain for `chain`.
    pub fn locked(&self, token: Tid, chain: &ChainId) -> Amount {
        // (A chain whose id shares its first 16 bytes with the vault's
        // chain has no vault: nothing is locked for it.)
        if self.vaults.get(&vault_tag(chain)) != Some(chain) {
            return 0;
        }
        self.l.at(token, &vault(BRIDGE, chain))
    }

    pub fn endorsed_for(&self, chain: &ChainId) -> Option<ChannelId> {
        self.channels.iter().find(|(_, c)| c.0 == *chain && c.1).map(|(id, _)| *id)
    }

    /// THE RELAY'S `endorse`: this chain's producers endorse a channel.
    /// Once per chain id: a second is refused, and there is no withdrawal.
    pub fn endorse(&mut self, channel: &ChannelId) -> bool {
        let chain = self.channels[channel].0;
        if self.endorsed_for(&chain).is_some() {
            return false;
        }
        self.channels.get_mut(channel).unwrap().1 = true;
        true
    }
}

pub fn chain_id(n: usize) -> ChainId {
    [n as u8 + 1; 32]
}

/// The id of the channel chain `on` holds for chain `of`.
pub fn channel_id(on: usize, of: usize, variant: u8) -> ChannelId {
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(&[0xc0, on as u8, of as u8, variant]);
    id[31] = 0xcc;
    id
}

/// Chains, every two connected in both directions by two channels:
/// variant 0, which the holding chain's producers may endorse, and
/// variant 1, a second registration of the same chain id, which they
/// never do.
#[derive(Debug, Clone)]
pub struct World {
    pub nodes: Vec<Node>,
    /// Each chain's own tokens.
    pub tokens: Vec<Vec<Tid>>,
}

impl World {
    /// `endorsed(a, b)`: whether chain a's producers endorsed its channel 0 for chain b.
    pub fn new(chains: usize, endorsed: impl Fn(usize, usize) -> bool) -> World {
        let mut nodes: Vec<Node> = (0..chains).map(|n| Node::new(chain_id(n))).collect();
        for a in 0..chains {
            for b in (0..chains).filter(|b| *b != a) {
                nodes[a].channels.insert(channel_id(a, b, 0), (chain_id(b), endorsed(a, b)));
                nodes[a].channels.insert(channel_id(a, b, 1), (chain_id(b), false));
            }
        }
        World { nodes, tokens: vec![Vec::new(); chains] }
    }

    /// A sendable token of chain `on`, opened to deposits at the bridge.
    pub fn home_token(&mut self, on: usize) -> Tid {
        let token = self.nodes[on].new_token(WRAPPED_FLAGS);
        open(&mut self.nodes[on], token).unwrap();
        self.tokens[on].push(token);
        token
    }

    /// Gives chain `n` another id, as every chain that holds a channel for it knows it.
    pub fn rename(&mut self, n: usize, id: ChainId) {
        let old = std::mem::replace(&mut self.nodes[n].id, id);
        for node in &mut self.nodes {
            for channel in node.channels.values_mut().filter(|c| c.0 == old) {
                channel.0 = id;
            }
        }
    }

    pub fn index_of(&self, chain: &ChainId) -> usize {
        self.nodes.iter().position(|n| n.id == *chain).unwrap()
    }

    /// Carries message `index` of chain `from`'s log to chain `to`,
    /// proven on `to`'s channel 0 for `from`.
    pub fn carry(&mut self, from: usize, index: usize, to: usize) -> Outcome {
        self.carry_over(from, index, to, &channel_id(to, from, 0))
    }

    /// The same, proven on a channel of the carrier's choosing.
    pub fn carry_over(&mut self, from: usize, index: usize, to: usize, channel: &ChannelId) -> Outcome {
        let msg = self.nodes[from].outbox[index].clone();
        self.nodes[to].deliver(&msg, channel)
    }

    /// Whether a message was delivered where it is for, on that chain's
    /// endorsed channel (the bridge acts on no other).
    pub fn arrived(&self, msg: &Msg) -> bool {
        let to = &self.nodes[self.index_of(&msg.to_chain)];
        to.endorsed_for(&msg.from_chain).is_some_and(|channel| to.delivered.contains(&(channel, msg.seq)))
    }

    /// Carries every message of `from` for `to` not yet delivered; what became of each.
    pub fn carry_all(&mut self, from: usize, to: usize) -> Vec<Outcome> {
        let id = self.nodes[to].id;
        let pending: Vec<usize> = self.nodes[from].outbox.iter().enumerate().filter(|(_, m)| m.to_chain == id && !self.arrived(m)).map(|(i, _)| i).collect();
        pending.into_iter().map(|i| self.carry(from, i, to)).collect()
    }

    /// The wrapped token on chain `on` of token `token` of chain `home`.
    pub fn wrapped_on(&self, on: usize, home: usize, token: Tid) -> Option<Tid> {
        self.nodes[on].wrapped.get(&(self.nodes[home].id, token)).copied()
    }

    /// The four quantities of the invariant, for a token of chain `home`
    /// and the foreign chain `b`: (vault for b, wrapped supply on b, on
    /// its way to b, on its way from b).
    pub fn quantities(&self, home: usize, token: Tid, b: usize) -> (Amount, Amount, Amount, Amount) {
        let (h, f) = (&self.nodes[home], &self.nodes[b]);
        let vault = h.locked(token, &f.id);
        let supply = self.wrapped_on(b, home, token).map_or(0, |w| f.supply(w));
        let mut to_b = 0;
        for m in h.outbox.iter().filter(|m| m.to_chain == f.id && !self.arrived(m)) {
            if let Some(BridgePayload::Lock(lock)) = payload::unpack(&m.payload) {
                if lock.token.token == token {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for m in f.outbox.iter().filter(|m| m.to_chain == h.id && !self.arrived(m)) {
            if let Some(BridgePayload::Return(ret)) = payload::unpack(&m.payload) {
                if ret.token.home == h.id && ret.token.token == token {
                    from_b += ret.amount;
                }
            }
        }
        (vault, supply, to_b, from_b)
    }

    /// THE INVARIANT, for every home token and every foreign chain; and
    /// the token ledger's own, for every token of every chain.
    pub fn check(&self) {
        for home in 0..self.nodes.len() {
            for &token in &self.tokens[home] {
                for b in (0..self.nodes.len()).filter(|b| *b != home) {
                    let (vault, supply, to_b, from_b) = self.quantities(home, token, b);
                    assert_eq!(
                        vault,
                        supply + to_b + from_b,
                        "chain {home} token {token}, foreign chain {b}: vault {vault} != wrapped supply {supply} + on its way there {to_b} + on its way back {from_b}"
                    );
                }
            }
        }
        for node in &self.nodes {
            for token in node.l.state.tokens.keys() {
                node.l.check(*token);
            }
        }
    }
}
