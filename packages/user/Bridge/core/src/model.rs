//! Several chains in memory, each with THE REAL TOKEN RULE
//! (`tokens-core`'s ledger), the bridge's rows, and a relay reduced to
//! what the bridge asks of it: a clock; numbered RECORDS that expire,
//! each naming the hash of a body relay never sees; channels of which the
//! producers endorse at most one a chain, once; the one channel a chain
//! the bridge DECLARED it listens on; a mark for each record PROCESSED
//! (accepted or voided), by channel and number; and the notices it sends
//! home when it voids. Relay keeps no body and calls nobody: whoever
//! carries a record brings its body and calls the bridge's own `receive`,
//! which has relay accept the record and checks the body itself.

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

/// A relay RECORD, as it lies in the sending chain's event log, and
/// beside it the BODY, where a carrier finds it: the bridge's `sent`
/// event for a transfer; for a notice, what anybody can rebuild from the
/// voided record. Relay proves and reads the record alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    pub from_chain: ChainId,
    pub to_chain: ChainId,
    pub seq: u64,
    pub from_service: Account,
    pub to_service: Account,
    /// When it can no longer be accepted: seconds, by the receiving chain's clock.
    pub expires: i64,
    pub body_hash: [u8; 32],
    /// NOT PART OF THE RECORD: the body, as the sender's log has it.
    pub body: Vec<u8>,
}

/// THE HASH, in this model: one fixed function, for sending, checking and
/// notices alike. (Not sha256: the rule asks only that it is one function
/// and that different bodies have different hashes.)
pub fn hash(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for lane in 0..4u64 {
        let mut h: u64 =
            0xcbf2_9ce4_8422_2325 ^ (lane.wrapping_mul(0x9e37_79b9_7f4a_7c15)) ^ bytes.len() as u64;
        for byte in bytes {
            h = (h ^ *byte as u64 ^ lane).wrapping_mul(0x0000_0100_0000_01b3);
            h ^= h >> 29;
        }
        h = (h ^ (h >> 32)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        out[lane as usize * 8..][..8].copy_from_slice(&(h ^ (h >> 33)).to_le_bytes());
    }
    out
}

/// A day, and relay's bounds: a message lives 1 to 22 days; after it
/// expires it can be voided for 7; a notice lives 22.
pub const DAY: i64 = 86_400;
pub const MAX_DAYS: u16 = 22;
pub const VOID_WINDOW: i64 = 7 * DAY;

/// WHY RELAY ITSELF REFUSES (not the bridge): the transaction fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayNo {
    /// The message is for another chain.
    NotForThisChain,
    /// The channel is not a registration of the chain the message is from.
    NotThatChainsChannel,
    /// The receiving service has not declared that channel for that chain.
    NotDeclared,
    /// `accept`: the message expired.
    Expired,
    /// `void`: the message has not expired yet.
    NotExpired,
    /// `void`: the window after its expiry has passed.
    WindowPassed,
    /// `void`: it was accepted, or voided, already.
    Processed,
    /// `void`: a notice is never voided.
    IsANotice,
    /// `notify`: no such message was voided here.
    NotVoided,
    /// `send`: a message lives 1 to 22 days.
    Days,
}

/// A refusal: relay's, or the bridge's. Either way nothing is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Relay(RelayNo),
    Bridge(Error),
}

/// What relay did with a message, for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Accepted,
    Voided,
}

/// The token's maximum in this model: exactly what its issuer minted, so
/// that an issuance used up (gofractally/psibase#2457) shows at once.
pub const SUPPLY: Amount = 400_000;

#[derive(Debug, Clone)]
pub struct Node {
    pub id: ChainId,
    pub l: MemLedger,
    pub wrapped: BTreeMap<(ChainId, Tid), Tid>,
    pub homes: BTreeMap<Tid, Wrapped>,
    /// What each wrapped token's home chain last said of it; the group
    /// given to each chain's tokens; the names the model's token ledger
    /// holds for the bridge (token -> (group, name)); what each chain
    /// calls itself as proven here (by its id); and what the tokens of
    /// THIS chain are called here (their symbols).
    pub heard: BTreeMap<Tid, crate::Heard>,
    pub groups: BTreeMap<ChainId, String>,
    pub names: BTreeMap<Tid, (String, String)>,
    pub network_names: BTreeMap<ChainId, String>,
    /// THE MODEL'S RECORD of every transfer the bridge made, in order, as a
    /// person's history would list them: token, from, to, amount, memo.
    pub moved: Vec<(Tid, Addr, Addr, Amount, String)>,
    pub symbols: BTreeMap<Tid, String>,
    pub vaults: BTreeMap<u128, ChainId>,
    /// What crossed, by (the other chain, the local token).
    pub totals: BTreeMap<(ChainId, Tid), crate::Totals>,
    pub events: Vec<Event>,
    // The relay.
    /// Each channel, the chain it is a registration of, and whether endorsed.
    pub channels: BTreeMap<ChannelId, (ChainId, bool)>,
    pub next_seq: BTreeMap<ChainId, u64>,
    pub outbox: Vec<Msg>,
    /// THIS CHAIN'S CLOCK: its block time, in seconds.
    pub now: i64,
    /// THE CHANNEL THE BRIDGE DECLARED for each chain (`relay.listen`):
    /// one a chain, for good.
    pub listening: BTreeMap<ChainId, ChannelId>,
    /// WHAT WAS PROCESSED, by channel and number. A record is accepted
    /// once or voided once. (A service listens on one channel a chain:
    /// no record is processed on two.)
    pub processed: BTreeMap<(ChannelId, u64), Mark>,
    /// What relay voided here: (channel, number) -> the service that sent
    /// it and its body hash, for the notices. No body: relay has none.
    pub voids: BTreeMap<(ChannelId, u64), (Account, [u8; 32])>,
    /// The record the running action was called with (`relay_accept`
    /// takes it), and why relay refused it, if it did.
    offered: Option<Msg>,
    pub relay_said: Option<RelayNo>,
    // The bridge's own.
    /// This chain's transfers that were voided where they were for:
    /// (the channel the notice was accepted on, number).
    pub voided: BTreeMap<(ChannelId, u64), VoidedRow>,
    /// THE MODEL'S RECORD, for the invariant: the messages the bridge
    /// here APPLIED, by sending chain and number.
    pub applied: BTreeSet<(ChainId, u64)>,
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
        assert!(
            self.wrapped
                .insert((w.home_chain, w.home_token), w.local)
                .is_none(),
            "one wrapped form per chain"
        );
        assert!(self.homes.insert(w.local, *w).is_none());
    }
    fn heard(&self, local: Tid) -> Option<crate::Heard> {
        self.heard.get(&local).copied()
    }
    fn put_heard(&mut self, local: Tid, heard: &crate::Heard) {
        self.heard.insert(local, *heard);
    }
    fn group_of(&self, chain: &ChainId) -> Option<String> {
        self.groups.get(chain).cloned()
    }
    fn chain_of_group(&self, group: &str) -> Option<ChainId> {
        self.groups
            .iter()
            .find(|(_, given)| given.as_str() == group)
            .map(|(chain, _)| *chain)
    }
    fn put_group(&mut self, chain: &ChainId, group: &str) {
        assert!(
            self.chain_of_group(group).is_none()
                && self.groups.insert(*chain, group.to_string()).is_none(),
            "a group is given once, to one chain"
        );
    }
    fn network_name(&mut self, channel: &ChannelId) -> String {
        self.channels
            .get(channel)
            .and_then(|(chain, _)| self.network_names.get(chain))
            .cloned()
            .unwrap_or_default()
    }
    fn home_name(&mut self, token: Tid) -> Option<String> {
        self.symbols.get(&token).cloned()
    }
    fn is_named(&mut self, token: Tid) -> bool {
        self.names.contains_key(&token)
    }
    fn name_taken(&mut self, group: &str, name: &str) -> bool {
        self.names.values().any(|(g, n)| g == group && n == name)
    }
    fn set_name(&mut self, token: Tid, group: &str, name: &str) -> Result<()> {
        // The token ledger's rule: once for a token, unique for the issuer, a name and a group as it takes them.
        assert!(crate::payload::is_name(name), "not a token name: {name}");
        assert!(
            group.len() <= 12
                && group
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && group
                    .chars()
                    .next()
                    .map_or(true, |c| c.is_ascii_lowercase()),
            "not a group: {group}"
        );
        assert!(
            !self.names.contains_key(&token),
            "the token is named already"
        );
        assert!(
            !self.name_taken(group, name),
            "the issuer has a token of this name"
        );
        self.names
            .insert(token, (group.to_string(), name.to_string()));
        Ok(())
    }
    fn totals(&self, chain: &ChainId, token: Tid) -> crate::Totals {
        self.totals
            .get(&(*chain, token))
            .copied()
            .unwrap_or_default()
    }
    fn put_totals(&mut self, chain: &ChainId, token: Tid, totals: &crate::Totals) {
        self.totals.insert((*chain, token), *totals);
    }
    fn day(&mut self) -> u32 {
        (self.now / DAY) as u32
    }
    fn vault_chain(&self, tag: u128) -> Option<ChainId> {
        self.vaults.get(&tag).copied()
    }
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId) {
        assert!(
            self.vaults.insert(tag, *chain).is_none(),
            "a vault's chain is recorded once"
        );
    }
    fn hash(&self, bytes: &[u8]) -> [u8; 32] {
        hash(bytes)
    }
    fn voided(&self, channel: &ChannelId, seq: u64) -> Option<VoidedRow> {
        self.voided.get(&(*channel, seq)).copied()
    }
    fn put_voided(&mut self, channel: &ChannelId, seq: u64, row: &VoidedRow) {
        if let Some(old) = self.voided.insert((*channel, seq), *row) {
            // A row is written twice only to mark it paid, once.
            assert!(
                !old.paid && row.paid && old.chain == row.chain && old.hash == row.hash,
                "a void is recorded once and refunded once"
            );
        }
    }
    fn emit(&mut self, event: Event) {
        // THE BODY IS IN THE SENDER'S LOG, in the bridge's own event:
        // the model lays it beside the record relay just numbered.
        if let Event::Sent {
            seq,
            to_chain,
            body,
            ..
        } = &event
        {
            let record = self
                .outbox
                .iter_mut()
                .find(|m| m.to_chain == *to_chain && m.seq == *seq)
                .expect("relay numbered it");
            assert!(
                record.from_service == BRIDGE
                    && record.body.is_empty()
                    && record.body_hash == hash(body),
                "the event has the body whose hash relay was given"
            );
            record.body = body.clone();
        }
        self.events.push(event);
    }
    fn chain_id(&mut self) -> ChainId {
        self.id
    }
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId> {
        self.endorsed_for(chain)
    }
    fn listen(&mut self, chain: &ChainId, channel: &ChannelId) -> Result<()> {
        assert_eq!(
            self.channels.get(channel).map(|c| c.0),
            Some(*chain),
            "a service declares a channel of that chain"
        );
        match self.listening.get(chain) {
            // The same channel again: nothing.
            Some(declared) if declared == channel => Ok(()),
            // ANOTHER CHANNEL FOR A CHAIN ALREADY DECLARED is relay's
            // refusal. (The bridge declares the endorsed channel, which
            // never changes: it does not come to this.)
            Some(_) => {
                self.relay_said = Some(RelayNo::NotDeclared);
                Err(RELAY_REFUSED)
            }
            None => {
                self.listening.insert(*chain, *channel);
                Ok(())
            }
        }
    }
    /// `relay.accept`: for the bridge, on the channel it declared for the
    /// record's chain, not expired; `None` if processed already. What
    /// relay refuses fails the transaction: the model notes why
    /// (`relay_said`) and `Node::receive` rolls everything back.
    fn relay_accept(&mut self, channel: &ChannelId) -> Option<Received> {
        let msg = self
            .offered
            .take()
            .expect("the action was called with a message");
        let refuse = |n: &mut Node, why: RelayNo| {
            n.relay_said = Some(why);
            None
        };
        if self.listening.get(&msg.from_chain) != Some(channel) {
            return refuse(self, RelayNo::NotDeclared);
        }
        if self.processed.contains_key(&(*channel, msg.seq)) {
            return None;
        }
        if self.now >= msg.expires {
            return refuse(self, RelayNo::Expired);
        }
        self.processed.insert((*channel, msg.seq), Mark::Accepted);
        Some(Received {
            from_chain: msg.from_chain,
            from_service: msg.from_service,
            body_hash: msg.body_hash,
        })
    }
    fn account_exists(&mut self, account: Account) -> bool {
        // The very set the token rule asks (`MemLedger::account_exists`).
        self.l.accounts.contains(&account)
    }
    fn relay_send(&mut self, to_chain: &ChainId, body_hash: &[u8; 32], days: u16) -> Result<u64> {
        if !(1..=MAX_DAYS).contains(&days) {
            self.relay_said = Some(RelayNo::Days);
            return Err(RELAY_REFUSED);
        }
        // `from_service` is relay's caller, never the caller's word.
        Ok(self.emit_message(to_chain, BRIDGE, BRIDGE, days, *body_hash, Vec::new()))
    }
    fn token(&mut self, token: Tid) -> Option<TokenInfo> {
        use tokens_core::ledger::Ledger;
        self.l.token(token).map(|t| TokenInfo {
            issuer: t.issuer,
            precision: t.precision,
            flags: t.flags,
            max_issued: t.max_issued,
            issued: self
                .l
                .state
                .totals
                .get(&token)
                .map_or(0, |totals| totals.issued),
            cancelled: t.cancelled != 0,
        })
    }
    fn accept(&mut self, token: Tid) -> Result<()> {
        token_err(self.l.push(BRIDGE, &T::Accept { token })).map(drop)
    }
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()> {
        token_err(self.l.push(
            BRIDGE,
            &T::SetOffer {
                token,
                kind,
                terms: Some(terms),
            },
        ))
        .map(drop)
    }
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid> {
        token_err(self.l.push(
            BRIDGE,
            &T::Create {
                precision,
                max_issued,
                flags,
                may_proxy: 0,
            },
        ))
        .map(|id| id.unwrap())
    }
    fn mint(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()> {
        token_err(self.l.push(
            BRIDGE,
            &T::Mint {
                token,
                amount,
                memo: memo.into(),
            },
        ))
        .map(drop)
    }
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look> {
        let row = token_err(self.l.read_row(BRIDGE, token, addr))?;
        Ok(row.map_or(Look::default(), |row| Look {
            amount: row.amount,
            frozen: row.orders & tokens_core::orders::FROZEN != 0,
        }))
    }
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        terms: u8,
    ) -> Result<()> {
        let action = T::Transfer {
            token,
            from: *from,
            to: *to,
            amount,
            memo: memo.into(),
            data: vec![],
            flags: 0,
            terms,
        };
        token_err(self.l.push(BRIDGE, &action))?;
        self.moved.push((token, *from, *to, amount, memo.into()));
        Ok(())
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
            heard: BTreeMap::new(),
            groups: BTreeMap::new(),
            names: BTreeMap::new(),
            network_names: BTreeMap::new(),
            moved: Vec::new(),
            symbols: BTreeMap::new(),
            vaults: BTreeMap::new(),
            totals: BTreeMap::new(),
            events: Vec::new(),
            channels: BTreeMap::new(),
            next_seq: BTreeMap::new(),
            outbox: Vec::new(),
            now: 1_000_000,
            listening: BTreeMap::new(),
            processed: BTreeMap::new(),
            voids: BTreeMap::new(),
            offered: None,
            relay_said: None,
            voided: BTreeMap::new(),
            applied: BTreeSet::new(),
        }
    }

    /// ONE TRANSACTION: on a refusal nothing it did is kept, as on chain.
    pub fn tx<V>(&mut self, f: impl FnOnce(&mut Node) -> Result<V>) -> Result<V> {
        let before = self.clone();
        let done = f(self);
        if done.is_err() {
            // (Why relay refused, if it did, is the model's own note: kept.)
            let said = self.relay_said.take();
            *self = before;
            self.relay_said = said;
        }
        done
    }

    /// A token of this chain, created by `ISSUER` with `flags`, 1000.00
    /// to each user (who accepts it and lets it land). ALL OF IT IS
    /// ISSUED: its maximum is what is in use.
    pub fn new_token(&mut self, flags: u8) -> Tid {
        let token = self
            .l
            .push(
                ISSUER,
                &T::Create {
                    precision: 2,
                    max_issued: SUPPLY,
                    flags,
                    may_proxy: 0,
                },
            )
            .unwrap()
            .unwrap();
        self.l
            .push(
                ISSUER,
                &T::Mint {
                    token,
                    amount: SUPPLY,
                    memo: String::new(),
                },
            )
            .unwrap();
        for user in USERS {
            self.l.push(user, &T::Accept { token }).unwrap();
            self.l
                .push(
                    user,
                    &T::SetState {
                        token,
                        state: tokens_core::State::Accept,
                    },
                )
                .unwrap();
            self.pay(
                ISSUER,
                token,
                Addr::own(ISSUER),
                Addr::own(user),
                SUPPLY / 4,
            )
            .unwrap();
        }
        token
    }

    /// The token's issuer freezes or unfreezes an address of it.
    pub fn freeze(&mut self, token: Tid, addr: &Addr, frozen: bool) -> Result<()> {
        token_err(self.l.push(
            ISSUER,
            &T::Freeze {
                token,
                addr: *addr,
                frozen,
            },
        ))
        .map(drop)
    }

    pub fn pay(
        &mut self,
        by: Account,
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
    ) -> Result<()> {
        token_err(self.l.push(
            by,
            &T::Transfer {
                token,
                from,
                to,
                amount,
                memo: String::new(),
                data: vec![],
                flags: 0,
                terms: 0,
            },
        ))
        .map(drop)
    }

    /// The user's one transaction on the sending chain: into the deposit,
    /// and `send`, to be received within a day.
    pub fn deposit_and_send(
        &mut self,
        user: Account,
        token: Tid,
        amount: Amount,
        to_chain: &ChainId,
        receiver: Account,
    ) -> Result<u64> {
        self.deposit_and_send_for(user, token, amount, to_chain, receiver, 1)
    }

    /// The same, to be received within `days`.
    pub fn deposit_and_send_for(
        &mut self,
        user: Account,
        token: Tid,
        amount: Amount,
        to_chain: &ChainId,
        receiver: Account,
        days: u16,
    ) -> Result<u64> {
        self.tx(|n| {
            n.pay(user, token, Addr::own(user), deposit(BRIDGE, user), amount)?;
            send(n, user, token, amount, to_chain, receiver, days)
        })
    }

    /// Relay numbers a record and puts it in this chain's log.
    fn emit_message(
        &mut self,
        to_chain: &ChainId,
        from_service: Account,
        to_service: Account,
        days: u16,
        body_hash: [u8; 32],
        body: Vec<u8>,
    ) -> u64 {
        let next = self.next_seq.entry(*to_chain).or_insert(0);
        let seq = *next;
        *next += 1;
        self.outbox.push(Msg {
            from_chain: self.id,
            to_chain: *to_chain,
            seq,
            from_service,
            to_service,
            expires: self.now + days as i64 * DAY,
            body_hash,
            body,
        });
        seq
    }

    /// Whether everything of the node that is kept is the same as `other`'s.
    pub fn same(&self, other: &Node) -> bool {
        self.l.state == other.l.state
            && self.wrapped == other.wrapped
            && self.vaults == other.vaults
            && self.events == other.events
            && self.channels == other.channels
            && self.outbox == other.outbox
            && self.listening == other.listening
            && self.processed == other.processed
            && self.voids == other.voids
            && self.voided == other.voided
            && self.applied == other.applied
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

    /// Relay's own checks of a proven message that do not depend on the
    /// receiving service: it is for this chain, and the channel is a
    /// registration of the chain it is from.
    fn proven_here(&self, msg: &Msg, channel: &ChannelId) -> core::result::Result<(), RelayNo> {
        if msg.to_chain != self.id {
            return Err(RelayNo::NotForThisChain);
        }
        if self.channels.get(channel).map(|c| c.0) != Some(msg.from_chain) {
            return Err(RelayNo::NotThatChainsChannel);
        }
        Ok(())
    }

    /// WHOEVER CARRIES A RECORD CALLS THE BRIDGE'S `receive` with it, its
    /// proof on `channel`, and `body`: the bytes the carrier says it
    /// names (`msg.body` is not read here: relay has no body, and the
    /// bridge has only what it is called with). One transaction. A FORGED
    /// record (a faulty chain's producers') is one a test hands here
    /// though no bridge sent it: relay takes it as proven, as it would
    /// that chain's proof. On any refusal, relay's or the bridge's,
    /// nothing is kept: relay's mark included.
    pub fn receive(
        &mut self,
        msg: &Msg,
        channel: &ChannelId,
        body: &[u8],
    ) -> core::result::Result<Outcome, No> {
        self.proven_here(msg, channel).map_err(No::Relay)?;
        // (Only `bridge` is installed in the model.)
        assert_eq!(msg.to_service, BRIDGE);
        let before = self.clone();
        self.offered = Some(msg.clone());
        self.relay_said = None;
        let done = receive(self, channel, &msg.from_chain, body);
        self.offered = None;
        let refusal = match (self.relay_said.take(), done) {
            (Some(why), _) => No::Relay(why),
            (None, Err(error)) => No::Bridge(error),
            (None, Ok(outcome)) => {
                if outcome == Outcome::Applied {
                    self.applied.insert((msg.from_chain, msg.seq));
                }
                return Ok(outcome);
            }
        };
        *self = before;
        Err(refusal)
    }

    /// THE BRIDGE'S `listen`, by anyone: it declares the endorsed channel
    /// of a chain to relay.
    pub fn listen(&mut self, chain: &ChainId) -> Result<ChannelId> {
        self.tx(|n| listen(n, chain))
    }

    /// THE BRIDGE'S `refund`, by anyone, as one transaction: `body` is
    /// what the caller says the voided transfer's body was.
    pub fn refund(&mut self, channel: &ChannelId, seq: u64, body: &[u8]) -> Result<Outcome> {
        self.tx(|n| refund(n, channel, seq, body))
    }

    /// Whether this chain's transfer `seq` to `chain` was refunded.
    pub fn refunded(&self, chain: &ChainId, seq: u64) -> bool {
        self.voided
            .iter()
            .any(|((_, n), row)| *n == seq && row.chain == *chain && row.paid)
    }

    /// RELAY'S `void`, by anyone: a RECORD (no body) for a service on
    /// this chain that expired, proven on the channel that service
    /// declared, within the window after its expiry; not processed; not a
    /// notice. Marks it and sends home a NOTICE naming its number and its
    /// body hash. Answers the notice's place in this chain's log.
    pub fn void(&mut self, msg: &Msg, channel: &ChannelId) -> core::result::Result<usize, RelayNo> {
        self.proven_here(msg, channel)?;
        if self.listening.get(&msg.from_chain) != Some(channel) {
            return Err(RelayNo::NotDeclared);
        }
        if msg.from_service == RELAY {
            return Err(RelayNo::IsANotice);
        }
        if self.processed.contains_key(&(*channel, msg.seq)) {
            return Err(RelayNo::Processed);
        }
        if self.now < msg.expires {
            return Err(RelayNo::NotExpired);
        }
        if self.now >= msg.expires + VOID_WINDOW {
            return Err(RelayNo::WindowPassed);
        }
        self.processed.insert((*channel, msg.seq), Mark::Voided);
        self.voids
            .insert((*channel, msg.seq), (msg.from_service, msg.body_hash));
        self.notify(channel, msg.seq)
    }

    /// RELAY'S `notify`, by anyone, at any time: the notice of a void
    /// made here, again. Each is a message of its own, living 22 days.
    pub fn notify(
        &mut self,
        channel: &ChannelId,
        seq: u64,
    ) -> core::result::Result<usize, RelayNo> {
        let (sender, body_hash) = self
            .voids
            .get(&(*channel, seq))
            .copied()
            .ok_or(RelayNo::NotVoided)?;
        let from_chain = self.channels[channel].0;
        let notice = payload::pack_voided(&payload::Voided {
            seq,
            bodyHash: body_hash,
        });
        self.emit_message(&from_chain, RELAY, sender, MAX_DAYS, hash(&notice), notice);
        Ok(self.outbox.len() - 1)
    }

    /// A wrapped token's supply as the invariant means it: issued, less
    /// retired, less what the bridge took back into its pool.
    pub fn supply(&self, token: Tid) -> Amount {
        self.l.state.totals.get(&token).map_or(0, |t| {
            wrapped_supply(t.issued, t.retired, self.l.at(token, &pool(BRIDGE)))
        })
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
        self.channels
            .iter()
            .find(|(_, c)| c.0 == *chain && c.1)
            .map(|(id, _)| *id)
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

/// What the bridge is told when relay refuses a call of its (`send` with
/// days relay does not take): the model has no word of the bridge's for
/// it, and `Node` says which of relay's it was.
pub const RELAY_REFUSED: Error = Error::Refused(0);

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
                nodes[a]
                    .channels
                    .insert(channel_id(a, b, 0), (chain_id(b), endorsed(a, b)));
                nodes[a]
                    .channels
                    .insert(channel_id(a, b, 1), (chain_id(b), false));
            }
        }
        World {
            nodes,
            tokens: vec![Vec::new(); chains],
        }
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

    /// Every chain's clock goes on by `seconds`.
    pub fn pass(&mut self, seconds: i64) {
        for node in &mut self.nodes {
            node.now += seconds;
        }
    }

    /// Record `index` of chain `from`'s log is CARRIED to chain `to` WITH
    /// ITS BODY from that log: its bridge's `receive` is called with
    /// both, the record proven on `to`'s channel 0 for `from`.
    pub fn receive(
        &mut self,
        from: usize,
        index: usize,
        to: usize,
    ) -> core::result::Result<Outcome, No> {
        self.receive_over(from, index, to, &channel_id(to, from, 0))
    }

    /// The same, proven on a channel of the carrier's choosing.
    pub fn receive_over(
        &mut self,
        from: usize,
        index: usize,
        to: usize,
        channel: &ChannelId,
    ) -> core::result::Result<Outcome, No> {
        let msg = self.nodes[from].outbox[index].clone();
        self.nodes[to].receive(&msg, channel, &msg.body)
    }

    /// The same, with a body of the carrier's choosing.
    pub fn receive_with(
        &mut self,
        from: usize,
        index: usize,
        to: usize,
        body: &[u8],
    ) -> core::result::Result<Outcome, No> {
        let msg = self.nodes[from].outbox[index].clone();
        self.nodes[to].receive(&msg, &channel_id(to, from, 0), body)
    }

    /// Message `index` of chain `from`'s log is VOIDED on chain `to`, on
    /// its channel 0 for `from`. The notice's place in `to`'s log.
    pub fn void(
        &mut self,
        from: usize,
        index: usize,
        to: usize,
    ) -> core::result::Result<usize, RelayNo> {
        let msg = self.nodes[from].outbox[index].clone();
        self.nodes[to].void(&msg, &channel_id(to, from, 0))
    }

    /// Whether a transfer is still ON ITS WAY: from when it is sent until
    /// it is applied where it is for, or refunded where it came from.
    /// Expired and not voided, voided and its notice not yet carried, the
    /// void recorded at home and not yet refunded: all on its way.
    pub fn on_its_way(&self, msg: &Msg) -> bool {
        let (from, to) = (
            &self.nodes[self.index_of(&msg.from_chain)],
            &self.nodes[self.index_of(&msg.to_chain)],
        );
        !to.applied.contains(&(msg.from_chain, msg.seq)) && !from.refunded(&msg.to_chain, msg.seq)
    }

    /// Carries every message of `from` for `to` that relay there has not
    /// processed; what became of each.
    pub fn carry_all(&mut self, from: usize, to: usize) -> Vec<core::result::Result<Outcome, No>> {
        let id = self.nodes[to].id;
        let channel = channel_id(to, from, 0);
        let pending: Vec<usize> = self.nodes[from]
            .outbox
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.to_chain == id && !self.nodes[to].processed.contains_key(&(channel, m.seq))
            })
            .map(|(i, _)| i)
            .collect();
        pending
            .into_iter()
            .map(|i| self.receive(from, i, to))
            .collect()
    }

    /// The wrapped token on chain `on` of token `token` of chain `home`.
    pub fn wrapped_on(&self, on: usize, home: usize, token: Tid) -> Option<Tid> {
        self.nodes[on]
            .wrapped
            .get(&(self.nodes[home].id, token))
            .copied()
    }

    /// The four quantities of the invariant, for a token of chain `home`
    /// and the foreign chain `b`: (vault for b, wrapped supply on b, on
    /// its way to b, on its way from b).
    pub fn quantities(
        &self,
        home: usize,
        token: Tid,
        b: usize,
    ) -> (Amount, Amount, Amount, Amount) {
        let (h, f) = (&self.nodes[home], &self.nodes[b]);
        let vault = h.locked(token, &f.id);
        let supply = self.wrapped_on(b, home, token).map_or(0, |w| f.supply(w));
        let mut to_b = 0;
        for m in h
            .outbox
            .iter()
            .filter(|m| m.to_chain == f.id && m.from_service == BRIDGE && self.on_its_way(m))
        {
            if let Some(BridgePayload::Lock(lock)) = payload::unpack(&m.body) {
                if lock.token.token == token {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for m in f
            .outbox
            .iter()
            .filter(|m| m.to_chain == h.id && m.from_service == BRIDGE && self.on_its_way(m))
        {
            if let Some(BridgePayload::Return(ret)) = payload::unpack(&m.body) {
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
