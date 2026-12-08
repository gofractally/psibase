//! WHAT ONLY A FORGED OR MISDELIVERED MESSAGE CAN SHOW, on tester chains
//! with the real token service and a STAND-IN for `relay` on the account
//! `relay` (`../test/relay`), which hands on whatever message a test gives
//! it, on whatever channel: the faulty producers of another chain, a false
//! channel, a message delivered on two channels, a caller that is not
//! relay, a sender that is not bridge, a token said to arrive from a chain
//! that is not its home, a Return for more than was sent, and a chain
//! whose id was ground to share a vault's tag.
//!
//! Everything two honest chains can show (both flows, the endorsed-only
//! rule with a real endorsement, every other rule, the client plugin's
//! action lists) is in `real_tests.rs`, through the real relay.
//!
//! After every step THE INVARIANT: vault for B = wrapped supply on B + on
//! its way to B + on its way from B.

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::KIND_DEPOSIT;
use bridge_test_relay::Wrapper as Relay;
use psibase::services::token_types::Precision;
use psibase::*;
use tokens::Address;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

const NOT_ENDORSED: &str = "bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from";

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

/// A message as it lies in a sending chain's log.
#[derive(Debug, Clone)]
struct Msg {
    from: Checksum256,
    to: Checksum256,
    seq: u64,
    from_service: AccountNumber,
    payload: Vec<u8>,
}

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

    /// A token of chain `on` that can be sent, opened to deposits at the bridge.
    fn home_token(&mut self, on: usize) -> u32 {
        let token = self.new_token(on, bridge_core::WRAPPED_FLAGS);
        Wrapper::push_from(&self.chains[on], alice()).open(token).get().unwrap();
        self.tokens[on].push(token);
        token
    }

    fn in_deposit(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on], account).getEscrow(token, deposit(account)).get().unwrap().amount.value
    }
    fn supply(&self, on: usize, token: u32) -> u64 {
        let row = tokens::Wrapper::push_from(&self.chains[on], alice()).getToken(token).get().unwrap().unwrap();
        row.issued - row.retired
    }

    // The bridge's queries, as another chain's page reads them.
    fn query(&self, on: usize, body: &str) -> serde_json::Value {
        let reply: serde_json::Value = self.chains[on].graphql(BRIDGE, &format!("query {{ {body} }}")).unwrap();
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

    /// THE CARRIER: hands a message to chain `to`'s relay as proven on
    /// `channel`. `Ok(true)` delivered, `Ok(false)` skipped as already
    /// delivered on that channel, `Err` the refusal.
    fn deliver(&self, to: usize, msg: &Msg, channel: Checksum256) -> Result<bool, String> {
        let done = Relay::push_from(&self.chains[to], mallory()).deliver(channel, msg.from, msg.to, msg.seq, msg.from_service, BRIDGE, msg.payload.clone());
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(done.get().unwrap()),
        }
    }

    /// Carries message `seq` of `from` to `to`, on `to`'s channel 0 for `from`.
    fn carry(&self, from: usize, seq: u64, to: usize) -> Result<bool, String> {
        self.deliver(to, &self.sent(from, to)[seq as usize], ch(to, from, 0))
    }

    /// Whether a message was delivered on the endorsed channel of where it is for.
    fn arrived(&self, to: usize, from: usize, msg: &Msg) -> bool {
        let relay = Relay::push(&self.chains[to]);
        match relay.endorsed(id(from)).get().unwrap() {
            Some(channel) => relay.delivered(channel, msg.seq).get().unwrap(),
            None => false,
        }
    }

    /// (vault for b, wrapped supply on b, on its way to b, on its way from b).
    fn quantities(&self, home: usize, token: u32, b: usize) -> (u64, u64, u64, u64) {
        let vault = self.locked(home, token, b);
        let supply = self.wrapped(b, home, token).map_or(0, |wrapped| self.supply(b, wrapped));
        let mut to_b = 0;
        for m in self.sent(home, b).iter().filter(|m| !self.arrived(b, home, m)) {
            if let Some(BridgePayload::Lock(lock)) = payload::unpack(&m.payload) {
                if lock.token.token == token {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for m in self.sent(b, home).iter().filter(|m| !self.arrived(home, b, m)) {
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

fn lock_bytes(home: usize, token: u32, amount: u64, receiver: AccountNumber) -> Vec<u8> {
    let lock = Lock { token: TokenRef { home: id(home), token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver: receiver.value };
    payload::pack(&BridgePayload::Lock(lock)).unwrap()
}

fn return_bytes(home: usize, token: u32, amount: u64, receiver: AccountNumber) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: id(home), token }, amount, receiver: receiver.value })).unwrap()
}

/// A message the producers of chain `from` forged: never sent by its bridge.
fn forged(from: usize, to: usize, seq: u64, payload: Vec<u8>) -> Msg {
    Msg { from: id(from), to: id(to), seq, from_service: BRIDGE, payload }
}

// ---- what a forged or misdelivered message would do ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn attack_a_token_cannot_be_forged_over_a_false_channel_and_burned_into_the_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let real = net.wrapped(B, A, t).unwrap();

    // MALLORY holds a channel of her own on B for chain A's id (channel
    // 1), and has a Lock of A's token for herself proven on it. Were it
    // minted, she would burn it, B's honest bridge would send a true
    // Return, and A would pay her out of the vault behind bob's token.
    let forgery = forged(A, B, 50, lock_bytes(A, t, 1000, mallory()));
    assert_eq!(net.deliver(B, &forgery, ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    // Nothing was minted, so she has nothing to burn, and no Return leaves B.
    assert_eq!(net.supply(B, real), 1000);
    assert_eq!(net.in_deposit(B, mallory(), real), 0);
    assert_eq!(net.send(B, mallory(), real, 1000, A, mallory()), Err("insufficient balance".into()));
    assert!(net.sent(B, A).is_empty());
    // The same the other way: a Return proven on a false channel for B takes nothing from the vault.
    let forgery = forged(B, A, 50, return_bytes(A, t, 1000, mallory()));
    assert_eq!(net.deliver(A, &forgery, ch(A, B, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();
    // Bob's wrapped token still goes home in full.
    net.send(B, bob(), real, 1000, A, bob()).unwrap();
    assert_eq!(net.carry(B, 0, A), Ok(true));
    assert_eq!(net.in_deposit(A, bob(), t), 1000);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn attack_one_message_delivered_on_two_channels_of_one_chain_id_counts_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // B holds two channels for chain A's id. The relay marks a delivery
    // per channel, so a real message reaches `onMessage` once on EACH.
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    net.deposit_and_send(A, alice(), t, 30, B, bob()).unwrap();
    let locks = net.sent(A, B);
    assert_eq!(net.deliver(B, &locks[0], ch(B, A, 0)), Ok(true));
    // The same real Lock on the second channel: the relay has no mark for
    // it there, so it reaches the bridge, which refuses it.
    assert_eq!(Relay::push(&net.chains[B]).delivered(ch(B, A, 1), 0).get()?, false);
    assert_eq!(net.deliver(B, &locks[0], ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.supply(B, wt), 500);
    // In the other order.
    assert_eq!(net.deliver(B, &locks[1], ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!(net.deliver(B, &locks[1], ch(B, A, 0)), Ok(true));
    assert_eq!(net.deliver(B, &locks[1], ch(B, A, 0)), Ok(false));
    assert_eq!(net.deliver(B, &locks[1], ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!(net.supply(B, wt), 530);
    net.check();

    // A Return at home: released once, on the endorsed channel.
    net.send(B, bob(), wt, 200, A, alice()).unwrap();
    let ret = net.sent(B, A)[0].clone();
    assert_eq!(net.deliver(A, &ret, ch(A, B, 0)), Ok(true));
    assert_eq!(net.deliver(A, &ret, ch(A, B, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!((net.locked(A, t, B), net.in_deposit(A, alice(), t)), (330, 200));
    net.check();

    // And the endorsement cannot move to the second channel.
    let again = Relay::push(&net.chains[B]).endorse(ch(B, A, 1));
    assert_eq!(again.trace.error_text().map(plain).as_deref(), Some("a channel is already endorsed for that chain"));
    assert_eq!(net.deliver(B, &locks[0], ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!(net.supply(B, wt), 330);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_a_message_is_accepted_only_from_relay_and_only_from_bridge(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    let bytes = lock_bytes(A, t, 5, bob());
    // Anybody calling `onMessage` itself, with the endorsed channel's id.
    for caller in [alice(), mallory(), issuer(), BRIDGE] {
        let called = Wrapper::push_from(&net.chains[B], caller).onMessage(ch(B, A, 0), id(A), BRIDGE, bytes.clone());
        assert_eq!(called.trace.error_text().map(plain).as_deref(), Some("only relay delivers a message to bridge"), "{caller}");
    }
    // The relay, with a message some other service of chain A sent.
    let mut msg = forged(A, B, 0, bytes.clone());
    msg.from_service = mallory();
    assert_eq!(net.deliver(B, &msg, ch(B, A, 0)), Err("a message is accepted only from the bridge of the sending chain".into()));
    // A payload that is not a bridge message.
    for junk in [vec![], vec![7], vec![2, 0, 0, 0, 0], vec![0xff; 40], bytes[..bytes.len() - 1].to_vec()] {
        assert_eq!(net.deliver(B, &forged(A, B, 0, junk), ch(B, A, 0)), Err("this is not a bridge message".into()));
    }
    assert_eq!(net.wrapped(B, A, t), None);
    // None of it was marked: the real message of that number is delivered.
    net.deposit_and_send(A, alice(), t, 5, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_a_lock_only_from_the_tokens_home_chain_and_a_return_only_on_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    // Chain C says a token of chain A is on its way to B.
    let msg = forged(C, B, 0, lock_bytes(A, t, 500, bob()));
    assert_eq!(net.deliver(B, &msg, ch(B, C, 0)), Err("a token arrives only from its home chain".into()));
    assert_eq!(net.wrapped(B, A, t), None);
    assert_eq!(net.query(B, "wrappedTokens { token }")["wrappedTokens"], serde_json::json!([]));

    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    net.deposit_and_send(A, alice(), t, 500, C, bob()).unwrap();
    assert_eq!((net.carry(A, 0, B), net.carry(A, 0, C)), (Ok(true), Ok(true)));
    // A Return of A's token delivered to C, which is not its home.
    let msg = forged(B, C, 0, return_bytes(A, t, 100, bob()));
    assert_eq!(net.deliver(C, &msg, ch(C, B, 0)), Err("a wrapped token returns only to its home chain, and this is not it".into()));
    // A Return naming C's wrapped token as if it were C's own.
    let wt = net.wrapped(C, A, t).unwrap();
    let msg = forged(B, C, 0, return_bytes(C, wt, 100, bob()));
    assert_eq!(net.deliver(C, &msg, ch(C, B, 0)), Err("this chain is not the home of that token".into()));
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_a_return_from_b_is_paid_from_the_vault_for_b_and_no_other(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // BR-R3: chain B's producers are faulty and forge messages.
    const SHORT: &str = "the vault for that chain holds too little";
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    let u = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 300, B, bob()).unwrap();
    net.deposit_and_send(A, alice(), t, 5000, C, bob()).unwrap();
    assert_eq!((net.carry(A, 0, B), net.carry(A, 0, C)), (Ok(true), Ok(true)));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (300, 5000));

    // More than was ever sent to B: fails, though A holds 5000 more for C.
    assert_eq!(net.deliver(A, &forged(B, A, 0, return_bytes(A, t, 301, mallory())), ch(A, B, 0)), Err(SHORT.into()));
    // A token B was never sent.
    assert_eq!(net.deliver(A, &forged(B, A, 0, return_bytes(A, u, 1, mallory())), ch(A, B, 0)), Err(SHORT.into()));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (300, 5000));
    net.check();

    // All that was sent to B: that much its producers can take, and no more.
    assert_eq!(net.deliver(A, &forged(B, A, 0, return_bytes(A, t, 300, mallory())), ch(A, B, 0)), Ok(true));
    assert_eq!(net.deliver(A, &forged(B, A, 1, return_bytes(A, t, 1, mallory())), ch(A, B, 0)), Err(SHORT.into()));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (0, 5000));
    assert_eq!(net.in_deposit(A, mallory(), t), 300);
    // Chain C is whole.
    let (vault, supply, to_c, from_c) = net.quantities(A, t, C);
    assert_eq!((vault, supply + to_c + from_c), (5000, 5000));
    // And B's forgery cannot be proven on the channel for C: the relay's own refusal.
    assert_eq!(net.deliver(A, &forged(B, A, 2, return_bytes(A, t, 1, mallory())), ch(A, C, 0)), Err("there is no such channel of that chain".into()));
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
    // And the twin's producers cannot have a Return paid out of it.
    let forgery = Msg { from: twin, to: id(A), seq: 0, from_service: BRIDGE, payload: return_bytes(A, t, 900, mallory()) };
    assert_eq!(net.deliver(A, &forgery, twin_channel), Err("another chain already uses this vault".into()));
    assert_eq!(net.locked(A, t, B), 900);
    let twin_vault = net.query(A, &format!(r#"vault(token: {t}, chain: "{}")"#, hex(&twin)));
    assert_eq!(twin_vault["vault"], "0", "nothing is locked for the twin");
    net.check();
    Ok(())
}
