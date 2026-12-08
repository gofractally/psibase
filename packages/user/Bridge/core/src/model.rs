//! Several chains in memory, each with THE REAL TOKEN RULE
//! (`tokens-core`'s ledger), the bridge's rows, and a relay reduced to
//! what the bridge asks of it: numbered messages, a mark for each one
//! delivered, channels, and the channel of the message being delivered.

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
    pub wrapped: BTreeMap<([u8; 32], Tid), Tid>,
    pub homes: BTreeMap<Tid, Wrapped>,
    pub choices: BTreeMap<(Account, ChainId), Choice>,
    pub pins: BTreeMap<ChainId, ChannelId>,
    pub events: Vec<Event>,
    // The relay.
    pub channels: BTreeMap<ChannelId, ChannelInfo>,
    pub next_seq: BTreeMap<ChainId, u64>,
    pub outbox: Vec<Msg>,
    /// A DELIVERY IS MARKED PER CHANNEL, as the relay does: a message
    /// proven on two channels of one chain id reaches `onMessage` once
    /// on each.
    pub delivered: BTreeSet<(ChannelId, u64)>,
    pub delivering: Option<ChannelId>,
}

/// A hash for the model: not sha-256, but as good at telling lanes apart.
pub fn model_hash(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, seed) in [0xcbf29ce484222325u64, 0x9e3779b97f4a7c15, 0xc2b2ae3d27d4eb4f, 0x165667b19e3779f9].into_iter().enumerate() {
        let mut h = seed;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3).rotate_left(29);
        }
        out[i * 8..i * 8 + 8].copy_from_slice(&h.to_le_bytes());
    }
    out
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
    fn hash(&self, bytes: &[u8]) -> [u8; 32] {
        model_hash(bytes)
    }
    fn wrapped(&self, lane_id: &[u8; 32], home_token: Tid) -> Option<Tid> {
        self.wrapped.get(&(*lane_id, home_token)).copied()
    }
    fn home(&self, local: Tid) -> Option<Wrapped> {
        self.homes.get(&local).copied()
    }
    fn put_wrapped(&mut self, lane_id: &[u8; 32], w: &Wrapped) {
        assert_eq!(*lane_id, lane_id_of(&w.home_chain, &w.lane));
        assert!(self.wrapped.insert((*lane_id, w.home_token), w.local).is_none(), "one wrapped form per lane");
        assert!(self.homes.insert(w.local, *w).is_none());
    }
    fn choice(&self, account: Account, chain: &ChainId) -> Option<Choice> {
        self.choices.get(&(account, *chain)).copied()
    }
    fn set_choice(&mut self, account: Account, chain: &ChainId, choice: Option<&Choice>) {
        match choice {
            Some(choice) => self.choices.insert((account, *chain), *choice),
            None => self.choices.remove(&(account, *chain)),
        };
    }
    fn pinned(&self, chain: &ChainId) -> Option<ChannelId> {
        self.pins.get(chain).copied()
    }
    fn pin(&mut self, chain: &ChainId, channel: &ChannelId) {
        assert!(self.pins.insert(*chain, *channel).is_none(), "pinned once");
    }
    fn emit(&mut self, event: Event) {
        self.events.push(event);
    }
    fn chain_id(&mut self) -> ChainId {
        self.id
    }
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId> {
        self.channels.iter().find(|(_, info)| info.chain == *chain && info.endorsed).map(|(id, _)| *id)
    }
    fn channel(&mut self, channel: &ChannelId) -> Option<ChannelInfo> {
        self.channels.get(channel).copied()
    }
    fn delivering(&mut self) -> ChannelId {
        // (The relay's `delivering` fails outside a delivery; no rule
        // asks before it has checked that its caller is the relay.)
        self.delivering.expect("relay is not delivering a message")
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
            choices: BTreeMap::new(),
            pins: BTreeMap::new(),
            events: Vec::new(),
            channels: BTreeMap::new(),
            next_seq: BTreeMap::new(),
            outbox: Vec::new(),
            delivered: BTreeSet::new(),
            delivering: None,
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
        if msg.to_chain != self.id || self.channels.get(channel).map(|c| c.chain) != Some(msg.from_chain) {
            return Outcome::Refused;
        }
        if self.delivered.contains(&(*channel, msg.seq)) {
            return Outcome::Skipped;
        }
        let done = self.tx(|n| {
            n.delivered.insert((*channel, msg.seq));
            n.delivering = Some(*channel);
            // (Only `bridge` is installed in the model.)
            assert_eq!(msg.to_service, BRIDGE);
            on_message(n, RELAY, &msg.from_chain, msg.from_service, &msg.payload)?;
            n.delivering = None;
            Ok(())
        });
        match done {
            Ok(()) => Outcome::Delivered,
            Err(e) => Outcome::Failed(e),
        }
    }

    pub fn supply(&self, token: Tid) -> Amount {
        self.l.state.totals.get(&token).map_or(0, |t| t.issued - t.retired)
    }

    /// What is locked of a token of this chain for `chain` on `lane`.
    pub fn locked(&self, token: Tid, chain: &ChainId, lane: &Lane) -> Amount {
        self.l.at(token, &vault(BRIDGE, &lane_id_of(chain, lane)))
    }

    /// The endorsed channel for a chain, as the bridge keeps to it: the
    /// one it pinned, else the one endorsed now.
    pub fn default_of(&self, chain: &ChainId) -> Option<ChannelId> {
        self.pins.get(chain).copied().or_else(|| self.channels.iter().find(|(_, c)| c.chain == *chain && c.endorsed).map(|(id, _)| *id))
    }

    /// The producers endorse `channel` (and no other of its chain).
    pub fn endorse(&mut self, channel: &ChannelId) {
        let chain = self.channels[channel].chain;
        for (id, info) in self.channels.iter_mut().filter(|(_, c)| c.chain == chain) {
            info.endorsed = id == channel;
        }
    }
}

pub fn lane_id_of(other_chain: &ChainId, lane: &Lane) -> [u8; 32] {
    if lane.is_default() {
        *other_chain
    } else {
        model_hash(&lane.bytes(other_chain))
    }
}

/// The lane a message travels on, and whether it is a `Lock`.
pub fn lane_of(msg: &Msg) -> Option<(Lane, bool)> {
    match payload::unpack(&msg.payload)? {
        BridgePayload::Lock(m) => Some((Lane { home: m.homeChannel, foreign: m.foreignChannel }, true)),
        BridgePayload::Return(m) => Some((Lane { home: m.homeChannel, foreign: m.foreignChannel }, false)),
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
/// variant 0, which the holding chain's producers may have endorsed, and
/// variant 1, which they have not.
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
                nodes[a].channels.insert(channel_id(a, b, 0), ChannelInfo { chain: chain_id(b), endorsed: endorsed(a, b) });
                nodes[a].channels.insert(channel_id(a, b, 1), ChannelInfo { chain: chain_id(b), endorsed: false });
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

    pub fn index_of(&self, chain: &ChainId) -> usize {
        self.nodes.iter().position(|n| n.id == *chain).unwrap()
    }

    /// The channel a message must be proven on where it is for: its
    /// lane's, or that chain's default; `None` if there is no default.
    pub fn right_channel(&self, msg: &Msg) -> Option<ChannelId> {
        let (lane, lock) = lane_of(msg)?;
        let named = if lock { lane.foreign } else { lane.home };
        named.or_else(|| self.nodes[self.index_of(&msg.to_chain)].default_of(&msg.from_chain))
    }

    /// Carries message `index` of chain `from`'s log to chain `to`, on
    /// the channel it must be proven on (channel 0 if it names none and
    /// nothing is endorsed).
    pub fn carry(&mut self, from: usize, index: usize, to: usize) -> Outcome {
        let msg = self.nodes[from].outbox[index].clone();
        let channel = if msg.to_chain == chain_id(to) { self.right_channel(&msg) } else { None };
        self.nodes[to].deliver(&msg, &channel.unwrap_or(channel_id(to, from, 0)))
    }

    /// The same, proven on a channel of the carrier's choosing.
    pub fn carry_over(&mut self, from: usize, index: usize, to: usize, channel: &ChannelId) -> Outcome {
        let msg = self.nodes[from].outbox[index].clone();
        self.nodes[to].deliver(&msg, channel)
    }

    /// Whether a message was delivered where it is for (on its lane's channel).
    pub fn arrived(&self, msg: &Msg) -> bool {
        let to = &self.nodes[self.index_of(&msg.to_chain)];
        self.right_channel(msg).is_some_and(|channel| to.delivered.contains(&(channel, msg.seq)))
    }

    /// Carries every message of `from` for `to` not yet delivered; what became of each.
    pub fn carry_all(&mut self, from: usize, to: usize) -> Vec<Outcome> {
        let id = chain_id(to);
        let pending: Vec<usize> = self.nodes[from].outbox.iter().enumerate().filter(|(_, m)| m.to_chain == id && !self.arrived(m)).map(|(i, _)| i).collect();
        pending.into_iter().map(|i| self.carry(from, i, to)).collect()
    }

    /// The wrapped token on chain `on` of token `token` of chain `home`, on a lane.
    pub fn wrapped_on(&self, on: usize, home: usize, token: Tid, lane: &Lane) -> Option<Tid> {
        self.nodes[on].wrapped.get(&(lane_id_of(&chain_id(home), lane), token)).copied()
    }

    /// The four quantities of the invariant, for a token of chain `home`,
    /// the foreign chain `b` and a lane: (vault for b, wrapped supply on
    /// b, on its way to b, on its way from b).
    pub fn quantities(&self, home: usize, token: Tid, b: usize, lane: &Lane) -> (Amount, Amount, Amount, Amount) {
        let (h, f) = (&self.nodes[home], &self.nodes[b]);
        let vault = h.locked(token, &f.id, lane);
        let supply = self.wrapped_on(b, home, token, lane).map_or(0, |w| f.supply(w));
        let mut to_b = 0;
        for m in h.outbox.iter().filter(|m| m.to_chain == f.id && !self.arrived(m)) {
            if let Some(BridgePayload::Lock(lock)) = payload::unpack(&m.payload) {
                if lock.token.token == token && lane_of(m).unwrap().0 == *lane {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for m in f.outbox.iter().filter(|m| m.to_chain == h.id && !self.arrived(m)) {
            if let Some(BridgePayload::Return(ret)) = payload::unpack(&m.payload) {
                if ret.token.home == h.id && ret.token.token == token && lane_of(m).unwrap().0 == *lane {
                    from_b += ret.amount;
                }
            }
        }
        (vault, supply, to_b, from_b)
    }

    /// Every lane a message of these chains' logs names, and the default.
    pub fn lanes(&self) -> BTreeSet<Lane> {
        let mut lanes: BTreeSet<Lane> = self.nodes.iter().flat_map(|n| n.outbox.iter()).filter_map(|m| lane_of(m).map(|l| l.0)).collect();
        lanes.insert(Lane::DEFAULT);
        lanes
    }

    /// THE INVARIANT, for every home token, every foreign chain and every
    /// lane; and the token ledger's own, for every token of every chain.
    pub fn check(&self) {
        let lanes = self.lanes();
        for home in 0..self.nodes.len() {
            for &token in &self.tokens[home] {
                for b in (0..self.nodes.len()).filter(|b| *b != home) {
                    for lane in &lanes {
                        let (vault, supply, to_b, from_b) = self.quantities(home, token, b, lane);
                        assert_eq!(
                            vault,
                            supply + to_b + from_b,
                            "chain {home} token {token}, foreign chain {b}, lane {lane:?}: vault {vault} != wrapped supply {supply} + on its way there {to_b} + on its way back {from_b}"
                        );
                    }
                }
            }
        }
        for node in &self.nodes {
            for token in node.l.state.tokens.keys() {
                node.l.check(*token);
            }
            assert!(node.delivering.is_none());
        }
    }
}
