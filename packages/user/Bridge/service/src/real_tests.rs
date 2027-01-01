//! The bridge between simulated chains that run THE REAL RELAY
//! (`relay-testing`): each chain has a producer with a key and runs BFT.
//! A send is a real `relay.send` of the body's SHA-256; a carrier fetches
//! the record with its claims and proofs from the sending chain's
//! `merkle+1` and the body from the bridge's `sent` event, and calls the
//! receiving bridge's `receive` in a transaction that carries the proofs,
//! which `verify-rly` checks before any action runs. A transfer that
//! expires is voided by a real `relay.void`, with the same proof, and its
//! notice is carried home with a real proof of its own. Nothing here can
//! be forged: these are the flows two honest chains show. What needs a
//! forged record or a second channel is in `tests.rs`, on a stand-in.
//!
//! After every step THE INVARIANT: vault for B = wrapped supply on B + on
//! its way to B + on its way from B, where a transfer is on its way from
//! when it is sent until relay on the other chain shows it accepted (a
//! refused receive undoes that) or the bridge at home shows it refunded.
//! The wrapped supply is the bridge's own answer (`supply`: issued less
//! retired less its pool).

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::{reason, KIND_DEPOSIT};
use psibase::services::producers::PRODUCER_ACCOUNT_STRONG;
use psibase::services::token_types::{Precision, TokenName};
use psibase::*;
use relay_core::{ChannelId, Record};
use relay_testing::{receivable, register, Receivable, TestChain};
use std::cell::RefCell;
use std::collections::BTreeMap;
use tokens::Address;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const RELAY: AccountNumber = relay::SERVICE;
const A: usize = 0;
const B: usize = 1;
const DAY: i64 = 86_400;
/// Every token of these tests: two decimal places, and this maximum.
const MAX_ISSUED: u64 = 1_000_000_000;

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
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn deposit(account: AccountNumber) -> Address {
    Address {
        trustee: BRIDGE,
        beneficiary: account,
        kind: tokens::Kind(KIND_DEPOSIT),
        tag: tokens::Tag::NONE,
    }
}

/// One transaction of several actions; the whole refusal if it fails.
fn tx(chain: &Chain, actions: Vec<Action>) -> Result<(), String> {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    chain.start_block();
    match trace.error_text() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Refused, and in the refusing service's own words (a refusal arrives
/// inside a longer text).
#[track_caller]
fn refused<T: std::fmt::Debug>(result: Result<T, String>, words: &str) {
    match result {
        Ok(done) => panic!("accepted ({done:?}); expected: {words}"),
        Err(error) => assert!(
            error.contains(words),
            "refused with: {error}\nexpected: {words}"
        ),
    }
}

/// What an action of a transaction answered, wherever it is in the trace.
fn answer_of(trace: &TransactionTrace, service: AccountNumber, method: &str) -> Option<Vec<u8>> {
    fn within<'a>(
        action: &'a ActionTrace,
        service: AccountNumber,
        method: MethodNumber,
    ) -> Option<&'a ActionTrace> {
        if action.action.service == service && action.action.method == method {
            return Some(action);
        }
        action
            .inner_traces
            .iter()
            .find_map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(inner) => within(inner, service, method),
                _ => None,
            })
    }
    trace
        .action_traces
        .iter()
        .find_map(|action| within(action, service, MethodNumber::from(method)))
        .map(|action| action.raw_retval.clone())
}

/// A transfer this test sent: what the invariant needs to know of it.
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

/// A void the bridge recorded, as its query lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Void {
    channel: Checksum256,
    to_chain: Checksum256,
    seq: u64,
    body_hash: Checksum256,
    refunded: bool,
}

/// Chains with tokens, the bridge and the real relay, every one
/// registered on every other.
struct Net {
    chains: Vec<TestChain>,
    /// (on, of): the channel chain `on` holds for chain `of`.
    channels: BTreeMap<(usize, usize), ChannelId>,
    /// Each chain's own tokens that were sent somewhere.
    tokens: Vec<Vec<u32>>,
    sent: RefCell<Vec<Sent>>,
}

impl Net {
    /// Every chain's producers endorse the channel of every other.
    fn new(count: usize) -> Result<Net, psibase::Error> {
        Net::with(count, &["Tokens", "Bridge"])
    }

    /// The same, of chains with these packages.
    fn with(count: usize, packages: &[&str]) -> Result<Net, psibase::Error> {
        let chains: Vec<TestChain> = (0..count)
            .map(|n| TestChain::boot(n as u8 + 1, packages))
            .collect();
        for chain in &chains {
            for account in [alice(), bob(), mallory(), issuer()] {
                chain.new_account(account)?;
            }
        }
        let mut channels = BTreeMap::new();
        for on in 0..count {
            for of in (0..count).filter(|of| *of != on) {
                let channel = register(&chains[on], &chains[of], mallory())?;
                // A real `relay.endorse`, signed with the producer's key.
                chains[on]
                    .as_producers(vec![
                        relay::Wrapper::pack_from(PRODUCER_ACCOUNT_STRONG).endorse(channel)
                    ])
                    .ok()?;
                channels.insert((on, of), channel);
            }
        }
        Ok(Net {
            chains,
            channels,
            tokens: vec![Vec::new(); count],
            sent: RefCell::new(Vec::new()),
        })
    }

    fn id(&self, n: usize) -> Checksum256 {
        self.chains[n].id
    }

    /// A token of chain `on` that can be sent, 1000.00 to alice and to
    /// bob, opened to deposits at the bridge; the invariant follows it.
    fn home_token(&mut self, on: usize) -> u32 {
        let chain = &self.chains[on].chain;
        let t = tokens::Wrapper::push_from(chain, issuer());
        let token = t
            .createWith(
                Precision::new(2).unwrap(),
                MAX_ISSUED.into(),
                tokens::TokenSettings(bridge_core::WRAPPED_FLAGS),
                tokens::Proxies::NONE,
            )
            .get()
            .unwrap();
        t.mint(token, 300_000.into(), memo("")).get().unwrap();
        for account in [alice(), bob()] {
            let a = tokens::Wrapper::push_from(chain, account);
            a.accept(token).get().unwrap();
            a.setState(token, 1).get().unwrap();
            t.transfer(
                token,
                Address::own(issuer()),
                Address::own(account),
                100_000.into(),
                memo(""),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
            .get()
            .unwrap();
        }
        Wrapper::push_from(chain, alice())
            .open(token)
            .get()
            .unwrap();
        self.tokens[on].push(token);
        token
    }

    fn balance(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, account)
            .getBalance(token, account)
            .get()
            .unwrap()
            .value
    }
    fn in_deposit(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, account)
            .getEscrow(token, deposit(account))
            .get()
            .unwrap()
            .amount
            .value
    }
    /// What the bridge took back of a wrapped token and has not given
    /// out again. The token ledger shows the pool only to the bridge
    /// (a party of it), and nobody signs as the bridge here: it is what
    /// was issued, less what was retired, less the supply the bridge
    /// answers (`supply` is issued less retired less the pool).
    fn in_pool(&self, on: usize, token: u32) -> u64 {
        let row = tokens::Wrapper::push_from(&self.chains[on].chain, alice())
            .getToken(token)
            .get()
            .unwrap()
            .unwrap();
        row.issued - row.retired - self.supply(on, token)
    }
    /// All that was ever minted of a token: the token ledger's total, which only grows.
    fn issued(&self, on: usize, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on].chain, alice())
            .getToken(token)
            .get()
            .unwrap()
            .unwrap()
            .issued
    }

    // The bridge's queries, as another chain's page reads them.
    fn query(&self, on: usize, body: &str) -> serde_json::Value {
        self.chains[on].query(BRIDGE, body)
    }
    fn locked(&self, on: usize, token: u32, of: usize) -> u64 {
        self.query(
            on,
            &format!(
                r#"vault(token: {token}, chain: "{}")"#,
                hex(&self.id(of)[..])
            ),
        )["vault"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    }
    fn wrapped(&self, on: usize, home: usize, token: u32) -> Option<u32> {
        self.query(
            on,
            &format!(
                r#"wrapped(homeChain: "{}", homeToken: {token})"#,
                hex(&self.id(home)[..])
            ),
        )["wrapped"]
            .as_u64()
            .map(|token| token as u32)
    }
    /// A wrapped token's supply as the invariant means it: the bridge's own answer.
    fn supply(&self, on: usize, token: u32) -> u64 {
        self.query(on, &format!("supply(localToken: {token})"))["supply"]
            .as_str()
            .expect("a wrapped token")
            .parse()
            .unwrap()
    }
    /// The voids the bridge on `on` recorded, on every channel.
    fn voids(&self, on: usize) -> Vec<Void> {
        let rows =
            self.query(on, "voided { channel toChain seq bodyHash refunded }")["voided"].clone();
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| Void {
                channel: unhex(row["channel"].as_str().unwrap()).try_into().unwrap(),
                to_chain: unhex(row["toChain"].as_str().unwrap()).try_into().unwrap(),
                seq: row["seq"].as_str().unwrap().parse().unwrap(),
                body_hash: unhex(row["bodyHash"].as_str().unwrap()).try_into().unwrap(),
                refunded: row["refunded"].as_bool().unwrap(),
            })
            .collect()
    }
    /// THE BODY OF A TRANSFER, where a carrier finds it: the bridge's
    /// `sent` event, through the query every sending service answers.
    fn body(&self, from: usize, to: usize, seq: u64) -> Vec<u8> {
        let data = self.query(
            from,
            &format!(
                r#"relayBody(toChain: "{}", seq: "{seq}")"#,
                hex(&self.id(to)[..])
            ),
        );
        unhex(
            data["relayBody"]
                .as_str()
                .expect("the sent event has the body"),
        )
    }

    // The real relay's queries.
    /// How many records chain `from` has sent to chain `to`: transfers and notices.
    fn relay_sent(&self, from: usize, to: usize) -> u64 {
        self.chains[from].query(
            RELAY,
            &format!(r#"sent(toChain: "{}")"#, hex(&self.id(to)[..])),
        )["sent"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    }
    /// (processed, voided): what relay on `to` holds of record `seq` of
    /// `from`, under the channel `to`'s bridge listens on.
    fn relay_holds(&self, to: usize, from: usize, seq: u64) -> (bool, bool) {
        let reply = self.chains[to].query(
            RELAY,
            &format!(
                r#"processed(channel: "{}", seq: "{seq}") {{ processed voided }}"#,
                hex(&self.channels[&(to, from)][..])
            ),
        );
        (
            reply["processed"]["processed"].as_bool().unwrap(),
            reply["processed"]["voided"].as_bool().unwrap(),
        )
    }
    /// The channel chain `on`'s bridge has declared for chain `of`, if any.
    fn listening(&self, on: usize, of: usize) -> Option<ChannelId> {
        let reply = self.chains[on].query(
            RELAY,
            &format!(
                r#"listening(service: "bridge", chain: "{}")"#,
                hex(&self.id(of)[..])
            ),
        );
        reply["listening"]
            .as_str()
            .map(|channel| unhex(channel).try_into().unwrap())
    }

    /// THE USER'S ONE TRANSACTION on the sending chain: into the deposit,
    /// and `send`, to be received within a day. The transfer's number.
    fn deposit_and_send(
        &self,
        on: usize,
        user: AccountNumber,
        token: u32,
        home: (usize, u32),
        amount: u64,
        to: usize,
        receiver: AccountNumber,
    ) -> Result<u64, String> {
        self.sending(on, user, token, home, amount, to, receiver, true)
    }
    /// `send` alone, out of what is in the deposit already.
    fn send(
        &self,
        on: usize,
        user: AccountNumber,
        token: u32,
        home: (usize, u32),
        amount: u64,
        to: usize,
        receiver: AccountNumber,
    ) -> Result<u64, String> {
        self.sending(on, user, token, home, amount, to, receiver, false)
    }
    #[allow(clippy::too_many_arguments)]
    fn sending(
        &self,
        on: usize,
        user: AccountNumber,
        token: u32,
        home: (usize, u32),
        amount: u64,
        to: usize,
        receiver: AccountNumber,
        deposit_first: bool,
    ) -> Result<u64, String> {
        let seq = self.relay_sent(on, to);
        let mut actions = Vec::new();
        if deposit_first {
            actions.push(tokens::Wrapper::pack_from(user).transfer(
                token,
                Address::own(user),
                deposit(user),
                amount.into(),
                memo("to send"),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            ));
        }
        actions.push(Wrapper::pack_from(user).send(token, amount.into(), self.id(to), receiver, 1));
        tx(&self.chains[on].chain, actions)?;
        assert_eq!(self.relay_sent(on, to), seq + 1, "one record left");
        self.sent.borrow_mut().push(Sent {
            from: on,
            to,
            seq,
            home: home.0,
            token: home.1,
            amount,
        });
        Ok(seq)
    }

    /// WHAT A CARRIER FETCHES for record `seq` of `from` for `to`: the
    /// record, and its claims and proofs for `to`'s channel. (The sending
    /// chain is first taken past the record's checkpoint.)
    fn proven(&self, from: usize, seq: u64, to: usize) -> Receivable {
        let chain = &self.chains[from];
        chain.produce_to(chain.checkpoint_after(chain.head()));
        receivable(chain, &self.chains[to], self.channels[&(to, from)], seq)
            .expect("the record is proven to its checkpoint")
    }

    /// THE BRIDGE'S `receive` on chain `to`, by anybody, in a transaction
    /// that carries the record's proofs, with `body` beside the record.
    /// What it answered, or the refusal.
    fn receive(
        &self,
        to: usize,
        from: usize,
        got: &Receivable,
        body: &[u8],
    ) -> Result<bool, String> {
        let action = Wrapper::pack_from(mallory()).receive(
            self.channels[&(to, from)],
            got.checkpoint.clone(),
            got.events.clone(),
            got.record.clone(),
            body.to_vec(),
        );
        let trace = self.chains[to].post(&got.proofs, vec![action]);
        if let Some(error) = trace.error_text() {
            return Err(error);
        }
        Ok(answer_of(&trace, BRIDGE, "receive")
            .and_then(|bytes| psio::from_pssz::<bool>(&bytes).ok())
            .expect("receive answers"))
    }

    /// THE CARRIER: transfer `seq` of `from`'s bridge for `to`, with its
    /// real proof and its body out of the `sent` event.
    fn carry(&self, from: usize, seq: u64, to: usize) -> Result<bool, String> {
        self.receive(
            to,
            from,
            &self.proven(from, seq, to),
            &self.body(from, to, seq),
        )
    }

    /// A NOTICE of `from`'s relay for `to` (record `seq` of its numbering),
    /// with its real proof and the body anybody rebuilds.
    fn carry_notice(
        &self,
        from: usize,
        seq: u64,
        to: usize,
        voided: &Record,
    ) -> Result<bool, String> {
        let body = relay::Voided {
            seq: voided.seq,
            bodyHash: voided.bodyHash,
        }
        .body();
        self.receive(to, from, &self.proven(from, seq, to), &body)
    }

    /// THE REAL `relay.void` on chain `to`, by anybody, of record `seq`
    /// of `from`, with the record's proof and no body. The number of the
    /// notice among `to`'s records for `from`.
    fn void(&self, to: usize, from: usize, seq: u64) -> Result<u64, String> {
        let got = self.proven(from, seq, to);
        let notice = self.relay_sent(to, from);
        let action = relay::Wrapper::pack_from(mallory()).void(
            self.channels[&(to, from)],
            got.checkpoint.clone(),
            got.events.clone(),
            got.record.clone(),
        );
        let trace = self.chains[to].post(&got.proofs, vec![action]);
        match trace.error_text() {
            Some(error) => Err(error),
            None => {
                assert_eq!(self.relay_sent(to, from), notice + 1, "one notice left");
                Ok(notice)
            }
        }
    }

    /// THE BRIDGE'S `refund`, by anybody (mallory: not the sender).
    fn refund(&self, on: usize, of: usize, seq: u64, body: &[u8]) -> Result<bool, String> {
        let done = Wrapper::push_from(&self.chains[on].chain, mallory()).refund(
            self.channels[&(on, of)],
            seq,
            body.to_vec(),
        );
        match done.trace.error_text() {
            Some(error) => Err(error),
            None => Ok(done.get().unwrap()),
        }
    }

    /// Whether a transfer is still ON ITS WAY: relay where it is for has
    /// not accepted it, and the bridge at home has not refunded it.
    /// (Expired, voided, its notice not yet home, the void recorded and
    /// not yet refunded: all on its way.)
    fn on_its_way(&self, m: &Sent) -> bool {
        let (processed, voided) = self.relay_holds(m.to, m.from, m.seq);
        let applied = processed && !voided;
        let refunded = self.voids(m.from).iter().any(|void| {
            void.channel == self.channels[&(m.from, m.to)] && void.seq == m.seq && void.refunded
        });
        !applied && !refunded
    }

    /// (vault for b, wrapped supply on b, on its way to b, on its way from b).
    fn quantities(&self, home: usize, token: u32, b: usize) -> (u64, u64, u64, u64) {
        let vault = self.locked(home, token, b);
        let supply = self
            .wrapped(b, home, token)
            .map_or(0, |wrapped| self.supply(b, wrapped));
        let sent = self.sent.borrow();
        let on_its_way = |from: usize, to: usize| -> u64 {
            sent.iter()
                .filter(|m| {
                    m.from == from
                        && m.to == to
                        && m.home == home
                        && m.token == token
                        && self.on_its_way(m)
                })
                .map(|m| m.amount)
                .sum()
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

    /// A LOCK'S BODY FROM WHAT ITS SENDER KNOWS: the home chain, the
    /// token, its precision and maximum, the amount, the receiver, the sender.
    fn lock_body(
        &self,
        home: usize,
        token: u32,
        amount: u64,
        receiver: AccountNumber,
        sender: AccountNumber,
    ) -> Vec<u8> {
        payload::pack(&BridgePayload::Lock(Lock {
            token: TokenRef {
                home: self.id(home).into(),
                token,
            },
            precision: 2,
            maxIssued: MAX_ISSUED,
            amount,
            receiver: receiver.value,
            name: bridge_core::payload::NO_NAME,
            issuer: issuer().value,
            sender: Some(sender.value),
        }))
        .unwrap()
    }

    /// A RETURN'S: the home chain, the home token, the amount, the receiver, the sender.
    fn return_body(
        &self,
        home: usize,
        token: u32,
        amount: u64,
        receiver: AccountNumber,
        sender: AccountNumber,
    ) -> Vec<u8> {
        payload::pack(&BridgePayload::Return(Return {
            token: TokenRef {
                home: self.id(home).into(),
                token,
            },
            amount,
            receiver: receiver.value,
            sender: Some(sender.value),
        }))
        .unwrap()
    }
}

// ---- the two flows ----

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn there_and_back_through_the_real_relay(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut net = Net::new(2)?;
    let t = net.home_token(A);
    let (on_a, on_b) = (net.channels[&(A, B)], net.channels[&(B, A)]);
    net.check();
    assert_eq!(
        (net.listening(A, B), net.listening(B, A)),
        (None, None),
        "nothing is declared before the bridge has anything to do with a chain"
    );

    // LOCK on A: out of alice's balance, through her deposit, into the vault for B.
    // WHERE THE BLOCKS ARE, for the record: nothing below assumes it. A
    // transfer is proven from the first checkpoint after the sending
    // chain's head AT THE TIME IT IS CARRIED (`Net::proven` produces to
    // it), wherever boot and the pushes before it happened to end.
    let before = net.chains[A].head();
    assert_eq!(
        net.deposit_and_send(A, alice(), t, (A, t), 1000, B, bob()),
        Ok(0)
    );
    let after = net.chains[A].head();
    println!("BLOCKS on A: head {before} before the send, {after} after it; the next checkpoint after that is block {}", net.chains[A].checkpoint_after(after));
    assert_eq!(
        (net.balance(A, alice(), t), net.in_deposit(A, alice(), t)),
        (99_000, 0)
    );
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    // THE SEND DECLARED the channel A's bridge listens on for B.
    assert_eq!(
        (net.listening(A, B), net.listening(B, A)),
        (Some(on_a), None)
    );

    // WHAT A CARRIER FETCHES: the record, proven; and the body, from the
    // bridge's `sent` event. The record names the body's SHA-256, and the
    // body is what its sender knows, byte for byte.
    let got = net.proven(A, 0, B);
    let body = net.body(A, B, 0);
    assert_eq!(
        (
            got.record.fromChain,
            got.record.toChain,
            got.record.seq,
            got.record.fromService,
            got.record.toService
        ),
        (net.id(A), net.id(B), 0, BRIDGE, BRIDGE)
    );
    assert_eq!(got.record.bodyHash, sha256(&body));
    assert_eq!(body, net.lock_body(A, t, 1000, bob(), alice()));

    // A WRONG BODY BESIDE A TRUE PROOF is refused: a larger amount,
    // another receiver, one byte changed, nothing. Nothing is kept:
    // relay's mark included.
    let mut one_byte = body.clone();
    *one_byte.last_mut().unwrap() ^= 1;
    for other in [
        net.lock_body(A, t, 100_000, bob(), alice()),
        net.lock_body(A, t, 1000, mallory(), alice()),
        one_byte,
        vec![],
    ] {
        refused(
            net.receive(B, A, &got, &other),
            reason::words(reason::NOT_THE_BODY),
        );
        assert_eq!(net.relay_holds(B, A, 0), (false, false));
        assert_eq!(net.wrapped(B, A, t), None);
        assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    }
    assert_eq!(
        net.listening(B, A),
        None,
        "a refused receive declares nothing"
    );

    // THE SAME RECORD WITH ITS TRUE BODY: received. Into bob's deposit,
    // not his balance; and B's bridge, which never sent to A, declared
    // its channel in this first receive.
    let got = net.proven(A, 0, B);
    assert_eq!(net.receive(B, A, &got, &body), Ok(true));
    assert_eq!(net.listening(B, A), Some(on_b));
    assert_eq!(net.relay_holds(B, A, 0), (true, false));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    assert_eq!(
        (
            net.in_deposit(B, bob(), wt),
            net.balance(B, bob(), wt),
            net.issued(B, wt),
            net.in_pool(B, wt)
        ),
        (1000, 0, 1000, 0)
    );
    net.check();
    // A SECOND RECEIVE of the same record, with the same proof: false, and nothing changes.
    assert_eq!(net.carry(A, 0, B), Ok(false));
    assert_eq!(
        (
            net.in_deposit(B, bob(), wt),
            net.issued(B, wt),
            net.supply(B, wt)
        ),
        (1000, 1000, 1000)
    );
    net.check();

    // THE FIRST ARRIVAL, THE RECEIVER'S PART: bob has never seen this
    // token. In a second transaction, his own, he accepts it and takes it
    // out of his deposit.
    tx(
        &net.chains[B].chain,
        vec![
            tokens::Wrapper::pack_from(bob()).accept(wt),
            tokens::Wrapper::pack_from(bob()).transfer(
                wt,
                deposit(bob()),
                Address::own(bob()),
                1000.into(),
                memo(""),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        (net.in_deposit(B, bob(), wt), net.balance(B, bob(), wt)),
        (0, 1000)
    );
    net.check();

    // BACK: 400 on B is taken into the pool, not burned; released on A
    // into alice's deposit, with a real proof of B's record.
    assert_eq!(
        net.deposit_and_send(B, bob(), wt, (A, t), 400, A, alice()),
        Ok(0)
    );
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.balance(B, bob(), wt)
        ),
        (400, 1000, 600)
    );
    assert_eq!(net.quantities(A, t, B), (1000, 600, 0, 400));
    net.check();
    assert_eq!(
        net.body(B, A, 0),
        net.return_body(A, t, 400, alice(), bob())
    );
    assert_eq!(
        net.proven(B, 0, A).record.bodyHash,
        sha256(&net.body(B, A, 0))
    );
    assert_eq!(net.carry(B, 0, A), Ok(true));
    assert_eq!(net.quantities(A, t, B), (600, 600, 0, 0));
    assert_eq!(net.in_deposit(A, alice(), t), 400);
    net.check();
    assert_eq!(net.carry(B, 0, A), Ok(false));
    assert_eq!(
        (net.in_deposit(A, alice(), t), net.locked(A, t, B)),
        (400, 600)
    );

    // A second Lock is paid FROM THE POOL first; one for more than the
    // pool has, the pool and the rest minted.
    net.deposit_and_send(A, alice(), t, (A, t), 50, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, 1, B), Ok(true));
    assert_eq!(
        (net.issued(B, wt), net.in_pool(B, wt), net.supply(B, wt)),
        (1000, 350, 650)
    );
    net.check();
    net.deposit_and_send(A, alice(), t, (A, t), 500, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, 2, B), Ok(true));
    assert_eq!(
        (net.issued(B, wt), net.in_pool(B, wt), net.supply(B, wt)),
        (1150, 0, 1150)
    );
    assert_eq!(net.in_deposit(B, bob(), wt), 550);
    net.check();

    // THE TOTALS, as anybody reads them: three transfers of 1550 left A for
    // B and one of 400 came back; on B the same, seen from there. One row a
    // (network, token), counted when a transfer leaves and when it is
    // received (the second carry of one message counted nothing).
    let totals = |on: usize, of: usize| {
        net.query(on, &format!(r#"totals(chain: "{}") {{ token sent sentUnits received receivedUnits returned returnedUnits }}"#, hex(&net.id(of)[..])))["totals"].clone()
    };
    assert_eq!(
        totals(A, B),
        serde_json::json!([{ "token": t, "sent": "3", "sentUnits": "1550", "received": "1", "receivedUnits": "400", "returned": "0", "returnedUnits": "0" }])
    );
    assert_eq!(
        totals(B, A),
        serde_json::json!([{ "token": wt, "sent": "1", "sentUnits": "400", "received": "3", "receivedUnits": "1550", "returned": "0", "returnedUnits": "0" }])
    );
    // The day's figures are of the day of the last crossing, by block time.
    let today = net.query(
        B,
        &format!(
            r#"totals(chain: "{}") {{ day receivedThatDay receivedUnitsThatDay }}"#,
            hex(&net.id(A)[..])
        ),
    )["totals"][0]
        .clone();
    // (The tester's chain starts its clock at 1970: the day is whatever that makes it, and all three were on it.)
    assert_eq!(
        (
            today["receivedThatDay"].as_str(),
            today["receivedUnitsThatDay"].as_str()
        ),
        (Some("3"), Some("1550"))
    );
    Ok(())
}

// ---- expired, voided by the real relay, and refunded ----

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn a_lock_that_expires_is_voided_by_the_real_relay_and_refunded_from_the_vault_once(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(2)?;
    let t = net.home_token(A);
    let (on_a, on_b) = (net.channels[&(A, B)], net.channels[&(B, A)]);
    net.deposit_and_send(A, alice(), t, (A, t), 1000, B, bob())
        .unwrap();
    let body = net.body(A, B, 0);
    let record = net.proven(A, 0, B).record;
    assert_eq!(record.bodyHash, sha256(&body));
    // BEFORE ANY NOTICE: no refund.
    refused(
        net.refund(A, B, 0, &body),
        reason::words(reason::NOT_VOIDED),
    );
    // B's bridge has had nothing to do with A: it has declared no
    // channel, and relay voids only where the service listens.
    refused(
        net.void(B, A, 0),
        "the service the message is for has declared no channel for that chain",
    );
    assert_eq!(
        Wrapper::push_from(&net.chains[B].chain, mallory())
            .listen(net.id(A))
            .get()?,
        on_b
    );
    assert_eq!(net.listening(B, A), Some(on_b));
    // Not yet expired: not voided.
    refused(
        net.void(B, A, 0),
        "the message has not expired: the service it is for can still accept it",
    );

    // Nobody carries it. At its expiry, by B's clock, relay refuses it
    // even with its true proof and body.
    net.chains[B].at(record.expires);
    refused(
        net.carry(A, 0, B),
        "the message has expired: it can no longer be accepted",
    );
    assert_eq!(net.wrapped(B, A, t), None);
    // VOIDED on B, by anybody, with the record's proof and no body.
    let notice = net.void(B, A, 0).unwrap();
    assert_eq!(net.relay_holds(B, A, 0), (true, true));
    refused(
        net.void(B, A, 0),
        "the message has been processed: it was accepted, or voided already",
    );
    // Voided, it is still locked and still on its way; and still no refund.
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    refused(
        net.refund(A, B, 0, &body),
        reason::words(reason::NOT_VOIDED),
    );

    // THE NOTICE: relay's own record home, proven like any other, naming
    // the hash of `Voided { seq, bodyHash }`: 40 bytes, which the
    // bridge's own packing gives too.
    let n = net.proven(B, notice, A);
    let notice_body = relay::Voided {
        seq: 0,
        bodyHash: record.bodyHash,
    }
    .body();
    assert_eq!(notice_body.len(), 40);
    assert_eq!(
        notice_body,
        payload::pack_voided(&payload::Voided {
            seq: 0,
            bodyHash: record.bodyHash.into()
        })
    );
    assert_eq!(
        (
            n.record.fromChain,
            n.record.toChain,
            n.record.fromService,
            n.record.toService,
            n.record.bodyHash
        ),
        (net.id(B), net.id(A), RELAY, BRIDGE, sha256(&notice_body))
    );
    // With another body beside its true proof, the notice records nothing.
    refused(
        net.receive(
            A,
            B,
            &n,
            &relay::Voided {
                seq: 1,
                bodyHash: record.bodyHash,
            }
            .body(),
        ),
        reason::words(reason::NOT_THE_BODY),
    );
    refused(
        net.receive(A, B, &n, &body),
        reason::words(reason::NOT_THE_BODY),
    );
    assert!(net.voids(A).is_empty());
    // CARRIED HOME with its real proof: the void is recorded. Nothing is paid yet.
    assert_eq!(net.carry_notice(B, notice, A, &record), Ok(true));
    let row = Void {
        channel: on_a,
        to_chain: net.id(B),
        seq: 0,
        body_hash: record.bodyHash,
        refunded: false,
    };
    assert_eq!(net.voids(A), [row.clone()]);
    assert_eq!(
        (net.in_deposit(A, alice(), t), net.quantities(A, t, B)),
        (0, (1000, 0, 1000, 0))
    );
    net.check();
    // The same notice again: false. Relay tells again (another record):
    // false too, and still one row.
    assert_eq!(net.carry_notice(B, notice, A, &record), Ok(false));
    relay::Wrapper::push_from(&net.chains[B].chain, mallory())
        .notify(on_b, 0)
        .get()?;
    assert_eq!(net.carry_notice(B, notice + 1, A, &record), Ok(false));
    assert_eq!(net.voids(A), [row.clone()]);

    // REFUND WITH ANOTHER BODY: refused, and nothing moves.
    let mut one_byte = body.clone();
    one_byte[10] ^= 0x80;
    for other in [
        net.lock_body(A, t, 1001, bob(), alice()),
        net.lock_body(A, t, 1000, bob(), mallory()),
        one_byte,
        notice_body.clone(),
        vec![],
    ] {
        refused(
            net.refund(A, B, 0, &other),
            reason::words(reason::NOT_THE_BODY),
        );
    }
    refused(
        net.refund(A, B, 1, &body),
        reason::words(reason::NOT_VOIDED),
    );
    assert_eq!(
        (
            net.in_deposit(A, alice(), t),
            net.in_deposit(A, mallory(), t),
            net.locked(A, t, B)
        ),
        (0, 0, 1000)
    );

    // THE REFUND, by mallory, with the body rebuilt from what the sender
    // knows: THE SENDER has it, in her deposit, out of the vault for B.
    assert_eq!(
        net.refund(A, B, 0, &net.lock_body(A, t, 1000, bob(), alice())),
        Ok(true)
    );
    assert_eq!(
        (
            net.in_deposit(A, alice(), t),
            net.in_deposit(A, mallory(), t),
            net.locked(A, t, B)
        ),
        (1000, 0, 0)
    );
    assert_eq!(
        net.voids(A),
        [Void {
            refunded: true,
            ..row
        }]
    );
    assert_eq!(net.quantities(A, t, B), (0, 0, 0, 0));
    net.check();
    // ONCE: a second answers false, and pays nothing.
    assert_eq!(net.refund(A, B, 0, &body), Ok(false));
    assert_eq!(
        (net.in_deposit(A, alice(), t), net.locked(A, t, B)),
        (1000, 0)
    );
    assert_eq!(
        net.wrapped(B, A, t),
        None,
        "the voided Lock was never received"
    );
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge"))]
fn a_return_that_expires_is_voided_by_the_real_relay_and_refunded_from_the_pool_and_by_minting(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(2)?;
    let t = net.home_token(A);
    let on_b = net.channels[&(B, A)];
    net.deposit_and_send(A, alice(), t, (A, t), 1000, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();

    // 1. Bob sends 300 home out of his deposit: into the pool. Nobody carries it.
    assert_eq!(net.send(B, bob(), wt, (A, t), 300, A, alice()), Ok(0));
    let body = net.body(B, A, 0);
    assert_eq!(body, net.return_body(A, t, 300, alice(), bob()));
    let record = net.proven(B, 0, A).record;
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.in_deposit(B, bob(), wt)
        ),
        (300, 1000, 700)
    );
    assert_eq!(net.quantities(A, t, B), (1000, 700, 0, 300));
    // 2. A Lock of 250 arrives on B and is PAID OUT OF THAT POOL.
    let lock = net
        .deposit_and_send(A, alice(), t, (A, t), 250, B, mallory())
        .unwrap();
    assert_eq!(net.carry(A, lock, B), Ok(true));
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.in_deposit(B, mallory(), wt)
        ),
        (50, 1000, 250)
    );
    assert_eq!(net.quantities(A, t, B), (1250, 950, 0, 300));
    net.check();
    // 3. The Return expires, by A's clock, and is voided at home by the
    // real relay. (A's bridge sent to B: it is listening already.)
    net.chains[A].at(record.expires);
    refused(
        net.carry(B, 0, A),
        "the message has expired: it can no longer be accepted",
    );
    let notice = net.void(A, B, 0).unwrap();
    assert_eq!(net.quantities(A, t, B), (1250, 950, 0, 300));
    net.check();
    refused(
        net.refund(B, A, 0, &body),
        reason::words(reason::NOT_VOIDED),
    );
    // Its notice, carried to B with its real proof, is recorded there.
    assert_eq!(net.carry_notice(A, notice, B, &record), Ok(true));
    assert_eq!(
        net.voids(B),
        [Void {
            channel: on_b,
            to_chain: net.id(A),
            seq: 0,
            body_hash: record.bodyHash,
            refunded: false
        }]
    );
    net.check();
    refused(
        net.refund(B, A, 0, &net.return_body(A, t, 301, alice(), bob())),
        reason::words(reason::NOT_THE_BODY),
    );
    // ITS REFUND: the 50 the pool has, and 250 MINTED (the original is
    // still locked at home for it). Into BOB's deposit; nothing was
    // released at home.
    assert_eq!(net.refund(B, A, 0, &body), Ok(true));
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.in_deposit(B, bob(), wt)
        ),
        (0, 1250, 1000)
    );
    assert_eq!(
        (net.locked(A, t, B), net.in_deposit(A, alice(), t)),
        (1250, 0)
    );
    assert_eq!(net.quantities(A, t, B), (1250, 1250, 0, 0));
    net.check();
    assert_eq!(net.refund(B, A, 0, &body), Ok(false));
    assert_eq!(
        (net.issued(B, wt), net.in_deposit(B, bob(), wt)),
        (1250, 1000)
    );
    let _ = DAY;
    Ok(())
}

// ---- a wrapped token's name in the token ledger ----

const C: usize = 2;

impl Net {
    /// Chain `of` says what it is called (its Branding service's own
    /// action, by its producers).
    fn call_itself(&self, of: usize, name: &str) {
        let branding = relay_core::BRANDING;
        self.chains[of]
            .as_producers(vec![Action {
                sender: branding,
                service: branding,
                method: MethodNumber::from("setNetworkName"),
                rawData: psio::to_pssz(&(name.to_string(),)).into(),
            }])
            .ok()
            .unwrap();
    }
    /// What chain `of` calls itself is PROVEN on chain `on`'s channel of it: anyone carries it.
    fn prove_name(&self, of: usize, on: usize) {
        let (from, to, channel) = (&self.chains[of], &self.chains[on], self.channels[&(on, of)]);
        from.produce_to(from.checkpoint_after(from.head()));
        let proof = relay_testing::name_proof(from, to, channel).expect("the name event, proven");
        let naming = relay::Wrapper::pack_from(mallory()).setName(
            channel,
            proof.checkpoint.clone(),
            proof.events.clone(),
            proof.event.serial,
            proof.event.time,
            proof.event.name.clone(),
            proof.event.profile.clone(),
        );
        assert_eq!(to.post(&proof.proofs, vec![naming]).error_text(), None);
    }
    /// The token's issuer on chain `on` names it, in the token ledger.
    fn issuer_names(&self, on: usize, token: u32, name: &str) {
        tokens::Wrapper::push_from(&self.chains[on].chain, issuer())
            .setName(token, TokenName::from_exact(name).expect("a name"))
            .get()
            .unwrap();
    }
    /// What the token ledger of chain `on` calls a token: (issuer, name), or nothing.
    fn ledger_name(&self, on: usize, token: u32) -> Option<(AccountNumber, String)> {
        tokens::Wrapper::push_from(&self.chains[on].chain, alice())
            .getName(token)
            .get()
            .unwrap()
            .map(|n| (n.issuer, n.name.text().expect("a name's code")))
    }
    /// The bridge's `name(token)` on chain `on`, by anybody: whether the token has a name after it.
    fn name(&self, on: usize, token: u32) -> Result<bool, String> {
        Wrapper::push_from(&self.chains[on].chain, mallory())
            .name(token)
            .get()
            .map_err(|e| e.to_string())
    }
}

/// A WRAPPED TOKEN IS CALLED `bridge.<network>-<home name>` IN THE TOKEN
/// LEDGER, one name: the network part from what the source network calls
/// itself, PROVEN here; the rest what its home chain calls it (a `Lock`
/// carries the name's number). Given at the first receive where both are
/// known; else later, by anybody's `name(token)`; where the bridge
/// already has a token of that name, with a digit after the network
/// part; where no such name is free, never. Against the real token
/// ledger and the real relay.
#[psibase::test_case(packages("Merkle", "Relay", "Tokens", "Bridge", "Branding"))]
fn a_wrapped_token_is_named_in_the_ledger_after_its_network_and_its_home_name(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::with(3, &["Tokens", "Bridge", "Branding"])?;
    let named = |name: &str| Some((BRIDGE, name.to_string()));

    // 1. UNNAMED, THEN NAMED BY `name(token)`. On A the issuer calls its
    // token gold (the issuer's own name for it is
    // what the Lock carries). It arrives on B before B knows what A calls
    // itself: the wrapped token has no name, and `name` gives it none.
    let gold = net.home_token(A);
    net.issuer_names(A, gold, "gold");
    net.call_itself(A, "open-net");
    let seq = net
        .deposit_and_send(A, alice(), gold, (A, gold), 1000, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, seq, B), Ok(true));
    let w_gold = net.wrapped(B, A, gold).unwrap();
    assert_eq!(
        net.ledger_name(B, w_gold),
        None,
        "the network's name is not proven on B yet"
    );
    assert_eq!(net.name(B, w_gold), Ok(false));
    assert_eq!(net.ledger_name(B, w_gold), None);
    // What its home chain said of it is kept: the bridge's own query.
    assert_eq!(
        net.query(B, "wrappedTokens { token homeName homeIssuer }")["wrappedTokens"][0],
        serde_json::json!({ "token": w_gold, "homeName": "gold", "homeIssuer": issuer().to_string() })
    );
    // A's name is proven on B: anybody's `name` now names it, ONCE AND FOR GOOD.
    net.prove_name(A, B);
    assert_eq!(net.name(B, w_gold), Ok(true));
    assert_eq!(net.ledger_name(B, w_gold), named("open-gold"));
    assert_eq!(
        net.name(B, w_gold),
        Ok(true),
        "again: nothing to do, and no failure"
    );
    // (`name` is for a wrapped token only.)
    let own = net.home_token(B);
    refused(net.name(B, own), "that is not a token of another network");
    net.check();

    // 2. A SECOND TOKEN OF THE SAME NETWORK, NAMED AT ITS FIRST RECEIVE
    // (the network's name is proven already): the same network part.
    let silver = net.home_token(A);
    net.issuer_names(A, silver, "silver");
    let seq = net
        .deposit_and_send(A, alice(), silver, (A, silver), 700, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, seq, B), Ok(true));
    let w_silver = net.wrapped(B, A, silver).unwrap();
    assert_eq!(net.in_deposit(B, bob(), w_silver), 700);
    assert_eq!(net.ledger_name(B, w_silver), named("open-silver"));
    assert_eq!(
        net.ledger_name(B, w_gold),
        named("open-gold"),
        "the first keeps its name"
    );

    // 3. THE SAME HOME NAME FROM A SECOND NETWORK OF THE SAME FIRST WORD
    // gets a digit: C calls itself open-two, and the bridge on B has
    // `open-gold` already. Its other tokens have the plain part.
    net.call_itself(C, "open-two");
    net.prove_name(C, B);
    let c_gold = net.home_token(C);
    net.issuer_names(C, c_gold, "gold");
    let seq = net
        .deposit_and_send(C, alice(), c_gold, (C, c_gold), 500, B, bob())
        .unwrap();
    assert_eq!(net.carry(C, seq, B), Ok(true));
    let w_c = net.wrapped(B, C, c_gold).unwrap();
    assert_eq!(net.ledger_name(B, w_c), named("open2-gold"));
    // A token its home chain gives no name stays unnamed there too.
    let plain = net.home_token(C);
    let seq = net
        .deposit_and_send(C, alice(), plain, (C, plain), 300, B, bob())
        .unwrap();
    assert_eq!(net.carry(C, seq, B), Ok(true));
    let w_plain = net.wrapped(B, C, plain).unwrap();
    assert_eq!(net.ledger_name(B, w_plain), None);
    assert_eq!(net.name(B, w_plain), Ok(false));

    // 4. NO NAME FREE: `usd-savings` is so long that the network part is
    // one letter and no digit has room (`o-usd-savings` only). A's has
    // it; C's, of the same home name, is received all the same and
    // stays unnamed.
    let (a_savings, c_savings) = (net.home_token(A), net.home_token(C));
    net.issuer_names(A, a_savings, "usd-savings");
    net.issuer_names(C, c_savings, "usd-savings");
    let seq = net
        .deposit_and_send(A, alice(), a_savings, (A, a_savings), 40, B, bob())
        .unwrap();
    assert_eq!(net.carry(A, seq, B), Ok(true));
    let seq = net
        .deposit_and_send(C, alice(), c_savings, (C, c_savings), 60, B, bob())
        .unwrap();
    assert_eq!(net.carry(C, seq, B), Ok(true));
    let (w_a_savings, w_c_savings) = (
        net.wrapped(B, A, a_savings).unwrap(),
        net.wrapped(B, C, c_savings).unwrap(),
    );
    assert_eq!(net.ledger_name(B, w_a_savings), named("o-usd-savings"));
    assert_eq!(net.in_deposit(B, bob(), w_c_savings), 60);
    assert_eq!(net.ledger_name(B, w_c_savings), None);
    assert_eq!(net.name(B, w_c_savings), Ok(false));
    // The bridge's own query says which token has the name this one
    // would have; a named token, and one with no home name, have none such.
    let same = |token: u32| {
        net.query(B, &format!("home(localToken: {token}) {{ sameName }}"))["home"]["sameName"]
            .as_u64()
    };
    assert_eq!(
        (
            same(w_c_savings),
            same(w_a_savings),
            same(w_c),
            same(w_plain)
        ),
        (Some(w_a_savings as u64), Some(0), Some(0), Some(0))
    );
    // The ledger finds each by its name, as the bridge's.
    let find = |name: &str| {
        tokens::Wrapper::push_from(&net.chains[B].chain, alice())
            .getNamed(BRIDGE, TokenName::from_exact(name).expect("a name"))
            .get()
            .unwrap()
    };
    assert_eq!(
        (
            find("open-gold"),
            find("open2-gold"),
            find("open-silver"),
            find("o-usd-savings"),
            find("gold")
        ),
        (
            Some(w_gold),
            Some(w_c),
            Some(w_silver),
            Some(w_a_savings),
            None
        )
    );
    net.check();
    Ok(())
}
