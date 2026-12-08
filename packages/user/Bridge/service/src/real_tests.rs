//! The bridge between simulated chains that run THE REAL RELAY
//! (`relay-testing`): each chain has a producer with a key and runs BFT, a
//! send is a real `relay.send`, a delivery is a real `relay.checkpoint`
//! and `relay.deliver` whose proofs are checked by `verify-rly` and which
//! puts the message in relay's inbox, and the bridge takes it there in
//! its own `receive`, which anyone calls. Nothing here can be forged:
//! these are the flows and the rules two (or three) honest chains show.
//! What needs a forged or misdelivered message is in `tests.rs`, on a
//! stand-in.
//!
//! After every step THE INVARIANT: vault for B = wrapped supply on B + on
//! its way to B + on its way from B, where "on its way" is every message
//! sent that the receiving bridge has not yet applied, sent back or
//! dropped: one relay has not delivered, one that waits in relay's inbox,
//! and one the bridge holds, are on their way. The wrapped supply is the
//! bridge's own answer (`supply`: issued less retired less its pool).

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::{KIND_DEPOSIT, KIND_VAULT};
use psibase::services::producers::PRODUCER_ACCOUNT_STRONG;
use psibase::services::token_types::Precision;
use psibase::*;
use relay_core::{ChannelId, RelayClaim, RelayProof};
use relay_testing::{register, TestChain};
use std::cell::RefCell;
use std::collections::BTreeMap;
use tokens::Address;

/// What the client plugin builds (`../../client-plugin/src/logic.rs`).
#[allow(dead_code)]
#[path = "../../client-plugin/src/logic.rs"]
mod plugin;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const RELAY: AccountNumber = relay::SERVICE;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

const NONE_ENDORSED: &str = "this chain's producers have endorsed no channel to that chain, and bridge uses no other";
const RECALLABLE: &str = "only a token its issuer can no longer take back (unrecallable) can be sent to another chain";
const CANCELLABLE: &str = "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain";
const WRAPPED_GOES_HOME: &str = "a wrapped token can be sent only to its home chain";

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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn deposit(account: AccountNumber) -> Address {
    Address { trustee: BRIDGE, beneficiary: account, kind: KIND_DEPOSIT, tag: String::new() }
}

/// One transaction of several actions; the whole refusal if it fails.
fn tx(chain: &Chain, actions: Vec<Action>) -> Result<(), String> {
    let mut trx = Transaction { tapos: Default::default(), actions, claims: vec![] };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction { transaction: psio::pssz::Nested::new(&trx).unwrap(), proofs: Default::default(), subjectiveData: None });
    chain.start_block();
    match trace.error_text() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn act(user: AccountNumber, a: &plugin::Act) -> Action {
    Action { sender: user, service: AccountNumber::from_exact(&a.service).unwrap(), method: MethodNumber::from(a.method.as_str()), rawData: a.data.clone().into() }
}

/// The plugin's action list as one transaction of `user`'s.
fn push(chain: &TestChain, user: AccountNumber, actions: &[plugin::Act]) -> Result<(), String> {
    tx(&chain.chain, actions.iter().map(|a| act(user, a)).collect())
}

/// Refused, and in the refusing service's own words (a refusal through
/// the real relay arrives inside a longer text).
#[track_caller]
fn refused<T: std::fmt::Debug>(result: Result<T, String>, words: &str) {
    match result {
        Ok(done) => panic!("accepted ({done:?}); expected: {words}"),
        Err(error) => assert!(error.contains(words), "refused with: {error}\nexpected: {words}"),
    }
}

/// A message this test sent: all it needs to know of it for the invariant.
#[derive(Debug, Clone, Copy)]
struct Sent {
    from: usize,
    to: usize,
    seq: u64,
    /// The token's home chain and its number there.
    home: usize,
    token: u32,
    amount: u64,
}

/// Chains with tokens, the bridge and the real relay, every one registered
/// on every other.
struct Net {
    chains: Vec<TestChain>,
    /// (on, of): the channel chain `on` holds for chain `of`.
    channels: BTreeMap<(usize, usize), ChannelId>,
    /// Each chain's own tokens that were sent somewhere.
    tokens: Vec<Vec<u32>>,
    sent: RefCell<Vec<Sent>>,
}

impl Net {
    /// `endorsed`: whether each chain's producers endorse the channel of every other.
    fn new(count: usize, endorsed: bool) -> Result<Net, psibase::Error> {
        let chains: Vec<TestChain> = (0..count).map(|n| TestChain::boot(n as u8 + 1, &["Tokens", "Bridge"])).collect();
        for chain in &chains {
            for account in [alice(), bob(), mallory(), issuer()] {
                chain.new_account(account)?;
            }
        }
        let mut channels = BTreeMap::new();
        for on in 0..count {
            for of in (0..count).filter(|of| *of != on) {
                channels.insert((on, of), register(&chains[on], &chains[of], mallory())?);
            }
        }
        let net = Net { chains, channels, tokens: vec![Vec::new(); count], sent: RefCell::new(Vec::new()) };
        if endorsed {
            for (on, of) in net.channels.keys().copied().collect::<Vec<_>>() {
                net.endorse(on, of);
            }
        }
        Ok(net)
    }

    /// Chain `on`'s producers endorse its channel for chain `of`: a real
    /// `relay.endorse`, signed with the producer's key.
    fn endorse(&self, on: usize, of: usize) {
        self.chains[on].as_producers(vec![relay::Wrapper::pack_from(PRODUCER_ACCOUNT_STRONG).endorse(self.channels[&(on, of)])]).ok().unwrap();
    }

    fn id(&self, n: usize) -> Checksum256 {
        self.chains[n].id
    }

    /// A token of chain `on` with these settings, 1000.00 to alice and to
    /// bob, who accept it and let it land. Nobody has opened it at the bridge.
    fn new_token(&self, on: usize, settings: u8) -> u32 {
        self.new_token_of(on, settings, 1_000_000_000)
    }

    /// The same, of which at most `max` can ever be issued (300,000 are).
    fn new_token_of(&self, on: usize, settings: u8, max: u64) -> u32 {
        let chain = &self.chains[on].chain;
        let t = tokens::Wrapper::push_from(chain, issuer());
        let token = t.createWith(Precision::new(2).unwrap(), max.into(), settings, 0).get().unwrap();
        t.mint(token, 300_000.into(), memo("")).get().unwrap();
        for account in [alice(), bob()] {
            let a = tokens::Wrapper::push_from(chain, account);
            a.accept(token).get().unwrap();
            a.setState(token, 1).get().unwrap();
            t.transfer(token, Address::own(issuer()), Address::own(account), 100_000.into(), memo(""), vec![], 0, 0).get().unwrap();
        }
        token
    }

    /// A token of chain `on` that can be sent; the invariant follows it.
    fn home_token(&mut self, on: usize) -> u32 {
        let token = self.new_token(on, bridge_core::WRAPPED_FLAGS);
        self.tokens[on].push(token);
        token
    }

    fn balance(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, account).getBalance(token, account).get().unwrap().value
    }
    fn in_deposit(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, account).getEscrow(token, deposit(account)).get().unwrap().amount.value
    }
    /// A wrapped token's supply as the invariant means it: the bridge's own answer.
    fn supply(&self, on: usize, token: u32) -> u64 {
        self.query(on, &format!("supply(localToken: {token})"))["supply"].as_str().expect("a wrapped token").parse().unwrap()
    }
    /// All that was ever minted of a token: the token ledger's total, which only grows.
    fn issued(&self, on: usize, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, alice()).getToken(token).get().unwrap().unwrap().issued
    }

    // The bridge's queries, as another chain's page reads them.
    fn query(&self, on: usize, body: &str) -> serde_json::Value {
        self.chains[on].query(BRIDGE, body)
    }
    fn locked(&self, on: usize, token: u32, of: usize) -> u64 {
        self.query(on, &format!(r#"vault(token: {token}, chain: "{}")"#, hex(&self.id(of))))["vault"].as_str().unwrap().parse().unwrap()
    }
    fn wrapped(&self, on: usize, home: usize, token: u32) -> Option<u32> {
        self.query(on, &format!(r#"wrapped(homeChain: "{}", homeToken: {token})"#, hex(&self.id(home))))["wrapped"].as_u64().map(|token| token as u32)
    }
    /// Where a local token of chain `on` comes from, if it is a wrapped one: (home chain, its number there).
    fn home_of(&self, on: usize, token: u32) -> Option<(usize, u32)> {
        let home = self.query(on, &format!("home(localToken: {token}) {{ homeChain homeToken }}"))["home"].clone();
        let chain = home["homeChain"].as_str()?;
        Some(((0..self.chains.len()).find(|n| hex(&self.id(*n)) == chain).expect("a chain of this test"), home["homeToken"].as_u64().unwrap() as u32))
    }
    fn opened(&self, on: usize, token: u32) -> bool {
        self.query(on, &format!("opened(token: {token})"))["opened"].as_bool().unwrap()
    }
    fn endorsed(&self, on: usize, of: &Checksum256) -> bool {
        self.query(on, &format!(r#"endorsed(chain: "{}")"#, hex(of)))["endorsed"].as_bool().unwrap()
    }

    /// A query as the account itself, on the bridge's own host.
    fn own_query(&self, on: usize, user: AccountNumber, body: &str) -> serde_json::Value {
        let chain = &self.chains[on].chain;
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

    // The real relay's queries.
    /// How many messages chain `from` has sent to chain `to`.
    fn relay_sent(&self, from: usize, to: usize) -> u64 {
        self.chains[from].query(RELAY, &format!(r#"sent(toChain: "{}")"#, hex(&self.id(to))))["sent"].as_str().unwrap().parse().unwrap()
    }
    /// Whether chain `to`'s relay shows message `seq` of chain `from`
    /// delivered on the channel its producers endorsed for `from`.
    fn delivered(&self, to: usize, from: usize, seq: u64) -> bool {
        let chain = &self.chains[to];
        let endorsed = chain.query(RELAY, &format!(r#"endorsed(chain: "{}")"#, hex(&self.id(from))))["endorsed"].clone();
        match endorsed.as_str() {
            Some(channel) => chain.query(RELAY, &format!(r#"delivered(channel: "{channel}", seq: "{seq}")"#))["delivered"].as_bool().unwrap(),
            None => false,
        }
    }

    /// The numbers that wait for the bridge of chain `to` in relay's
    /// inbox on its channel for chain `from` (relay's own query), each
    /// with what the bridge's query says `receive` would do with it now
    /// and the reason's number.
    fn waiting(&self, to: usize, from: usize) -> Vec<(u64, String, u8)> {
        let channel = hex(&self.channels[&(to, from)]);
        let inbox = self.chains[to].query(RELAY, &format!(r#"inbox(channel: "{channel}", service: "bridge") {{ waiting full messages {{ seq fromService payload }} }}"#))["inbox"].clone();
        let rows: Vec<(u64, String, u8)> = inbox["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let judged = self.query(to, &format!(r#"judged(channel: "{channel}", fromService: "{}", payload: "{}") {{ would reason }}"#, m["fromService"].as_str().unwrap(), m["payload"].as_str().unwrap()))["judged"].clone();
                (m["seq"].as_str().unwrap().parse().unwrap(), judged["would"].as_str().unwrap().to_string(), judged["reason"].as_u64().unwrap() as u8)
            })
            .collect();
        assert_eq!((inbox["waiting"].as_u64().unwrap() as usize, inbox["full"].as_bool().unwrap()), (rows.len(), false));
        rows
    }
    /// The numbers the bridge of chain `to` holds from chain `from`, each with its reason.
    fn held(&self, to: usize, from: usize) -> Vec<(u64, u8)> {
        let rows = self.query(to, &format!(r#"held(channel: "{}") {{ seq reason }}"#, hex(&self.channels[&(to, from)])))["held"].clone();
        rows.as_array().unwrap().iter().map(|m| (m["seq"].as_str().unwrap().parse().unwrap(), m["reason"].as_u64().unwrap() as u8)).collect()
    }
    /// Whether message `seq` of chain `from` is NO LONGER ON ITS WAY to
    /// chain `to`: relay there shows it taken by the bridge on the
    /// endorsed channel, and the bridge does not hold it (it was applied,
    /// sent back or dropped).
    fn finished(&self, to: usize, from: usize, seq: u64) -> bool {
        let chain = &self.chains[to];
        let endorsed = chain.query(RELAY, &format!(r#"endorsed(chain: "{}")"#, hex(&self.id(from))))["endorsed"].clone();
        let Some(channel) = endorsed.as_str() else { return false };
        let taken = chain.query(RELAY, &format!(r#"taken(channel: "{channel}", service: "bridge", seq: "{seq}")"#))["taken"].as_bool().unwrap();
        taken && !self.held(to, from).iter().any(|(held, _)| *held == seq)
    }

    /// THE BRIDGE'S `receive` on chain `to`, for message `seq` on its
    /// channel for chain `from`, called by `by` (anyone may). Answers the
    /// outcome's number. A message SENT BACK leaves an answer on its way
    /// the other way, which the invariant counts from now on.
    fn receive(&self, to: usize, from: usize, seq: u64, by: AccountNumber) -> u8 {
        let before = self.relay_sent(to, from);
        let outcome = Wrapper::push_from(&self.chains[to].chain, by).receive(self.channels[&(to, from)], seq).get().expect("receive ends without failing");
        self.answered(to, from, seq, outcome, before);
        outcome
    }
    /// THE BRIDGE'S `apply`, likewise.
    fn apply(&self, to: usize, from: usize, seq: u64, by: AccountNumber) -> u8 {
        let before = self.relay_sent(to, from);
        let outcome = Wrapper::push_from(&self.chains[to].chain, by).apply(self.channels[&(to, from)], seq).get().expect("apply ends without failing");
        self.answered(to, from, seq, outcome, before);
        outcome
    }
    fn answered(&self, to: usize, from: usize, seq: u64, outcome: u8, before: u64) {
        let sent = self.relay_sent(to, from);
        if outcome == bridge_core::Outcome::SentBack as u8 {
            assert_eq!(sent, before + 1, "one answer left");
            let original = *self.sent.borrow().iter().find(|m| m.from == from && m.to == to && m.seq == seq).expect("a message of this test");
            self.sent.borrow_mut().push(Sent { from: to, to: from, seq: before, ..original });
        } else {
            assert_eq!(sent, before, "nothing left this chain");
        }
    }

    /// THE USER'S ONE TRANSACTION on the sending chain, as the client
    /// plugin builds it (`plugin::send_actions`): `open` where the token
    /// was never sent, into the deposit, `send`. Answers the message's
    /// number.
    fn send(&self, on: usize, user: AccountNumber, token: u32, units: u64, to: usize, receiver: AccountNumber) -> Result<u64, String> {
        let seq = self.relay_sent(on, to);
        let (home, home_token) = self.home_of(on, token).unwrap_or((on, token));
        push(&self.chains[on], user, &plugin::send_actions(user, token, units, &self.id(to), receiver, 7, self.opened(on, token)))?;
        assert_eq!(self.relay_sent(on, to), seq + 1, "one message left");
        self.sent.borrow_mut().push(Sent { from: on, to, seq, home, token: home_token, amount: units });
        Ok(seq)
    }

    /// `bridge.send` alone, out of what is in the deposit already.
    fn send_alone(&self, on: usize, user: AccountNumber, token: u32, units: u64, to_chain: Checksum256, receiver: AccountNumber) -> Result<(), String> {
        tx(&self.chains[on].chain, vec![Wrapper::pack_from(user).send(token, units.into(), to_chain, receiver, 7)])
    }

    /// Gets chain `n` past the checkpoint of everything it has sent.
    fn provable(&self, n: usize) {
        let chain = &self.chains[n];
        chain.produce_to(chain.checkpoint_after(chain.head()));
    }

    /// THE CARRIER: everything chain `from` sent to chain `to` that is
    /// not delivered, each with its real proofs, INTO RELAY'S INBOX. The
    /// numbers delivered now. Nobody is called.
    fn deliver(&self, from: usize, to: usize) -> Result<Vec<u64>, String> {
        self.provable(from);
        relay_testing::carry(&self.chains[from], &self.chains[to], self.channels[&(to, from)], mallory()).map_err(|error| format!("{error:#}"))
    }

    /// CARRIED AND RECEIVED: the delivery, and then `receive` (by
    /// anybody) for every message that waits for the bridge on that
    /// channel. The numbers delivered now.
    fn carry(&self, from: usize, to: usize) -> Result<Vec<u64>, String> {
        let delivered = self.deliver(from, to)?;
        for (seq, _, _) in self.waiting(to, from) {
            self.receive(to, from, seq, mallory());
        }
        Ok(delivered)
    }

    /// What a carrier posts for ONE message: its checkpoint if chain `to`
    /// lacks it, and the message, each a claim with its proof; and
    /// relay's actions, sent by `by`.
    fn posting(&self, from: usize, seq: u64, to: usize, by: AccountNumber) -> (Vec<(RelayClaim, RelayProof)>, Vec<Action>) {
        let (a, b) = (&self.chains[from], &self.chains[to]);
        let channel = self.channels[&(to, from)];
        self.provable(from);
        let proven = a.messages(&b.id, seq..seq + 1).pop().expect("the message is proven to its checkpoint");
        let has = b.query(RELAY, &format!(r#"hasCheckpoint(chain: "{}", number: {}, channel: "{}")"#, hex(&a.id), proven.checkpoint, hex(&channel)))["hasCheckpoint"].as_bool().unwrap();
        let (mut proofs, mut actions) = (Vec::new(), Vec::new());
        if !has {
            let (held, _) = b.channel_state(&channel);
            let (claim, proof) = a.checkpoint(proven.checkpoint, &held);
            proofs.push((RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)));
            actions.push(relay::Wrapper::pack_from(by).checkpoint(channel));
        }
        proofs.push((RelayClaim::Events(proven.claim), RelayProof::Events(proven.proof)));
        actions.push(relay::Wrapper::pack_from(by).deliver(channel, proven.checkpoint, proven.messages));
        (proofs, actions)
    }

    /// ONE message delivered by itself, whatever was delivered before it.
    fn deliver_one(&self, from: usize, seq: u64, to: usize) -> Result<(), String> {
        let (proofs, actions) = self.posting(from, seq, to, mallory());
        self.chains[to].post(&proofs, actions).ok().map(|_| ()).map_err(|error| format!("{error:#}"))
    }

    /// THE TAKE, as the client plugin builds it (`plugin::take_actions`):
    /// all that is in the account's deposit, into its balance.
    fn take(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        let units = self.in_deposit(on, account, token);
        push(&self.chains[on], account, &plugin::take_actions(account, token, units)).unwrap();
        units
    }

    /// (vault for b, wrapped supply on b, on its way to b, on its way from b).
    fn quantities(&self, home: usize, token: u32, b: usize) -> (u64, u64, u64, u64) {
        let vault = self.locked(home, token, b);
        let supply = self.wrapped(b, home, token).map_or(0, |wrapped| self.supply(b, wrapped));
        let on_its_way = |from: usize, to: usize| -> u64 {
            let sent = self.sent.borrow();
            sent.iter().filter(|m| m.from == from && m.to == to && m.home == home && m.token == token && !self.finished(to, from, m.seq)).map(|m| m.amount).sum()
        };
        (vault, supply, on_its_way(home, b), on_its_way(b, home))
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

// ---- the two flows ----

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn a_token_goes_to_another_chain_and_back_with_real_proofs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(2, true)?;
    let t = net.home_token(A);
    net.check();
    assert!(!net.opened(A, t), "nobody has opened it at the bridge");
    assert!(net.endorsed(A, &net.id(B)) && !net.endorsed(A, &[9; 32]));

    // What makes no sense is refused, and nothing leaves.
    refused(net.send(A, alice(), t, 10, A, bob()), "that is this chain: name another chain");
    refused(net.send_alone(A, alice(), t, 0, net.id(B), bob()), "amount must be more than zero");
    refused(net.send_alone(A, alice(), t, 10, [9; 32], bob()), NONE_ENDORSED);
    refused(net.send_alone(A, alice(), 999, 10, net.id(B), bob()), "token not found");
    // Without `open` first the ledger refuses the deposit: the query `opened` is what tells the plugin.
    refused(push(&net.chains[A], alice(), &plugin::send_actions(alice(), t, 1000, &net.id(B), bob(), 7, true)), "no such escrow, and the trustee does not offer one");
    assert_eq!((net.relay_sent(A, B), net.balance(A, alice(), t)), (0, 100_000));
    net.check();

    // LOCK. The plugin's one transaction on A: open, into the deposit, send.
    let actions = plugin::send_actions(alice(), t, 1000, &net.id(B), bob(), 7, net.opened(A, t));
    assert_eq!(actions.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["bridge.open", "tokens.transfer", "bridge.send"]);
    assert_eq!(net.send(A, alice(), t, 1000, B, bob()), Ok(0));
    assert!(net.opened(A, t));
    assert_eq!((net.balance(A, alice(), t), net.in_deposit(A, alice(), t)), (99_000, 0));
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    assert_eq!(net.wrapped(B, A, t), None, "B knows nothing of it until it is delivered");
    // `send` with nothing in the deposit.
    refused(net.send_alone(A, alice(), t, 10, net.id(B), bob()), "insufficient balance");

    // Not provable before the checkpoint after its block: a carrier finds nothing.
    assert_eq!(relay_testing::carry(&net.chains[A], &net.chains[B], net.channels[&(B, A)], mallory())?, Vec::<u64>::new());
    assert_eq!(net.wrapped(B, A, t), None);

    // DELIVERED on B, with the real proofs: it waits in relay's inbox.
    // Nothing is minted by that, and it is still on its way.
    assert_eq!(net.deliver(A, B), Ok(vec![0]));
    assert_eq!(net.waiting(B, A), [(0, "applied".to_string(), 0)]);
    assert_eq!(net.wrapped(B, A, t), None);
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    // RECEIVED, by a stranger's call: into BOB's deposit, nothing to the caller.
    assert_eq!(net.receive(B, A, 0, mallory()), 1);
    assert!(net.waiting(B, A).is_empty());
    // A second receive takes nothing: 0.
    assert_eq!(net.receive(B, A, 0, bob()), 0);
    assert_eq!(net.receive(B, A, 7, bob()), 0);
    let wt = net.wrapped(B, A, t).expect("the delivery made the wrapped token");
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (1000, 0));
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();
    // The wrapped token has the original's precision and room, the bridge
    // is its issuer, and it can never be taken back, frozen or cancelled.
    let row = tokens::Wrapper::push_from(&net.chains[B].chain, bob()).getToken(wt).get()?.unwrap();
    assert_eq!((row.precision, row.max_issued, row.issuer, row.flags, row.may_proxy), (2, 1_000_000_000, BRIDGE, bridge_core::WRAPPED_FLAGS, 0));
    let home = net.query(B, &format!("home(localToken: {wt}) {{ homeChain homeToken token }}"));
    assert_eq!(home["home"], serde_json::json!({ "homeChain": hex(&net.id(A)), "homeToken": t, "token": wt }));
    assert_eq!(net.query(A, &format!("home(localToken: {t}) {{ homeToken }}"))["home"], serde_json::Value::Null);

    // A second carrying delivers nothing, and the same proof posted again mints nothing.
    assert_eq!(net.carry(A, B), Ok(vec![]));
    net.deliver_one(A, 0, B).unwrap();
    assert!(net.waiting(B, A).is_empty(), "relay skipped it: it was delivered before");
    assert_eq!(net.receive(B, A, 0, mallory()), 0);
    assert_eq!((net.supply(B, wt), net.in_deposit(B, bob(), wt), net.in_deposit(B, mallory(), wt)), (1000, 1000, 0));
    net.check();

    // THE TAKE: the plugin's second transaction, the token's number read
    // after the delivery, the amount as the bridge's query says it.
    assert_eq!(net.deposit_query(B, bob(), wt), 1000);
    assert_eq!(net.take(B, bob(), wt), 1000);
    assert_eq!(net.deposit_query(B, bob(), wt), 0);
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (0, 1000));
    net.check();

    // BURN. One transaction on B: 4.00 back to alice on A. A wrapped token is open to deposits from its creation.
    assert!(net.opened(B, wt));
    assert_eq!(net.send(B, bob(), wt, 400, A, alice()), Ok(0));
    assert_eq!(net.balance(B, bob(), wt), 600);
    assert_eq!((net.issued(B, wt), net.supply(B, wt)), (1000, 600), "taken back into the pool: nothing was burned");
    assert_eq!(net.quantities(A, t, B), (1000, 600, 0, 400));
    net.check();

    // RELEASE on A, with the real proofs, into alice's deposit; and her take.
    assert_eq!(net.carry(B, A), Ok(vec![0]));
    assert_eq!((net.in_deposit(A, alice(), t), net.quantities(A, t, B)), (400, (600, 600, 0, 0)));
    net.check();
    assert_eq!(net.take(A, alice(), t), 400);
    assert_eq!(net.balance(A, alice(), t), 99_400);
    net.check();

    // A second Lock mints the same wrapped token.
    assert_eq!(net.send(A, alice(), t, 50, B, bob()), Ok(1));
    assert_eq!(net.carry(A, B), Ok(vec![1]));
    assert_eq!((net.wrapped(B, A, t), net.supply(B, wt), net.in_deposit(B, bob(), wt)), (Some(wt), 650, 50));
    assert_eq!(net.issued(B, wt), 1000, "paid from the pool: nothing was minted");
    net.check();
    // The transfers' numbers, as the plugin reads them back: the `sent` events, the newest first.
    let sent = net.own_query(A, alice(), r#"sentBy(user: "alice", first: 10) { seq toChain token amount receiver locked }"#);
    assert_eq!(
        sent["sentBy"],
        serde_json::json!([
            { "seq": "1", "toChain": hex(&net.id(B)), "token": t, "amount": "50", "receiver": "bob", "locked": true },
            { "seq": "0", "toChain": hex(&net.id(B)), "token": t, "amount": "1000", "receiver": "bob", "locked": true },
        ])
    );
    let sent = net.own_query(B, bob(), r#"sentBy(user: "bob", first: 10) { seq token amount receiver locked }"#);
    assert_eq!(sent["sentBy"], serde_json::json!([{ "seq": "0", "token": wt, "amount": "400", "receiver": "alice", "locked": false }]));
    // An account's own rows are not answered to anybody else.
    let login = net.chains[A].chain.login(bob(), BRIDGE).unwrap();
    for body in [r#"sentBy(user: "alice", first: 10) { seq }"#.to_string(), format!(r#"deposit(user: "alice", token: {t})"#)] {
        let refused: serde_json::Value = net.chains[A].chain.graphql_auth(BRIDGE, &format!("query {{ {body} }}"), &login).unwrap();
        assert!(refused["errors"][0]["message"].as_str().unwrap().starts_with("permission denied"), "{refused}");
        let refused: serde_json::Value = net.chains[A].chain.graphql(BRIDGE, &format!("query {{ {body} }}")).unwrap();
        assert!(refused["errors"][0]["message"].as_str().unwrap().starts_with("permission denied"), "{refused}");
    }
    // Nobody takes out of somebody else's deposit with the take's actions.
    assert!(push(&net.chains[B], mallory(), &plugin::take_actions(mallory(), wt, 50)).is_err());
    assert_eq!(net.in_deposit(B, bob(), wt), 50);
    net.check();

    // EVERYTHING IN AN ACCOUNT'S DEPOSIT IS LISTED TO IT, whoever sent it
    // and whatever it has done here before: mallory has sent nothing and
    // was given no link, on either chain.
    let deposits = |on: usize, user: AccountNumber| net.own_query(on, user, &format!(r#"deposits(user: "{user}") {{ token amount wrapped }}"#))["deposits"].clone();
    assert_eq!(deposits(B, mallory()), serde_json::json!([]));
    assert_eq!(net.send(A, alice(), t, 30, B, mallory()), Ok(2));
    assert_eq!(net.carry(A, B), Ok(vec![2]));
    assert_eq!(deposits(B, mallory()), serde_json::json!([{ "token": wt, "amount": "30", "wrapped": true }]));
    assert_eq!(deposits(B, bob()), serde_json::json!([{ "token": wt, "amount": "50", "wrapped": true }]));
    net.check();
    assert_eq!(net.take(B, mallory(), wt), 30);
    assert_eq!((deposits(B, mallory()), net.balance(B, mallory(), wt)), (serde_json::json!([]), 30));
    // A token of this chain coming home to an account that never sent it.
    assert_eq!(net.send(B, bob(), wt, 20, A, mallory()), Ok(1));
    assert_eq!(net.carry(B, A), Ok(vec![1]));
    assert_eq!(deposits(A, mallory()), serde_json::json!([{ "token": t, "amount": "20", "wrapped": false }]));
    net.check();
    assert_eq!(net.take(A, mallory(), t), 20);
    assert_eq!((deposits(A, mallory()), net.balance(A, mallory(), t)), (serde_json::json!([]), 20));
    // And to nobody else.
    let login = net.chains[A].chain.login(bob(), BRIDGE).unwrap();
    let refused: serde_json::Value = net.chains[A].chain.graphql_auth(BRIDGE, r#"query { deposits(user: "mallory") { token } }"#, &login).unwrap();
    assert!(refused["errors"][0]["message"].as_str().unwrap().starts_with("permission denied"), "{refused}");
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn messages_arrive_in_any_order_one_waits_and_a_script_delivers_and_takes_in_one_transaction(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(2, true)?;
    let t = net.home_token(A);
    for (seq, amount) in [10, 20, 30, 40].into_iter().enumerate() {
        assert_eq!(net.send(A, alice(), t, amount, B, bob()), Ok(seq as u64));
        net.check();
    }
    // The third first: it creates the wrapped token, since every Lock says how.
    for seq in [2, 0, 3] {
        net.deliver_one(A, seq, B).unwrap();
        net.check();
        assert_eq!(net.receive(B, A, seq, mallory()), 1);
        net.check();
    }
    let wt = net.wrapped(B, A, t).unwrap();
    // The second was not carried: its 20 stays locked, on its way.
    assert!(!net.delivered(B, A, 1) && net.delivered(B, A, 0) && net.delivered(B, A, 2) && net.delivered(B, A, 3));
    assert_eq!(net.quantities(A, t, B), (100, 80, 20, 0));
    assert_eq!(net.in_deposit(B, bob(), wt), 80);
    // It is carried later, by anyone: the one number that is not delivered.
    assert_eq!(net.carry(A, B), Ok(vec![1]));
    assert!(net.delivered(B, A, 1));
    assert_eq!(net.supply(B, wt), 100);
    assert_eq!(net.quantities(A, t, B), (100, 100, 0, 0));
    net.check();
    assert_eq!(net.take(B, bob(), wt), 100);

    // A SCRIPT (not the plugin, which may not put another service's
    // actions beside a proof) carries its own transfer in ONE transaction:
    // relay's checkpoint and delivery with their proofs, the bridge's
    // receive, then the receiver's accept and transfer out of the deposit.
    assert_eq!(net.send(A, alice(), t, 5, B, bob()), Ok(4));
    let channel = net.channels[&(B, A)];
    let (proofs, mut actions) = net.posting(A, 4, B, bob());
    assert_eq!(actions.len(), 2, "relay.checkpoint and relay.deliver");
    actions.push(Wrapper::pack_from(bob()).receive(channel, 4));
    actions.push(tokens::Wrapper::pack_from(bob()).accept(wt));
    actions.push(tokens::Wrapper::pack_from(bob()).transfer(wt, deposit(bob()), Address::own(bob()), 5.into(), memo("received"), vec![], 0, 0));
    net.chains[B].post(&proofs, actions).ok()?;
    assert!(net.delivered(B, A, 4) && net.finished(B, A, 4));
    assert!(net.waiting(B, A).is_empty());
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (0, 105));
    net.check();

    // If the script's own part fails, the delivery is undone with it, and is made again.
    assert_eq!(net.send(A, alice(), t, 6, B, bob()), Ok(5));
    let (proofs, mut actions) = net.posting(A, 5, B, bob());
    actions.push(Wrapper::pack_from(bob()).receive(channel, 5));
    actions.push(tokens::Wrapper::pack_from(bob()).transfer(wt, deposit(bob()), Address::own(bob()), 600.into(), memo("too much"), vec![], 0, 0));
    assert!(net.chains[B].post(&proofs, actions).ok().is_err());
    assert!(!net.delivered(B, A, 5));
    assert_eq!((net.supply(B, wt), net.quantities(A, t, B)), (105, (111, 105, 6, 0)));
    net.check();
    assert_eq!(net.carry(A, B), Ok(vec![5]));
    assert_eq!(net.in_deposit(B, bob(), wt), 6);
    net.check();
    Ok(())
}

// ---- the rules two honest chains show ----

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn rule_a_send_only_with_an_endorsed_channel_and_a_proven_message_only_on_it(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    // Each chain is registered on the other, with its proof of descent;
    // neither chain's producers have endorsed anything yet.
    let mut net = Net::new(2, false)?;
    let t = net.home_token(A);
    let u = net.home_token(B);

    // No send: what came back could never be accepted.
    refused(net.send(A, alice(), t, 100, B, bob()), NONE_ENDORSED);
    assert_eq!((net.balance(A, alice(), t), net.relay_sent(A, B)), (100_000, 0));

    // Endorsing is this chain's producers': not anybody's.
    let by_alice = relay::Wrapper::push_from(&net.chains[A].chain, alice()).endorse(net.channels[&(A, B)]);
    assert!(by_alice.trace.error_text().unwrap_or_default().contains("only this chain's producers"));
    refused(net.send(A, alice(), t, 100, B, bob()), NONE_ENDORSED);

    // A's producers endorse their channel for B: A sends. B's have not:
    // the Lock, REALLY PROVEN on B's channel for A, is delivered there
    // (relay needs no endorsement) and waits; B's bridge DOES NOT TAKE
    // IT. It stays locked, on its way.
    net.endorse(A, B);
    assert_eq!(net.send(A, alice(), t, 100, B, bob()), Ok(0));
    assert_eq!(net.deliver(A, B), Ok(vec![0]));
    assert_eq!(net.waiting(B, A), [(0, "not-taken".to_string(), 0)]);
    assert_eq!(net.receive(B, A, 0, bob()), 0);
    assert_eq!(net.waiting(B, A).len(), 1, "the row still waits");
    assert_eq!(net.wrapped(B, A, t), None);
    assert_eq!(net.quantities(A, t, B), (100, 0, 100, 0));
    net.check();
    // And B sends nothing to A.
    refused(net.send(B, bob(), u, 5, A, alice()), NONE_ENDORSED);

    // B's producers endorse: THE SAME ROW is received then.
    net.endorse(B, A);
    assert_eq!(net.waiting(B, A), [(0, "applied".to_string(), 0)]);
    assert_eq!(net.receive(B, A, 0, mallory()), 1);
    assert!(net.delivered(B, A, 0) && net.finished(B, A, 0));
    assert_eq!(net.quantities(A, t, B), (100, 100, 0, 0));
    net.check();
    // The endorsement is made once.
    let again = net.chains[B].as_producers(vec![relay::Wrapper::pack_from(PRODUCER_ACCOUNT_STRONG).endorse(net.channels[&(B, A)])]);
    assert!(again.ok().unwrap_err().to_string().contains("already endorsed"));
    // Now B's own token goes to A.
    assert_eq!(net.send(B, bob(), u, 5, A, alice()), Ok(0));
    assert_eq!(net.carry(B, A), Ok(vec![0]));
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn rule_a_wrapped_token_goes_only_home_and_a_return_from_b_reduces_only_the_vault_for_b(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(3, true)?;
    let t = net.home_token(A);
    assert_eq!(net.send(A, alice(), t, 300, B, bob()), Ok(0));
    assert_eq!(net.send(A, alice(), t, 5000, C, bob()), Ok(0));
    assert_eq!((net.carry(A, B), net.carry(A, C)), (Ok(vec![0]), Ok(vec![0])));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C)), (300, 5000));
    net.check();
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.take(B, bob(), wt), 300);

    // A WRAPPED TOKEN GOES ONLY HOME: not to the third chain, though B's producers endorsed a channel for it.
    assert!(net.endorsed(B, &net.id(C)));
    refused(net.send(B, bob(), wt, 100, C, alice()), WRAPPED_GOES_HOME);
    assert_eq!((net.balance(B, bob(), wt), net.relay_sent(B, C)), (300, 0), "nothing left his balance, and no message left B");
    // The plugin refuses it before signing, in the same words.
    let sending = plugin::Sending { units: 100, here: net.id(B), to_chain: net.id(C), receiver: alice().value, days: 7, home: Some(net.id(A)), unrecallable: true, uncancellable: true, endorsed: true };
    assert_eq!(plugin::refuse_send(&sending).as_deref(), Some(WRAPPED_GOES_HOME));
    net.check();

    // A RETURN FROM B is paid from the vault for B: C's is untouched.
    assert_eq!(net.send(B, bob(), wt, 200, A, alice()), Ok(0));
    assert_eq!(net.quantities(A, t, B), (300, 100, 0, 200));
    net.check();
    assert_eq!(net.carry(B, A), Ok(vec![0]));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C), net.in_deposit(A, alice(), t)), (100, 5000, 200));
    assert_eq!(net.quantities(A, t, C), (5000, 5000, 0, 0));
    net.check();
    // All that is left on B goes home; the vault for B is empty, C's whole.
    assert_eq!(net.send(B, bob(), wt, 100, A, alice()), Ok(1));
    assert_eq!(net.carry(B, A), Ok(vec![1]));
    assert_eq!((net.locked(A, t, B), net.locked(A, t, C), net.supply(B, wt)), (0, 5000, 0));
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn rule_arrivals_go_to_a_deposit_which_the_receiver_cannot_refuse(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    // BR-R4.
    let mut net = Net::new(2, true)?;
    let t = net.home_token(A);
    // Bob has never seen the wrapped token: it lands in his deposit, not his balance.
    net.send(A, alice(), t, 100, B, bob()).unwrap();
    assert_eq!(net.carry(A, B), Ok(vec![0]));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (100, 0));
    // Bob accepts the token and then REJECTS it: his balance refuses every deposit.
    let b = tokens::Wrapper::push_from(&net.chains[B].chain, bob());
    b.accept(wt).get()?;
    b.setState(wt, 2).get()?;
    // (The bridge's own account answers to the producer's key on these chains.)
    let by_bridge = net.chains[B].as_producers(vec![tokens::Wrapper::pack_from(BRIDGE).transfer(wt, deposit(bob()), Address::own(bob()), 1.into(), memo(""), vec![], 0, 0)]);
    refused(by_bridge.ok().map(|_| ()).map_err(|error| format!("{error:#}")), "the receiver rejects this token");
    // The delivery is not blocked.
    net.send(A, alice(), t, 50, B, bob()).unwrap();
    assert_eq!(net.carry(A, B), Ok(vec![1]));
    assert_eq!((net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)), (150, 0));
    net.check();
    // He lets it land again, and takes it.
    b.setState(wt, 1).get()?;
    assert_eq!(net.take(B, bob(), wt), 150);
    // The same on the home chain, for a Return: alice rejects her own chain's token.
    net.send(B, bob(), wt, 150, A, alice()).unwrap();
    tokens::Wrapper::push_from(&net.chains[A].chain, alice()).setState(t, 2).get()?;
    assert_eq!(net.carry(B, A), Ok(vec![0]));
    assert_eq!(net.in_deposit(A, alice(), t), 150);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn rule_only_a_token_its_issuer_cannot_take_back_or_cancel_is_sent_and_only_bridge_moves_a_vault(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::services::tokens::{TOKEN_UNCANCELLABLE, TOKEN_UNFREEZABLE, TOKEN_UNRECALLABLE};
    let mut net = Net::new(2, true)?;
    let open = |net: &Net, by: AccountNumber, token: u32| tx(&net.chains[A].chain, vec![Wrapper::pack_from(by).open(token)]);
    let cases = [(0, RECALLABLE), (TOKEN_UNCANCELLABLE, RECALLABLE), (TOKEN_UNRECALLABLE, CANCELLABLE), (TOKEN_UNRECALLABLE | TOKEN_UNFREEZABLE, CANCELLABLE)];
    let mut last = 0;
    for (settings, message) in cases {
        let t = net.new_token(A, settings);
        // The bridge does not open deposits of it, so nothing can be put in ...
        refused(open(&net, alice(), t), message);
        refused(net.send(A, alice(), t, 10, B, bob()), message);
        // ... and `send` itself says why.
        refused(net.send_alone(A, alice(), t, 10, net.id(B), bob()), message);
        // What the plugin refuses before signing is the same sentence.
        let sending = plugin::Sending {
            units: 10,
            here: net.id(A),
            to_chain: net.id(B),
            receiver: bob().value,
            days: 7,
            home: None,
            unrecallable: settings & TOKEN_UNRECALLABLE != 0,
            uncancellable: settings & TOKEN_UNCANCELLABLE != 0,
            endorsed: true,
        };
        assert_eq!(plugin::refuse_send(&sending).as_deref(), Some(message));
        assert_eq!(net.relay_sent(A, B), net.sent.borrow().len() as u64, "no message left");
        // Once the issuer gives both rights up, it is sent.
        for index in [0, 2] {
            tokens::Wrapper::push_from(&net.chains[A].chain, issuer()).setTokenConf(t, index, true).get()?;
        }
        open(&net, mallory(), t).unwrap();
        // (Opening again does nothing.)
        open(&net, alice(), t).unwrap();
        net.tokens[A].push(t);
        net.send(A, alice(), t, 10, B, bob()).unwrap();
        net.check();
        last = t;
    }
    assert_eq!(net.carry(A, B).map(|seqs| seqs.len()), Ok(4));
    net.check();

    // "`bridge` never calls recall", and nobody but the bridge moves what
    // is in a vault: not the sender, not the token's issuer.
    let vault = Address { trustee: BRIDGE, beneficiary: BRIDGE, kind: KIND_VAULT, tag: hex(&net.id(B)[..16]) };
    assert_eq!(net.locked(A, last, B), 10);
    for who in [alice(), bob(), issuer()] {
        let taken = tx(&net.chains[A].chain, vec![tokens::Wrapper::pack_from(who).transfer(last, vault.clone(), Address::own(who), 1.into(), memo(""), vec![], 0, 0)]);
        refused(taken, "not authorized");
    }
    // The bridge is the wrapped token's issuer and has no right over a
    // holder's balance: the token is unrecallable from its creation. (The
    // bridge's own account answers to the producer's key on these chains.)
    let wt = net.wrapped(B, A, last).unwrap();
    assert_eq!(net.take(B, bob(), wt), 10);
    let taken = net.chains[B].as_producers(vec![tokens::Wrapper::pack_from(BRIDGE).transfer(wt, Address::own(bob()), Address::own(BRIDGE), 1.into(), memo(""), vec![], 0, 0)]);
    refused(taken.ok().map(|_| ()).map_err(|error| format!("{error:#}")), "not authorized");
    assert_eq!(net.balance(B, bob(), wt), 10);
    net.check();
    // Nor does anybody send out of somebody else's deposit.
    tokens::Wrapper::push_from(&net.chains[A].chain, alice()).transfer(last, Address::own(alice()), deposit(alice()), 70.into(), memo(""), vec![], 0, 0).get()?;
    refused(net.send_alone(A, bob(), last, 70, net.id(B), bob()), "insufficient balance");
    assert_eq!(net.in_deposit(A, alice(), last), 70);
    net.check();
    Ok(())
}

// ---- sent back; and gofractally/psibase#2457 ----

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn a_transfer_to_nobody_comes_back_and_a_token_cycles_far_past_its_maximum(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(2, true)?;
    // A token ALL of which is issued: its maximum is what is in use.
    const MAX: u64 = 300_000;
    let t = net.new_token_of(A, bridge_core::WRAPPED_FLAGS, MAX);
    net.tokens[A].push(t);
    let nobody = account!("nobody");

    // TO AN ACCOUNT THAT DOES NOT EXIST ON B. Delivered with its real
    // proof; the bridge there mints nothing and sends it back.
    assert_eq!(net.send(A, alice(), t, 1000, B, nobody), Ok(0));
    assert_eq!(net.deliver(A, B), Ok(vec![0]));
    assert_eq!(net.waiting(B, A), [(0, "sent-back".to_string(), 0)]);
    assert_eq!(net.receive(B, A, 0, mallory()), 4);
    assert_eq!((net.wrapped(B, A, t), net.relay_sent(B, A)), (None, 1), "no wrapped token was made; an answer left B");
    assert!(net.held(B, A).is_empty() && net.waiting(B, A).is_empty());
    // The amount is on its way back: still locked, still counted.
    assert_eq!(net.quantities(A, t, B), (1000, 0, 0, 1000));
    net.check();
    // The answer, with ITS real proof, is released at home into the SENDER's deposit.
    assert_eq!(net.deliver(B, A), Ok(vec![0]));
    assert_eq!(net.waiting(A, B), [(0, "applied".to_string(), 0)]);
    assert_eq!(net.receive(A, B, 0, mallory()), 1);
    assert_eq!((net.in_deposit(A, alice(), t), net.quantities(A, t, B)), (1000, (0, 0, 0, 0)));
    net.check();
    assert_eq!(net.take(A, alice(), t), 1000);

    // THERE AND BACK, AGAIN AND AGAIN: more goes to B in all than can ever
    // be issued of the token. The wrapped token is taken back into the
    // bridge's pool and given out of it again: its issued total stays at
    // the most that was ever on B at once.
    let mut gone_to_b = 0;
    let mut wt = 0;
    for round in 0..4 {
        net.send(A, alice(), t, 90_000, B, bob()).unwrap();
        net.check();
        assert_eq!(net.carry(A, B).map(|seqs| seqs.len()), Ok(1));
        net.check();
        gone_to_b += 90_000;
        wt = net.wrapped(B, A, t).unwrap();
        assert_eq!((net.issued(B, wt), net.supply(B, wt)), (90_000, 90_000), "round {round}");
        assert!(net.issued(B, wt) <= MAX);
        assert_eq!(net.take(B, bob(), wt), 90_000);
        net.send(B, bob(), wt, 90_000, A, alice()).unwrap();
        net.check();
        assert_eq!((net.issued(B, wt), net.supply(B, wt)), (90_000, 0));
        assert_eq!(net.carry(B, A).map(|seqs| seqs.len()), Ok(1));
        net.check();
        assert_eq!(net.take(A, alice(), t), 90_000);
        assert_eq!(net.quantities(A, t, B), (0, 0, 0, 0));
    }
    assert!(gone_to_b > MAX, "{gone_to_b} went to B, of a token of which {MAX} can ever exist");
    let row = tokens::Wrapper::push_from(&net.chains[B].chain, bob()).getToken(wt).get()?.unwrap();
    assert_eq!((row.max_issued, row.issued, row.retired), (MAX, 90_000, 0));
    Ok(())
}
