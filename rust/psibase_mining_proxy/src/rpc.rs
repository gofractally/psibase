//! THE TWO CALLS POOL SOFTWARE MAKES FOR AN AUXILIARY CHAIN, as Namecoin
//! Core answers them (namecoin-core `src/rpc/auxpow_miner.cpp`,
//! `AuxpowMiner::createAuxBlock` / `submitAuxBlock`; `src/rpc/mining.cpp`
//! `createauxblock`, `submitauxblock`; `src/wallet/rpc/auxpow.cpp`
//! `getauxblock`), and what this chain puts in them.
//!
//! `createauxblock <address>` → `{hash, chainid, previousblockhash,
//! coinbasevalue, bits, height, _target}`. `submitauxblock <hash>
//! <auxpow>` → `true` / `false`. `getauxblock` with no parameter is the
//! first, with two the second. JSON-RPC 1.0 over HTTP POST, as a
//! daemon's.
//!
//! HOW THIS CHAIN FITS THEM. Pool software sees none of the auxiliary
//! chain's block: it takes `hash` as 32 opaque bytes, puts them (reversed
//! from the hex) in its tree at the place `chainid` gives, and hands the
//! same hex back with the proof. So:
//!
//! * `hash` is THE COMMITMENT, `sha256(chain id ‖ block id ‖ account)`,
//!   of the newest block the node has, shown reversed as a block hash
//!   is. The account is the `<address>` parameter when it is an account
//!   name of this chain, else the one the program was started for;
//! * `chainid` is the mining service's `chainNumber`;
//! * `bits`, `_target` and `target` are the target of the committed
//!   block's window: `_target` and `target` exact, as 32 bytes least
//!   significant first (Namecoin's "reversed byte order"); `bits`
//!   bitcoin's compact form ROUNDED DOWN, so a pool that reads `bits`
//!   never sends a proof the chain refuses for its work;
//! * `submitauxblock` finds the block id and the account it gave `hash`
//!   for, takes the proof apart and sends the service's `submit`.
//!
//! WHICH BLOCK. The mining service takes a commitment only to a block
//! whose id it has noted (its `note` action: a service cannot read the
//! chain's recent block ids itself), so the commitment is to the newest
//! NOTED block. When that one is older than half the freshness limit
//! (the query's `noteDue`), this program sends `note` before it answers.
//! Every commitment handed out is remembered until its block is past the
//! freshness limit, so a proof of an older one is still passed on.

use mining_core::{expand, hex, unhex, unhex32, AuxPow, Hash, Proof, Target};
use serde_json::{json, Value};
use std::collections::HashMap;

/// What the mining service's query `work(account)` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub chain_number: u32,
    pub block_id: Hash,
    pub block_num: u32,
    pub target: Target,
    pub commitment: Hash,
    pub fresh_through: u32,
    pub pot: u64,
}

impl Work {
    /// From the query's JSON: the work, if a noted block is fresh, and
    /// whether a note is due. The commitment is NOT taken on trust: it is
    /// computed here and must be the node's.
    pub fn read(data: &Value, account: u64) -> Result<(Option<Work>, bool), String> {
        if data["rules"].is_null() {
            return Err("mining has not been started on this chain".into());
        }
        let due = data["noteDue"].as_bool().unwrap_or(false);
        let w = &data["work"];
        if w.is_null() {
            return Ok((None, due));
        }
        let hash = |name: &str| {
            w[name]
                .as_str()
                .and_then(unhex32)
                .ok_or(format!("the node's answer has no {name}"))
        };
        let number = |name: &str| {
            w[name]
                .as_u64()
                .map(|n| n as u32)
                .ok_or(format!("the node's answer has no {name}"))
        };
        let work = Work {
            chain_number: number("chainNumber")?,
            block_id: hash("blockId")?,
            block_num: number("blockNum")?,
            target: hash("target")?,
            commitment: hash("commitment")?,
            fresh_through: number("freshThrough")?,
            pot: w["pot"]
                .as_str()
                .and_then(|p| p.parse().ok())
                .ok_or("the node's answer has no pot")?,
        };
        if work.commitment != mining_core::commitment(&hash("chainId")?, &work.block_id, account) {
            return Err(
                "the node's commitment is not that of its chain id, block id and the account"
                    .into(),
            );
        }
        Ok((Some(work), due))
    }

    /// `createauxblock`'s result.
    pub fn aux_block(&self) -> Value {
        let reversed = |bytes: &[u8; 32]| hex(&bytes.iter().rev().copied().collect::<Vec<u8>>());
        let bits = mining_core::compact(&self.target);
        debug_assert!(expand(bits) <= self.target);
        json!({
            "hash": reversed(&self.commitment),
            "chainid": self.chain_number,
            "previousblockhash": hex(&self.block_id),
            "coinbasevalue": self.pot,
            "bits": format!("{bits:08x}"),
            "height": self.block_num,
            "_target": reversed(&self.target),
            "target": reversed(&self.target),
        })
    }
}

/// The node, as the calls need it.
#[allow(async_fn_in_trait)]
pub trait Chain {
    /// The work for an account, if a noted block is fresh, and whether a
    /// note is due.
    async fn work(&self, account: u64) -> Result<(Option<Work>, bool), String>;
    /// Sends `note`.
    async fn note(&self) -> Result<(), String>;
    /// Sends `submit`; `Err` is the chain's refusal, in its words.
    async fn submit(&self, proof: Proof, block_id: Hash, account: u64) -> Result<(), String>;
}

/// A commitment handed out.
struct Given {
    block_id: Hash,
    account: u64,
    fresh_through: u32,
}

pub struct Rpc<C: Chain> {
    pub chain: C,
    /// The account paid when a call names none.
    pub account: u64,
    given: HashMap<Hash, Given>,
}

/// A JSON-RPC error, with bitcoin's codes.
pub struct Fault(pub i64, pub String);
const INVALID_PARAMETER: i64 = -8;
const MISC: i64 = -1;
const NO_METHOD: i64 = -32601;

impl<C: Chain> Rpc<C> {
    pub fn new(chain: C, account: u64) -> Self {
        Rpc {
            chain,
            account,
            given: HashMap::new(),
        }
    }

    async fn create(&mut self, address: Option<&str>) -> Result<Value, Fault> {
        let account = match address {
            // An address that is an account's name here is the account
            // paid. Anything else a pool's configuration holds (a
            // bitcoin address copied from another chain's line) is not
            // guessed at.
            Some(name) if !name.is_empty() => {
                psibase::AccountNumber::from_exact(name)
                    .map_err(|_| {
                        Fault(
                            INVALID_PARAMETER,
                            format!("{name} is not an account name of this chain"),
                        )
                    })?
                    .value
            }
            _ => self.account,
        };
        let work = match self
            .chain
            .work(account)
            .await
            .map_err(|why| Fault(MISC, why))?
        {
            (Some(work), false) => work,
            // The newest noted block is getting old, or there is none: have the newest block noted, and ask again.
            (held, true) => {
                let noted = self.chain.note().await;
                match (
                    self.chain
                        .work(account)
                        .await
                        .map_err(|why| Fault(MISC, why))?
                        .0
                        .or(held),
                    noted,
                ) {
                    (Some(work), _) => work,
                    (None, Err(why)) => {
                        return Err(Fault(
                            MISC,
                            format!("no block to commit to, and noting one failed: {why}"),
                        ))
                    }
                    (None, Ok(())) => return Err(Fault(MISC, "no block to commit to".into())),
                }
            }
            (None, false) => return Err(Fault(MISC, "no block to commit to".into())),
        };
        self.given
            .retain(|_, given| given.fresh_through + 1 >= work.block_num);
        self.given.insert(
            work.commitment,
            Given {
                block_id: work.block_id,
                account,
                fresh_through: work.fresh_through,
            },
        );
        Ok(work.aux_block())
    }

    async fn submit(&mut self, hash: &Value, auxpow: &Value) -> Result<Value, Fault> {
        // The hash comes back as it was given: reversed.
        let mut commitment = hash.as_str().and_then(unhex32).ok_or(Fault(
            INVALID_PARAMETER,
            "hash must be 64 hex digits".into(),
        ))?;
        commitment.reverse();
        let Some(given) = self.given.get(&commitment) else {
            return Err(Fault(INVALID_PARAMETER, "block hash unknown".into()));
        };
        let proof = auxpow
            .as_str()
            .and_then(unhex)
            .and_then(|bytes| AuxPow::parse(&bytes))
            .ok_or(Fault(
                INVALID_PARAMETER,
                "the auxpow is not a serialized auxiliary proof of work".into(),
            ))?;
        // As Namecoin: a proof the chain refuses is `false`, not an error.
        match self
            .chain
            .submit(proof.into_proof(), given.block_id, given.account)
            .await
        {
            Ok(()) => Ok(json!(true)),
            Err(why) => {
                eprintln!("refused: {why}");
                Ok(json!(false))
            }
        }
    }

    pub async fn call(&mut self, method: &str, params: &[Value]) -> Result<Value, Fault> {
        match (method, params) {
            ("createauxblock", [address]) => self.create(address.as_str()).await,
            ("createauxblock", []) | ("getauxblock", []) => self.create(None).await,
            ("submitauxblock", [hash, auxpow]) | ("getauxblock", [hash, auxpow]) => self.submit(hash, auxpow).await,
            ("createauxblock" | "submitauxblock" | "getauxblock", _) => Err(Fault(MISC, "wrong number of parameters".into())),
            // Pool software asks a daemon's help to learn which of the
            // calls it has.
            ("help", _) => Ok(json!("createauxblock <address>\nsubmitauxblock <hash> <auxpow>\ngetauxblock (hash auxpow)")),
            _ => Err(Fault(NO_METHOD, "Method not found".into())),
        }
    }

    /// One JSON-RPC request body to its response body.
    pub async fn answer(&mut self, body: &[u8]) -> Value {
        let Ok(request) = serde_json::from_slice::<Value>(body) else {
            return json!({ "result": null, "error": { "code": -32700, "message": "Parse error" }, "id": null });
        };
        let id = request["id"].clone();
        let none = Vec::new();
        let params = request["params"].as_array().unwrap_or(&none);
        match self
            .call(request["method"].as_str().unwrap_or(""), params)
            .await
        {
            Ok(result) => json!({ "result": result, "error": null, "id": id }),
            Err(Fault(code, message)) => {
                json!({ "result": null, "error": { "code": code, "message": message }, "id": id })
            }
        }
    }
}
