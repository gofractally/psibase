//! A PERSON BRINGS THEIR OWN DEPOSIT OVER, relying on nobody else: the
//! move in from the wallet (the Ethereum transactions, signed by the
//! vault and sent here), the deposits a person follows (one they sent
//! here, or any deposit into the bridge's vault named by its
//! transaction's hash), the proof of each, made on this device, and the
//! press that publishes it.
//!
//! WHAT THE PLUGIN HOLDS, AND WHERE.
//! - KEPT ON THIS DEVICE, for the account (a persistent table of this
//!   plugin, [`KeptMove`]): the deposits the person follows, each with
//!   how far it had come when it was last read. ON THIS DEVICE AND NO
//!   OTHER: another device of the same person does not show them (there a
//!   deposit is named by its hash again; the chain credits it once
//!   whoever brings it).
//! - IN MEMORY ONLY, gone when the plugin starts again: the proof made
//!   for a deposit (its steps), what there is to say of each, the last
//!   review of a move in. A proof is made again by a read.
//!
//! WHO IS ASKED, AND WHEN. Only inside an intent, while the call a view
//! made is open: [`quote`] asks an Ethereum node; [`send`] the vault, then
//! that node; [`add`] and [`read`] an Ethereum node, the bridge's query
//! service (one read: which deposits are credited, and what the relay
//! holds) and, where finality has to be proven, a beacon node. [`bring`]
//! asks nobody outside. NOTHING HERE SPAWNS A TASK OR WAITS FOR A TIME: a
//! deposit's state changes only by a read the person caused, and each row
//! says when to come back.
//!
//! NOBODY THAT IS ASKED IS BELIEVED. What the nodes answer becomes steps
//! only through `evidence`, which checks every part on this device (see
//! that file's first page); what is published is only what was checked.
//! WHAT A LYING NODE CAN DO: say a deposit is not there, or not final
//! (the person waits, or asks another node); and, a beacon node only,
//! hand over a finality update whose committee signature is false, which
//! this device does not check (no BLS here) and the chain's validator
//! refuses before the transaction runs.

use crate::api::{self, move_state};
use crate::evidence::{self, Said};
use crate::evm::{self, Word};
use crate::wallet::{self, Endpoint, Failure, List};
use crate::{live, logic, queries};
use ethrelay_core::{ExecutionFact, PERIOD};
use psibase_client_plugin::host::{self, VaultKey, VaultSignItem};
use psibase_client_plugin::table::{Batch, Table};
use psibase_client_plugin::{self as pcp, kind, table, Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::ops::Range;

/// The most deposits followed on one network.
pub const MAX_MOVES: usize = 20;
/// How many blocks' headers one request asks an Ethereum node for, and
/// how many receipts. With the network's id asked first, each is a batch
/// of at most 25 calls: what the public nodes the app names all take
/// (asked on 21 December 2026: one of them refuses a batch of more than
/// 25 without a key).
pub const HEADERS_AT_ONCE: usize = 16;
pub const RECEIPTS_AT_ONCE: usize = 24;
/// The most gas a transaction of a move in may use where the node cannot
/// be asked (it follows one that is not in a block yet, so the node would
/// say it fails): a coin's `approve`, and the vault's `depositToken`.
/// STATED BOUNDS, not estimates: what is not used is not paid for.
pub const APPROVE_GAS: u64 = 100_000;
pub const DEPOSIT_TOKEN_GAS: u64 = 300_000;
/// The selector of a coin's `allowance(address,address)`.
pub const ALLOWANCE_SELECTOR: [u8; 4] = [0xdd, 0x62, 0xed, 0x3e];
/// How long before the relay goes stale (by this device's clock) a proof
/// brings it a newer finality with it: publishing takes a while.
const STALE_MARGIN_S: u64 = 120;
/// What is said of a relay that takes no finality any more.
const EXPIRED_WORDS: &str = "The Ethereum relay has gone longer without a finality than it trusts one for, and takes none any more: nothing can be brought over until its operator sets it up anew.";

const FINALITY_ROUTE: &str = "/eth/v1/beacon/light_client/finality_update";

/// Where the list is kept, in words for a person.
pub const KEPT_WORDS: &str =
    "Kept on this device only. On another device, name a deposit by its Ethereum transaction's hash.";
/// When to come back for a deposit that is in a block.
pub const NOT_FINAL_WORDS: &str =
    "Ethereum makes this final about 15 minutes after it is in a block: come back then.";

// ---------------------------------------------------------------------------
// WHAT IS KEPT ON THE DEVICE
// ---------------------------------------------------------------------------

/// A deposit the person follows. KEPT ON THIS DEVICE (see this file's
/// first page).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptMove {
    pub chain_id: u64,
    /// The Ethereum transaction: 64 hex digits.
    pub hash: String,
    /// This wallet sent it.
    pub started: bool,
    /// The coin's token here, how much in its units, and the account it
    /// is for: as the deposit said when it was read (for one sent here,
    /// as it was sent). 0 and empty: not known yet.
    pub token: u32,
    pub units: u64,
    pub account: String,
    /// When it was sent or named (milliseconds since 1970).
    pub added: u64,
    /// One of [`move_state`]; a proof that is ready is not kept (it is
    /// made again), so never `READY`.
    pub state: u8,
    pub block: u64,
    /// Why there is nothing to bring over, where that is so.
    pub said: String,
}
table!(KeptMove as "OwnDeposit", persistent, (u64, String), |row| (
    row.chain_id,
    row.hash.clone()
));

// ---------------------------------------------------------------------------
// WHAT IS HELD IN MEMORY
// ---------------------------------------------------------------------------

/// What the relay must still hold for a proof's steps to be taken as
/// they were made.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Base {
    /// They begin with finality: made for a relay that held this finalized
    /// block, in this period.
    Finality {
        slot: u64,
        root: String,
        period: u64,
    },
    /// They begin at an execution header the relay holds: its hash.
    Header(String),
}

/// A proof that is ready: the steps, in the order they are published.
#[derive(Debug, Clone)]
struct Plan {
    steps: Vec<Value>,
    /// How the steps go into transactions.
    groups: Vec<Range<usize>>,
    /// How many blocks short of the deposit's the steps end (0: they end
    /// with the deposit itself).
    short: u64,
    base: Base,
}

struct Move {
    kept: KeptMove,
    plan: Option<Plan>,
    said: String,
    bringing: bool,
    /// The vault's numbers of the transaction's deposits, as the last
    /// read of its receipt found them. In memory only; empty: not read in
    /// a block since this instance began.
    ids: Vec<u64>,
}

impl Move {
    /// THE BRIDGE SAID IT CREDITED EVERY DEPOSIT OF IT (its own event to
    /// the account, or a read: `live::credited_said`), whoever brought it
    /// over: nothing is left to bring over, and no read of Ethereum is
    /// needed to say so.
    fn credited_by(&self, credited: &dyn Fn(u64) -> bool) -> bool {
        !over(self.kept.state) && !self.ids.is_empty() && self.ids.iter().all(|id| credited(*id))
    }
}

/// The last review of a move in: the transactions a send of it signs.
#[derive(Clone)]
struct Quoted {
    chain_id: u64,
    seed: String,
    index: u32,
    said: api::MoveIn,
    txs: Vec<evm::Tx>,
    endpoint: Endpoint,
}

#[derive(Default)]
struct State {
    user: String,
    /// Of every network, the newest first.
    moves: Vec<Move>,
    reading: bool,
    said: String,
    quote: Option<Quoted>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// What is held, for who is signed in now: another account's is nobody's.
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let user = host::user();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.user != user {
            *state = State {
                user,
                ..State::default()
            };
        }
        f(&mut state)
    })
}

/// A new client: nothing is held. For this crate's tests.
pub(crate) fn reset() {
    STATE.with(|state| *state.borrow_mut() = State::default());
}

/// What is kept on the device, as the wallet's `load` read it.
pub(crate) fn loaded(mut rows: Vec<KeptMove>) {
    rows.sort_by(|a, b| (b.added, &b.hash).cmp(&(a.added, &a.hash)));
    state(|s| {
        s.moves = rows
            .into_iter()
            .map(|kept| Move {
                said: kept.said.clone(),
                kept,
                plan: None,
                bringing: false,
                ids: Vec::new(),
            })
            .collect();
    });
}

/// The person's choice of Ethereum nodes changed: a review names the node
/// it is sent to, and that may be another now.
pub(crate) fn nodes_changed() {
    state(|s| s.quote = None);
}

fn tell() {
    live::tell();
}

/// An Ethereum transaction's hash as a person gives it: 64 hex digits,
/// with or without `0x`. Answers the digits in lower case.
pub fn tx_hash(text: &str) -> Result<String> {
    let text = text.trim();
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if digits.len() != 64 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new(
            "an Ethereum transaction's hash is 64 hex digits, with or without 0x",
        ));
    }
    Ok(digits.to_ascii_lowercase())
}

/// HOW THE STEPS GO INTO TRANSACTIONS, in their order: each transaction
/// carries at most as many pieces of evidence as a host takes
/// (`host::MAX_EVIDENCE`) and at most `host::MAX_PROOFS_TOTAL` bytes of
/// proofs and claims together, AND AT MOST ONE FINALITY UPDATE, which
/// begins its transaction (its check, the committee's signature, is the
/// heaviest there is). Each step: whether it is a finality update, and
/// the bytes of its proof and claim.
pub fn grouped(steps: &[(bool, usize)]) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    let mut bytes = 0;
    for (n, (update, size)) in steps.iter().enumerate() {
        let joins = match groups.last() {
            Some(group) => {
                !update
                    && group.len() < host::MAX_EVIDENCE
                    && bytes + size <= host::MAX_PROOFS_TOTAL
            }
            None => false,
        };
        if joins {
            groups.last_mut().unwrap().end = n + 1;
            bytes += size;
        } else {
            groups.push(n..n + 1);
            bytes = *size;
        }
    }
    groups
}

/// A step's part in [`grouped`]: whether it is a finality update, and the
/// bytes of its proof (the witness, as it is published) and its claim.
fn weighed(step: &Value) -> (bool, usize) {
    let witness = &step["witness"];
    (
        witness["kind"] == "Update",
        serde_json::to_vec(witness).map_or(0, |bytes| bytes.len()) + 32,
    )
}

fn plan_of(steps: Vec<Value>, short: u64, base: Base) -> Plan {
    let weights: Vec<(bool, usize)> = steps.iter().map(weighed).collect();
    Plan {
        groups: grouped(&weights),
        steps,
        short,
        base,
    }
}

// ---------------------------------------------------------------------------
// ASKING
// ---------------------------------------------------------------------------

/// What a read is made with: who it is for, the Ethereum node that
/// answered first (every later question of the read goes to it), the
/// bridge's vault, and what the relay holds.
struct Asking {
    user: String,
    chain_id: u64,
    node: Endpoint,
    vault: [u8; 20],
    /// What the relay holds that a proof of finality must agree with, as
    /// the bridge's query service said it; none: the relay is not set up.
    relay: Option<evidence::Relay>,
    /// The relay as its own app shows it (the headers it holds, when it
    /// goes stale); `Err`: why there is none to go by.
    shown: Said<api::Relay>,
    /// Finality as a beacon node proved it in this read: asked once, by
    /// the first deposit that needs it.
    tip: Option<Said<Tip>>,
}

/// Finality, proven: the steps that bring the relay to it, and the
/// execution block that is then the newest the relay holds.
#[derive(Clone)]
struct Tip {
    steps: Vec<Value>,
    block: ExecutionFact,
}

fn gone() -> String {
    wallet::GONE.to_string()
}

impl Asking {
    fn still(&self) -> Said<()> {
        match host::user() == self.user {
            true => Ok(()),
            false => Err(gone()),
        }
    }

    /// ONE REQUEST to the read's Ethereum node: the network's id, which
    /// must be the bridge's, and `calls`. Answers each call's result, in
    /// order.
    async fn once(
        &self,
        calls: &[(&'static str, Value)],
    ) -> std::result::Result<Vec<Value>, Failure> {
        let mut requests = vec![evm::request(0, "eth_chainId", json!([]))];
        for (n, (method, params)) in calls.iter().enumerate() {
            requests.push(evm::request(n as u64 + 1, method, params.clone()));
        }
        let answers = wallet::ask_one(&self.node, self.chain_id, &requests).await?;
        calls
            .iter()
            .enumerate()
            .map(|(n, (method, _))| {
                wallet::answer(&answers, n as u64 + 1, method)
                    .cloned()
                    .map_err(Failure::Failing)
            })
            .collect()
    }

    /// EVERY ONE OF `calls`, asked `at_once` to a request and FEWER WHERE
    /// THE NODE'S ANSWER IS MORE THAN A CLIENT TAKES (`host::OUTSIDE_CAP`
    /// bytes an answer): such a request is asked again as two halves. A
    /// single call whose answer alone is more than that cannot be had at
    /// all: `Err`, saying so of `what`.
    async fn each(
        &self,
        calls: &[(&'static str, Value)],
        at_once: usize,
        what: &str,
    ) -> Said<Vec<Value>> {
        let mut answers: Vec<Option<Value>> = vec![None; calls.len()];
        let mut ranges: Vec<Range<usize>> = (0..calls.len())
            .step_by(at_once)
            .map(|from| from..(from + at_once).min(calls.len()))
            .rev()
            .collect();
        while let Some(range) = ranges.pop() {
            let asked = self.once(&calls[range.clone()]).await;
            self.still()?;
            match asked {
                Ok(values) => {
                    for (at, value) in range.zip(values) {
                        answers[at] = Some(value);
                    }
                }
                Err(Failure::TooLong) if range.len() > 1 => {
                    let middle = range.start + range.len() / 2;
                    ranges.push(middle..range.end);
                    ranges.push(range.start..middle);
                }
                Err(Failure::TooLong) => {
                    wallet::mark(
                        List::Nodes,
                        self.chain_id,
                        &self.node,
                        Err(&Failure::TooLong),
                    );
                    return Err(format!(
                        "{what} is more than an app can be answered at once ({} bytes)",
                        host::OUTSIDE_CAP
                    ));
                }
                Err(failure) => {
                    return Err(wallet::noted(
                        List::Nodes,
                        self.chain_id,
                        &self.node,
                        &failure,
                    ))
                }
            }
        }
        Ok(answers.into_iter().flatten().collect())
    }

    /// The blocks `numbers`, each with its transactions' hashes.
    async fn blocks(&self, numbers: &[u64]) -> Said<Vec<Value>> {
        let calls: Vec<(&'static str, Value)> = numbers
            .iter()
            .map(|number| {
                (
                    "eth_getBlockByNumber",
                    json!([format!("0x{number:x}"), false]),
                )
            })
            .collect();
        let blocks = self
            .each(&calls, HEADERS_AT_ONCE, "An Ethereum block's header")
            .await?;
        for (block, number) in blocks.iter().zip(numbers) {
            if !block.is_object() {
                return Err(format!(
                    "{} does not have Ethereum block {number}",
                    self.node.address
                ));
            }
        }
        Ok(blocks)
    }
}

/// Reads the bridge's query service once, as `crate::read` reads.
async fn asked_bridge(query: String) -> Result<String> {
    Ok(crate::read_text(query).await?.0)
}

/// ASKS THE BEACON NODES OF A NETWORK IN TURN until one answers `route`
/// with JSON: the one picked, then (where the person left that on) the
/// next. Answers the node and what it said. `Err`: none did, in words.
async fn ask_beacon(user: &str, chain_id: u64, route: &str) -> Said<(Endpoint, Value)> {
    let nodes = wallet::state(|s| wallet::candidates(s, List::Beacons, chain_id));
    if nodes.is_empty() {
        return Err(
            "No beacon node is set for this network. Give your own in Settings.".to_string(),
        );
    }
    let mut notes: Vec<String> = Vec::new();
    for node in nodes {
        let answered = wallet::get(&node, route).await;
        if host::user() != user {
            return Err(gone());
        }
        match answered {
            Ok(answer) => {
                wallet::mark(List::Beacons, chain_id, &node, Ok(()));
                return Ok((node, answer));
            }
            Err(failure) => notes.push(wallet::noted(List::Beacons, chain_id, &node, &failure)),
        }
    }
    Err(notes.join(" "))
}

// ---------------------------------------------------------------------------
// FINALITY
// ---------------------------------------------------------------------------

/// The slot an update's attested header is of: its period is the
/// update's.
fn attested_slot(data: &Value) -> Said<u64> {
    data["attested_header"]["beacon"]["slot"]
        .as_str()
        .and_then(|slot| slot.parse().ok())
        .ok_or_else(|| "the beacon node's update names no attested slot".to_string())
}

/// Why no witness was made of a beacon node's update.
enum Unmade {
    /// The update itself does not hold: why.
    Update(String),
    /// Not the update's matter (her Ethereum node did not give the block
    /// it builds on, or the account changed meanwhile): said as it is.
    Other(String),
}

impl Unmade {
    fn said(self, of_the_update: impl Fn(String) -> String) -> String {
        match self {
            Unmade::Update(why) => of_the_update(why),
            Unmade::Other(why) => why,
        }
    }
}

impl Asking {
    /// A finality update's witness, from a beacon node's `data` of it,
    /// signed by `signing`. WHERE THE RELAY'S SCHEDULE HAS ITS FINALIZED
    /// BLOCK IN GLOAS, the update names that block by its hash and no
    /// more, and the witness carries the block's header: asked of her
    /// Ethereum node by that hash, and held to it here before a witness
    /// is made of it.
    async fn update(
        &self,
        relay: &evidence::Relay,
        signing: &ethrelay_core::Committee,
        data: &Value,
    ) -> std::result::Result<(ethrelay_core::Update, ethrelay_core::UpdateFact), Unmade> {
        let block = match evidence::built_on(&relay.network, data).map_err(Unmade::Update)? {
            None => None,
            Some(hash) => {
                let asked = self
                    .each(
                        &[("eth_getBlockByHash", json!([hash, false]))],
                        1,
                        "An Ethereum block's header",
                    )
                    .await
                    .map_err(Unmade::Other)?;
                match asked.into_iter().next() {
                    Some(block) if block.is_object() => {
                        evidence::header(&block, &hash).map_err(|why| {
                            Unmade::Other(format!(
                                "{} was asked for the Ethereum block the beacon node's finality builds on, and its answer cannot be used: {why}.",
                                self.node.address
                            ))
                        })?;
                        Some(block)
                    }
                    _ => {
                        return Err(Unmade::Other(format!(
                            "{} does not have the Ethereum block {hash} that the beacon node's finality builds on.",
                            self.node.address
                        )))
                    }
                }
            }
        };
        evidence::update(&relay.network, signing, data, block.as_ref()).map_err(Unmade::Update)
    }

    /// FINALITY, FROM A BEACON NODE, as steps the relay will take: the
    /// newest finality update, and before it the update of each period
    /// the relay has to be brought through (it holds the committee of its
    /// own period, and of the next only where it was shown it). Every
    /// update is checked here (`evidence::update`) and held to what the
    /// relay holds, one after the other, by the relay's own rules
    /// (`evidence::Relay::after`).
    ///
    /// THE NEXT COMMITTEE. A beacon node's newest finality names no next
    /// committee, so a relay that only ever took those would hold none
    /// when its period ends, and take nothing signed after it: stopped for
    /// good, with nobody at fault. So where the newest finality alone
    /// would leave the relay without the next committee, THE NEWEST
    /// PERIOD'S OWN UPDATE (which names it) goes first, in a transaction
    /// of its own; and where that update's finality is the newest already,
    /// it goes in the newest's place. It is left out, and nothing is said,
    /// where the beacon node has none of that period yet, where it does
    /// not hold, or where the relay would not take it (its finality is
    /// before what the relay holds: the relay then waits for a later one,
    /// or for whoever brings it into the next period, who is asked the
    /// same).
    async fn finality(&self) -> Said<Tip> {
        let relay = self
            .relay
            .as_ref()
            .ok_or("The Ethereum relay is not set up here.")?;
        let (beacon, answer) = ask_beacon(&self.user, self.chain_id, FINALITY_ROUTE).await?;
        let failing = |why: String| {
            wallet::noted(
                List::Beacons,
                self.chain_id,
                &beacon,
                &Failure::Failing(why),
            )
        };
        let newest = evidence::data(&answer).map_err(failing)?;
        let signed = evidence::signature_slot(newest).map_err(failing)? / PERIOD;
        let held = relay.period;
        if signed < held {
            return Err(failing(format!(
                "its newest finality is of period {signed}, and the relay is in period {held} already"
            )));
        }
        // (A relay that has not expired is within its window of trust of
        // now, which is seven periods at most: a finality further on is
        // not one of now.)
        if signed - held > evidence::MAX_PERIODS {
            return Err(failing(format!(
                "its newest finality is {} sync-committee periods after the relay's: more than the relay takes",
                signed - held
            )));
        }
        // The committees: that of a period is the one the period before
        // it names as the next.
        let first = held.saturating_sub(1);
        let route = format!(
            "/eth/v1/beacon/light_client/updates?start_period={first}&count={}",
            signed - first + 1
        );
        let answered = wallet::get(&beacon, &route).await;
        self.still()?;
        let updates = match answered {
            Ok(Value::Array(updates)) => updates,
            Ok(_) => return Err(failing("its updates are not a list".to_string())),
            Err(failure) => {
                return Err(wallet::noted(
                    List::Beacons,
                    self.chain_id,
                    &beacon,
                    &failure,
                ))
            }
        };
        let answered = |period: u64| -> Option<&Value> {
            updates
                .iter()
                .filter_map(|update| evidence::data(update).ok())
                .find(|data| attested_slot(data).is_ok_and(|slot| slot / PERIOD == period))
        };
        let of_period = |period: u64| -> Said<&Value> {
            answered(period)
                .ok_or_else(|| failing(format!("it answered no update of period {period}")))
        };
        let committee = |period: u64| -> Said<ethrelay_core::Committee> {
            match period.checked_sub(1) {
                Some(before) => evidence::next_committee(of_period(before)?).map_err(failing),
                None => Err("The relay is in Ethereum's first sync-committee period, whose committee no update names: a proof from an app cannot bring it finality.".to_string()),
            }
        };
        // Which updates, in order: the relay's own period's where it has
        // not been shown the next committee, each period's after it up to
        // the one before the newest finality's; then the newest period's
        // own where it is to go first (see above); then the newest.
        let mut wanted: Vec<&Value> = Vec::new();
        for period in held..signed {
            if period > held || relay.next.is_none() {
                wanted.push(of_period(period)?);
            }
        }
        let does_not_hold =
            |why: String| format!("{}'s finality update does not hold: {why}.", beacon.address);
        let not_taken = |why: String| {
            format!(
                "{}'s finality update is not one the relay takes: {why}.",
                beacon.address
            )
        };
        let mut now = relay.clone();
        let mut steps = Vec::with_capacity(wanted.len() + 2);
        for data in wanted {
            let signing = committee(evidence::signature_slot(data).map_err(failing)? / PERIOD)?;
            let (update, fact) = self
                .update(relay, &signing, data)
                .await
                .map_err(|unmade| unmade.said(does_not_hold))?;
            now = now.after(&fact).map_err(not_taken)?;
            steps.push(evidence::update_step(update)?);
        }
        let signing = committee(signed)?;
        let (update, fact) = self
            .update(relay, &signing, newest)
            .await
            .map_err(|unmade| unmade.said(does_not_hold))?;
        let alone = now.after(&fact).map_err(not_taken)?;
        if alone.next.is_none() {
            if let Some(own) = self
                .own_update(relay, &now, answered(signed), &committee)
                .await?
            {
                // (Its finality is the newest's, or newer: the beacon node
                // was asked for it after. It goes in the newest's place.)
                if own.1.finalized_slot >= fact.finalized_slot && own.2.next.is_some() {
                    steps.push(evidence::update_step(own.0)?);
                    return Ok(Tip {
                        steps,
                        block: own.1.execution,
                    });
                }
                if own.2.after(&fact).is_ok_and(|then| then.next.is_some()) {
                    steps.push(evidence::update_step(own.0)?);
                }
            }
        }
        steps.push(evidence::update_step(update)?);
        Ok(Tip {
            steps,
            block: fact.execution,
        })
    }

    /// THE NEWEST PERIOD'S OWN UPDATE (`data`: as the beacon node answered
    /// it, where it did), checked, with the relay as it would be after
    /// taking it (`now`: the relay as the steps before leave it). None:
    /// there is none, it does not hold, or the relay would not take it;
    /// none of which is the person's concern, the newest finality being
    /// brought all the same. `Err` only where the account changed while an
    /// Ethereum node was asked.
    async fn own_update(
        &self,
        relay: &evidence::Relay,
        now: &evidence::Relay,
        data: Option<&Value>,
        committee: &impl Fn(u64) -> Said<ethrelay_core::Committee>,
    ) -> Said<
        Option<(
            ethrelay_core::Update,
            ethrelay_core::UpdateFact,
            evidence::Relay,
        )>,
    > {
        let Some(data) = data else { return Ok(None) };
        let Ok(signing) = evidence::signature_slot(data).and_then(|slot| committee(slot / PERIOD))
        else {
            return Ok(None);
        };
        let made = self.update(relay, &signing, data).await;
        self.still()?;
        Ok(made.ok().and_then(|(update, fact)| {
            let then = now.after(&fact).ok()?;
            Some((update, fact, then))
        }))
    }

    /// The same, asked once in a read.
    async fn tip(&mut self) -> Said<Tip> {
        if self.tip.is_none() {
            self.tip = Some(self.finality().await);
        }
        self.tip.clone().unwrap()
    }
}

// ---------------------------------------------------------------------------
// A DEPOSIT'S PROOF
// ---------------------------------------------------------------------------

/// A transaction's deposits, in a block: as an Ethereum node's receipt of
/// it says (nothing of it is proven yet).
#[derive(Clone)]
struct InBlock {
    number: u64,
    /// The block's hash as the node said it: 64 hex digits.
    block: String,
    /// The transaction's place in the block.
    place: usize,
    deposits: Vec<evidence::Deposit>,
}

/// What a read found of a deposit that is in a block.
enum Found {
    /// Ethereum has not made its block final yet.
    NotFinal(String),
    /// Final, and why no proof was made.
    Final(String),
    Ready(Plan),
}

impl Asking {
    /// THE PROOF OF A DEPOSIT THAT IS IN A BLOCK: from a block the relay
    /// holds, or that finality proves, back header by header to the
    /// deposit's block, each header held to the hash its child names, and
    /// then the deposit's receipt in that block's receipts, their trie's
    /// root held to the block's header.
    async fn proof(&mut self, hash: &str, found: &InBlock) -> Found {
        let shown = match &self.shown {
            Ok(shown) => shown.clone(),
            Err(why) => return Found::NotFinal(why.clone()),
        };
        if shown.paused {
            return Found::NotFinal(
                "The Ethereum relay is stopped: nothing can be brought over until it is set up anew."
                    .to_string(),
            );
        }
        // What the relay holds at or after the deposit's block: the
        // lowest such block is the nearest to walk back from.
        let soon = pcp::now_ms() / 1000 + STALE_MARGIN_S;
        let stale = soon >= shown.stale_at;
        // (`lost`: how many of the headers shown, counted from the one
        // the relay took first, are not to be walked back from.)
        let held = |lost: usize| {
            let kept = shown.headers.len().saturating_sub(lost);
            shown.headers[..kept]
                .iter()
                .filter(|header| header.number >= found.number)
                .min_by_key(|header| header.number)
                .cloned()
        };
        let mut steps: Vec<Value> = Vec::new();
        let (top, parent, base) = match held(0) {
            Some(header) if !stale => (
                (header.number, header.hash.clone()),
                None,
                Base::Header(header.hash),
            ),
            covered => {
                // (THE RELAY'S OWN WORD: from `expires_at` on it takes no
                // finality at all, and nothing a person publishes moves
                // it. No beacon node is asked for what it would refuse.)
                if soon >= shown.expires_at {
                    return match covered {
                        Some(_) => Found::Final(EXPIRED_WORDS.to_string()),
                        None => Found::NotFinal(EXPIRED_WORDS.to_string()),
                    };
                }
                let tip = match self.tip().await {
                    Ok(tip) => tip,
                    Err(why) => {
                        return match covered {
                            Some(_) => Found::Final(why),
                            None => Found::NotFinal(why),
                        }
                    }
                };
                let relay = self.relay.as_ref().expect("finality was made for a relay");
                let base = Base::Finality {
                    slot: relay.slot,
                    root: relay.root.clone(),
                    period: relay.period,
                };
                // (EACH FINALITY UPDATE MAY BE ONE MORE HEADER FOR THE RELAY:
                // where it holds all it can, the ones it took first make
                // way, and are not ones to walk back from. The headers
                // shown are the newest it took, the newest first; what it
                // holds beyond those shown makes way before they do.)
                let free = shown.capacity.saturating_sub(shown.kept) as usize;
                let unseen = (shown.kept as usize).saturating_sub(shown.headers.len());
                let lost = tip.steps.len().saturating_sub(free).saturating_sub(unseen);
                steps.extend(tip.steps.iter().cloned());
                match held(lost) {
                    Some(header) => ((header.number, header.hash), None, base),
                    None if tip.block.block_number >= found.number => (
                        (tip.block.block_number, tip.block.block_hash.clone()),
                        Some(tip.block.clone()),
                        base,
                    ),
                    None => {
                        return Found::NotFinal(format!(
                            "Ethereum has made final up to block {}. {NOT_FINAL_WORDS}",
                            tip.block.block_number
                        ))
                    }
                }
            }
        };
        match self.walk(hash, found, top, parent, steps).await {
            Ok((steps, short)) => Found::Ready(plan_of(steps, short, base)),
            Err(why) => Found::Final(why),
        }
    }

    /// From the block `top` (its number and hash, which the relay holds or
    /// finality proves; `known`: what its header says, where finality
    /// gave it) back to the deposit's block, and the deposit's receipt
    /// there. Adds its steps to `steps`. Answers them, and how many blocks
    /// short of the deposit's they end (more than one proof walks back).
    ///
    /// WHAT IS PROVEN IS THE DEPOSIT, NOT THE HASH'S TIE TO IT. The steps
    /// prove the receipt at a place of the block, and so the deposit the
    /// row shows (the vault's event in it). That the transaction of the
    /// hash named is the one at that place is the node's word: the
    /// block's list of its transactions' hashes is taken as answered,
    /// and a receipts trie is keyed by the place. A row's states before
    /// "proof ready" are the node's word altogether. (A deposit this
    /// wallet sent is held to what was sent: `pass`.)
    async fn walk(
        &self,
        hash: &str,
        found: &InBlock,
        top: (u64, String),
        known: Option<ExecutionFact>,
        mut steps: Vec<Value>,
    ) -> Said<(Vec<Value>, u64)> {
        let (top_number, top_hash) = top;
        let lowest = found
            .number
            .max(top_number.saturating_sub(evidence::MAX_HEADERS));
        let short = lowest - found.number;
        // The blocks to ask for, the highest first: the top's own where
        // only its hash is known, then each below it.
        let first = match known {
            Some(_) => top_number.saturating_sub(1),
            None => top_number,
        };
        let numbers: Vec<u64> = (lowest..=first).rev().collect();
        let asked: Vec<u64> = match (short, known.is_some(), numbers.contains(&found.number)) {
            // (The deposit's block is the top itself, which finality
            // gave: its transactions are still to be asked for.)
            (0, true, false) => vec![found.number],
            _ => numbers.clone(),
        };
        let blocks = self.blocks(&asked).await?;
        let mut at = known.clone();
        let mut child = top_hash.clone();
        let mut last: Option<&Value> = None;
        for (number, block) in asked.iter().zip(&blocks) {
            // The hash this block must have: the top's own, or the one
            // its child names as its parent.
            let wanted = match &at {
                Some(above) if above.block_number == *number => above.block_hash.clone(),
                Some(above) => above.parent_hash.clone(),
                None => top_hash.clone(),
            };
            let (encoded, fact) = evidence::header(block, &wanted)?;
            if *number < top_number {
                steps.push(evidence::header_step(&encoded, &child)?);
            }
            child = fact.block_hash.clone();
            at = Some(fact);
            last = Some(block);
        }
        if short > 0 {
            return Ok((steps, short));
        }
        // THE DEPOSIT'S BLOCK, proven: the transaction must be in it.
        let (Some(block), Some(header)) = (last, at) else {
            return Err("the deposit's block was not read".to_string());
        };
        if !header.block_hash.eq_ignore_ascii_case(&found.block) {
            return Err(format!(
                "The transaction is not in block {} of the chain Ethereum made final: the Ethereum node named another block for it.",
                found.number
            ));
        }
        let transactions: Vec<&str> = block["transactions"]
            .as_array()
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let named = transactions
            .get(found.place)
            .map(|named| named.trim_start_matches("0x").to_ascii_lowercase());
        if named.as_deref() != Some(hash) {
            return Err(format!(
                "block {} does not have the transaction at the place the Ethereum node named",
                found.number
            ));
        }
        // Every receipt of the block: its trie is built of them here.
        let calls: Vec<(&'static str, Value)> = transactions
            .iter()
            .map(|hash| ("eth_getTransactionReceipt", json!([hash])))
            .collect();
        let receipts = self
            .each(
                &calls,
                RECEIPTS_AT_ONCE,
                &format!(
                    "One receipt of Ethereum block {} (which holds {} transactions)",
                    found.number,
                    transactions.len()
                ),
            )
            .await
            .map_err(|why| match why.contains("more than an app can be answered") {
                true => format!("{why}: this deposit cannot be proven from an app today. A relayer can bring it over."),
                false => why,
            })?;
        steps.extend(evidence::receipt_steps(
            &receipts,
            found.place,
            &header.receipts_root,
            &header.block_hash,
            &found.deposits,
            &self.vault,
        )?);
        Ok((steps, 0))
    }
}

// ---------------------------------------------------------------------------
// THE INTENTS: FOLLOWING A DEPOSIT
// ---------------------------------------------------------------------------

/// A read that is under way: no longer so when this is dropped.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        let _ = STATE.try_with(|state| {
            if let Ok(mut state) = state.try_borrow_mut() {
                state.reading = false;
            }
        });
        tell();
    }
}

/// The deposit `hash` of the network, where it is on the list.
fn find<'a>(s: &'a mut State, chain_id: u64, hash: &str) -> Option<&'a mut Move> {
    s.moves
        .iter_mut()
        .find(|m| m.kept.chain_id == chain_id && m.kept.hash == hash)
}

/// Whether a deposit is over: credited, or nothing to bring over.
fn over(state: u8) -> bool {
    state == move_state::CREDITED || state == move_state::NOTHING
}

/// Room for one more deposit on the network's list: the hash of the
/// oldest that is over, which makes way, where the list is full. `Err`:
/// every one of them is still on its way.
fn room(s: &State, chain_id: u64) -> std::result::Result<Option<String>, ()> {
    let here: Vec<&Move> = s
        .moves
        .iter()
        .filter(|m| m.kept.chain_id == chain_id)
        .collect();
    match here.len() < MAX_MOVES {
        true => Ok(None),
        false => here
            .iter()
            .rev()
            .find(|m| over(m.kept.state))
            .map(|m| Some(m.kept.hash.clone()))
            .ok_or(()),
    }
}

fn no_room() -> Error {
    Error::new(format!(
        "{MAX_MOVES} deposits are on their way already: bring one over, or take one off the list"
    ))
}

/// Puts a row on the list (in memory at once, then on the device), the
/// one that makes way taken off.
async fn put(user: &str, row: KeptMove, makes_way: Option<String>) -> Result<()> {
    let chain_id = row.chain_id;
    state(|s| {
        if let Some(gone) = &makes_way {
            s.moves
                .retain(|m| !(m.kept.chain_id == chain_id && m.kept.hash == *gone));
        }
        s.moves
            .retain(|m| !(m.kept.chain_id == chain_id && m.kept.hash == row.hash));
        s.moves.insert(
            0,
            Move {
                said: row.said.clone(),
                kept: row.clone(),
                plan: None,
                bringing: false,
                ids: Vec::new(),
            },
        );
    });
    tell();
    // (One write: the row that makes way goes with the one that takes its
    // place, or neither does.)
    let mut written = Batch::new().put(&row);
    if let Some(gone) = makes_way {
        written = written.erase::<KeptMove>(&(chain_id, gone));
    }
    written.commit().await?;
    wallet::still(user)
}

/// WHOM A CALL IS FOR, AND ON WHICH NETWORK: the account that is signed
/// in, the Ethereum network the bridge names, and what is kept on the
/// device read into memory. Where another account signed in while those
/// were waited for, the call ends here.
async fn entered() -> Result<(String, u64)> {
    let user = wallet::signed_in()?;
    let chain_id = wallet::chain().await?;
    wallet::load().await?;
    wallet::still(&user)?;
    Ok((user, chain_id))
}

/// `deposit_add`: see the interface.
pub async fn add(hash: String) -> Result<()> {
    let (user, chain_id) = entered().await?;
    let hash = tx_hash(&hash)?;
    // (One that is on the list already is read again; one that was said
    // to be nothing to bring over is looked at anew, as the person asks.)
    let known = state(|s| find(s, chain_id, &hash).map(|m| (m.kept.clone(), m.bringing)));
    match known {
        Some((_, true)) => {
            return Err(Error::new("that deposit is being brought over now"));
        }
        Some((kept, _)) if kept.state != move_state::NOTHING => {}
        known => {
            let makes_way = match known {
                Some(_) => None,
                None => state(|s| room(s, chain_id)).map_err(|()| no_room())?,
            };
            let row = KeptMove {
                chain_id,
                hash: hash.clone(),
                started: known.as_ref().is_some_and(|(kept, _)| kept.started),
                added: known
                    .as_ref()
                    .map_or_else(pcp::now_ms, |(kept, _)| kept.added),
                state: move_state::SENT,
                // (What this wallet sent stays known: a read holds the
                // node's answer to it.)
                ..known
                    .as_ref()
                    .filter(|(kept, _)| kept.started)
                    .map(|(kept, _)| KeptMove {
                        token: kept.token,
                        units: kept.units,
                        account: kept.account.clone(),
                        ..KeptMove::default()
                    })
                    .unwrap_or_default()
            };
            put(&user, row, makes_way).await?;
        }
    }
    read().await
}

/// `deposit_forget`: see the interface.
pub async fn forget(hash: String) -> Result<()> {
    let (_, chain_id) = entered().await?;
    let hash = tx_hash(&hash)?;
    let known = state(|s| find(s, chain_id, &hash).map(|m| m.bringing));
    match known {
        None => return Err(Error::new("that deposit is not on your list")),
        Some(true) => return Err(Error::new("that deposit is being brought over now")),
        Some(false) => {}
    }
    state(|s| {
        s.moves
            .retain(|m| !(m.kept.chain_id == chain_id && m.kept.hash == hash))
    });
    tell();
    Table::<KeptMove>::new().erase(&(chain_id, hash)).await
}

/// A row's words where the node's answer is not of the deposit this
/// wallet sent.
pub const NOT_THE_ONE_SENT: &str = "The Ethereum node's answer is not of the deposit sent from here: it is not believed. Pick another Ethereum node and read again.";

/// What a read learned of one deposit.
struct Learned {
    hash: String,
    state: u8,
    block: u64,
    /// The first deposit of the transaction: its coin's token, its units,
    /// its account. None: not known (it is in no block, or is none).
    first: Option<(u32, u64, String)>,
    said: String,
    plan: Option<Plan>,
    /// The vault's numbers of its deposits; none where it is in no block
    /// or is no deposit.
    ids: Vec<u64>,
    /// The node's answer is that the transaction succeeded and made no
    /// deposit the bridge takes.
    none: bool,
}

/// `deposit_read`: see the interface.
pub async fn read() -> Result<()> {
    let (user, chain_id) = entered().await?;
    if state(|s| std::mem::replace(&mut s.reading, true)) {
        return Ok(());
    }
    tell();
    let _reading = Reading;
    let open: Vec<String> = state(|s| {
        s.moves
            .iter()
            .filter(|m| m.kept.chain_id == chain_id && !over(m.kept.state) && !m.bringing)
            .map(|m| m.kept.hash.clone())
            .collect()
    });
    if open.is_empty() {
        state(|s| s.said.clear());
        return Ok(());
    }
    // (`pass` holds the account to the one it began for after each of its
    // waits, the last one too: what it answers is this account's.)
    let (learned, note) = match pass(&user, chain_id, &open).await? {
        Ok(learned) => learned,
        // (What was read before is still shown.)
        Err(why) => {
            state(|s| s.said = why);
            tell();
            return Ok(());
        }
    };
    let mut changed: Vec<KeptMove> = Vec::new();
    state(|s| {
        s.said = note;
        for learned in learned {
            let Some(m) = find(s, chain_id, &learned.hash) else {
                continue;
            };
            // (One that began to be brought over meanwhile is the
            // press's to say.)
            if m.bringing {
                continue;
            }
            let before = m.kept.clone();
            // WHAT THIS WALLET SENT IS KNOWN HERE: a deposit of this coin,
            // of these units, for this account. That a receipt is the
            // named transaction's is the node's word (nothing here proves
            // a transaction's place in its block): a node that answers
            // with another deposit than the one sent (another coin,
            // another account, more units), or that it made none, is not
            // believed. (That it FAILED is the node's word, and is said.)
            let another = before.started
                && match &learned.first {
                    Some((token, units, account)) => {
                        (*token, account.as_str()) != (before.token, before.account.as_str())
                            || *units > before.units
                    }
                    None => learned.none,
                };
            if another {
                m.plan = None;
                m.ids.clear();
                m.said = NOT_THE_ONE_SENT.to_string();
                continue;
            }
            m.kept.state = match learned.state {
                move_state::READY => move_state::FINAL,
                state => state,
            };
            m.kept.block = learned.block;
            if let Some((token, units, account)) = learned.first {
                (m.kept.token, m.kept.units, m.kept.account) = (token, units, account);
            }
            m.kept.said = match learned.state {
                move_state::NOTHING => learned.said.clone(),
                _ => String::new(),
            };
            m.said = learned.said;
            m.plan = learned.plan;
            m.ids = learned.ids;
            if m.kept != before {
                changed.push(m.kept.clone());
            }
        }
    });
    tell();
    // (One write for the rows that changed, and the call's last wait.)
    if !changed.is_empty() {
        let written = changed
            .iter()
            .fold(Batch::new(), |written, row| written.put(row));
        written.commit().await?;
    }
    Ok(())
}

/// A deposit's words when its proof is ready.
fn ready_words(plan: &Plan) -> String {
    let (steps, transactions) = (plan.steps.len(), plan.groups.len());
    let sends = format!(
        "Bring it over sends {steps} proof step{} in {transactions} transaction{} of this network.",
        if steps == 1 { "" } else { "s" },
        if transactions == 1 { "" } else { "s" },
    );
    match plan.short {
        0 => format!("Final on Ethereum, and its proof is checked on this device. {sends}"),
        short => format!(
            "Final on Ethereum, and further back than one proof reaches ({} blocks). {sends} The relay is then {short} blocks short of the deposit's: read again and press again.",
            evidence::MAX_HEADERS
        ),
    }
}

/// ONE READ of the deposits `open`: what each was found to be, and what
/// there is to say of the read as a whole. The inner `Err`: nothing could
/// be read, in words.
async fn pass(user: &str, chain_id: u64, open: &[String]) -> Result<Said<(Vec<Learned>, String)>> {
    let held = crate::coins_now().await?;
    wallet::still(user)?;
    // (`wallet::chain` has refused already where there is no bridge, and
    // a bridge that is set up stays so: no test reaches this `else`.)
    let Some((bridge, coins)) = held else {
        return Ok(Err("The bridge is not set up on this network.".to_string()));
    };
    let Some(vault) = evm::address_bytes(&bridge.vault) else {
        return Ok(Err("The bridge names no vault.".to_string()));
    };
    // 1. Ethereum: each transaction's receipt, from the node picked.
    let mut requests = vec![evm::request(0, "eth_chainId", json!([]))];
    for (n, hash) in open.iter().enumerate() {
        requests.push(evm::request(
            n as u64 + 1,
            "eth_getTransactionReceipt",
            json!([format!("0x{hash}")]),
        ));
    }
    let asked = wallet::ask(chain_id, &requests, |answers| {
        (1..=open.len() as u64)
            .map(|id| wallet::answer(answers, id, "eth_getTransactionReceipt").cloned())
            .collect::<Said<Vec<Value>>>()
    })
    .await;
    wallet::still(user)?;
    let (node, receipts, note) = match asked {
        Ok(found) => found,
        Err(why) => return Ok(Err(why)),
    };
    let token_of = |coin: &[u8; 20]| {
        coins
            .iter()
            .find(|held| match held.contract.is_empty() {
                true => *coin == [0; 20],
                false => held.contract.as_slice() == coin.as_slice(),
            })
            .map(|held| held.token)
    };
    let mut learned: Vec<Learned> = Vec::new();
    let mut in_block: Vec<(usize, InBlock)> = Vec::new();
    for (hash, receipt) in open.iter().zip(&receipts) {
        let nothing = |block: u64, said: String, none: bool| Learned {
            hash: hash.clone(),
            state: move_state::NOTHING,
            block,
            first: None,
            said,
            plan: None,
            ids: Vec::new(),
            none,
        };
        if receipt.is_null() {
            learned.push(Learned {
                hash: hash.clone(),
                state: move_state::SENT,
                block: 0,
                first: None,
                said: format!(
                    "Not in a block yet, as {} says. Come back in a minute.",
                    node.address
                ),
                plan: None,
                ids: Vec::new(),
                none: false,
            });
            continue;
        }
        let read = (
            evm::quantity_small(&receipt["status"]),
            evm::quantity_small(&receipt["blockNumber"]),
            evm::data(&receipt["blockHash"]).filter(|hash| hash.len() == 32),
            evm::quantity_small(&receipt["transactionIndex"]),
        );
        let (Some(status @ (0 | 1)), Some(number), Some(block), Some(place)) = read else {
            return Ok(Err(wallet::noted(
                List::Nodes,
                chain_id,
                &node,
                &Failure::Failing("its receipt of a transaction cannot be read".to_string()),
            )));
        };
        if status == 0 {
            learned.push(nothing(
                number,
                "This transaction failed in its block: nothing was deposited.".to_string(),
                false,
            ));
            continue;
        }
        // A DEPOSIT ONLY BY THE BRIDGE'S OWN RULE, for the bridge's own
        // vault: anything else is nothing to bring over.
        let deposits = evidence::deposits(receipt, &vault);
        let Some(first) = deposits.first() else {
            learned.push(nothing(
                number,
                format!(
                    "This transaction is no deposit into the bridge's vault (0x{}): there is nothing to bring over.",
                    bridge.vault
                ),
                true,
            ));
            continue;
        };
        let Some(token) = token_of(&first.coin) else {
            learned.push(nothing(
                number,
                format!(
                    "This deposit is of a coin the bridge does not have here (0x{}).",
                    evm::hex(&first.coin)
                ),
                true,
            ));
            continue;
        };
        let account = psibase::AccountNumber::new(first.owner).to_string();
        learned.push(Learned {
            hash: hash.clone(),
            state: move_state::IN_BLOCK,
            block: number,
            first: Some((token, first.units, account)),
            said: String::new(),
            plan: None,
            ids: Vec::new(),
            none: false,
        });
        in_block.push((
            learned.len() - 1,
            InBlock {
                number,
                block: evm::hex(&block),
                place: place as usize,
                deposits,
            },
        ));
    }
    // (The bridge says of at most so many deposits at a time whether it
    // credited them. A transaction that made more is not brought over
    // from an app: what is not known to be uncredited is not proven.)
    let (in_block, many): (Vec<_>, Vec<_>) = in_block
        .into_iter()
        .partition(|(_, found)| found.deposits.len() <= queries::MAX_CREDITED);
    for (at, found) in many {
        learned[at].said = format!(
            "In Ethereum block {}. This transaction made {} deposits: more than a proof from an app brings over at once ({}). A relayer can bring them over.",
            found.number,
            found.deposits.len(),
            queries::MAX_CREDITED
        );
    }
    if in_block.is_empty() {
        return Ok(Ok((learned, note)));
    }
    // 2. The bridge: which of them it has credited, and what the relay
    // holds that a proof of finality must agree with. One read for every
    // `MAX_CREDITED` deposits: every one of them is asked about.
    let ids: Vec<u64> = in_block
        .iter()
        .flat_map(|(_, found)| found.deposits.iter().map(|deposit| deposit.id))
        .collect();
    let mut credited: Vec<bool> = Vec::with_capacity(ids.len());
    let mut relay = None;
    for some in ids.chunks(queries::MAX_CREDITED) {
        let answered = match asked_bridge(queries::proving_query(some)).await {
            Ok(text) => text,
            Err(error) => {
                wallet::still(user)?;
                return Ok(Err(format!(
                    "The bridge could not be read: {}.",
                    error.text()
                )));
            }
        };
        wallet::still(user)?;
        match (
            queries::credited_of(&answered),
            queries::relay_of(&answered),
        ) {
            (Ok(said), Ok(held)) if said.len() == some.len() => {
                credited.extend(said);
                relay = held;
            }
            (Err(why), _) | (_, Err(why)) => return Ok(Err(format!("{why}."))),
            _ => return Ok(Err("the bridge's answer could not be read.".to_string())),
        }
    }
    let is_credited = |id: u64| {
        ids.iter()
            .position(|known| *known == id)
            .is_some_and(|at| credited[at])
    };
    let relay = match relay {
        None => None,
        Some(held) => {
            let network: ethrelay_core::Network = match serde_json::from_str(&held.network) {
                Ok(network) => network,
                Err(_) => return Ok(Err("the relay's network could not be read.".to_string())),
            };
            Some(evidence::Relay {
                network,
                period: held.period,
                current: held.current,
                next: held.next,
                slot: held.slot,
                root: held.root,
            })
        }
    };
    // 3. The relay as its own app shows it: no node is asked.
    let shown = match live::relay_now().await {
        Ok(Some(shown)) => Ok(shown),
        Ok(None) => Err("The Ethereum relay is not set up here.".to_string()),
        Err(error) => Err(format!("{}.", error.text())),
    };
    wallet::still(user)?;
    let node_said = node.address.clone();
    let mut asking = Asking {
        user: user.to_string(),
        chain_id,
        node,
        vault,
        relay,
        shown,
        tip: None,
    };
    // 4. Each deposit's proof.
    for (at, found) in in_block {
        let hash = learned[at].hash.clone();
        if found.deposits.iter().all(|deposit| is_credited(deposit.id)) {
            // THE BRIDGE HAS CREDITED EVERY DEPOSIT THE NODE NAMES FOR
            // THIS TRANSACTION. That they are this transaction's is the
            // node's word until its receipt is proven here: "Credited."
            // is said of a receipt proven on this device, and of nothing
            // else. (One too far back to prove in one read, or that the
            // relay cannot be asked about, is said as the node's word.)
            let made = asking.proof(&hash, &found).await;
            wallet::still(user)?;
            let row = &mut learned[at];
            match made {
                Found::Ready(plan) if plan.short == 0 => {
                    row.state = move_state::CREDITED;
                    row.said = "Credited.".to_string();
                }
                _ => {
                    let numbers: Vec<String> = found
                        .deposits
                        .iter()
                        .map(|deposit| deposit.id.to_string())
                        .collect();
                    row.state = move_state::NOTHING;
                    row.said = format!(
                        "As {node_said} says, this transaction made the vault's deposit{} {}, which the bridge has credited: there is nothing to bring over. That it made {} is not checked on this device.",
                        if numbers.len() == 1 { "" } else { "s" },
                        numbers.join(", "),
                        if numbers.len() == 1 { "it" } else { "them" },
                    );
                }
            }
            continue;
        }
        // (A transaction of several deposits, some credited: what is
        // left is brought over.)
        let left = InBlock {
            deposits: found
                .deposits
                .iter()
                .filter(|deposit| !is_credited(deposit.id))
                .cloned()
                .collect(),
            ..found.clone()
        };
        let made = asking.proof(&hash, &left).await;
        wallet::still(user)?;
        let row = &mut learned[at];
        match made {
            Found::NotFinal(why) => {
                row.said = format!("In Ethereum block {}. {why}", found.number);
            }
            Found::Final(why) => {
                row.state = move_state::FINAL;
                row.said = format!("Final on Ethereum. Its proof could not be made: {why}");
            }
            Found::Ready(plan) => {
                row.state = move_state::READY;
                row.said = ready_words(&plan);
                // (A row shows one deposit: the transaction's first.)
                if found.deposits.len() > 1 {
                    row.said.push_str(&format!(
                        " This transaction made {} deposits: the row shows its first, and the press brings over each one the bridge has not credited yet.",
                        found.deposits.len()
                    ));
                }
                // (Its receipt is proven here: what the bridge says of
                // these deposits from now on is said of this row.)
                if plan.short == 0 {
                    row.ids = left.deposits.iter().map(|deposit| deposit.id).collect();
                }
                row.plan = Some(plan);
            }
        }
    }
    Ok(Ok((learned, note)))
}

/// A deposit that is being brought over: no longer so when this is
/// dropped.
struct Bringing(u64, String);

impl Drop for Bringing {
    fn drop(&mut self) {
        let _ = STATE.try_with(|state| {
            if let Ok(mut state) = state.try_borrow_mut() {
                if let Some(m) = find(&mut state, self.0, &self.1) {
                    m.bringing = false;
                }
            }
        });
        tell();
    }
}

/// `deposit_bring`: see the interface.
pub async fn bring(hash: String) -> Result<Vec<String>> {
    let (user, chain_id) = entered().await?;
    let hash = tx_hash(&hash)?;
    // THE PROOF THAT WAS MADE, taken for this press: a second press while
    // this one is under way is refused, and sends nothing.
    let plan = state(|s| {
        let Some(m) = find(s, chain_id, &hash) else {
            return Err("that deposit is not on your list");
        };
        if m.bringing {
            return Err("it is being brought over already: nothing more was sent");
        }
        // (Somebody else brought it over since its proof was made, and
        // the bridge said so: the press that raced that word sends
        // nothing.)
        if m.credited_by(&live::credited_said) {
            m.plan = None;
            return Err("the bridge has credited it already: nothing was sent");
        }
        let plan = m
            .plan
            .clone()
            .ok_or("no proof is ready for it: read first")?;
        m.bringing = true;
        Ok(plan)
    })
    .map_err(Error::new)?;
    tell();
    let _bringing = Bringing(chain_id, hash.clone());
    // What a failure leaves: no proof (it is made again by a read), and
    // why.
    let dropped = |why: &str| {
        state(|s| {
            if let Some(m) = find(s, chain_id, &hash) {
                m.plan = None;
                m.said = format!("Final on Ethereum. {why} Read again.");
            }
        });
    };
    // The relay as its own app shows it now (no node is asked): a proof
    // made for a relay that has moved on since is not sent.
    let shown = live::relay_now().await?;
    wallet::still(&user)?;
    let holds = shown.as_ref().is_some_and(|shown| {
        !shown.paused
            && match &plan.base {
                Base::Finality { slot, root, period } => {
                    (shown.slot, &shown.root, shown.period) == (*slot, root, *period)
                }
                Base::Header(held) => shown.headers.iter().any(|header| header.hash == *held),
            }
    });
    if shown.as_ref().is_some_and(|shown| shown.paused) {
        dropped("The Ethereum relay is stopped, so nothing was sent.");
        return Err(Error::new(
            "the Ethereum relay is stopped: nothing was sent",
        ));
    }
    if !holds {
        dropped("The relay has moved on since its proof was made, so nothing was sent.");
        return Err(Error::new(
            "the relay has moved on since this proof was made: nothing was sent. Read again.",
        ));
    }
    let held = crate::bridge_now().await?;
    wallet::still(&user)?;
    // (As in `pass`: `wallet::chain` has refused already where there is
    // no bridge, and no test reaches this `else`.)
    let Some(bridge) = held else {
        return Err(Error::new("the bridge is not set up on this network"));
    };
    let vault = evm::address_bytes(&bridge.vault);
    // Read whole before anything is sent.
    let mut proofs = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        proofs.push(logic::proof(step.clone(), vault.as_ref())?);
    }
    let count = plan.groups.len();
    let mut proofs = proofs.into_iter();
    let mut ids = Vec::with_capacity(count);
    let mut failure = None;
    for (n, group) in plan.groups.iter().enumerate() {
        let together: Vec<logic::Proof> = proofs.by_ref().take(group.len()).collect();
        let published = crate::publish_all(together).await;
        // (ANOTHER ACCOUNT SIGNED IN MEANWHILE: the next transaction would
        // be published in its name, and at its cost. None is.)
        wallet::still(&user)?;
        match published {
            Ok(applied) => ids.push(applied.id),
            Err(error) => {
                failure = Some((n, error));
                break;
            }
        }
    }
    // (What a step changed the services say; where no events are sent, it
    // is read again.)
    if !ids.is_empty() {
        live::own_command();
    }
    if let Some((n, error)) = failure {
        let said = format!(
            "transaction {} of {count}: {}; {}",
            n + 1,
            error.text(),
            match n {
                0 => "nothing was published".to_string(),
                n => format!("the {n} before it were published"),
            }
        );
        dropped(&format!("Bringing it over stopped at {said}."));
        return Err(match error.kind() == kind::PLUGIN {
            true => Error::new(said),
            false => Error::of(error.kind(), said),
        });
    }
    if plan.short > 0 {
        let short = plan.short;
        state(|s| {
            if let Some(m) = find(s, chain_id, &hash) {
                m.plan = None;
                m.said = format!(
                    "Final on Ethereum. The relay is now {short} blocks short of the deposit's: read again and press again."
                );
            }
        });
        return Ok(ids);
    }
    // THE CHAIN APPLIED THE DEPOSIT'S OWN STEP: the bridge credited it.
    let row = state(|s| {
        find(s, chain_id, &hash).map(|m| {
            m.plan = None;
            m.said = "Credited.".to_string();
            m.kept.state = move_state::CREDITED;
            m.kept.said.clear();
            m.kept.clone()
        })
    });
    tell();
    if let Some(row) = row {
        Table::<KeptMove>::new().put(&row).await?;
    }
    Ok(ids)
}

// ---------------------------------------------------------------------------
// THE INTENTS: A MOVE IN FROM THE WALLET
// ---------------------------------------------------------------------------

/// `allowance(owner, spender)`.
fn allowance(owner: &[u8; 20], spender: &[u8; 20]) -> Vec<u8> {
    let mut data = ALLOWANCE_SELECTOR.to_vec();
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(owner);
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(spender);
    data
}

/// One Ethereum call of a move in, as it will be sent.
struct Call {
    said: api::EthCall,
    to: [u8; 20],
    value: Word,
    /// The most gas it may use where the node cannot be asked.
    bound: u64,
}

fn call_of(said: api::EthCall, bound: u64) -> Result<Call> {
    let to = evm::address_bytes(&said.to)
        .ok_or_else(|| Error::new("the bridge names a contract that is not an address"))?;
    let value = said
        .value_wei
        .parse::<u128>()
        .map(evm::word_of)
        .map_err(|_| Error::new("an amount of ETH beyond counting"))?;
    Ok(Call {
        said,
        to,
        value,
        bound,
    })
}

/// What a move in is asked for, read.
struct Wanted {
    seed: String,
    index: u32,
    from: String,
    coin: api::Coin,
    bridge: queries::Bridge,
    amount: Word,
}

async fn wanted(user: &str, from: &str, token: u32, units: u64) -> Result<Wanted> {
    let from = logic::address(from)?;
    let held = crate::coins_now().await?;
    wallet::still(user)?;
    // (As in `pass`: `wallet::chain` has refused already where there is
    // no bridge, and no test reaches this `else`.)
    let Some((bridge, coins)) = held else {
        return Err(Error::new("the bridge is not set up on this network"));
    };
    let coin = crate::coin_of(coins, token)?;
    if units == 0 {
        return Err(Error::new("an amount is more than nothing"));
    }
    let amount = logic::smallest(units, &coin)
        .ok_or_else(|| Error::new("that is more than the coin can count"))?;
    let (seed, index) = wallet::place_of(&from)
        .ok_or_else(|| Error::new("that is not an address of the wallet that is shown"))?;
    Ok(Wanted {
        seed,
        index,
        from,
        coin,
        bridge,
        amount,
    })
}

/// `movein_quote`: see the interface.
pub async fn quote(from: String, token: u32, units: u64) -> Result<api::MoveIn> {
    let (user, chain_id) = entered().await?;
    let wanted = wanted(&user, &from, token, units).await?;
    let Wanted { coin, bridge, .. } = &wanted;
    let of_coin = !coin.contract.is_empty();
    let sender = evm::address_bytes(&wanted.from).unwrap_or_default();
    let vault =
        evm::address_bytes(&bridge.vault).ok_or_else(|| Error::new("the bridge names no vault"))?;
    // THE CALLS A MOVE IN CAN BE MADE OF, each as the bridge's own words
    // say it (`logic`): for a coin, its allowance set to nothing, its
    // allowance, and the deposit; for ETH the deposit alone.
    let deposit = call_of(
        logic::deposit_call(bridge, coin, &user, units)?,
        DEPOSIT_TOKEN_GAS,
    )?;
    let (revoke, approve) = match of_coin {
        true => (
            Some(call_of(logic::revoke_call(bridge, coin)?, APPROVE_GAS)?),
            Some(call_of(
                logic::approve_call(bridge, coin, units)?,
                APPROVE_GAS,
            )?),
        ),
        false => (None, None),
    };
    let from_text = evm::data_text(&sender);
    let estimate = |id: u64, call: &Call| {
        evm::request(
            id,
            "eth_estimateGas",
            json!([{
                "from": from_text,
                "to": evm::data_text(&call.to),
                "value": evm::quantity_text(&call.value),
                "data": evm::data_text(&call.said.data),
            }]),
        )
    };
    let mut requests = vec![
        evm::request(0, "eth_chainId", json!([])),
        evm::request(1, "eth_getTransactionCount", json!([from_text, "pending"])),
        evm::request(2, "eth_getBalance", json!([from_text, "latest"])),
        evm::request(3, "eth_maxPriorityFeePerGas", json!([])),
        evm::request(4, "eth_feeHistory", json!(["0x1", "latest", []])),
        estimate(5, &deposit),
    ];
    if let (Some(revoke), Some(approve)) = (&revoke, &approve) {
        let at: [u8; 20] = coin.contract.as_slice().try_into().unwrap_or_default();
        requests.push(evm::call(6, &at, &evm::balance_of(&sender)));
        requests.push(evm::call(7, &at, &allowance(&sender, &vault)));
        requests.push(estimate(8, revoke));
        requests.push(estimate(9, approve));
    }
    /// A call's gas as the node estimates it now, or the node's words for
    /// why it would fail now.
    type Estimate = std::result::Result<u64, String>;
    /// What the node says of a coin: what the address holds of it and what
    /// the vault may take (none: its contract did not say), and what
    /// setting the allowance to nothing, and setting it, would use.
    struct OfCoin {
        held: Option<Word>,
        allowed: Option<Word>,
        revoke: Estimate,
        approve: Estimate,
    }
    struct Quoting {
        nonce: u64,
        balance: Word,
        tip: u64,
        base_fee: u64,
        deposit: Estimate,
        coin: Option<OfCoin>,
    }
    let found = wallet::ask(chain_id, &requests, |answers| {
        let number = |id: u64, method: &str| {
            evm::quantity_small(wallet::answer(answers, id, method)?)
                .ok_or(format!("its answer to {method} is not a number"))
        };
        // (A call the coin's contract refuses is the contract's matter,
        // not the node's: it did not say.)
        let word = |id: u64| match answers.get(&id) {
            Some(Ok(value)) => Ok(evm::data(value)
                .filter(|data| data.len() == 32)
                .and_then(|data| evm::word(&data))),
            Some(Err(_)) => Ok(None),
            None => Err("it did not answer eth_call".to_string()),
        };
        // (What would fail is the transaction's matter, not the node's.)
        let gas_said = |id: u64| -> std::result::Result<Estimate, String> {
            match answers.get(&id) {
                Some(Ok(value)) => evm::quantity_small(value)
                    .map(Ok)
                    .ok_or_else(|| "its answer to eth_estimateGas is not a number".to_string()),
                Some(Err(why)) => Ok(Err(why.clone())),
                None => Err("it did not answer eth_estimateGas".to_string()),
            }
        };
        let history = wallet::answer(answers, 4, "eth_feeHistory")?;
        let base_fee = history["baseFeePerGas"]
            .as_array()
            .and_then(|fees| fees.last())
            .and_then(evm::quantity_small)
            .ok_or("its answer to eth_feeHistory names no base fee")?;
        Ok(Quoting {
            nonce: number(1, "eth_getTransactionCount")?,
            balance: evm::quantity(wallet::answer(answers, 2, "eth_getBalance")?)
                .ok_or("its answer to eth_getBalance is not an amount")?,
            tip: number(3, "eth_maxPriorityFeePerGas")?,
            base_fee,
            deposit: gas_said(5)?,
            coin: match of_coin {
                true => Some(OfCoin {
                    held: word(6)?,
                    allowed: word(7)?,
                    revoke: gas_said(8)?,
                    approve: gas_said(9)?,
                }),
                false => None,
            },
        })
    })
    .await;
    tell();
    // (Where another account signed in meanwhile `wallet::ask` ended
    // saying so, and nothing waits between it and here.)
    let (node, said, _) = found.map_err(Error::new)?;
    // WHICH CALLS, IN ORDER. A coin: where the vault may already take
    // exactly this amount, the deposit alone; where it may take nothing,
    // the allowance and the deposit; where an allowance of another amount
    // is unspent, that is set to nothing first (some coins, Tether among
    // them, refuse to change one that is not nothing).
    let mut calls: Vec<(Call, Estimate)> = Vec::new();
    if let (Some(revoke), Some(approve), Some(of)) = (revoke, approve, said.coin) {
        let held = of.held.ok_or_else(|| {
            Error::new("the coin's contract did not say what this address holds of it")
        })?;
        if wanted.amount > held {
            return Err(Error::new(
                "that is more than this address holds of the coin",
            ));
        }
        let allowed = of.allowed.ok_or_else(|| {
            Error::new("the coin's contract did not say what the vault may take of it")
        })?;
        if allowed != wanted.amount {
            if allowed != evm::ZERO {
                calls.push((revoke, of.revoke));
            }
            calls.push((approve, of.approve));
        }
    }
    calls.push((deposit, said.deposit));
    let beyond = || Error::new("the node's figures for the fee are beyond counting");
    let max_fee = said
        .base_fee
        .checked_mul(2)
        .and_then(|twice| twice.checked_add(said.tip))
        .ok_or_else(beyond)?;
    let mut txs: Vec<evm::Tx> = Vec::new();
    let mut listed: Vec<api::MoveInTx> = Vec::new();
    let mut fee_most = evm::ZERO;
    for (n, (call, estimate)) in calls.into_iter().enumerate() {
        // THE FIRST IS ASKED OF THE NODE, which says now whether it would
        // fail. One after it follows a transaction that is in no block
        // yet, so the node cannot say: it gets the stated bound.
        let gas = match n {
            0 => {
                let estimate = estimate
                    .map_err(|why| Error::new(format!("the node says it would fail: {why}")))?;
                estimate.checked_add(estimate / 5).ok_or_else(beyond)?
            }
            _ => call.bound,
        };
        let most = evm::word_of(gas as u128 * max_fee as u128);
        // (At most three products of two 64-bit numbers: their sum does
        // not pass a word, and no answer of a node makes this `None`.)
        fee_most = evm::add(&fee_most, &most).ok_or_else(beyond)?;
        let nonce = said.nonce.checked_add(n as u64).ok_or_else(beyond)?;
        listed.push(api::MoveInTx {
            text: call.said.text.clone(),
            to: call.said.to.clone(),
            nonce,
            gas,
            fee_most: most.to_vec(),
        });
        txs.push(evm::Tx {
            chain_id,
            nonce,
            tip: evm::word_of(said.tip as u128),
            max_fee: evm::word_of(max_fee as u128),
            gas,
            to: call.to,
            value: call.value,
            data: call.said.data,
        });
    }
    let needed = match of_coin {
        true => Some(fee_most),
        false => evm::add(&wanted.amount, &fee_most),
    };
    if !needed.is_some_and(|needed| needed <= said.balance) {
        return Err(Error::new(match of_coin {
            true => "this address does not hold the ETH that Ethereum's fees may take",
            false => "this address holds the amount, and not Ethereum's fee on top of it",
        }));
    }
    let split = |fee: u32, publisher: u32| {
        match (u16::try_from(fee).ok(), u16::try_from(publisher).ok()) {
            (Some(fee), Some(publisher)) => ethbridge_core::split(units, fee, publisher).ok(),
            _ => None,
        }
        .ok_or_else(|| Error::new("the bridge's fee cannot be read"))
    };
    let (credited, _, bounty) = split(bridge.fee_bps, bridge.publisher_bps)?;
    // (A fee that was announced: what the deposit is credited if its proof
    // is brought over from then on. None announced: the bridge says the
    // fee's own two shares again. The review says the time only where the
    // account would be credited another amount.)
    let (next_credited, _, _) = split(bridge.next_fee_bps, bridge.next_publisher_bps)?;
    let next_fee_at = match next_credited == credited {
        true => 0,
        false => bridge.next_fee_at,
    };
    let review = api::MoveIn {
        from: wanted.from.clone(),
        token,
        units,
        amount: wanted.amount.to_vec(),
        txs: listed,
        fee_most: fee_most.to_vec(),
        max_fee,
        bridge_fee: units - credited,
        publisher_part: bounty,
        credited,
        next_fee_at,
        next_credited,
        server: node.address.clone(),
    };
    state(|s| {
        s.quote = Some(Quoted {
            chain_id,
            seed: wanted.seed,
            index: wanted.index,
            said: review.clone(),
            txs,
            endpoint: node,
        })
    });
    Ok(review)
}

/// `movein_send`: see the interface.
pub async fn send(from: String, token: u32, units: u64) -> Result<String> {
    let (user, chain_id) = entered().await?;
    let from = logic::address(&from)?;
    // EXACTLY WHAT WAS REVIEWED, AND ONCE: the review is taken here,
    // before anybody is asked, so a second press while this one is under
    // way finds none and sends nothing.
    let quoted = state(|s| {
        let matches = s.quote.as_ref().is_some_and(|q| {
            q.chain_id == chain_id
                && q.said.from == from
                && q.said.token == token
                && q.said.units == units
        });
        match matches {
            true => s.quote.take(),
            false => None,
        }
    })
    .filter(|q| wallet::place_of(&from) == Some((q.seed.clone(), q.index)))
    .ok_or_else(|| {
        Error::new("review it first: what is sent is the review you were shown, once")
    })?;
    let makes_way = state(|s| room(s, chain_id)).map_err(|()| no_room())?;
    let digests: Vec<Word> = quoted.txs.iter().map(evm::Tx::digest).collect();
    let items = digests
        .iter()
        .map(|digest| VaultSignItem {
            kind: host::vault_sign_kind::ECDSA,
            key: VaultKey {
                seed: quoted.seed.clone(),
                path: wallet::path(quoted.index),
                tweak: Vec::new(),
            },
            digest: digest.to_vec(),
        })
        .collect();
    let signed = host::vault_sign(items).await;
    wallet::still(&user)?;
    let signatures = match signed {
        Ok(signatures) => signatures,
        Err(error) if error.is_unknown_method() => {
            return Err(Error::new("this client has no vault: nothing was signed"))
        }
        Err(error) => {
            if error.kind() == kind::VAULT_LOCKED {
                wallet::set_vault(api::vault::LOCKED);
            }
            return Err(error);
        }
    };
    if signatures.len() != quoted.txs.len() {
        return Err(Error::new(
            "the vault's answer is not a signature for each transaction: nothing was sent",
        ));
    }
    // Every transaction is made whole before any is sent: a signature
    // that is not this address's (a wallet whose phrase changed under its
    // name) sends nothing.
    let sender = evm::address_bytes(&from).unwrap_or_default();
    let mut raws: Vec<Vec<u8>> = Vec::with_capacity(quoted.txs.len());
    for ((tx, digest), signature) in quoted.txs.iter().zip(&digests).zip(&signatures) {
        let signature: [u8; 64] = signature
            .as_slice()
            .try_into()
            .map_err(|_| Error::new("the vault's answer is not a signature: nothing was sent"))?;
        let parity = evm::parity(digest, &signature, &sender).map_err(|why| {
            Error::new(format!(
                "the vault's signature was not used ({why}): nothing was sent"
            ))
        })?;
        raws.push(tx.signed(parity, &signature));
    }
    let count = raws.len();
    let node = quoted.endpoint.address.clone();
    let deposit = evm::hex(&evm::hash_of(raws.last().expect("a deposit")));
    // SENT IN ORDER, each after the node took the one before. What the
    // node refuses, or gives no answer to, stops the rest.
    let mut outcome: std::result::Result<(), String> = Ok(());
    for (n, raw) in raws.iter().enumerate() {
        let request = evm::request(1, "eth_sendRawTransaction", json!([evm::data_text(raw)]));
        let posted = wallet::post(&quoted.endpoint, format!("[{request}]").into_bytes()).await;
        wallet::still(&user)?;
        let last = n + 1 == count;
        let before = match n {
            0 => "Nothing was sent.".to_string(),
            n => format!("The {n} before it of {count} were sent, and the deposit itself was not."),
        };
        let unknown = |why: String| {
            match last {
            true => format!("{node} gave no answer to the deposit{why}. It may or may not have taken it"),
            false => format!(
                "{node} gave no answer to transaction {} of {count}{why}: it may or may not have taken it, and nothing after it was sent",
                n + 1
            ),
        }
        };
        let failed = match &posted {
            Ok(answers) => match answers.get(&1) {
                Some(Ok(_)) => None,
                Some(Err(why)) => {
                    wallet::mark(List::Nodes, chain_id, &quoted.endpoint, Ok(()));
                    tell();
                    return Err(Error::new(format!(
                        "the node refused transaction {} of {count} ({}): {why}. {before}",
                        n + 1,
                        quoted.said.txs[n].text
                    )));
                }
                None => Some(unknown(String::new())),
            },
            Err(Failure::NotAllowed) => {
                wallet::mark(
                    List::Nodes,
                    chain_id,
                    &quoted.endpoint,
                    Err(&Failure::NotAllowed),
                );
                tell();
                return Err(Error::of(
                    kind::NOT_ALLOWED,
                    format!("you have not allowed this app to reach {node}. {before}"),
                ));
            }
            Err(failure @ (Failure::Silent(why) | Failure::Failing(why))) => {
                wallet::mark(List::Nodes, chain_id, &quoted.endpoint, Err(failure));
                Some(unknown(format!(" ({why})")))
            }
            Err(Failure::TooLong) => Some(unknown(" (its answer was too long)".to_string())),
        };
        match failed {
            None => {
                wallet::mark(List::Nodes, chain_id, &quoted.endpoint, Ok(()));
            }
            Some(why) if last => outcome = Err(why),
            Some(why) => {
                tell();
                return Err(Error::new(format!("{why}.")));
            }
        }
    }
    // Shown at once, then kept: a deposit that is out is never left
    // unsaid because the device could not write it down.
    let row = KeptMove {
        chain_id,
        hash: deposit.clone(),
        started: true,
        token,
        units,
        account: user.clone(),
        added: pcp::now_ms(),
        state: move_state::SENT,
        block: 0,
        said: String::new(),
    };
    put(&user, row, makes_way).await?;
    state(|s| {
        if let Some(m) = find(s, chain_id, &deposit) {
            m.said = "Sent to Ethereum. Come back in a minute: it is in a block then.".to_string();
        }
    });
    tell();
    match outcome {
        Ok(()) => Ok(deposit),
        Err(why) => Err(Error::new(format!(
            "{why}. It is kept among your deposits: a read will say if it is in a block."
        ))),
    }
}

// ---------------------------------------------------------------------------
// WHAT A LIVE QUERY IS ANSWERED
// ---------------------------------------------------------------------------

/// The deposits the person follows on the network `chain_id`, from what
/// is held. `None`: what is kept on the device is not read yet
/// (`wallet::load`).
///
/// `credited`: whether the bridge has said it credited the vault's
/// deposit of this number (`live::credited_said`). A deposit all of whose
/// deposits it has is shown credited, with nothing to bring over.
pub fn moves_shown(chain_id: u64, credited: &dyn Fn(u64) -> bool) -> Option<api::OwnDeposits> {
    if !wallet::loaded() {
        return None;
    }
    Some(state(|s| api::OwnDeposits {
        chain_id,
        kept: KEPT_WORDS.to_string(),
        deposits: s
            .moves
            .iter()
            .filter(|m| m.kept.chain_id == chain_id)
            .map(|m| {
                let credited = m.credited_by(credited);
                let plan = m.plan.as_ref().filter(|_| !credited);
                api::OwnDeposit {
                    hash: m.kept.hash.clone(),
                    started: m.kept.started,
                    token: m.kept.token,
                    units: m.kept.units,
                    account: m.kept.account.clone(),
                    added: m.kept.added,
                    state: match (plan, m.kept.state) {
                        _ if credited => move_state::CREDITED,
                        (Some(_), move_state::FINAL) => move_state::READY,
                        (_, state) => state,
                    },
                    block: m.kept.block,
                    steps: plan.map_or(0, |plan| plan.steps.len() as u32),
                    transactions: plan.map_or(0, |plan| plan.groups.len() as u32),
                    short: plan.map_or(0, |plan| plan.short),
                    said: match credited {
                        true => "Credited.".to_string(),
                        false => m.said.clone(),
                    },
                    bringing: m.bringing,
                }
            })
            .collect(),
        reading: s.reading,
        said: s.said.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_64_hex_digits_with_or_without_0x() {
        let digits = "Ab".repeat(32);
        assert_eq!(tx_hash(&digits).unwrap(), "ab".repeat(32));
        assert_eq!(tx_hash(&format!(" 0x{digits} ")).unwrap(), "ab".repeat(32));
        for bad in [
            "",
            "0x",
            &digits[1..],
            &format!("{digits}0"),
            &"zz".repeat(32),
        ] {
            assert!(tx_hash(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn steps_go_into_as_few_transactions_as_the_bounds_allow() {
        let header = (false, 700);
        let update = (true, 110_000);
        // Eight pieces of evidence a transaction, in order.
        assert_eq!(grouped(&[header; 8]), [0..8]);
        assert_eq!(grouped(&[header; 9]), [0..8, 8..9]);
        assert_eq!(grouped(&[]), Vec::<Range<usize>>::new());
        // A finality update begins a transaction, and what follows joins
        // it: never two updates in one.
        let mut steps = vec![update, update];
        steps.extend([header; 9]);
        steps.push((false, 20_000));
        assert_eq!(grouped(&steps), [0..1, 1..9, 9..12]);
        // No transaction's proofs and claims are more than a host takes
        // together.
        let big = (false, host::MAX_PROOFS_TOTAL / 2);
        assert_eq!(grouped(&[big, big, header]), [0..2, 2..3]);
        assert_eq!(grouped(&[big, header, big]), [0..2, 2..3]);
    }
}
