//! WHAT ONLY A FORGED OR MISDELIVERED MESSAGE CAN SHOW, on tester chains
//! with the real token service and a STAND-IN for `relay` on the account
//! `relay` (`../test/relay`), which puts whatever message a test gives it
//! into its inbox, on whatever channel: the faulty producers of another
//! chain, a false channel, a message delivered on two channels, a sender
//! that is not bridge, bytes that are no message, a token said to arrive
//! from a chain that is not its home, a Return for more than was sent, a
//! chain whose id was ground to share a vault's tag, and an inbox filled
//! with junk.
//!
//! Each such row is PUT IN THE INBOX and the bridge's `receive` is
//! called: it answers dropped or held (never fails), the reason's number
//! is what the bridge's own query said it would be, and nothing moved.
//!
//! Everything two honest chains can show (both flows, the endorsed-only
//! rule with a real endorsement, sending back, the pool) is in
//! `real_tests.rs`, through the real relay.
//!
//! After every step THE INVARIANT: vault for B = wrapped supply on B + on
//! its way to B + on its way from B.

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::{reason, KIND_DEPOSIT};
use bridge_test_relay::Wrapper as Relay;
use psibase::services::token_types::Precision;
use psibase::*;
use tokens::Address;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

/// The outcomes of `receive` and `apply`, by number.
const NOTHING: u8 = 0;
const APPLIED: u8 = 1;
const HELD: u8 = 2;
const DROPPED: u8 = 3;
const SENT_BACK: u8 = 4;

fn alice() -> AccountNumber {
    account!("alice")
}
fn bob() -> AccountNumber {
    account!("bob")
}
fn mallory() -> AccountNumber {
    account!("mallory")
}
fn issuer() -> AccountNumber {
    account!("mint")
}

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

/// The id a test gives chain `n`, and the id of the channel chain `on`
/// holds for chain `of` (variant 0: the one its producers endorse).
fn id(n: usize) -> Checksum256 {
    [n as u8 + 1; 32]
}
fn ch(on: usize, of: usize, variant: u8) -> Checksum256 {
    let mut channel = [0u8; 32];
    channel[..4].copy_from_slice(&[0xc0, on as u8, of as u8, variant]);
    channel
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn deposit(account: AccountNumber) -> Address {
    Address { trustee: BRIDGE, beneficiary: account, kind: KIND_DEPOSIT, tag: String::new() }
}

/// A refusal as the refusing service worded it: the tester names the
/// service before it.
fn plain(error: String) -> String {
    match error.split_once("' aborted with message: ") {
        Some((service, message)) if service.starts_with("service '") => message.to_string(),
        _ => error,
    }
}

/// One transaction of several actions; the refusal's message if it fails.
fn tx(chain: &Chain, actions: Vec<Action>) -> Result<(), String> {
    let mut trx = Transaction { tapos: Default::default(), actions, claims: vec![] };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction { transaction: psio::pssz::Nested::new(&trx).unwrap(), proofs: Default::default(), subjectiveData: None });
    chain.start_block();
    match trace.error_text().map(plain) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// A message as it lies in a sending chain's log, or as its producers forged it.
#[derive(Debug, Clone)]
struct Msg {
    from: Checksum256,
    to: Checksum256,
    seq: u64,
    from_service: AccountNumber,
    payload: Vec<u8>,
}

/// What the bridge's query says of a row that waits: what `receive` would
/// do with it, and the reason's number.
type Would = (String, u8);

/// Tester chains, each with tokens, the bridge and the stand-in relay,
/// every two connected by two channels each way.
struct Net {
    chains: Vec<Chain>,
    /// Each chain's own tokens that were sent somewhere.
    tokens: Vec<Vec<u32>>,
}

impl Net {
    /// `endorsed`: whether each chain's producers endorse channel 0 for every other.
    fn new(first: Chain, count: usize, endorsed: bool) -> Result<Net, psibase::Error> {
        for account in [alice(), bob(), mallory(), issuer()] {
            first.new_account(account)?;
        }
        let mut chains = vec![first];
        for _ in 1..count {
            let next = chains[0].fork();
            chains.push(next);
        }
        for (n, chain) in chains.iter().enumerate() {
            let relay = Relay::push(chain);
            relay.setup(id(n)).get()?;
            for of in (0..count).filter(|of| *of != n) {
                for variant in [0, 1] {
                    relay.register(ch(n, of, variant), id(of)).get()?;
                }
                if endorsed {
                    relay.endorse(ch(n, of, 0)).get()?;
                }
            }
        }
        Ok(Net { tokens: vec![Vec::new(); count], chains })
    }

    /// A token of chain `on` with these settings, 1000.00 to alice and to
    /// bob, who accept it and let it land.
    fn new_token(&self, on: usize, settings: u8) -> u32 {
        let chain = &self.chains[on];
        let t = tokens::Wrapper::push_from(chain, issuer());
        let token = t.createWith(Precision::new(2).unwrap(), 1_000_000_000.into(), settings, 0).get().unwrap();
        t.mint(token, 300_000.into(), memo("")).get().unwrap();
        for account in [alice(), bob()] {
            let a = tokens::Wrapper::push_from(chain, account);
            a.accept(token).get().unwrap();
            a.setState(token, 1).get().unwrap();
            t.transfer(token, Address::own(issuer()), Address::own(account), 100_000.into(), memo(""), vec![], 0, 0).get().unwrap();
        }
        token
    }

    /// A token of chain `on` with these settings, opened to deposits at the bridge.
    fn opened_token(&mut self, on: usize, settings: u8) -> u32 {
        let token = self.new_token(on, settings);
        Wrapper::push_from(&self.chains[on], alice()).open(token).get().unwrap();
        self.tokens[on].push(token);
        token
    }

    /// A token of chain `on` that can be sent (and never frozen).
    fn home_token(&mut self, on: usize) -> u32 {
        self.opened_token(on, bridge_core::WRAPPED_FLAGS)
    }

    fn in_deposit(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on], account).getEscrow(token, deposit(account)).get().unwrap().amount.value
    }

    // The bridge's queries, as another chain's page reads them.
    fn query(&self, on: usize, body: &str) -> serde_json::Value {
        let reply: serde_json::Value = self.chains[on].graphql(BRIDGE, &format!("query {{ {body} }}")).unwrap();
        assert!(reply.get("errors").is_none(), "{body}: {reply}");
        reply["data"].clone()
    }
    fn locked(&self, on: usize, token: u32, of: usize) -> u64 {
        let data = self.query(on, &format!(r#"vault(token: {token}, chain: "{}")"#, hex(&id(of))));
        data["vault"].as_str().unwrap().parse().unwrap()
    }
    fn wrapped(&self, on: usize, home: usize, token: u32) -> Option<u32> {
        let data = self.query(on, &format!(r#"wrapped(homeChain: "{}", homeToken: {token})"#, hex(&id(home))));
        data["wrapped"].as_u64().map(|token| token as u32)
    }
    /// A wrapped token's supply as the invariant means it.
    fn supply(&self, on: usize, token: u32) -> u64 {
        self.query(on, &format!("supply(localToken: {token})"))["supply"].as_str().expect("a wrapped token").parse().unwrap()
    }
    /// What waits for the bridge in the inbox on a channel (the stand-in
    /// lists it): each number with what the bridge's query says `receive`
    /// would do with it now.
    fn waiting(&self, on: usize, channel: Checksum256) -> Vec<(u64, Would)> {
        let rows = Relay::push(&self.chains[on]).inbox(channel, BRIDGE).get().unwrap();
        rows.into_iter()
            .map(|row| {
                let judged = self.query(on, &format!(r#"judged(channel: "{}", fromService: "{}", payload: "{}") {{ would reason why }}"#, hex(&channel), row.fromService, hex(&row.payload)))["judged"].clone();
                let why = judged["reason"].as_u64().unwrap() as u8;
                assert_eq!(judged["why"], if why == 0 { "" } else { reason::words(why) });
                (row.seq, (judged["would"].as_str().unwrap().to_string(), why))
            })
            .collect()
    }
    /// What the bridge holds from a channel: each number with its reason.
    fn held(&self, on: usize, channel: Checksum256) -> Vec<(u64, u8)> {
        let rows = self.query(on, &format!(r#"held(channel: "{}") {{ seq reason why }}"#, hex(&channel)))["held"].clone();
        rows.as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let why = m["reason"].as_u64().unwrap() as u8;
                assert_eq!(m["why"], reason::words(why));
                (m["seq"].as_str().unwrap().parse().unwrap(), why)
            })
            .collect()
    }

    /// The user's ONE TRANSACTION on the sending chain: into the deposit, and `send`.
    fn deposit_and_send(&self, on: usize, user: AccountNumber, token: u32, amount: u64, to: usize, receiver: AccountNumber) -> Result<u64, String> {
        let before = self.sent(on, to).len() as u64;
        tx(
            &self.chains[on],
            vec![
                tokens::Wrapper::pack_from(user).transfer(token, Address::own(user), deposit(user), amount.into(), memo("to send"), vec![], 0, 0),
                Wrapper::pack_from(user).send(token, amount.into(), id(to), receiver, 1),
            ],
        )?;
        Ok(before)
    }

    /// `send` alone, out of what is in the deposit already.
    fn send(&self, on: usize, user: AccountNumber, token: u32, amount: u64, to: usize, receiver: AccountNumber) -> Result<u64, String> {
        let sent = Wrapper::push_from(&self.chains[on], user).send(token, amount.into(), id(to), receiver, 1);
        match sent.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(sent.get().unwrap()),
        }
    }

    /// The messages chain `from` sent to chain `to`, in order.
    fn sent(&self, from: usize, to: usize) -> Vec<Msg> {
        let relay = Relay::push(&self.chains[from]);
        let mut out = Vec::new();
        while let Some(m) = relay.sentMessage(id(to), out.len() as u64).get().unwrap() {
            out.push(Msg { from: id(from), to: m.toChain, seq: m.seq, from_service: m.fromService, payload: m.payload });
        }
        out
    }

    /// THE CARRIER, or another chain's producers: hands a message to
    /// chain `to`'s relay as proven on `channel`. Relay's answer for it
    /// (0 delivered: it waits in the inbox; 1 already delivered on that
    /// channel; 2 left out, the inbox being full), or its refusal.
    fn deliver(&self, to: usize, msg: &Msg, channel: Checksum256) -> Result<u8, String> {
        let done = Relay::push_from(&self.chains[to], mallory()).deliver(channel, msg.from, msg.to, msg.seq, msg.from_service, BRIDGE, msg.payload.clone());
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(done.get().unwrap()),
        }
    }

    /// THE BRIDGE'S `receive`, called by anybody. It never fails.
    fn receive(&self, on: usize, channel: Checksum256, seq: u64) -> u8 {
        Wrapper::push_from(&self.chains[on], mallory()).receive(channel, seq).get().expect("receive ends without failing")
    }
    /// THE BRIDGE'S `apply`, likewise.
    fn apply(&self, on: usize, channel: Checksum256, seq: u64) -> u8 {
        Wrapper::push_from(&self.chains[on], mallory()).apply(channel, seq).get().expect("apply ends without failing")
    }

    /// PUT IN THE INBOX AND RECEIVED: what the bridge's query said
    /// `receive` would do with the row, and what `receive` answered.
    #[track_caller]
    fn put(&self, to: usize, msg: &Msg, channel: Checksum256) -> (Would, u8) {
        assert_eq!(self.deliver(to, msg, channel), Ok(relay::outcome::DELIVERED));
        let would = self.waiting(to, channel).into_iter().find(|(seq, _)| *seq == msg.seq).expect("it waits in the inbox").1;
        let outcome = self.receive(to, channel, msg.seq);
        // Taken means gone from relay's inbox.
        assert_eq!(self.waiting(to, channel).iter().any(|(seq, _)| *seq == msg.seq), outcome == NOTHING);
        (would, outcome)
    }

    /// Carries message `seq` of `from` to `to`, on `to`'s channel 0 for
    /// `from`, and has it received: what `receive` answered.
    fn carry(&self, from: usize, seq: u64, to: usize) -> u8 {
        let channel = ch(to, from, 0);
        self.deliver(to, &self.sent(from, to)[seq as usize], channel).unwrap();
        self.receive(to, channel, seq)
    }

    fn take_out(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        let amount = self.in_deposit(on, account, token);
        let t = tokens::Wrapper::push_from(&self.chains[on], account);
        t.accept(token).get().unwrap();
        t.transfer(token, deposit(account), Address::own(account), amount.into(), memo(""), vec![], 0, 0).get().unwrap();
        amount
    }

    /// Whether a real message is no longer on its way: taken by the
    /// bridge on the endorsed channel of where it is for, and not held.
    fn finished(&self, to: usize, from: usize, msg: &Msg) -> bool {
        let relay = Relay::push(&self.chains[to]);
        let Some(channel) = relay.endorsed(id(from)).get().unwrap() else { return false };
        relay.delivered(channel, msg.seq).get().unwrap() && relay.inboxRow(channel, BRIDGE, msg.seq).get().unwrap().is_none() && !self.held(to, channel).iter().any(|(seq, _)| *seq == msg.seq)
    }

    /// (vault for b, wrapped supply on b, on its way to b, on its way from b).
    fn quantities(&self, home: usize, token: u32, b: usize) -> (u64, u64, u64, u64) {
        let vault = self.locked(home, token, b);
        let supply = self.wrapped(b, home, token).map_or(0, |wrapped| self.supply(b, wrapped));
        let mut to_b = 0;
        for m in self.sent(home, b).iter().filter(|m| !self.finished(b, home, m)) {
            if let Some(BridgePayload::Lock(lock)) = payload::unpack(&m.payload) {
                if lock.token.token == token {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for m in self.sent(b, home).iter().filter(|m| !self.finished(home, b, m)) {
            if let Some(BridgePayload::Return(ret)) = payload::unpack(&m.payload) {
                if ret.token.home == id(home) && ret.token.token == token {
                    from_b += ret.amount;
                }
            }
        }
        (vault, supply, to_b, from_b)
    }

    /// THE INVARIANT, for every home token sent and every foreign chain.
    #[track_caller]
    fn check(&self) {
        for home in 0..self.chains.len() {
            for &token in &self.tokens[home] {
                for b in (0..self.chains.len()).filter(|b| *b != home) {
                    let (vault, supply, to_b, from_b) = self.quantities(home, token, b);
                    assert_eq!(vault, supply + to_b + from_b, "chain {home} token {token}, foreign chain {b}: vault {vault} != wrapped supply {supply} + on its way there {to_b} + on its way back {from_b}");
                }
            }
        }
    }
}

fn lock_of(home: usize, token: u32, amount: u64, receiver: AccountNumber, sender: Option<AccountNumber>) -> Lock {
    Lock { token: TokenRef { home: id(home), token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver: receiver.value, sender: sender.map(|s| s.value) }
}

fn lock_bytes(home: usize, token: u32, amount: u64, receiver: AccountNumber) -> Vec<u8> {
    payload::pack(&BridgePayload::Lock(lock_of(home, token, amount, receiver, None))).unwrap()
}

fn return_bytes(home: usize, token: u32, amount: u64, receiver: AccountNumber) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: id(home), token }, amount, receiver: receiver.value, sender: None })).unwrap()
}

/// A message the producers of chain `from` forged: never sent by its
/// bridge. (Its number is one no real message of the test has: relay
/// marks a number once on a channel.)
fn forged(from: usize, to: usize, seq: u64, payload: Vec<u8>) -> Msg {
    Msg { from: id(from), to: id(to), seq, from_service: BRIDGE, payload }
}

fn dropped(why: u8) -> (Would, u8) {
    (("dropped".to_string(), why), DROPPED)
}
fn held(why: u8) -> (Would, u8) {
    (("held".to_string(), why), HELD)
}
fn applied() -> (Would, u8) {
    (("applied".to_string(), 0), APPLIED)
}

// ---- what a forged or misdelivered message would do ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn attack_a_token_cannot_be_forged_over_a_false_channel_and_sent_home_into_the_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), APPLIED);
    let real = net.wrapped(B, A, t).unwrap();

    // MALLORY holds a channel of her own on B for chain A's id (channel
    // 1), and has a Lock of A's token for herself proven on it. Relay
    // puts it in the bridge's inbox. Were it minted, she would send it
    // home, B's honest bridge would send a true Return, and A would pay
    // her out of the vault behind bob's token.
    let forgery = forged(A, B, 50, lock_bytes(A, t, 1000, mallory()));
    // The bridge takes it and DROPS it.
    assert_eq!(net.put(B, &forgery, ch(B, A, 1)), dropped(reason::WRONG_CHANNEL));
    // Nothing was minted, so she has nothing to send home, and no Return leaves B.
    assert_eq!(net.supply(B, real), 1000);
    assert_eq!(net.in_deposit(B, mallory(), real), 0);
    assert_eq!(net.send(B, mallory(), real, 1000, A, mallory()), Err("insufficient balance".into()));
    assert!(net.sent(B, A).is_empty());
    // The same the other way: a Return proven on a false channel for B takes nothing from the vault.
    let forgery = forged(B, A, 50, return_bytes(A, t, 1000, mallory()));
    assert_eq!(net.put(A, &forgery, ch(A, B, 1)), dropped(reason::WRONG_CHANNEL));
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();
    // Bob's wrapped token still goes home in full.
    net.send(B, bob(), real, 1000, A, bob()).unwrap();
    assert_eq!(net.carry(B, 0, A), APPLIED);
    assert_eq!(net.in_deposit(A, bob(), t), 1000);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn attack_one_message_delivered_on_two_channels_of_one_chain_id_counts_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // B holds two channels for chain A's id. Relay marks a delivery per
    // channel, so a real message waits for the bridge once on EACH.
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    net.deposit_and_send(A, alice(), t, 30, B, bob()).unwrap();
    let locks = net.sent(A, B);
    assert_eq!(net.put(B, &locks[0], ch(B, A, 0)), applied());
    // The same real Lock on the second channel: relay has no mark for it
    // there, so it waits there too. The bridge drops it.
    assert_eq!(Relay::push(&net.chains[B]).delivered(ch(B, A, 1), 0).get()?, false);
    assert_eq!(net.put(B, &locks[0], ch(B, A, 1)), dropped(reason::WRONG_CHANNEL));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.supply(B, wt), 500);
    // In the other order.
    assert_eq!(net.put(B, &locks[1], ch(B, A, 1)), dropped(reason::WRONG_CHANNEL));
    assert_eq!(net.put(B, &locks[1], ch(B, A, 0)), applied());
    // Delivered again on either: relay skips it, and a receive takes nothing.
    for variant in [0, 1] {
        assert_eq!(net.deliver(B, &locks[1], ch(B, A, variant)), Ok(relay::outcome::ALREADY));
        assert_eq!(net.receive(B, ch(B, A, variant), 1), NOTHING);
    }
    assert_eq!(net.supply(B, wt), 530);
    net.check();

    // A Return at home: released once, on the endorsed channel.
    net.send(B, bob(), wt, 200, A, alice()).unwrap();
    let ret = net.sent(B, A)[0].clone();
    assert_eq!(net.put(A, &ret, ch(A, B, 0)), applied());
    assert_eq!(net.put(A, &ret, ch(A, B, 1)), dropped(reason::WRONG_CHANNEL));
    assert_eq!((net.locked(A, t, B), net.in_deposit(A, alice(), t)), (330, 200));
    net.check();

    // And the endorsement cannot move to the second channel.
    let again = Relay::push(&net.chains[B]).endorse(ch(B, A, 1));
    assert_eq!(again.trace.error_text().map(plain).as_deref(), Some("a channel of that chain is already endorsed"));
    assert_eq!(net.supply(B, wt), 330);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn every_reason_a_forged_message_is_dropped_for_with_its_number(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // A is the home of `t`; B has its wrapped form; C is a third chain.
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), APPLIED);
    let wt = net.wrapped(B, A, t).unwrap();
    let (on_b, on_a) = (ch(B, A, 0), ch(A, B, 0));
    let lock_with = |change: &dyn Fn(&mut Lock)| {
        let mut lock = lock_of(A, t, 5, bob(), Some(alice()));
        change(&mut lock);
        payload::pack(&BridgePayload::Lock(lock)).unwrap()
    };
    let mut not_bridge = forged(A, B, 101, lock_bytes(A, t, 5, bob()));
    not_bridge.from_service = mallory();
    // (chain, message, channel, the reason)
    let cases: Vec<(usize, Msg, Checksum256, u8)> = vec![
        // Some other service of chain A sent it.
        (B, not_bridge, on_b, reason::NOT_BRIDGE),
        (B, forged(A, B, 102, lock_bytes(A, t, 5, bob())), ch(B, A, 1), reason::WRONG_CHANNEL),
        // Bytes that say they are a Lock and are not; nothing at all; a cut message.
        (B, forged(A, B, 103, vec![0, 1, 2, 3]), on_b, reason::MALFORMED),
        (B, forged(A, B, 113, vec![]), on_b, reason::MALFORMED),
        (B, forged(A, B, 123, lock_bytes(A, t, 5, bob())[..40].to_vec()), on_b, reason::MALFORMED),
        (B, forged(A, B, 104, lock_with(&|l| l.amount = 0)), on_b, reason::ZERO_AMOUNT),
        (B, forged(A, B, 105, lock_with(&|l| l.receiver = 0)), on_b, reason::NO_RECEIVER),
        // Chain C says a token of chain A is on its way to B.
        (B, forged(C, B, 106, lock_bytes(A, t, 500, bob())), ch(B, C, 0), reason::LOCK_NOT_FROM_HOME),
        // A Return of A's token delivered to B, which is not its home.
        (B, forged(C, B, 107, return_bytes(A, t, 100, bob())), ch(B, C, 0), reason::RETURN_NOT_HOME),
        // A Return naming B's wrapped token as if it were B's own; and one naming no token.
        (B, forged(C, B, 108, return_bytes(B, wt, 100, bob())), ch(B, C, 0), reason::NOT_A_HOME_TOKEN),
        (A, forged(B, A, 118, return_bytes(A, 999, 5, bob())), on_a, reason::NOT_A_HOME_TOKEN),
        (B, forged(A, B, 109, lock_with(&|l| l.precision = 9)), on_b, reason::BAD_PRECISION),
        // More than the wrapped token can ever be issued.
        (B, forged(A, B, 110, lock_with(&|l| l.amount = 1_000_000_000)), on_b, reason::PAST_MAXIMUM),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (on, msg, channel, why) in cases {
        assert_eq!(net.put(on, &msg, channel), dropped(why), "{}", reason::words(why));
        seen.insert(why);
        // Gone: not held, and never taken again.
        assert!(net.held(on, channel).is_empty());
        assert_eq!((net.receive(on, channel, msg.seq), net.apply(on, channel, msg.seq)), (NOTHING, NOTHING));
        // Nothing moved.
        assert_eq!((net.supply(B, wt), net.in_deposit(B, bob(), wt), net.locked(A, t, B), net.in_deposit(A, bob(), t)), (1000, 1000, 1000, 0));
        net.check();
    }
    // Every reason for dropping but the one a ground chain id needs (the next test).
    assert_eq!(seen.into_iter().collect::<Vec<u8>>(), (1..=10).collect::<Vec<u8>>());
    assert_eq!(net.query(B, "wrappedTokens { token }")["wrappedTokens"].as_array().unwrap().len(), 1, "no forged Lock made a token");
    // None of it used a real message's number: the next real one is applied.
    net.deposit_and_send(A, alice(), t, 5, B, bob()).unwrap();
    assert_eq!(net.carry(A, 1, B), APPLIED);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_chain_whose_id_shares_a_vaults_16_bytes_is_refused(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // Chain C's id was ground to share its first 16 bytes with chain B's;
    // A's producers endorsed a channel for each.
    let mut net = Net::new(chain, 2, true)?;
    let mut twin = id(B);
    twin[16..].copy_from_slice(&[0x77; 16]);
    let twin_channel = [0xdd; 32];
    let relay = Relay::push(&net.chains[A]);
    relay.register(twin_channel, twin).get()?;
    relay.endorse(twin_channel).get()?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 900, B, bob()).unwrap();
    // No send to the twin: it would lock into B's vault.
    let sent = tx(
        &net.chains[A],
        vec![
            tokens::Wrapper::pack_from(alice()).transfer(t, Address::own(alice()), deposit(alice()), 5.into(), memo(""), vec![], 0, 0),
            Wrapper::pack_from(alice()).send(t, 5.into(), twin, bob(), 1),
        ],
    );
    assert_eq!(sent, Err("another chain already uses this vault".into()));
    // And the twin's producers cannot have a Return paid out of it: dropped.
    let forgery = Msg { from: twin, to: id(A), seq: 100, from_service: BRIDGE, payload: return_bytes(A, t, 900, mallory()) };
    assert_eq!(net.put(A, &forgery, twin_channel), dropped(reason::VAULT_TAKEN));
    assert_eq!((net.locked(A, t, B), net.in_deposit(A, mallory(), t)), (900, 0));
    let twin_vault = net.query(A, &format!(r#"vault(token: {t}, chain: "{}")"#, hex(&twin)));
    assert_eq!(twin_vault["vault"], "0", "nothing is locked for the twin");
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_a_return_from_b_is_held_when_the_vault_for_b_is_short_and_applied_once_it_covers_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // BR-R3: chain B's producers are faulty and forge messages.
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    let u = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 300, B, bob()).unwrap();
    net.deposit_and_send(A, alice(), t, 5000, C, bob()).unwrap();
    assert_eq!((net.carry(A, 0, B), net.carry(A, 0, C)), (APPLIED, APPLIED));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (300, 5000));
    let from_b = ch(A, B, 0);

    // More than was ever sent to B: HELD, though A holds 5000 more for C.
    assert_eq!(net.put(A, &forged(B, A, 100, return_bytes(A, t, 301, mallory())), from_b), held(reason::VAULT_SHORT));
    // A token B was never sent.
    assert_eq!(net.put(A, &forged(B, A, 101, return_bytes(A, u, 1, mallory())), from_b), held(reason::VAULT_SHORT));
    assert_eq!(net.held(A, from_b), [(100, reason::VAULT_SHORT), (101, reason::VAULT_SHORT)]);
    assert!(net.waiting(A, from_b).is_empty(), "what is held is the bridge's own: relay's inbox is empty");
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (300, 5000));
    net.check();
    // What the held rows say, for a page.
    let seen = net.query(A, &format!(r#"held(channel: "{}") {{ seq kind homeChain homeToken token amount receiver sender }}"#, hex(&from_b)))["held"][0].clone();
    assert_eq!(seen, serde_json::json!({ "seq": "100", "kind": "return", "homeChain": hex(&id(A)), "homeToken": t, "token": t, "amount": "301", "receiver": "mallory", "sender": null }));

    // All that was sent to B: that much its producers can take, and no more.
    assert_eq!(net.put(A, &forged(B, A, 102, return_bytes(A, t, 300, mallory())), from_b), applied());
    assert_eq!(net.put(A, &forged(B, A, 103, return_bytes(A, t, 1, mallory())), from_b), held(reason::VAULT_SHORT));
    // Trying a held one again takes nothing from C's vault: it stays held.
    for seq in [100, 101, 103] {
        assert_eq!(net.apply(A, from_b, seq), HELD);
    }
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (0, 5000));
    assert_eq!(net.in_deposit(A, mallory(), t), 300);
    // Chain C is whole.
    let (vault, supply, to_c, from_c) = net.quantities(A, t, C);
    assert_eq!((vault, supply + to_c + from_c), (5000, 5000));
    // And B's forgery cannot be proven on the channel for C: relay's own refusal.
    assert_eq!(net.deliver(A, &forged(B, A, 104, return_bytes(A, t, 1, mallory())), ch(A, C, 0)), Err("a message is not from the channel's chain".into()));

    // HELD, THEN APPLIED: once the vault for B covers one, anybody's `apply` applies it, once.
    net.deposit_and_send(A, alice(), t, 1, B, bob()).unwrap();
    assert_eq!(net.apply(A, from_b, 103), APPLIED);
    assert_eq!(net.apply(A, from_b, 103), NOTHING);
    assert_eq!((net.locked(A, t, B), net.in_deposit(A, mallory(), t)), (0, 301));
    assert_eq!(net.held(A, from_b), [(100, reason::VAULT_SHORT), (101, reason::VAULT_SHORT)]);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn an_unknown_alternative_and_a_frozen_vault_hold_a_message_and_nobody_is_bounced(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    // A token its issuer can still freeze (and can neither take back nor cancel).
    let f = net.opened_token(A, bridge_core::HOME_TOKEN_MUST);
    net.deposit_and_send(A, alice(), f, 300, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), APPLIED);
    let wt = net.wrapped(B, A, f).unwrap();
    let (on_a, on_b) = (ch(A, B, 0), ch(B, A, 0));

    // AN ALTERNATIVE THIS VERSION CANNOT READ: held for one that can, and stays held.
    let mut unknown = lock_bytes(A, f, 5, bob());
    unknown[0] = 2;
    assert_eq!(net.put(B, &forged(A, B, 100, unknown), on_b), held(reason::UNKNOWN_ALTERNATIVE));
    assert_eq!(net.put(B, &forged(A, B, 101, vec![0xaa; 30]), on_b), held(reason::UNKNOWN_ALTERNATIVE));
    assert_eq!((net.apply(B, on_b, 100), net.apply(B, on_b, 101)), (HELD, HELD));
    assert_eq!(net.held(B, on_b), [(100, reason::UNKNOWN_ALTERNATIVE), (101, reason::UNKNOWN_ALTERNATIVE)]);
    net.check();

    // THE VAULT IS FROZEN by the token's issuer: bob's real Return is held, not lost.
    let vault = Address { trustee: BRIDGE, beneficiary: BRIDGE, kind: bridge_core::KIND_VAULT, tag: hex(&id(B)[..16]) };
    tokens::Wrapper::push_from(&net.chains[A], issuer()).freeze(f, vault.clone(), true).get()?;
    net.send(B, bob(), wt, 100, A, alice()).unwrap();
    let ret = net.sent(B, A)[0].clone();
    assert_eq!(net.put(A, &ret, on_a), held(reason::FROZEN));
    assert_eq!(net.quantities(A, f, B), (300, 200, 0, 100), "held, it is still on its way");
    net.check();
    assert_eq!(net.apply(A, on_a, 0), HELD);
    tokens::Wrapper::push_from(&net.chains[A], issuer()).freeze(f, vault, false).get()?;
    assert_eq!(net.apply(A, on_a, 0), APPLIED);
    assert_eq!((net.in_deposit(A, alice(), f), net.quantities(A, f, B)), (100, (200, 200, 0, 0)));
    assert!(net.held(A, on_a).is_empty());
    net.check();

    // A FORGED LOCK FOR NOBODY, FROM NOBODY: sent back once (B's producers
    // are not the forger here: A's are), and its answer, whose receiver
    // does not exist at home and which names nobody to go back to, is
    // HELD there. Nothing bounces between the chains.
    let nobody = account!("nobody");
    let made_up = account!("madeup");
    let lock = payload::pack(&BridgePayload::Lock(lock_of(A, f, 10, nobody, Some(made_up)))).unwrap();
    assert_eq!(net.put(B, &forged(A, B, 102, lock), on_b), (("sent-back".to_string(), 0), SENT_BACK));
    assert_eq!((net.supply(B, wt), net.sent(B, A).len()), (200, 2), "nothing was minted; an answer left B");
    let answer = net.sent(B, A)[1].clone();
    assert_eq!(payload::unpack(&answer.payload), Some(BridgePayload::Return(Return { token: TokenRef { home: id(A), token: f }, amount: 10, receiver: made_up.value, sender: None })));
    assert_eq!(net.put(A, &answer, on_a), held(reason::NO_WAY_BACK));
    assert_eq!(net.sent(A, B).len(), 1, "an answer is never answered");
    // With no sender, or a sender of 0, it is held where it arrived.
    for (seq, sender) in [(103, None), (104, Some(AccountNumber::new(0)))] {
        let lock = payload::pack(&BridgePayload::Lock(lock_of(A, f, 10, nobody, sender))).unwrap();
        assert_eq!(net.put(B, &forged(A, B, seq, lock), on_b), held(reason::NO_WAY_BACK));
    }
    assert_eq!(net.sent(B, A).len(), 2);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_full_inbox_is_emptied_by_receive_alone_and_the_next_transfer_goes_through(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    let on_b = ch(B, A, 0);
    // The bridge's inbox on B takes four on a channel (its own to set: `relay.setInboxLimit`).
    Relay::push_from(&net.chains[B], BRIDGE).setInboxLimit(4).get()?;
    let nobody = account!("nobody");
    // DUST: mallory... has none of the token; bob really sends 1 to an account that does not exist, twice.
    for _ in 0..2 {
        net.deposit_and_send(A, bob(), t, 1, B, nobody).unwrap();
    }
    let dust = net.sent(A, B);
    // JUNK, A's producers' doing: a Lock for nothing, and one from another service.
    let mut other = forged(A, B, 101, lock_bytes(A, t, 5, bob()));
    other.from_service = mallory();
    let junk = [forged(A, B, 100, payload::pack(&BridgePayload::Lock(lock_of(A, t, 0, bob(), None))).unwrap()), other];
    for msg in dust.iter().chain(&junk) {
        assert_eq!(net.deliver(B, msg, on_b), Ok(relay::outcome::DELIVERED));
    }
    assert_eq!(Relay::push(&net.chains[B]).waiting(on_b, BRIDGE).get()?, 4);

    // THE INBOX IS FULL. Alice's real transfer is left out: not marked,
    // nothing kept. It stays locked, on its way.
    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    let real = net.sent(A, B)[2].clone();
    for _ in 0..2 {
        assert_eq!(net.deliver(B, &real, on_b), Ok(relay::outcome::INBOX_FULL));
    }
    assert_eq!(Relay::push(&net.chains[B]).delivered(on_b, 2).get()?, false);
    assert_eq!(net.receive(B, on_b, 2), NOTHING);
    assert_eq!(net.quantities(A, t, B), (502, 0, 502, 0));
    net.check();

    // ANYONE EMPTIES IT, with `receive` alone on every waiting row. None fails.
    let rows = net.waiting(B, on_b);
    assert_eq!(
        rows,
        [(0, ("sent-back".to_string(), 0)), (1, ("sent-back".to_string(), 0)), (100, ("dropped".to_string(), reason::ZERO_AMOUNT)), (101, ("dropped".to_string(), reason::NOT_BRIDGE))]
    );
    let outcomes: Vec<u8> = rows.iter().map(|(seq, _)| net.receive(B, on_b, *seq)).collect();
    assert_eq!(outcomes, [SENT_BACK, SENT_BACK, DROPPED, DROPPED]);
    assert_eq!(Relay::push(&net.chains[B]).waiting(on_b, BRIDGE).get()?, 0);
    assert!(net.held(B, on_b).is_empty() && net.waiting(B, on_b).is_empty(), "no row is left anywhere");
    assert_eq!(net.wrapped(B, A, t), None, "the dust made no token");
    assert_eq!(net.sent(B, A).len(), 2, "each dust Lock is on its way back to its sender");

    // The next real transfer is delivered, and applied.
    assert_eq!(net.deliver(B, &real, on_b), Ok(relay::outcome::DELIVERED));
    assert_eq!(net.receive(B, on_b, 2), APPLIED);
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!((net.supply(B, wt), net.in_deposit(B, bob(), wt)), (500, 500));
    // The dust comes home to its sender's deposit when somebody carries it.
    assert_eq!((net.carry(B, 0, A), net.carry(B, 1, A)), (APPLIED, APPLIED));
    assert_eq!((net.in_deposit(A, bob(), t), net.locked(A, t, B)), (2, 500));
    Ok(())
}
