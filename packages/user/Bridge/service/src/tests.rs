//! The bridge on simulated chains, with the real token service and a
//! stand-in for `relay` on the account `relay` (`../test/relay`): two or
//! three tester chains in one test, a test carrying each message's bytes
//! from one chain's stand-in to another's. Every row of bridge.md's Rules
//! table, each refusal with its message, both flows, and after every step
//! THE INVARIANT: vault for B = wrapped supply on B + on its way to B +
//! on its way from B.

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::{KIND_DEPOSIT, KIND_VAULT};
use bridge_test_relay::Wrapper as Relay;
use psibase::services::token_types::Precision;
use psibase::*;
use tokens::Address;

/// WHAT THE CLIENT PLUGIN BUILDS (`../../client-plugin/src/logic.rs`):
/// the action lists of its commands. The tests at the end push exactly
/// these.
#[allow(dead_code)]
#[path = "../../client-plugin/src/logic.rs"]
mod plugin;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

const NOT_ENDORSED: &str = "bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from";
const NONE_ENDORSED: &str = "this chain's producers have endorsed no channel to that chain, and bridge uses no other";
const RECALLABLE: &str = "only a token its issuer can no longer take back (unrecallable) can be sent to another chain";
const CANCELLABLE: &str = "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain";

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

    fn balance(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on], account).getBalance(token, account).get().unwrap().value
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

    /// THE RECEIVER'S ONE TRANSACTION, when it carries its own transfer:
    /// `deliver`, then out of the deposit into the balance.
    fn receive(&self, from: usize, seq: u64, to: usize, receiver: AccountNumber, token: u32, amount: u64) -> Result<(), String> {
        let msg = &self.sent(from, to)[seq as usize];
        tx(
            &self.chains[to],
            vec![
                Relay::pack_from(receiver).deliver(ch(to, from, 0), msg.from, msg.to, msg.seq, msg.from_service, BRIDGE, msg.payload.clone()),
                tokens::Wrapper::pack_from(receiver).accept(token),
                tokens::Wrapper::pack_from(receiver).transfer(token, deposit(receiver), Address::own(receiver), amount.into(), memo("received"), vec![], 0, 0),
            ],
        )
    }

    fn take_out(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        let amount = self.in_deposit(on, account, token);
        let t = tokens::Wrapper::push_from(&self.chains[on], account);
        t.accept(token).get().unwrap();
        t.transfer(token, deposit(account), Address::own(account), amount.into(), memo(""), vec![], 0, 0).get().unwrap();
        amount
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

// ---- the two flows ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn to_a_foreign_chain_and_back(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.check();

    // LOCK. One transaction on A: 10.00 out of alice's balance, through
    // her deposit, into the vault for B.
    let seq = net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(seq, 0);
    assert_eq!((net.balance(A, alice(), t), net.in_deposit(A, alice(), t)), (99_000, 0));
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    assert_eq!(net.wrapped(B, A, t), None, "B knows nothing of it until it is delivered");

    // MINT. One transaction on B, bob carrying his own transfer: deliver,
    // and out of his deposit into his balance. For the FIRST arrival of a
    // token the wrapped token does not exist before the delivery, so the
    // transaction names the number it will get: the next token of chain
    // B (here the same number as on A, the two chains having made as many
    // tokens). A wrong guess fails the whole transaction, the delivery
    // with it, and it is made again.
    let wt = t;
    net.receive(A, 0, B, bob(), wt, 1000).unwrap();
    assert_eq!(net.wrapped(B, A, t), Some(wt));
    assert_eq!((net.balance(B, bob(), wt), net.in_deposit(B, bob(), wt)), (1000, 0));
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();

    // The wrapped token has the original's precision and room, the bridge
    // is its issuer, and it can never be taken back, frozen or cancelled.
    let row = tokens::Wrapper::push_from(&net.chains[B], bob()).getToken(wt).get()?.unwrap();
    assert_eq!((row.precision, row.max_issued, row.issuer, row.flags, row.may_proxy), (2, 1_000_000_000, BRIDGE, bridge_core::WRAPPED_FLAGS, 0));
    let home = net.query(B, &format!("home(localToken: {wt}) {{ homeChain homeToken token }}"));
    assert_eq!(home["home"], serde_json::json!({ "homeChain": hex(&id(A)), "homeToken": t, "token": wt }));
    assert_eq!(net.query(A, &format!("home(localToken: {t}) {{ homeToken }}"))["home"], serde_json::Value::Null);

    // A second delivery of the same message is skipped: nothing more is minted.
    assert_eq!(net.carry(A, 0, B), Ok(false));
    assert_eq!(net.supply(B, wt), 1000);
    net.check();

    // BURN. One transaction on B: 4.00 back to alice on A.
    assert_eq!(net.deposit_and_send(B, bob(), wt, 400, A, alice()), Ok(0));
    assert_eq!(net.balance(B, bob(), wt), 600);
    assert_eq!(net.quantities(A, t, B), (1000, 600, 0, 400));
    net.check();

    // RELEASE. One transaction on A, alice carrying it.
    net.receive(B, 0, A, alice(), t, 400).unwrap();
    assert_eq!(net.balance(A, alice(), t), 99_400);
    assert_eq!(net.quantities(A, t, B), (600, 600, 0, 0));
    net.check();

    // A second Lock mints the same wrapped token, carried by anyone, into the deposit.
    net.deposit_and_send(A, alice(), t, 50, B, bob()).unwrap();
    assert_eq!(net.carry(A, 1, B), Ok(true));
    assert_eq!((net.wrapped(B, A, t), net.supply(B, wt), net.in_deposit(B, bob(), wt)), (Some(wt), 650, 50));
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn messages_arrive_in_any_order_and_one_never_carried_stays_locked(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    for amount in [10, 20, 30, 40] {
        net.deposit_and_send(A, alice(), t, amount, B, bob()).unwrap();
        net.check();
    }
    // The third first: it creates the wrapped token, since every Lock says how.
    for seq in [2, 0, 3] {
        assert_eq!(net.carry(A, seq, B), Ok(true));
        net.check();
    }
    // The second is never carried: its 20 stays locked, on its way.
    assert_eq!(net.quantities(A, t, B), (100, 80, 20, 0));
    Ok(())
}

// ---- the rules table, a test a row ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_a_message_only_on_the_endorsed_channel_and_a_send_only_with_one(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // Neither chain's producers have endorsed a channel for the other yet.
    let mut net = Net::new(chain, 2, false)?;
    let t = net.home_token(A);
    let u = net.home_token(B);

    // No send: what came back could never be accepted.
    assert_eq!(net.deposit_and_send(A, alice(), t, 100, B, bob()), Err(NONE_ENDORSED.into()));
    assert_eq!(net.balance(A, alice(), t), 100_000, "nothing left her balance");

    // A's producers endorse their channel for B: A sends. B's have not:
    // the Lock is not acted on there, on either channel. It stays locked.
    Relay::push(&net.chains[A]).endorse(ch(A, B, 0)).get()?;
    net.deposit_and_send(A, alice(), t, 100, B, bob()).unwrap();
    let lock = net.sent(A, B)[0].clone();
    for variant in [0, 1] {
        assert_eq!(net.deliver(B, &lock, ch(B, A, variant)), Err(NOT_ENDORSED.into()));
    }
    assert_eq!(net.wrapped(B, A, t), None);
    assert_eq!(net.quantities(A, t, B), (100, 0, 100, 0));
    net.check();
    assert_eq!(net.deposit_and_send(B, bob(), u, 5, A, alice()), Err(NONE_ENDORSED.into()));

    // B's producers endorse: THE SAME PROOF is delivered then, on that channel and no other.
    Relay::push(&net.chains[B]).endorse(ch(B, A, 0)).get()?;
    assert_eq!(net.deliver(B, &lock, ch(B, A, 1)), Err(NOT_ENDORSED.into()));
    assert_eq!(net.deliver(B, &lock, ch(B, A, 0)), Ok(true));
    assert_eq!(net.quantities(A, t, B), (100, 100, 0, 0));
    net.check();
    Ok(())
}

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
fn rule_a_wrapped_token_goes_only_to_its_home_chain(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();
    net.take_out(B, bob(), wt);
    assert_eq!(net.deposit_and_send(B, bob(), wt, 100, C, alice()), Err("a wrapped token can be sent only to its home chain".into()));
    assert_eq!(net.balance(B, bob(), wt), 500, "nothing left his balance");
    assert!(net.sent(B, C).is_empty());
    net.check();
    net.deposit_and_send(B, bob(), wt, 100, A, alice()).unwrap();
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
fn rule_arrivals_go_to_a_deposit_which_the_receiver_cannot_refuse(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // BR-R4.
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    // Bob has never seen the wrapped token: it lands in his deposit, not his balance.
    net.deposit_and_send(A, alice(), t, 100, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (100, 0));
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    let b = tokens::Wrapper::push_from(&net.chains[B], bob());
    b.accept(wt).get()?;
    b.setState(wt, 2).get()?;
    let refused = tokens::Wrapper::push_from(&net.chains[B], BRIDGE).transfer(wt, deposit(bob()), Address::own(bob()), 1.into(), memo(""), vec![], 0, 0);
    assert_eq!(refused.trace.error_text().map(plain).as_deref(), Some("the receiver rejects this token"), "his balance does refuse it");
    // The delivery is not blocked.
    net.deposit_and_send(A, alice(), t, 50, B, bob()).unwrap();
    assert_eq!(net.carry(A, 1, B), Ok(true));
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (150, 0));
    net.check();
    // The same on the home chain, for a Return: alice rejects her own chain's token.
    net.send(B, bob(), wt, 150, A, alice()).unwrap();
    tokens::Wrapper::push_from(&net.chains[A], alice()).setState(t, 2).get()?;
    assert_eq!(net.carry(B, 0, A), Ok(true));
    assert_eq!(net.in_deposit(A, alice(), t), 150);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_only_a_token_its_issuer_cannot_take_back_or_cancel_is_accepted_for_sending(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::services::tokens::{TOKEN_UNCANCELLABLE, TOKEN_UNFREEZABLE, TOKEN_UNRECALLABLE};
    let mut net = Net::new(chain, 2, true)?;
    let cases = [(0, RECALLABLE), (TOKEN_UNCANCELLABLE, RECALLABLE), (TOKEN_UNRECALLABLE, CANCELLABLE), (TOKEN_UNRECALLABLE | TOKEN_UNFREEZABLE, CANCELLABLE)];
    for (settings, message) in cases {
        let t = net.new_token(A, settings);
        // The bridge does not open deposits of it, so nothing can be put in ...
        assert_eq!(Wrapper::push_from(&net.chains[A], alice()).open(t).trace.error_text().map(plain).as_deref(), Some(message));
        assert_eq!(net.deposit_and_send(A, alice(), t, 10, B, bob()), Err("no such escrow, and the trustee does not offer one".into()));
        // ... and `send` itself says why.
        assert_eq!(net.send(A, alice(), t, 10, B, bob()), Err(message.into()));
        // Once the issuer gives both rights up, it is sent.
        for index in [0, 2] {
            tokens::Wrapper::push_from(&net.chains[A], issuer()).setTokenConf(t, index, true).get()?;
        }
        Wrapper::push_from(&net.chains[A], mallory()).open(t).get()?;
        // (Opening again does nothing.)
        Wrapper::push_from(&net.chains[A], alice()).open(t).get()?;
        net.tokens[A].push(t);
        net.deposit_and_send(A, alice(), t, 10, B, bob()).unwrap();
        net.check();
    }
    assert_eq!(net.send(A, alice(), 999, 10, B, bob()), Err("token not found".into()));
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn rule_bridge_never_takes_a_holders_tokens_and_only_bridge_moves_a_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // "`bridge` never calls recall": it has no action that could, and the
    // wrapped token gives its issuer no right to.
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 100, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();
    net.take_out(B, bob(), wt);
    // The token's issuer (the bridge's own account) taking from a holder's balance.
    let taken = tokens::Wrapper::push_from(&net.chains[B], BRIDGE).transfer(wt, Address::own(bob()), Address::own(BRIDGE), 1.into(), memo(""), vec![], 0, 0);
    assert_eq!(taken.trace.error_text().map(plain).as_deref(), Some("not authorized"));
    // Nobody but the bridge moves what is in a vault: not the sender, not the token's issuer.
    let vault = Address { trustee: BRIDGE, beneficiary: BRIDGE, kind: KIND_VAULT, tag: hex(&id(B)[..16]) };
    assert_eq!(tokens::Wrapper::push_from(&net.chains[A], BRIDGE).getEscrow(t, vault.clone()).get()?.amount.value, 100);
    for who in [alice(), bob(), issuer()] {
        let taken = tokens::Wrapper::push_from(&net.chains[A], who).transfer(t, vault.clone(), Address::own(who), 1.into(), memo(""), vec![], 0, 0);
        assert_eq!(taken.trace.error_text().map(plain).as_deref(), Some("not authorized"), "{who}");
    }
    // Nor does anybody send out of somebody else's deposit.
    net.deposit_and_send(A, alice(), t, 1, B, bob()).unwrap();
    tokens::Wrapper::push_from(&net.chains[A], alice()).transfer(t, Address::own(alice()), deposit(alice()), 70.into(), memo(""), vec![], 0, 0).get()?;
    assert_eq!(net.send(A, bob(), t, 70, B, bob()), Err("insufficient balance".into()));
    assert_eq!(net.in_deposit(A, alice(), t), 70);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn send_refuses_what_makes_no_sense(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    assert_eq!(net.deposit_and_send(A, alice(), t, 10, A, bob()), Err("that is this chain: name another chain".into()));
    assert_eq!(net.send(A, alice(), t, 0, B, bob()), Err("amount must be more than zero".into()));
    assert_eq!(net.send(A, alice(), t, 10, B, bob()), Err("insufficient balance".into()));
    assert_eq!(net.send(A, alice(), t, 10, 7, bob()), Err(NONE_ENDORSED.into()));
    assert!(net.sent(A, B).is_empty());
    assert_eq!(net.balance(A, alice(), t), 100_000);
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
    // And the twin's producers cannot have a Return paid out of it.
    let forgery = Msg { from: twin, to: id(A), seq: 0, from_service: BRIDGE, payload: return_bytes(A, t, 900, mallory()) };
    assert_eq!(net.deliver(A, &forgery, twin_channel), Err("another chain already uses this vault".into()));
    assert_eq!(net.locked(A, t, B), 900);
    let twin_vault = net.query(A, &format!(r#"vault(token: {t}, chain: "{}")"#, hex(&twin)));
    assert_eq!(twin_vault["vault"], "0", "nothing is locked for the twin");
    net.check();
    Ok(())
}

// ---- what the client plugin sends (`plugin`: client-plugin/src/logic.rs) ----

/// The plugin's action list as one transaction of `user`'s.
fn push(chain: &Chain, user: AccountNumber, actions: &[plugin::Act]) -> Result<(), String> {
    let actions = actions
        .iter()
        .map(|a| Action { sender: user, service: AccountNumber::from_exact(&a.service).unwrap(), method: MethodNumber::from(a.method.as_str()), rawData: a.data.clone().into() })
        .collect();
    tx(chain, actions)
}

impl Net {
    /// THE CARRIER'S "READY" ANSWER for message `seq` from `from` to
    /// `to`, as `carrier` would carry it: the stand-in relay's `deliver`
    /// in place of `relay.deliver` with its proof.
    fn ready(&self, from: usize, seq: u64, to: usize, carrier: AccountNumber) -> Vec<plugin::Act> {
        let msg = &self.sent(from, to)[seq as usize];
        let action = Relay::pack_from(carrier).deliver(ch(to, from, 0), msg.from, msg.to, msg.seq, msg.from_service, BRIDGE, msg.payload.clone());
        vec![plugin::Act { service: "relay".into(), method: action.method.to_string(), data: action.rawData.into() }]
    }

    /// What the plugin asks the bridge's queries before a send.
    fn opened(&self, on: usize, token: u32) -> bool {
        self.query(on, &format!("opened(token: {token})"))["opened"].as_bool().unwrap()
    }
    fn endorsed(&self, on: usize, of: Checksum256) -> bool {
        self.query(on, &format!(r#"endorsed(chain: "{}")"#, hex(&of)))["endorsed"].as_bool().unwrap()
    }

    /// A query as the account itself, on the bridge's own host.
    fn own_query(&self, on: usize, user: AccountNumber, body: &str) -> serde_json::Value {
        let chain = &self.chains[on];
        chain.finish_block();
        let login = chain.login(user, BRIDGE).unwrap();
        let reply: serde_json::Value = chain.graphql_auth(BRIDGE, &format!("query {{ {body} }}"), &login).unwrap();
        assert!(reply.get("errors").is_none(), "{body}: {reply}");
        reply["data"].clone()
    }
    /// What the bridge holds for `user`, as the plugin's `take` reads it.
    fn deposit_query(&self, on: usize, user: AccountNumber, token: u32) -> u64 {
        self.own_query(on, user, &format!(r#"deposit(user: "{user}", token: {token})"#))["deposit"].as_str().unwrap().parse().unwrap()
    }

    /// THE PLUGIN'S `send`: what it reads, what it would refuse, and its
    /// one transaction.
    fn plugin_send(&self, on: usize, user: AccountNumber, token: u32, units: u64, to: usize, receiver: AccountNumber) -> Result<(), String> {
        let home = self.query(on, &format!("home(localToken: {token}) {{ homeChain }}"))["home"]["homeChain"].as_str().and_then(plugin::chain_id);
        let row = tokens::Wrapper::push_from(&self.chains[on], user).getToken(token).get().unwrap().unwrap();
        let sending = plugin::Sending {
            units,
            here: id(on),
            to_chain: id(to),
            receiver: receiver.value,
            days: 7,
            home,
            unrecallable: row.flags & psibase::services::tokens::TOKEN_UNRECALLABLE != 0,
            uncancellable: row.flags & psibase::services::tokens::TOKEN_UNCANCELLABLE != 0,
            endorsed: self.endorsed(on, id(to)),
        };
        if let Some(why) = plugin::refuse_send(&sending) {
            return Err(why);
        }
        push(&self.chains[on], user, &plugin::send_actions(user, token, units, &id(to), receiver, 7, self.opened(on, token)))
    }
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn plugin_sends_a_never_opened_home_token_in_one_transaction(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    // A token that can be sent, and that nobody has opened at the bridge.
    let t = net.new_token(A, bridge_core::WRAPPED_FLAGS);
    net.tokens[A].push(t);
    net.check();
    assert!(!net.opened(A, t));
    assert!(net.endorsed(A, id(B)) && !net.endorsed(A, [9; 32]));
    // Without `open` first, the ledger refuses the deposit: the query is what tells.
    let unopened = plugin::send_actions(alice(), t, 1000, &id(B), bob(), 7, true);
    assert_eq!(push(&net.chains[A], alice(), &unopened), Err("no such escrow, and the trustee does not offer one".into()));
    net.check();

    // The plugin's one transaction: open, into the deposit, send.
    let actions = plugin::send_actions(alice(), t, 1000, &id(B), bob(), 7, net.opened(A, t));
    assert_eq!(actions.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["bridge.open", "tokens.transfer", "bridge.send"]);
    push(&net.chains[A], alice(), &actions).unwrap();
    net.check();
    assert_eq!((net.balance(A, alice(), t), net.in_deposit(A, alice(), t)), (99_000, 0));
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    assert!(net.opened(A, t));

    // The second send of it: two actions, through the same door.
    net.plugin_send(A, alice(), t, 50, B, bob()).unwrap();
    net.check();
    assert_eq!(net.quantities(A, t, B), (1050, 0, 1050, 0));

    // The transfer's number, as the plugin reads it back: the `sent` events, the newest first.
    let sent = net.own_query(A, alice(), r#"sentBy(user: "alice", first: 10) { seq toChain token amount receiver locked }"#);
    assert_eq!(
        sent["sentBy"],
        serde_json::json!([
            { "seq": "1", "toChain": hex(&id(B)), "token": t, "amount": "50", "receiver": "bob", "locked": true },
            { "seq": "0", "toChain": hex(&id(B)), "token": t, "amount": "1000", "receiver": "bob", "locked": true },
        ])
    );
    // An account's own rows are not answered to anybody else.
    let login = net.chains[A].login(bob(), BRIDGE).unwrap();
    for body in [r#"sentBy(user: "alice", first: 10) { seq }"#.to_string(), format!(r#"deposit(user: "alice", token: {t})"#)] {
        let refused: serde_json::Value = net.chains[A].graphql_auth(BRIDGE, &format!("query {{ {body} }}"), &login).unwrap();
        assert!(refused["errors"][0]["message"].as_str().unwrap().starts_with("permission denied"), "{refused}");
        let refused: serde_json::Value = net.chains[A].graphql(BRIDGE, &format!("query {{ {body} }}")).unwrap();
        assert!(refused["errors"][0]["message"].as_str().unwrap().starts_with("permission denied"), "{refused}");
    }

    // What the plugin refuses before signing is what the service refuses, in its words.
    for (units, to, receiver) in [(0, B, bob()), (10, A, bob()), (10, B, AccountNumber::new(0))] {
        let refused = net.plugin_send(A, alice(), t, units, to, receiver).unwrap_err();
        let service = push(&net.chains[A], alice(), &plugin::send_actions(alice(), t, units, &id(to), receiver, 7, true)).unwrap_err();
        assert_eq!(refused, service, "{units} to chain {to}");
        net.check();
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn plugin_receives_a_first_arrival_in_two_transactions_and_a_later_one_in_one(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.new_token(A, bridge_core::WRAPPED_FLAGS);
    net.tokens[A].push(t);
    net.plugin_send(A, alice(), t, 1000, B, bob()).unwrap();
    net.check();

    // The message, as the plugin reads it on B.
    let msg = net.sent(A, B)[0].clone();
    let arriving = plugin::arriving(&msg.from_service.to_string(), &msg.payload, &id(A), &id(B)).unwrap();
    assert_eq!((arriving.wrapped, arriving.home_chain, arriving.home_token, arriving.units, arriving.receiver, arriving.precision), (true, id(A), t, 1000, bob().value, Some(2)));

    // THE FIRST ARRIVAL: the wrapped token is not here, so bob's receive is two transactions.
    assert_eq!(net.wrapped(B, A, t), None);
    assert_eq!(plugin::receiving(true, net.wrapped(B, A, t)), plugin::Receiving::FirstArrival);
    // 1: the delivery alone.
    push(&net.chains[B], bob(), &plugin::receive_actions(&net.ready(A, 0, B, bob()), None)).unwrap();
    net.check();
    let wt = net.wrapped(B, A, t).expect("the delivery made the wrapped token");
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (1000, 0));
    assert_eq!(net.deposit_query(B, bob(), wt), 1000);
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    // 2: accept the token, now that it has a number, and into the balance.
    push(&net.chains[B], bob(), &plugin::take_actions(bob(), wt, arriving.units)).unwrap();
    net.check();
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (0, 1000));

    // A LATER ARRIVAL: one transaction, the delivery and into the balance.
    net.plugin_send(A, alice(), t, 50, B, bob()).unwrap();
    net.check();
    assert_eq!(plugin::receiving(true, net.wrapped(B, A, t)), plugin::Receiving::One { token: wt });
    let one = plugin::receive_actions(&net.ready(A, 1, B, bob()), Some((bob(), wt, 50)));
    assert_eq!(one.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["relay.deliver", "tokens.accept", "tokens.transfer"]);
    push(&net.chains[B], bob(), &one).unwrap();
    net.check();
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (0, 1050));
    assert_eq!(net.quantities(A, t, B), (1050, 1050, 0, 0));

    // Had the first arrival been tried as ONE transaction, naming a token
    // that is not there yet, all of it would have failed, the delivery too.
    let u = net.new_token(A, bridge_core::WRAPPED_FLAGS);
    net.tokens[A].push(u);
    net.plugin_send(A, alice(), u, 70, B, bob()).unwrap();
    let guess = wt + 1000;
    assert!(push(&net.chains[B], bob(), &plugin::receive_actions(&net.ready(A, 2, B, bob()), Some((bob(), guess, 70)))).is_err());
    assert_eq!(net.wrapped(B, A, u), None, "nothing was delivered");
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn plugin_sends_a_wrapped_token_back_and_its_owner_receives_it_at_home(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 3, true)?;
    let t = net.new_token(A, bridge_core::WRAPPED_FLAGS);
    net.tokens[A].push(t);
    net.plugin_send(A, alice(), t, 1000, B, bob()).unwrap();
    push(&net.chains[B], bob(), &plugin::receive_actions(&net.ready(A, 0, B, bob()), None)).unwrap();
    let wt = net.wrapped(B, A, t).unwrap();
    push(&net.chains[B], bob(), &plugin::take_actions(bob(), wt, 1000)).unwrap();
    net.check();

    // A wrapped token to a chain that is not its home: the plugin refuses, in the service's words.
    assert_eq!(net.plugin_send(B, bob(), wt, 400, C, alice()), Err("a wrapped token can be sent only to its home chain".into()));
    assert_eq!(push(&net.chains[B], bob(), &plugin::send_actions(bob(), wt, 400, &id(C), alice(), 7, true)), Err("a wrapped token can be sent only to its home chain".into()));
    net.check();

    // SEND BACK: one transaction on B. A wrapped token is open to deposits from its creation.
    assert!(net.opened(B, wt));
    net.plugin_send(B, bob(), wt, 400, A, alice()).unwrap();
    net.check();
    assert_eq!(net.balance(B, bob(), wt), 600);
    assert_eq!(net.quantities(A, t, B), (1000, 600, 0, 400));

    // At home the token is alice's own chain's: one transaction, whenever.
    let msg = net.sent(B, A)[0].clone();
    let arriving = plugin::arriving(&msg.from_service.to_string(), &msg.payload, &id(B), &id(A)).unwrap();
    assert_eq!((arriving.wrapped, arriving.home_token, arriving.units, arriving.receiver), (false, t, 400, alice().value));
    assert_eq!(plugin::receiving(true, Some(arriving.home_token)), plugin::Receiving::One { token: t });
    push(&net.chains[A], alice(), &plugin::receive_actions(&net.ready(B, 0, A, alice()), Some((alice(), t, 400)))).unwrap();
    net.check();
    assert_eq!(net.balance(A, alice(), t), 99_400);
    assert_eq!(net.quantities(A, t, B), (600, 600, 0, 0));
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn plugin_takes_what_somebody_else_delivered_into_the_balance(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.new_token(A, bridge_core::WRAPPED_FLAGS);
    net.tokens[A].push(t);
    net.plugin_send(A, alice(), t, 300, B, bob()).unwrap();
    net.plugin_send(A, alice(), t, 25, B, bob()).unwrap();
    net.check();
    // Mallory carries both: she is not the receiver, so the delivery alone.
    assert_eq!(plugin::receiving(false, None), plugin::Receiving::ForAnother);
    for seq in [0, 1] {
        push(&net.chains[B], mallory(), &plugin::receive_actions(&net.ready(A, seq, B, mallory()), None)).unwrap();
        net.check();
    }
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.in_deposit(B, mallory(), wt), 0, "the carrier gets nothing");
    // TAKE: all that the bridge's query says is in bob's deposit.
    let waiting = net.deposit_query(B, bob(), wt);
    assert_eq!(waiting, 325);
    push(&net.chains[B], bob(), &plugin::take_actions(bob(), wt, waiting)).unwrap();
    net.check();
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (0, 325));
    assert_eq!(net.deposit_query(B, bob(), wt), 0);
    // Nothing is left: a second take is the ledger's refusal, and changes nothing.
    assert!(push(&net.chains[B], bob(), &plugin::take_actions(bob(), wt, 1)).is_err());
    // Nobody takes out of somebody else's deposit with these actions.
    net.plugin_send(A, alice(), t, 10, B, bob()).unwrap();
    push(&net.chains[B], mallory(), &plugin::receive_actions(&net.ready(A, 2, B, mallory()), None)).unwrap();
    assert!(push(&net.chains[B], mallory(), &plugin::take_actions(mallory(), wt, 10)).is_err());
    assert_eq!(net.in_deposit(B, bob(), wt), 10);
    net.check();
    Ok(())
}
