//! THE BRIDGE ON TESTER CHAINS, with the real token service and a
//! STAND-IN for `relay` on the account `relay` (`../test/relay`): relay's
//! names, types and rules, and NO PROOF CHECK. A test is the carrier: it
//! reads a record out of the sending chain's log and its body out of the
//! bridge's `sent` event, and calls the receiving bridge's `receive` with
//! both. A test is also the faulty producers of another chain, and
//! whoever registered a second channel: it hands `receive` a record no
//! bridge sent.
//!
//! RELAY NEVER SEES A BODY: a record names a body's SHA-256, and the
//! bridge checks the bytes it is handed against it.
//!
//! After every step THE INVARIANT: vault for B = wrapped supply on B + on
//! its way to B + on its way from B (a transfer is on its way from when
//! it is sent until it is applied where it is for, or refunded where it
//! came from).

#![allow(non_snake_case)]

use crate::Wrapper;
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_core::{reason, KIND_DEPOSIT, KIND_POOL};
use bridge_test_relay::Wrapper as Relay;
use psibase::services::token_types::Precision;
use psibase::*;
use relay::core::EventsClaim;
use relay::Record;
use tokens::Address;

const BRIDGE: AccountNumber = Wrapper::SERVICE;
const RELAY: AccountNumber = relay::SERVICE;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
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

/// The id a test gives chain `n`, and the id of the channel chain `on`
/// holds for chain `of` (variant 0: the one its producers endorse).
fn id(n: usize) -> Checksum256 {
    [n as u8 + 1; 32].into()
}
fn ch(on: usize, of: usize, variant: u8) -> Checksum256 {
    let mut channel = [0u8; 32];
    channel[..4].copy_from_slice(&[0xc0, on as u8, of as u8, variant]);
    channel.into()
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
fn the_pool() -> Address {
    Address {
        trustee: BRIDGE,
        beneficiary: BRIDGE,
        kind: tokens::Kind(KIND_POOL),
        tag: tokens::Tag::NONE,
    }
}

/// A refusal as the refusing service worded it: its words alone, with no
/// service named before them.
fn plain(error: String) -> String {
    assert!(
        !error.contains("aborted with message"),
        "a refusal is the service's words alone: {error}"
    );
    error
}

/// The bridge's refusal for a reason: its words.
fn no<V>(why: u8) -> Result<V, String> {
    Err(reason::words(why).to_string())
}

/// One transaction of several actions; the refusal's message if it fails.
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
    match trace.error_text().map(plain) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The claims the stand-in does not read.
fn no_proof(record: &Record) -> EventsClaim {
    EventsClaim {
        chain: record.fromChain,
        checkpoint: 0,
        rangeRoot: Default::default(),
        leaves: vec![],
    }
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
        Ok(Net {
            tokens: vec![Vec::new(); count],
            chains,
        })
    }

    /// A token of chain `on` with these settings, 1000.00 to alice and to
    /// bob, who accept it and let it land.
    fn new_token(&self, on: usize, settings: u8) -> u32 {
        let chain = &self.chains[on];
        let t = tokens::Wrapper::push_from(chain, issuer());
        let token = t
            .createWith(
                Precision::new(2).unwrap(),
                MAX_ISSUED.into(),
                tokens::TokenSettings(settings),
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
        token
    }

    /// A token of chain `on` that can be sent, opened to deposits at the bridge.
    fn home_token(&mut self, on: usize) -> u32 {
        let token = self.new_token(on, bridge_core::WRAPPED_FLAGS);
        Wrapper::push_from(&self.chains[on], alice())
            .open(token)
            .get()
            .unwrap();
        self.tokens[on].push(token);
        token
    }

    fn in_deposit(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on], account)
            .getEscrow(token, deposit(account))
            .get()
            .unwrap()
            .amount
            .value
    }
    /// What the bridge took back of a wrapped token and has not given out again.
    fn in_pool(&self, on: usize, token: u32) -> u64 {
        tokens::Wrapper::push_from(&self.chains[on], BRIDGE)
            .getEscrow(token, the_pool())
            .get()
            .unwrap()
            .amount
            .value
    }
    fn issued(&self, on: usize, token: u32) -> u64 {
        tokens::Wrapper::push(&self.chains[on])
            .getToken(token)
            .get()
            .unwrap()
            .unwrap()
            .issued
    }

    // The bridge's queries, as another chain's page reads them.
    fn query(&self, on: usize, body: &str) -> serde_json::Value {
        let reply: serde_json::Value = self.chains[on]
            .graphql(BRIDGE, &format!("query {{ {body} }}"))
            .unwrap();
        assert!(reply.get("errors").is_none(), "{body}: {reply}");
        reply["data"].clone()
    }
    fn locked(&self, on: usize, token: u32, of: usize) -> u64 {
        let data = self.query(
            on,
            &format!(r#"vault(token: {token}, chain: "{}")"#, hex(&id(of)[..])),
        );
        data["vault"].as_str().unwrap().parse().unwrap()
    }
    fn wrapped(&self, on: usize, home: usize, token: u32) -> Option<u32> {
        let data = self.query(
            on,
            &format!(
                r#"wrapped(homeChain: "{}", homeToken: {token})"#,
                hex(&id(home)[..])
            ),
        );
        data["wrapped"].as_u64().map(|token| token as u32)
    }
    /// A wrapped token's supply as the invariant means it: issued, less
    /// retired, less the pool.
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
    /// `sent` event, through the bridge's own query.
    fn body(&self, from: usize, to: usize, seq: u64) -> Vec<u8> {
        let data = self.query(
            from,
            &format!(
                r#"relayBody(toChain: "{}", seq: "{seq}")"#,
                hex(&id(to)[..])
            ),
        );
        unhex(
            data["relayBody"]
                .as_str()
                .expect("the sent event has the body"),
        )
    }
    /// The user's ONE TRANSACTION on the sending chain: into the deposit,
    /// and `send`, to be received within a day. The transfer's number.
    fn deposit_and_send(
        &self,
        on: usize,
        user: AccountNumber,
        token: u32,
        amount: u64,
        to: usize,
        receiver: AccountNumber,
    ) -> Result<u64, String> {
        let before = self.sent(on, to).len() as u64;
        tx(
            &self.chains[on],
            vec![
                tokens::Wrapper::pack_from(user).transfer(
                    token,
                    Address::own(user),
                    deposit(user),
                    amount.into(),
                    memo("to send"),
                    vec![],
                    psibase::services::tokens::TransferFlags::NONE,
                    psibase::services::tokens::Terms::NONE,
                ),
                Wrapper::pack_from(user).send(token, amount.into(), id(to), receiver, 1),
            ],
        )?;
        Ok(before)
    }

    /// `send` alone, out of what is in the deposit already.
    fn send(
        &self,
        on: usize,
        user: AccountNumber,
        token: u32,
        amount: u64,
        to: usize,
        receiver: AccountNumber,
    ) -> Result<u64, String> {
        let sent = Wrapper::push_from(&self.chains[on], user).send(
            token,
            amount.into(),
            id(to),
            receiver,
            1,
        );
        match sent.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(sent.get().unwrap()),
        }
    }

    /// The records chain `from` sent to chain `to`, in order: transfers
    /// of its bridge, and notices of its relay.
    fn sent(&self, from: usize, to: usize) -> Vec<Record> {
        let relay = Relay::push(&self.chains[from]);
        let mut out = Vec::new();
        while let Some(record) = relay.sentRecord(id(to), out.len() as u64).get().unwrap() {
            out.push(record);
        }
        out
    }
    fn record(&self, from: usize, to: usize, seq: u64) -> Record {
        Relay::push(&self.chains[from])
            .sentRecord(id(to), seq)
            .get()
            .unwrap()
            .expect("it was sent")
    }

    /// THE BRIDGE'S `receive`, called by anybody with a record, as proven
    /// on `channel`, and a body. What it answered, or the refusal.
    fn receive(
        &self,
        to: usize,
        channel: Checksum256,
        record: &Record,
        body: &[u8],
    ) -> Result<bool, String> {
        let done = Wrapper::push_from(&self.chains[to], mallory()).receive(
            channel,
            None,
            no_proof(record),
            record.clone(),
            body.to_vec(),
        );
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(done.get().unwrap()),
        }
    }

    /// THE CARRIER: transfer `seq` of `from`'s bridge for `to`, its record
    /// out of the log and its body out of the `sent` event, received on
    /// `to`'s channel 0 for `from`.
    fn carry(&self, from: usize, seq: u64, to: usize) -> Result<bool, String> {
        self.receive(
            to,
            ch(to, from, 0),
            &self.record(from, to, seq),
            &self.body(from, to, seq),
        )
    }

    /// A NOTICE of `from`'s relay for `to` (record `seq` of its log),
    /// carried with the body anybody rebuilds: the voided record's number
    /// and body hash.
    fn carry_notice(
        &self,
        from: usize,
        seq: u64,
        to: usize,
        voided: &Record,
    ) -> Result<bool, String> {
        self.receive(
            to,
            ch(to, from, 0),
            &self.record(from, to, seq),
            &notice_body(voided.seq, voided.bodyHash),
        )
    }

    /// RELAY'S `void`, by anybody, of a record of `from` on `to`'s
    /// channel 0 for it. The number of the notice in `to`'s log for `from`.
    fn void(&self, to: usize, from: usize, record: &Record) -> Result<u64, String> {
        let next = self.sent(to, from).len() as u64;
        let done = Relay::push_from(&self.chains[to], mallory()).void(
            ch(to, from, 0),
            None,
            no_proof(record),
            record.clone(),
        );
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(next),
        }
    }

    /// RELAY'S `void` and nothing before it: the one push, at the time
    /// the chain's clock was just set to.
    fn void_now(&self, to: usize, from: usize, record: &Record) -> Result<(), String> {
        let done = Relay::push_from(&self.chains[to], mallory()).void(
            ch(to, from, 0),
            None,
            no_proof(record),
            record.clone(),
        );
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// THE BRIDGE'S `refund`, by anybody (mallory: not the sender).
    fn refund(
        &self,
        on: usize,
        channel: Checksum256,
        seq: u64,
        body: &[u8],
    ) -> Result<bool, String> {
        let done =
            Wrapper::push_from(&self.chains[on], mallory()).refund(channel, seq, body.to_vec());
        match done.trace.error_text().map(plain) {
            Some(error) => Err(error),
            None => Ok(done.get().unwrap()),
        }
    }

    /// Whether relay on `on` has processed a record on a channel.
    fn processed(&self, on: usize, channel: Checksum256, record: &Record) -> bool {
        Relay::push(&self.chains[on])
            .processed(channel, record.seq, record.expires)
            .get()
            .unwrap()
    }

    /// Every chain's clock goes on: by `seconds`, AND TEN MINUTES MORE.
    /// The tester chains' clocks are not one clock: each chain's time
    /// goes on by a second with each of its own blocks (every push a
    /// test makes, a read included, is a block), and a chain that has
    /// made more blocks is ahead: MEASURED in the Lock test below, A is
    /// 8 s ahead of B when the record is read. An expiry is set by the
    /// sending chain's clock and judged by the receiving chain's, so
    /// exactly a day later on the receiving chain is still some seconds
    /// before it, and the transfer is rightly still accepted: that is
    /// the difference, not the boundary (which the Lock test and
    /// `a_transfer_is_received_in_the_last_second_before_it_expires`
    /// pin to the second). A test that only means "long expired" passes
    /// ten minutes more than the difference could be.
    /// (This is the difference relay's `CLOCK_MARGIN`, one day, is for,
    /// but the margin does nothing here: it only makes the SENDING chain
    /// keep a proof a day longer. What is accepted or voided is judged
    /// by the receiving chain's clock alone, with no allowance.)
    fn pass(&self, seconds: i64) {
        for chain in &self.chains {
            chain.start_block_after(Seconds::from_ticks(seconds + 600).into());
        }
    }

    /// A chain's block time, seconds since 1970: what relay reads.
    fn now(&self, on: usize) -> i64 {
        psibase::seconds_of(
            self.chains[on]
                .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
                .unwrap()
                .unwrap()
                .current
                .time,
        )
        .ticks()
    }
    /// Moves one chain's clock to `time`: what is pushed next runs then.
    /// (Each push ends its block and opens the next, a second on: after
    /// one push the clock may be there already.)
    fn at(&self, on: usize, time: i64) {
        if self.now(on) != time {
            self.chains[on]
                .start_block_at(psibase::BlockTime::from_ticks(u32::try_from(time).unwrap()));
        }
        assert_eq!(self.now(on), time);
    }

    fn take_out(&self, on: usize, account: AccountNumber, token: u32) -> u64 {
        let amount = self.in_deposit(on, account, token);
        let t = tokens::Wrapper::push_from(&self.chains[on], account);
        t.accept(token).get().unwrap();
        t.transfer(
            token,
            deposit(account),
            Address::own(account),
            amount.into(),
            memo(""),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()
        .unwrap();
        amount
    }

    /// Whether a transfer `from` sent to `to` is still ON ITS WAY:
    /// neither applied there (accepted by relay on the endorsed channel,
    /// which a refused receive undoes; and not voided) nor refunded at home.
    fn on_its_way(&self, from: usize, to: usize, record: &Record) -> bool {
        let there = Relay::push(&self.chains[to]);
        let on_to = ch(to, from, 0);
        let applied = there
            .processed(on_to, record.seq, record.expires)
            .get()
            .unwrap()
            && there.voidedRow(on_to, record.seq).get().unwrap().is_none();
        let refunded = self
            .voids(from)
            .iter()
            .any(|void| void.channel == ch(from, to, 0) && void.seq == record.seq && void.refunded);
        !applied && !refunded
    }

    /// (vault for b, wrapped supply on b, on its way to b, on its way from b).
    fn quantities(&self, home: usize, token: u32, b: usize) -> (u64, u64, u64, u64) {
        let vault = self.locked(home, token, b);
        let supply = self
            .wrapped(b, home, token)
            .map_or(0, |wrapped| self.supply(b, wrapped));
        let mut to_b = 0;
        for record in self
            .sent(home, b)
            .iter()
            .filter(|r| r.fromService == BRIDGE && self.on_its_way(home, b, r))
        {
            if let Some(BridgePayload::Lock(lock)) =
                payload::unpack(&self.body(home, b, record.seq))
            {
                if lock.token.token == token {
                    to_b += lock.amount;
                }
            }
        }
        let mut from_b = 0;
        for record in self
            .sent(b, home)
            .iter()
            .filter(|r| r.fromService == BRIDGE && self.on_its_way(b, home, r))
        {
            if let Some(BridgePayload::Return(ret)) =
                payload::unpack(&self.body(b, home, record.seq))
            {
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

fn lock_of(
    home: usize,
    token: u32,
    amount: u64,
    receiver: AccountNumber,
    sender: Option<AccountNumber>,
) -> Lock {
    Lock {
        token: TokenRef {
            home: id(home).into(),
            token,
        },
        precision: 2,
        maxIssued: MAX_ISSUED,
        amount,
        receiver: receiver.value,
        name: bridge_core::payload::NO_NAME,
        issuer: issuer().value,
        sender: sender.map(|s| s.value),
    }
}

/// A LOCK'S BODY FROM WHAT ITS SENDER KNOWS: the home chain, the token,
/// its precision and maximum, the amount, the receiver, the sender.
fn lock_body(
    home: usize,
    token: u32,
    amount: u64,
    receiver: AccountNumber,
    sender: AccountNumber,
) -> Vec<u8> {
    payload::pack(&BridgePayload::Lock(lock_of(
        home,
        token,
        amount,
        receiver,
        Some(sender),
    )))
    .unwrap()
}

/// A RETURN'S: the home chain, the home token, the amount, the receiver, the sender.
fn return_body(
    home: usize,
    token: u32,
    amount: u64,
    receiver: AccountNumber,
    sender: AccountNumber,
) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return {
        token: TokenRef {
            home: id(home).into(),
            token,
        },
        amount,
        receiver: receiver.value,
        sender: Some(sender.value),
    }))
    .unwrap()
}

/// A NOTICE'S BODY, which anybody rebuilds: the voided record's number
/// and its body hash, in the 40 bytes the bridge reads.
fn notice_body(seq: u64, body_hash: Checksum256) -> Vec<u8> {
    payload::pack_voided(&payload::Voided {
        seq,
        bodyHash: body_hash.into(),
    })
}

/// A record the producers of chain `from` forged, naming `body`: never
/// sent by its bridge. It does not expire soon. (Its number is one no
/// real record of the test has.)
fn forged(from: usize, to: usize, seq: u64, body: &[u8]) -> Record {
    Record {
        fromChain: id(from),
        toChain: id(to),
        seq,
        fromService: BRIDGE,
        toService: BRIDGE,
        expires: 4_000_000_000,
        bodyHash: sha256(body),
    }
}

// ---- the two flows ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn there_and_back_with_the_body_from_the_sent_event(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.check();
    let listening = |on: usize, of: usize| {
        Relay::push(&net.chains[on])
            .listening(BRIDGE, id(of))
            .get()
            .unwrap()
    };
    assert_eq!(
        (listening(A, B), listening(B, A)),
        (None, None),
        "nothing is declared before the bridge has anything to do with a chain"
    );

    // LOCK on A: out of alice's balance, through her deposit, into the vault for B.
    assert_eq!(net.deposit_and_send(A, alice(), t, 1000, B, bob()), Ok(0));
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    // THE SEND DECLARED the channel A's bridge listens on for B.
    assert_eq!(
        (listening(A, B), listening(B, A)),
        (Some(ch(A, B, 0)), None)
    );
    // The record names the bridge on both ends and THE SHA-256 OF THE
    // BODY; the body is in the `sent` event, and is what its sender
    // knows, byte for byte.
    let record = net.record(A, B, 0);
    let body = net.body(A, B, 0);
    assert_eq!(
        (
            record.fromChain,
            record.toChain,
            record.seq,
            record.fromService,
            record.toService
        ),
        (id(A), id(B), 0, BRIDGE, BRIDGE)
    );
    assert_eq!(record.bodyHash, sha256(&body));
    assert_eq!(body, lock_body(A, t, 1000, bob(), alice()));
    // (The digest is SHA-256 and no other: of a known input.)
    assert_eq!(
        hex(&sha256(b"abc")[..]),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    // CARRIED to B with its body: into bob's deposit, not his balance.
    assert_eq!(net.carry(A, 0, B), Ok(true));
    // B's bridge never sent to A: its FIRST RECEIVE declared its channel.
    assert_eq!(listening(B, A), Some(ch(B, A, 0)));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    assert_eq!(
        (
            net.in_deposit(B, bob(), wt),
            net.issued(B, wt),
            net.in_pool(B, wt)
        ),
        (1000, 1000, 0)
    );
    net.check();

    // A SECOND RECEIVE of the same record answers false, and changes nothing.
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
    assert_eq!(net.take_out(B, bob(), wt), 1000);

    // BACK: 400 on B is taken into the pool, not burned; released on A
    // into alice's deposit.
    assert_eq!(net.deposit_and_send(B, bob(), wt, 400, A, alice()), Ok(0));
    assert_eq!((net.in_pool(B, wt), net.issued(B, wt)), (400, 1000));
    assert_eq!(net.quantities(A, t, B), (1000, 600, 0, 400));
    net.check();
    let home = net.record(B, A, 0);
    assert_eq!(home.bodyHash, sha256(&net.body(B, A, 0)));
    assert_eq!(net.body(B, A, 0), return_body(A, t, 400, alice(), bob()));
    assert_eq!(net.carry(B, 0, A), Ok(true));
    assert_eq!(net.quantities(A, t, B), (600, 600, 0, 0));
    assert_eq!(net.in_deposit(A, alice(), t), 400);
    net.check();
    assert_eq!(net.carry(B, 0, A), Ok(false));
    assert_eq!(net.in_deposit(A, alice(), t), 400);

    // A second Lock is paid FROM THE POOL first; one for more than the
    // pool has, the pool and the rest minted.
    net.deposit_and_send(A, alice(), t, 50, B, bob()).unwrap();
    assert_eq!(net.carry(A, 1, B), Ok(true));
    assert_eq!(
        (net.issued(B, wt), net.in_pool(B, wt), net.supply(B, wt)),
        (1000, 350, 650)
    );
    net.check();
    net.deposit_and_send(A, alice(), t, 500, B, bob()).unwrap();
    assert_eq!(net.carry(A, 2, B), Ok(true));
    assert_eq!(
        (net.issued(B, wt), net.in_pool(B, wt), net.supply(B, wt)),
        (1150, 0, 1150)
    );
    assert_eq!(net.in_deposit(B, bob(), wt), 550);
    net.check();
    Ok(())
}

// ---- the body ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_body_that_does_not_hash_to_the_record_is_refused(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    let record = net.record(A, B, 0);
    let body = net.body(A, B, 0);
    let on_b = ch(B, A, 0);
    // A TRUE RECORD, and beside it a body of the carrier's choosing: a
    // larger amount; another receiver; one byte changed; a byte more; a
    // byte less; nothing.
    let mut one_byte = body.clone();
    *one_byte.last_mut().unwrap() ^= 1;
    let mut longer = body.clone();
    longer.push(0);
    let others = [
        lock_body(A, t, 100_000, bob(), alice()),
        lock_body(A, t, 1000, mallory(), alice()),
        one_byte,
        longer,
        body[..body.len() - 1].to_vec(),
        vec![],
    ];
    for other in &others {
        assert_eq!(
            net.receive(B, on_b, &record, other),
            no(reason::NOT_THE_BODY)
        );
        assert!(
            !net.processed(B, on_b, &record),
            "relay's mark went with the refusal"
        );
        assert_eq!(net.wrapped(B, A, t), None);
        assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    }
    assert_eq!(
        reason::words(reason::NOT_THE_BODY),
        "this is not the transfer that was sent"
    );
    // THE SAME RECORD WITH ITS TRUE BODY is then received.
    assert_eq!(net.receive(B, on_b, &record, &body), Ok(true));
    assert!(net.processed(B, on_b, &record));
    let wt = net.wrapped(B, A, t).unwrap();
    assert_eq!(
        (
            net.in_deposit(B, bob(), wt),
            net.in_deposit(B, mallory(), wt)
        ),
        (1000, 0)
    );
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();
    // (Once relay has processed the record, any body beside it answers
    // false: nothing is done, and nothing is read.)
    assert_eq!(net.receive(B, on_b, &record, &others[0]), Ok(false));
    assert_eq!(net.supply(B, wt), 1000);
    Ok(())
}

// ---- the channel, the sender, and what no honest bridge sends ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn the_wrong_channel_another_service_and_forged_transfers_are_refused_with_their_words(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // A is the home of `t`; B has its wrapped form; C is a third chain.
    let mut net = Net::new(chain, 3, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();
    let (on_b, on_a) = (ch(B, A, 0), ch(A, B, 0));
    let nothing_moved = |net: &Net| {
        assert_eq!(
            (
                net.supply(B, wt),
                net.in_deposit(B, bob(), wt),
                net.locked(A, t, B),
                net.in_deposit(A, bob(), t),
                net.in_deposit(B, mallory(), wt)
            ),
            (1000, 1000, 1000, 0, 0)
        );
        net.check();
    };

    // A REAL RECORD ON THE SECOND CHANNEL of the same chain id: refused
    // by the bridge; received on the endorsed one, once.
    net.deposit_and_send(A, alice(), t, 30, B, bob()).unwrap();
    let (real, real_body) = (net.record(A, B, 1), net.body(A, B, 1));
    assert_eq!(
        net.receive(B, ch(B, A, 1), &real, &real_body),
        no(reason::WRONG_CHANNEL)
    );
    assert_eq!(reason::words(reason::WRONG_CHANNEL), "this chain accepts transfers from that chain only on the channel its producers endorsed, and this came on another");
    assert!(!net.processed(B, ch(B, A, 1), &real) && !net.processed(B, on_b, &real));
    assert_eq!(net.quantities(A, t, B), (1030, 1000, 30, 0));
    // On the channel of another chain: the same refusal, before relay is asked.
    assert_eq!(
        net.receive(B, ch(B, C, 0), &real, &real_body),
        no(reason::WRONG_CHANNEL)
    );
    assert_eq!(net.receive(B, on_b, &real, &real_body), Ok(true));
    assert_eq!(
        net.receive(B, ch(B, A, 1), &real, &real_body),
        no(reason::WRONG_CHANNEL)
    );
    assert_eq!(
        (net.supply(B, wt), net.in_deposit(B, bob(), wt)),
        (1030, 1030)
    );
    net.check();
    // Home again, so that the numbers below are round.
    net.send(B, bob(), wt, 30, A, alice()).unwrap();
    assert_eq!(net.carry(B, 0, A), Ok(true));
    assert_eq!(net.take_out(A, alice(), t), 30);
    // And the endorsement cannot move to the second channel.
    let again = Relay::push(&net.chains[B]).endorse(ch(B, A, 1));
    assert_eq!(
        again.trace.error_text().map(plain).as_deref(),
        Some("a channel of that chain is already endorsed")
    );

    // MALLORY'S FORGERY ON HER OWN CHANNEL: a Lock of A's token for
    // herself. Nothing is minted, so she has nothing to send home.
    let hers = lock_body(A, t, 1000, mallory(), mallory());
    assert_eq!(
        net.receive(B, ch(B, A, 1), &forged(A, B, 50, &hers), &hers),
        no(reason::WRONG_CHANNEL)
    );
    assert_eq!(
        net.send(B, mallory(), wt, 1000, A, mallory()),
        Err("insufficient balance".into())
    );
    // The other way: a Return on a false channel for B takes nothing from the vault.
    let hers = return_body(A, t, 1000, mallory(), mallory());
    assert_eq!(
        net.receive(A, ch(A, B, 1), &forged(B, A, 50, &hers), &hers),
        no(reason::WRONG_CHANNEL)
    );
    nothing_moved(&net);

    // (chain, the forged record's chain, the channel, its sender, the body, the reason)
    let lock_with = |change: &dyn Fn(&mut Lock)| {
        let mut lock = lock_of(A, t, 5, bob(), Some(alice()));
        change(&mut lock);
        payload::pack(&BridgePayload::Lock(lock)).unwrap()
    };
    let mut unknown = lock_body(A, t, 5, bob(), alice());
    unknown[0] = 2;
    let cases: Vec<(usize, usize, Checksum256, AccountNumber, Vec<u8>, u8, &str)> = vec![
        // Some other service of chain A sent it.
        (
            B,
            A,
            on_b,
            mallory(),
            lock_body(A, t, 5, bob(), alice()),
            reason::NOT_BRIDGE,
            "it was not sent by the bridge of the chain it came from",
        ),
        // Bytes that say they are a Lock and are not; nothing at all; a cut message.
        (
            B,
            A,
            on_b,
            BRIDGE,
            vec![0, 1, 2, 3],
            reason::MALFORMED,
            "this is not a transfer",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            vec![],
            reason::MALFORMED,
            "this is not a transfer",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_body(A, t, 5, bob(), alice())[..40].to_vec(),
            reason::MALFORMED,
            "this is not a transfer",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            unknown,
            reason::UNKNOWN_ALTERNATIVE,
            "this version of the bridge cannot read it",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_with(&|l| l.amount = 0),
            reason::ZERO_AMOUNT,
            "its amount is nothing",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_with(&|l| l.receiver = 0),
            reason::NO_RECEIVER,
            "it names no receiver",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_with(&|l| l.receiver = account!("nobody").value),
            reason::NO_ACCOUNT,
            "its receiver is not an account here",
        ),
        // Chain C says a token of chain A is on its way to B.
        (
            B,
            C,
            ch(B, C, 0),
            BRIDGE,
            lock_body(A, t, 500, bob(), alice()),
            reason::LOCK_NOT_FROM_HOME,
            "a token arrives only from its home chain",
        ),
        // A Return of A's token handed to B, which is not its home.
        (
            B,
            C,
            ch(B, C, 0),
            BRIDGE,
            return_body(A, t, 100, bob(), bob()),
            reason::RETURN_NOT_HOME,
            "a wrapped token returns only to its home chain, and this is not it",
        ),
        // A Return naming B's wrapped token as if it were B's own; and one naming no token.
        (
            B,
            C,
            ch(B, C, 0),
            BRIDGE,
            return_body(B, wt, 100, bob(), bob()),
            reason::NOT_A_HOME_TOKEN,
            "this chain is not the home of that token",
        ),
        (
            A,
            B,
            on_a,
            BRIDGE,
            return_body(A, 999, 5, bob(), bob()),
            reason::NOT_A_HOME_TOKEN,
            "this chain is not the home of that token",
        ),
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_with(&|l| l.precision = 9),
            reason::BAD_PRECISION,
            "its token has more decimal places than a token can",
        ),
        // More than the wrapped token can ever be issued.
        (
            B,
            A,
            on_b,
            BRIDGE,
            lock_with(&|l| l.amount = MAX_ISSUED),
            reason::PAST_MAXIMUM,
            "it is for more than the token can ever be issued",
        ),
        // BR-R3: a Return from B for more than was ever sent to B.
        (
            A,
            B,
            on_a,
            BRIDGE,
            return_body(A, t, 1001, mallory(), mallory()),
            reason::VAULT_SHORT,
            "the vault for that chain holds too little",
        ),
    ];
    for (i, (on, from, channel, sender, body, why, words)) in cases.into_iter().enumerate() {
        let seq = 100 + i as u64;
        let record = Record {
            fromService: sender,
            ..forged(from, on, seq, &body)
        };
        assert_eq!(
            net.receive(on, channel, &record, &body),
            Err(words.to_string()),
            "{}",
            reason::words(why)
        );
        assert_eq!(reason::words(why), words);
        assert!(
            !net.processed(on, channel, &record),
            "relay's mark went with the refusal"
        );
        nothing_moved(&net);
    }
    assert_eq!(
        net.query(B, "wrappedTokens { token }")["wrappedTokens"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "no forged Lock made a token"
    );
    // And B's forgery cannot be taken as proven on the channel for C.
    let hers = return_body(A, t, 1, mallory(), mallory());
    assert_eq!(
        net.receive(A, ch(A, C, 0), &forged(B, A, 200, &hers), &hers),
        no(reason::WRONG_CHANNEL)
    );
    // All that was sent to B, its producers can take: and no more.
    let all = return_body(A, t, 1000, mallory(), mallory());
    assert_eq!(
        net.receive(A, on_a, &forged(B, A, 201, &all), &all),
        Ok(true)
    );
    assert_eq!(
        net.receive(A, on_a, &forged(B, A, 202, &hers), &hers),
        no(reason::VAULT_SHORT)
    );
    assert_eq!(
        (net.locked(A, t, B), net.in_deposit(A, mallory(), t)),
        (0, 1000)
    );
    Ok(())
}

// ---- voided, and refunded ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_lock_not_received_in_time_is_voided_and_refunded_from_the_vault_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    let (on_a, on_b) = (ch(A, B, 0), ch(B, A, 0));
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    let record = net.record(A, B, 0);
    let body = net.body(A, B, 0);
    assert_eq!(body, lock_body(A, t, 1000, bob(), alice()));
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    // BEFORE ANY NOTICE: no refund.
    assert_eq!(net.refund(A, on_a, 0, &body), no(reason::NOT_VOIDED));
    assert_eq!(reason::words(reason::NOT_VOIDED), "that transfer cannot be given back yet: this chain has not been told that it was not received");
    // Not yet expired: relay does not void it. (B's bridge declares first.)
    assert_eq!(
        net.void(B, A, &record),
        Err("the service the message is for has declared no channel for that chain".into())
    );
    assert_eq!(
        Wrapper::push_from(&net.chains[B], mallory())
            .listen(id(A))
            .get()?,
        on_b
    );
    assert_eq!(
        net.void(B, A, &record),
        Err("the message has not expired: the service it is for can still accept it".into())
    );

    // THE TWO CLOCKS, MEASURED. The expiry was set by A's clock at the
    // send; it is judged by B's.
    let (a_now, b_now) = (net.now(A), net.now(B));
    println!("CLOCKS: A {a_now}, B {b_now}, A ahead of B by {} s; the record expires at {} = {} s after B's now", a_now - b_now, record.expires, record.expires - b_now);
    // THE RULE AT THE BOUNDARY, by B's clock: voided iff expires <= time;
    // accepted iff time < expires. One second before: not voidable.
    // (Every push a test makes, a read included, is a block, and a block
    // is a second: so the clock is set, and then ONE push is made.)
    net.at(B, record.expires - 1);
    assert_eq!(
        net.void_now(B, A, &record),
        Err("the message has not expired: the service it is for can still accept it".into())
    );
    println!(
        "CLOCKS: after that one push B is at {}, the expiry at {}",
        net.now(B),
        record.expires
    );
    // Nobody carries it. At its expiry, to the second, relay refuses it.
    net.at(B, record.expires);
    assert_eq!(
        net.receive(B, on_b, &record, &body),
        Err("the message has expired: it can no longer be accepted".into())
    );
    assert_eq!(net.wrapped(B, A, t), None);
    // VOIDED on B, by anybody, with the record alone.
    let notice = net.void(B, A, &record).unwrap();
    assert!(net.processed(B, on_b, &record));
    assert_eq!(
        net.void(B, A, &record),
        Err("the message has been processed: it was accepted, or voided already".into())
    );
    // Voided, it is still locked and still on its way; and still no refund.
    assert_eq!(net.quantities(A, t, B), (1000, 0, 1000, 0));
    net.check();
    assert_eq!(net.refund(A, on_a, 0, &body), no(reason::NOT_VOIDED));

    // THE NOTICE: relay's own record home, naming the hash of a `Voided`
    // body: the voided record's number and body hash, 40 bytes.
    let n = net.record(B, A, notice);
    let notice_body = notice_body(0, record.bodyHash);
    assert_eq!(notice_body.len(), 40);
    assert_eq!(
        (
            n.fromChain,
            n.toChain,
            n.fromService,
            n.toService,
            n.bodyHash
        ),
        (id(B), id(A), RELAY, BRIDGE, sha256(&notice_body))
    );
    // With another body beside it (another number, another hash), the
    // notice records nothing.
    for other in [
        self::notice_body(1, record.bodyHash),
        self::notice_body(0, [7; 32].into()),
    ] {
        assert_eq!(net.receive(A, on_a, &n, &other), no(reason::NOT_THE_BODY));
    }
    assert!(net.voids(A).is_empty());
    // CARRIED HOME: the void is recorded. Nothing is paid yet.
    assert_eq!(net.carry_notice(B, notice, A, &record), Ok(true));
    let row = Void {
        channel: on_a,
        to_chain: id(B),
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
    // A second notice of the same void (anybody has relay send it again): false, and one row.
    Relay::push_from(&net.chains[B], mallory())
        .notify(on_b, 0)
        .get()?;
    assert_eq!(net.carry_notice(B, notice + 1, A, &record), Ok(false));
    assert_eq!(net.carry_notice(B, notice, A, &record), Ok(false));
    assert_eq!(net.voids(A), [row.clone()]);

    // REFUND WITH ANOTHER BODY: refused, and nothing moves.
    let mut one_byte = body.clone();
    one_byte[10] ^= 0x80;
    for other in [
        lock_body(A, t, 1001, bob(), alice()),
        lock_body(A, t, 1000, bob(), mallory()),
        lock_body(A, t, 1000, mallory(), alice()),
        one_byte,
        notice_body.clone(),
        vec![],
    ] {
        assert_eq!(net.refund(A, on_a, 0, &other), no(reason::NOT_THE_BODY));
    }
    // On the other channel of that chain; another number.
    assert_eq!(net.refund(A, ch(A, B, 1), 0, &body), no(reason::NOT_VOIDED));
    assert_eq!(net.refund(A, on_a, 1, &body), no(reason::NOT_VOIDED));
    assert_eq!(
        (
            net.in_deposit(A, alice(), t),
            net.in_deposit(A, mallory(), t),
            net.locked(A, t, B)
        ),
        (0, 0, 1000)
    );
    assert_eq!(net.voids(A), [row.clone()]);

    // THE REFUND, by mallory, with the true body: THE SENDER has it, in
    // her deposit, out of the vault for B.
    assert_eq!(net.refund(A, on_a, 0, &body), Ok(true));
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
            ..row.clone()
        }]
    );
    assert_eq!(net.quantities(A, t, B), (0, 0, 0, 0));
    net.check();
    // ONCE: a second answers false, and pays nothing.
    assert_eq!(net.refund(A, on_a, 0, &body), Ok(false));
    assert_eq!(
        (net.in_deposit(A, alice(), t), net.locked(A, t, B)),
        (1000, 0)
    );
    assert_eq!(net.take_out(A, alice(), t), 1000);
    // The voided Lock is never received: relay answers that it was processed.
    assert_eq!(net.receive(B, on_b, &record, &body), Ok(false));
    assert_eq!(net.wrapped(B, A, t), None);
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_transfer_is_received_in_the_last_second_before_it_expires(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    let record = net.record(A, B, 0);
    // By B's clock, one second before the expiry: still received.
    let body = net.body(A, B, 0);
    net.at(B, record.expires - 1);
    assert_eq!(net.receive(B, ch(B, A, 0), &record, &body), Ok(true));
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    // And then never voided, in the window or out of it.
    net.at(B, record.expires + 5);
    assert_eq!(
        net.void_now(B, A, &record),
        Err("the message has been processed: it was accepted, or voided already".into())
    );
    net.check();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn a_voided_return_is_refunded_from_the_pool_and_by_minting_what_the_pool_lacks(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    let on_b = ch(B, A, 0);
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    assert_eq!(net.carry(A, 0, B), Ok(true));
    let wt = net.wrapped(B, A, t).unwrap();

    // FROM THE POOL. Bob sends 100 home out of his deposit; nobody carries it.
    assert_eq!(net.send(B, bob(), wt, 100, A, alice()), Ok(0));
    let (first, first_body) = (net.record(B, A, 0), net.body(B, A, 0));
    assert_eq!(first_body, return_body(A, t, 100, alice(), bob()));
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.in_deposit(B, bob(), wt),
            net.quantities(A, t, B)
        ),
        (100, 900, (1000, 900, 0, 100))
    );
    net.pass(DAY);
    // (A's bridge sent to B: it is listening already.)
    let notice = net.void(A, B, &first).unwrap();
    assert_eq!(net.quantities(A, t, B), (1000, 900, 0, 100));
    assert_eq!(net.refund(B, on_b, 0, &first_body), no(reason::NOT_VOIDED));
    assert_eq!(net.carry_notice(A, notice, B, &first), Ok(true));
    assert_eq!(
        net.voids(B),
        [Void {
            channel: on_b,
            to_chain: id(A),
            seq: 0,
            body_hash: first.bodyHash,
            refunded: false
        }]
    );
    net.check();
    assert_eq!(
        net.refund(B, on_b, 0, &return_body(A, t, 101, alice(), bob())),
        no(reason::NOT_THE_BODY)
    );
    // Out of the pool, into BOB's deposit. Nothing is minted; nothing was released at home.
    assert_eq!(net.refund(B, on_b, 0, &first_body), Ok(true));
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.in_deposit(B, bob(), wt)
        ),
        (0, 1000, 1000)
    );
    assert_eq!(
        (net.locked(A, t, B), net.in_deposit(A, alice(), t)),
        (1000, 0)
    );
    assert_eq!(net.quantities(A, t, B), (1000, 1000, 0, 0));
    net.check();
    assert_eq!(net.refund(B, on_b, 0, &first_body), Ok(false));
    assert_eq!(net.in_deposit(B, bob(), wt), 1000);

    // MINTING WHAT THE POOL LACKS. 1. Bob sends 300 home: into the pool. Nobody carries it.
    assert_eq!(net.send(B, bob(), wt, 300, A, alice()), Ok(1));
    let (second, second_body) = (net.record(B, A, 1), net.body(B, A, 1));
    assert_eq!((net.in_pool(B, wt), net.issued(B, wt)), (300, 1000));
    // 2. A Lock of 250 arrives on B and is PAID OUT OF THAT POOL.
    let lock = net
        .deposit_and_send(A, alice(), t, 250, B, mallory())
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
    // 3. The Return expires and is voided at home; its notice is recorded on B.
    net.pass(DAY);
    let notice = net.void(A, B, &second).unwrap();
    assert_eq!(net.carry_notice(A, notice, B, &second), Ok(true));
    net.check();
    // ITS REFUND STILL SUCCEEDS: the 50 the pool has, and 250 MINTED (the
    // original is still locked at home for it).
    assert_eq!(net.refund(B, on_b, 1, &second_body), Ok(true));
    assert_eq!(
        (
            net.in_pool(B, wt),
            net.issued(B, wt),
            net.in_deposit(B, bob(), wt)
        ),
        (0, 1250, 1000)
    );
    assert_eq!(net.quantities(A, t, B), (1250, 1250, 0, 0));
    net.check();
    assert_eq!(net.refund(B, on_b, 1, &second_body), Ok(false));
    assert_eq!(
        (net.issued(B, wt), net.in_deposit(B, bob(), wt)),
        (1250, 1000)
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn attack_a_notice_forged_on_a_second_channel_is_refused_and_writes_no_row(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // A holds two channels for chain B's id: channel 0, endorsed; channel
    // 1, MALLORY'S, with producers that are hers.
    let mut net = Net::new(chain, 2, true)?;
    let t = net.home_token(A);
    let (endorsed, hers) = (ch(A, B, 0), ch(A, B, 1));
    // Alice's Lock, record 0 for B, is not received, and is voided there.
    net.deposit_and_send(A, alice(), t, 1000, B, bob()).unwrap();
    let (record, body) = (net.record(A, B, 0), net.body(A, B, 0));
    net.pass(DAY);
    Wrapper::push_from(&net.chains[B], mallory())
        .listen(id(A))
        .get()?;
    let notice = net.void(B, A, &record).unwrap();

    // BEFORE THE TRUE NOTICE IS HOME, mallory has hers taken as proven on
    // her channel: that record 0 was voided, naming THE HASH OF A BODY OF
    // HERS (the same amount, refunded to her).
    let her_body = lock_body(A, t, 1000, bob(), mallory());
    let her_notice_body = notice_body(0, sha256(&her_body));
    let her_notice = Record {
        fromService: RELAY,
        ..forged(B, A, 500, &her_notice_body)
    };
    assert_eq!(
        net.receive(A, hers, &her_notice, &her_notice_body),
        no(reason::WRONG_CHANNEL)
    );
    // REFUSED BEFORE ANYTHING IS WRITTEN: no row under either channel,
    // no mark of relay's, and A's bridge still listens on the endorsed one.
    assert!(net.voids(A).is_empty());
    assert!(!net.processed(A, hers, &her_notice) && !net.processed(A, endorsed, &her_notice));
    assert_eq!(
        Relay::push(&net.chains[A]).listening(BRIDGE, id(B)).get()?,
        Some(endorsed)
    );
    assert_eq!(net.refund(A, hers, 0, &her_body), no(reason::NOT_VOIDED));
    assert_eq!(
        net.refund(A, endorsed, 0, &her_body),
        no(reason::NOT_VOIDED)
    );

    // The true notice, on the endorsed channel, is recorded: one row, under it.
    assert_eq!(net.carry_notice(B, notice, A, &record), Ok(true));
    assert_eq!(
        net.voids(A),
        [Void {
            channel: endorsed,
            to_chain: id(B),
            seq: 0,
            body_hash: record.bodyHash,
            refunded: false
        }]
    );
    // Hers again, after: still refused; nothing under her channel.
    assert_eq!(
        net.receive(A, hers, &her_notice, &her_notice_body),
        no(reason::WRONG_CHANNEL)
    );
    assert_eq!(net.voids(A).len(), 1);
    // `refund` naming her channel is refused, with either body; and her
    // body is not the one the true row names.
    assert_eq!(net.refund(A, hers, 0, &her_body), no(reason::NOT_VOIDED));
    assert_eq!(net.refund(A, hers, 0, &body), no(reason::NOT_VOIDED));
    assert_eq!(
        net.refund(A, endorsed, 0, &her_body),
        no(reason::NOT_THE_BODY)
    );
    assert_eq!(
        (net.in_deposit(A, mallory(), t), net.locked(A, t, B)),
        (0, 1000)
    );
    net.check();

    // THE TRUE REFUND IS MADE: to alice.
    assert_eq!(net.refund(A, endorsed, 0, &body), Ok(true));
    assert_eq!(
        (
            net.in_deposit(A, alice(), t),
            net.in_deposit(A, mallory(), t),
            net.locked(A, t, B)
        ),
        (1000, 0, 0)
    );
    assert_eq!(net.quantities(A, t, B), (0, 0, 0, 0));
    net.check();
    Ok(())
}

// ---- the bytes ----

#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn the_notices_bytes_are_relays_own(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    // What the bridge reads as a notice's body is what relay hashes into
    // a notice's record: `relay::Voided { .. }.body()`, 40 bytes.
    for (seq, hash) in [(0, [0x11; 32]), (42, [0xbb; 32]), (u64::MAX, [0; 32])] {
        let ours = payload::pack_voided(&payload::Voided {
            seq,
            bodyHash: hash,
        });
        assert_eq!(ours.len(), 40);
        let mut written_out = seq.to_le_bytes().to_vec();
        written_out.extend_from_slice(&hash);
        assert_eq!(ours, written_out, "the number, then the hash");
        assert_eq!(
            hex(&relay::Voided {
                seq,
                bodyHash: hash.into()
            }
            .body()),
            hex(&ours),
            "relay's bytes (left) are not the bridge's (right)"
        );
    }
    Ok(())
}

// ---- the two lists, by pages ----

/// One field of the bridge's queries, as it is answered on the bridge's
/// own host to the account whose session this is (`Chain::login`); "":
/// to nobody. The whole reply, with its refusal where it has one.
fn asked_with(chain: &Chain, session: &str, body: &str) -> serde_json::Value {
    chain
        .graphql_auth(BRIDGE, &format!("query {{ {body} }}"), session)
        .unwrap()
}

/// The two paged queries as the real query service answers them. NO ROW
/// OF `deposits` WITH `wrapped: true` IS HELD HERE: `deposits` is asked
/// on chain A, where what is held is of A's own tokens; the wrapped
/// tokens are held on B, which is a fork, and no case signs in on one.
#[psibase::test_case(packages("Tokens", "BridgeTest", "Bridge"))]
fn what_is_held_and_the_wrapped_tokens_are_answered_by_pages(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut net = Net::new(chain, 2, true)?;
    // THREE TOKENS OF A go to bob on B, where each arrives as a wrapped
    // token. Of the first and of the third bob sends a part home: that
    // is held for alice on A. Of the second nothing is held for her.
    let home = [net.home_token(A), net.home_token(A), net.home_token(A)];
    let mut wrapped = Vec::new();
    for (&token, back) in home.iter().zip([100u64, 0, 300]) {
        let seq = net
            .deposit_and_send(A, alice(), token, 1000, B, bob())
            .unwrap();
        assert_eq!(net.carry(A, seq, B), Ok(true));
        let here = net.wrapped(B, A, token).unwrap();
        if back > 0 {
            let seq = net.send(B, bob(), here, back, A, alice()).unwrap();
            assert_eq!(net.carry(B, seq, A), Ok(true));
        }
        wrapped.push(here);
    }
    net.check();
    assert_eq!(
        (
            net.in_deposit(A, alice(), home[0]),
            net.in_deposit(A, alice(), home[1]),
            net.in_deposit(A, alice(), home[2])
        ),
        (100, 0, 300)
    );
    // (Each list is in the order of the tokens' numbers, and tokens are
    // numbered in the order they are made.)
    assert!(home[0] < home[1] && home[1] < home[2], "{home:?}");
    assert!(
        wrapped[0] < wrapped[1] && wrapped[1] < wrapped[2],
        "{wrapped:?}"
    );

    // WHAT IS HELD FOR ALICE ON A (`deposits`), asked by alice on the
    // bridge's own host.
    let a = &net.chains[A];
    let hers = a.login(alice(), BRIDGE).unwrap();
    let his = a.login(bob(), BRIDGE).unwrap();
    let page = |args: &str| {
        let reply = asked_with(
            a,
            &hers,
            &format!(
                r#"deposits(user: "alice"{args}) {{ rows {{ token amount wrapped }} hasNextPage endCursor }}"#
            ),
        );
        assert!(reply.get("errors").is_none(), "{args}: {reply}");
        reply["data"]["deposits"].clone()
    };
    let row = |token: u32, amount: &str| serde_json::json!({ "token": token, "amount": amount, "wrapped": false });
    // No `first`: all of it, and no next page. The token with nothing
    // is no row.
    assert_eq!(
        page(""),
        serde_json::json!({
            "rows": [row(home[0], "100"), row(home[2], "300")],
            "hasNextPage": false,
            "endCursor": home[2]
        })
    );
    // `first: 1`: the first row, and there is a next page. THE CURSOR IS
    // A NUMBER, that of the last token the page settled: here the token
    // with nothing, which is no row's.
    let first = page(", first: 1");
    assert_eq!(
        first,
        serde_json::json!({
            "rows": [row(home[0], "100")],
            "hasNextPage": true,
            "endCursor": home[1]
        })
    );
    assert!(first["endCursor"].is_u64(), "{first}");
    // The next page is asked `after` that cursor, and is read from the
    // token after it: the third token's row, and the list ends.
    let last = serde_json::json!({
        "rows": [row(home[2], "300")],
        "hasNextPage": false,
        "endCursor": home[2]
    });
    assert_eq!(page(&format!(", first: 1, after: {}", home[1])), last);
    // After the first row's own token: that row is not given again.
    assert_eq!(page(&format!(", first: 1, after: {}", home[0])), last);
    // `first: 0` is read as 1.
    assert_eq!(page(", first: 0"), first);
    // After the last token: no row, no next page, and no cursor.
    assert_eq!(
        page(&format!(", after: {}", home[2])),
        serde_json::json!({ "rows": [], "hasNextPage": false, "endCursor": null })
    );

    // THE ACCOUNT CHECK: what is held for alice is answered to alice.
    // Bob, signed in on the same host, is refused; so is nobody.
    for (who, session) in [("bob", his.as_str()), ("nobody", "")] {
        let reply = asked_with(a, session, r#"deposits(user: "alice") { rows { token } }"#);
        assert_eq!(
            reply["errors"][0]["message"].as_str(),
            Some("permission denied: these are alice's own, answered to alice on the bridge's own host"),
            "{who}: {reply}"
        );
    }

    // THE WRAPPED TOKENS ON B (`wrappedTokens`), as anybody reads them:
    // each with where it comes from, in the order of their numbers.
    let from_a = hex(&id(A)[..]);
    let comes_from = |i: usize| serde_json::json!({ "token": wrapped[i], "homeChain": from_a, "homeToken": home[i] });
    assert_eq!(
        net.query(B, "wrappedTokens { token homeChain homeToken }")["wrappedTokens"],
        serde_json::json!([comes_from(0), comes_from(1), comes_from(2)])
    );
    let tokens = |args: &str| -> Vec<u32> {
        net.query(B, &format!("wrappedTokens{args} {{ token }}"))["wrappedTokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["token"].as_u64().unwrap() as u32)
            .collect()
    };
    // `first` of them at most; `after` a token, those after it.
    assert_eq!(tokens("(first: 2)"), wrapped[..2].to_vec());
    assert_eq!(
        tokens(&format!("(first: 2, after: {})", wrapped[0])),
        wrapped[1..].to_vec()
    );
    // Fewer rows than were asked for: the end of the list.
    assert_eq!(
        tokens(&format!("(first: 2, after: {})", wrapped[1])),
        vec![wrapped[2]]
    );
    assert_eq!(
        tokens(&format!("(after: {})", wrapped[2])),
        Vec::<u32>::new()
    );
    // `first: 0` is read as 1.
    assert_eq!(tokens("(first: 0)"), vec![wrapped[0]]);
    Ok(())
}
