//! TEST TOOL. A TEST BEACON CHAIN around the node's blocks, answered on
//! the two routes of a beacon node's API that a light client asks:
//!
//! - `GET /eth/v1/beacon/light_client/finality_update`
//! - `GET /eth/v1/beacon/light_client/updates?start_period=P&count=N`
//!
//! so that what proves a deposit to the bridge (finality, then headers,
//! then the receipt) can be gathered from this one program, with no
//! relayer and no Ethereum.
//!
//! IT IS NOT ETHEREUM'S CONSENSUS AND PROVES NOTHING OF ANY NETWORK. The
//! sync committee of a period is ONE KNOWN KEY, 512 times: the relay's own
//! test committee (`apps/eth-relay/core/examples/make_fixture.rs`, used
//! here as it is, and `dev_beacon`'s rule for a period's key: the seed 41
//! and the period, modulo 128). Anybody can sign for it. NEVER CONFIGURE A
//! RELAY THAT HOLDS ANYTHING OF VALUE WITH THIS COMMITTEE OR ITS NETWORK.
//! The signatures are real BLS signatures of that key, and the branches
//! are real Merkle branches: a relay set up with this network and this
//! committee checks them as it checks Ethereum's.
//!
//! THE CLOCK is the network's (`genesis_time`, 12 seconds a slot), read
//! from the file `--beacon` names: the relay's own network, so the hash
//! of it in every proof is the one the relay holds. At the slot `now`:
//!
//! - the newest FINALIZED beacon block is the one of slot `now - 3`, its
//!   attested header is of `now - 2`, and it is signed at `now - 1` (a
//!   slot the relay's chain has certainly reached);
//! - THE EXECUTION BLOCK OF A SLOT is the node's newest block dated before
//!   the slot's end (the first block, where none is): a block is so FINAL
//!   BETWEEN 24 AND 36 SECONDS AFTER ITS DATE, where Ethereum takes about
//!   a quarter of an hour. A block made later is dated later (`Node::send`),
//!   so a slot's block never changes once the slot is finalized: the same
//!   slot is never answered with two blocks, which a relay would take for
//!   a split of the chain and stop at.
//! - an update of an earlier PERIOD (8192 slots) is the one of its last
//!   slots, signed by that period's committee and naming the next one.
//!
//! WHAT IS IN THE REAL FORM, as a beacon node of Electra or Deneb writes
//! it: the finalized header whole (its beacon header, the 17 members of
//! its execution payload header, the branch from the payload to the body
//! root), the finality branch, the sync aggregate, the signature slot,
//! and in an update the next committee with its branch. WHAT IS LEFT OUT
//! OR MADE UP, and says so here: the attested header has its beacon part
//! only; a beacon block has no parent, no proposer and no body but the
//! payload; the state holds only what the branches prove; a payload's
//! `withdrawals_root` is the execution header's (Ethereum's is another
//! tree's root) and its two blob figures are 0.
//!
//! FROM GLOAS, by the network's schedule, a finalized header holds no
//! payload header: in its place the hash of the execution block the
//! beacon block builds on (`execution_block_hash`), with its branch to
//! the body root. The block's header is then the Ethereum node's to
//! answer (`eth_getBlockByHash`). The form is that of the fork of THE
//! FINALIZED SLOT, which is the form a relay takes; a real beacon node
//! answers an update attested after the fork in Gloas's form even where
//! its finalized block is before it, and a relay cannot take that one.
//! (The node's blocks are what they are in either form: a header of 17
//! members, which Ethereum's own blocks have no more by then.)

// (The relay's test committee, its Merkle branches and its signature:
// the relay's own file, read from where it is.)
#[allow(dead_code)]
#[path = "../../../../eth-relay/core/examples/make_fixture.rs"]
mod fixture;

use crate::rpc;
use blst::min_pk::SecretKey;
use ethbridge_fixtures::chain::Block;
use ethrelay_core::{
    hex, pair, tree, uint, Committee, Hash, Layout, Network, BUILT_ON_BLOCK_HASH,
    EXECUTION_PAYLOAD, PERIOD,
};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The routes, as a beacon node has them.
pub const ROUTES: &str = "/eth/v1/beacon/light_client/";
pub const FINALITY: &str = "/eth/v1/beacon/light_client/finality_update";
pub const UPDATES: &str = "/eth/v1/beacon/light_client/updates";
/// The most updates one request is answered (a beacon node's own limit).
pub const MAX_UPDATES: u64 = 128;
/// How many slots behind the clock the newest finalized block is.
pub const FINAL_AFTER: u64 = 3;

/// The seed of the test committee of a period: `dev_beacon`'s rule.
pub fn seed(period: u64) -> u8 {
    41 + (period % 128) as u8
}

pub struct Beacon {
    network: Network,
    /// The test committee of each period asked for so far, with its key.
    committees: HashMap<u64, (SecretKey, Committee)>,
}

fn x(bytes: impl AsRef<[u8]>) -> String {
    format!("0x{}", hex(bytes))
}

/// A hash a branch or a header says without `0x`, with it.
fn x_of(digits: &str) -> String {
    format!("0x{digits}")
}

fn word(bytes: &[u8]) -> Hash {
    let mut word = [0; 32];
    word[..bytes.len()].copy_from_slice(bytes);
    word
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, byte| (n << 8) | u64::from(*byte))
}

/// THE EXECUTION PAYLOAD HEADER OF A BLOCK, as a beacon node writes it
/// (17 members), and its root: the root of the roots of its members, each
/// by SSZ's rule for its kind (a number in 8 bytes, the low byte first;
/// the bloom as a tree of its 8 chunks; the extra data with its length).
fn payload(block: &Block) -> (Value, Hash) {
    let fields = rpc::header_fields(block);
    let (extra, bloom) = (fields[12], fields[6]);
    let n = |field: usize| number(fields[field]);
    let roots: [Hash; 17] = [
        word(fields[0]),
        word(fields[2]),
        word(fields[3]),
        word(fields[5]),
        tree(bloom.chunks(32).map(word).collect()),
        word(fields[13]),
        uint(n(8)),
        uint(n(9)),
        uint(n(10)),
        uint(n(11)),
        pair(word(extra), uint(extra.len() as u64)),
        uint(n(15)),
        block.hash.0,
        word(fields[4]),
        word(fields[16]),
        uint(0),
        uint(0),
    ];
    let said = json!({
        "parent_hash": x(fields[0]),
        "fee_recipient": x(fields[2]),
        "state_root": x(fields[3]),
        "receipts_root": x(fields[5]),
        "logs_bloom": x(bloom),
        "prev_randao": x(fields[13]),
        "block_number": n(8).to_string(),
        "gas_limit": n(9).to_string(),
        "gas_used": n(10).to_string(),
        "timestamp": n(11).to_string(),
        "extra_data": x(extra),
        "base_fee_per_gas": n(15).to_string(),
        "block_hash": x(block.hash),
        "transactions_root": x(fields[4]),
        "withdrawals_root": x(fields[16]),
        "blob_gas_used": "0",
        "excess_blob_gas": "0",
    });
    (said, tree(roots.to_vec()))
}

fn header(beacon: &ethrelay_core::Beacon) -> Value {
    json!({
        "slot": beacon.slot.to_string(),
        "proposer_index": beacon.proposer_index.to_string(),
        "parent_root": x_of(&beacon.parent_root),
        "state_root": x_of(&beacon.state_root),
        "body_root": x_of(&beacon.body_root),
    })
}

fn branch(branch: &[String]) -> Vec<String> {
    branch.iter().map(|hash| x_of(hash)).collect()
}

/// What a beacon node answers where it has nothing: its own form.
fn none(why: &str) -> (&'static str, Value) {
    ("404 Not Found", json!({ "code": 404, "message": why }))
}

impl Beacon {
    /// The test beacon chain of `network`. `Err`: a network it does not
    /// serve, in words.
    pub fn new(network: Network) -> Result<Self, String> {
        network.validate()?;
        Ok(Self {
            network,
            committees: HashMap::new(),
        })
    }

    fn committee(&mut self, period: u64) -> (SecretKey, Committee) {
        self.committees
            .entry(period)
            .or_insert_with(|| fixture::committee(seed(period)))
            .clone()
    }

    /// The slot of the network's clock at `now` (seconds); none before its
    /// genesis.
    fn slot(&self, now: u64) -> Option<u64> {
        self.network.slot(now).ok()
    }

    /// The node's newest block dated before the end of `slot`; the first
    /// block, where none is.
    fn block_of<'a>(&self, blocks: &'a [Block], slot: u64) -> &'a Block {
        let end = self.network.genesis_time + 12 * (slot + 1);
        blocks
            .iter()
            .rev()
            .find(|block| block.timestamp < end)
            .unwrap_or(&blocks[0])
    }

    /// The light-client update whose slots are `slots` (the finalized
    /// block's, the attested block's, the signature's), with the next
    /// committee or without: `version` and `data`. None: the network has
    /// no fork for those slots.
    fn update(&mut self, blocks: &[Block], slots: [u64; 3], with_next: bool) -> Option<Value> {
        let [finalized_slot, attested_slot, signature_slot] = slots;
        let layout = self.network.fork(attested_slot).ok()?.layout;
        let block = self.block_of(blocks, finalized_slot);
        // THE EXECUTION PART, in the form of the finalized slot's fork:
        // the block's payload header; from Gloas its hash, and no more.
        let (body, mut finalized_header) = match self.network.fork(finalized_slot).ok()?.layout {
            Layout::Gloas => {
                let leaf = [(BUILT_ON_BLOCK_HASH, block.hash.0)];
                let (body, to_body) = fixture::merkle(BUILT_ON_BLOCK_HASH, &leaf);
                let said = json!({
                    "execution_block_hash": x(block.hash),
                    "execution_branch": branch(&to_body),
                });
                (body, said)
            }
            _ => {
                let (execution, root) = payload(block);
                let (body, to_body) =
                    fixture::merkle(EXECUTION_PAYLOAD, &[(EXECUTION_PAYLOAD, root)]);
                let said = json!({
                    "execution": execution,
                    "execution_branch": branch(&to_body),
                });
                (body, said)
            }
        };
        let finalized = fixture::beacon(finalized_slot, [9; 32], hex(body));
        finalized_header["beacon"] = header(&finalized);
        let (key, _) = self.committee(signature_slot / PERIOD);
        let next = with_next.then(|| self.committee(attested_slot / PERIOD + 1).1);
        let mut leaves = vec![(layout.finalized_root(), finalized.root().ok()?)];
        if let Some(next) = &next {
            leaves.push((layout.next_committee(), next.root().ok()?));
        }
        let (state, finality_branch) = fixture::merkle(layout.finalized_root(), &leaves);
        let attested = fixture::beacon(attested_slot, state, "00".repeat(32));
        let signature = fixture::sign(&self.network, &key, &attested, signature_slot);
        let mut data = json!({
            "attested_header": { "beacon": header(&attested) },
            "finalized_header": finalized_header,
            "finality_branch": branch(&finality_branch),
            "sync_aggregate": {
                "sync_committee_bits": x_of(&"ff".repeat(64)),
                "sync_committee_signature": x_of(&signature),
            },
            "signature_slot": signature_slot.to_string(),
        });
        if let Some(next) = next {
            data["next_sync_committee"] = json!({
                "pubkeys": branch(&next.pubkeys),
                "aggregate_pubkey": x_of(&next.aggregate_pubkey),
            });
            data["next_sync_committee_branch"] =
                json!(branch(&fixture::merkle(layout.next_committee(), &leaves).1));
        }
        let version = match layout {
            Layout::Deneb => "deneb",
            Layout::Gloas => "gloas",
            _ => "electra",
        };
        Some(json!({ "version": version, "data": data }))
    }

    /// The newest finality: the slots three, two and one before `now`'s.
    fn finality(&mut self, blocks: &[Block], now: u64) -> Option<Value> {
        let slot = self.slot(now)?.checked_sub(FINAL_AFTER)?;
        self.update(blocks, [slot, slot + 1, slot + 2], false)
    }

    /// The update of `period`: of its last slots, where the period is
    /// over; of the newest finality, where it is the one the clock is in;
    /// none of a period that has not begun.
    fn of_period(&mut self, blocks: &[Block], period: u64, now: u64) -> Option<Value> {
        let newest = self.slot(now)?.checked_sub(FINAL_AFTER)?;
        // (The update of a period is one whose attested header is in it.)
        let attested = newest + 1;
        match period.cmp(&(attested / PERIOD)) {
            std::cmp::Ordering::Greater => None,
            std::cmp::Ordering::Equal => self.update(blocks, [newest, attested, newest + 2], true),
            std::cmp::Ordering::Less => {
                let last = period.checked_add(1)?.checked_mul(PERIOD)? - 1;
                self.update(blocks, [last - 3, last - 1, last], true)
            }
        }
    }

    /// Answers a GET of `target` (the path, with what follows a `?`) at
    /// `now` (seconds): the status, and the JSON. None: not a route of
    /// this beacon chain.
    pub fn answer(
        &mut self,
        blocks: &[Block],
        target: &str,
        now: u64,
    ) -> Option<(&'static str, Value)> {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        if !path.starts_with(ROUTES) {
            return None;
        }
        Some(match path {
            FINALITY => match self.finality(blocks, now) {
                Some(update) => ("200 OK", update),
                None => none("No finality update is available: this TEST beacon chain's clock has not reached its fourth slot"),
            },
            UPDATES => {
                let asked = |name: &str| {
                    query
                        .split('&')
                        .filter_map(|pair| pair.split_once('='))
                        .find(|(key, _)| *key == name)
                        .and_then(|(_, value)| value.parse::<u64>().ok())
                };
                let (Some(start), Some(count)) = (asked("start_period"), asked("count")) else {
                    return Some((
                        "400 Bad Request",
                        json!({ "code": 400, "message": "start_period and count are numbers" }),
                    ));
                };
                let updates: Vec<Value> = (start..start.saturating_add(count.min(MAX_UPDATES)))
                    .filter_map(|period| self.of_period(blocks, period, now))
                    .collect();
                ("200 OK", Value::Array(updates))
            }
            _ => none("This TEST beacon chain has the light client's finality_update and updates only"),
        })
    }
}
