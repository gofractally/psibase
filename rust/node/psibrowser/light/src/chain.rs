//! The chain, as far as a client without state can check it.
//!
//! Everything here is a check of bytes a provider gave against the chain
//! id (the trust anchor) or against something already checked. The rules
//! are `relay-core`'s (`packages/user/Relay/core`), which is the chain's
//! own definition "with no chain access"; what is added here is that the
//! signatures those rules return are verified ([`crate::sig`]), and that
//! each claim is held to what this client already holds: the chain id,
//! the consensus it has followed the producers to.
//!
//! The bytes are what the `merkle` account's query service answers
//! (`packages/user/Merkle/query-service/src/lib.rs`): `descent`,
//! `blockProofs`, `checkpoint`, each a packed `RelayClaim` and
//! `RelayProof`.

use crate::{sig, Refused};
use psibase::AccountNumber;
use relay_core::{RelayClaim, RelayProof};

/// Where this client has followed the producers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The hash a header names while this consensus is in force with no
    /// change pending (`relay_core::settled`).
    pub consensus: [u8; 32],
    /// How many changes of producers since the first block led to it.
    pub changes: u32,
    /// The consensus is crash-tolerant: it proves no block final.
    pub crash_tolerant: bool,
}

/// A verify service the producers' keys name, with the hash of its code
/// in the chain's consensus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verifier {
    pub service: String,
    pub code_hash: [u8; 32],
}

/// A block proven final, and what its header carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Final {
    pub number: u32,
    pub id: [u8; 32],
    pub event_root: [u8; 32],
}

fn claim_of(bytes: &[u8]) -> Result<RelayClaim, Refused> {
    psio::from_pssz(bytes).map_err(|_| "the provider's claim does not unpack".into())
}

fn proof_of(bytes: &[u8]) -> Result<RelayProof, Refused> {
    psio::from_pssz(bytes).map_err(|_| "the provider's proof does not unpack".into())
}

/// THE PRODUCERS NOW, FROM THE CHAIN ID: the first block's header hashes
/// to `chain`, names the first producers, and each change since is proven
/// by the set before it (`relay_core::check_descent`), with every
/// signature verified.
pub fn descent(chain: &[u8; 32], claim: &[u8], proof: &[u8]) -> Result<(Held, Vec<Verifier>), Refused> {
    let (RelayClaim::Descent(claim), RelayProof::Descent(proof)) = (claim_of(claim)?, proof_of(proof)?) else {
        return Err("the provider did not answer with the descent of the chain's producers".into());
    };
    if claim.chain != *chain {
        return Err(format!("the provider is of another network: its chain id is {}, and this program follows {}", crate::hex(&claim.chain), crate::hex(chain)).into());
    }
    let checks = relay_core::check_descent(&claim, &proof).map_err(|why| Refused(format!("the provider's account of the network's producers does not hold: {why}")))?;
    sig::verify_all(&checks)?;
    for verifier in &claim.verifiers {
        if !sig::knows(&verifier.service.to_string()) {
            return Err(format!("this program cannot check signatures of the verify service {}", verifier.service).into());
        }
    }
    let verifiers = claim.verifiers.iter().map(|v| Verifier { service: v.service.to_string(), code_hash: v.codeHash }).collect();
    Ok((Held { consensus: claim.consensus, changes: claim.changes, crash_tolerant: claim.anyOneProducer }, verifiers))
}

fn held_after(held: &Held, claim: &relay_core::CheckpointClaim) -> Result<Held, Refused> {
    if claim.fromConsensus != held.consensus {
        return Err("the proof does not start from the producers this program has followed the network to".into());
    }
    Ok(Held { consensus: claim.toConsensus, changes: held.changes.checked_add(claim.changes).ok_or("too many changes of producers")?, crash_tolerant: false })
}

fn first_header(headers: &[Vec<u8>]) -> Result<relay_core::HeaderRead, Refused> {
    headers.first().and_then(|bytes| relay_core::read_header(bytes)).ok_or_else(|| "the proof has no header".into())
}

/// A BLOCK IS FINAL, AND ITS EVENT ROOT: from the consensus held, by the
/// changes of producers the proof carries, more than two thirds of the
/// producers committed the block or one that descends from it
/// (`relay_core::check_block`), with every signature verified. Gives the
/// block and the consensus the proof leads to.
pub fn final_block(chain: &[u8; 32], held: &Held, claim: &[u8], proof: &[u8]) -> Result<(Final, Held), Refused> {
    let (RelayClaim::Block(claim), RelayProof::Block(proof)) = (claim_of(claim)?, proof_of(proof)?) else {
        return Err("the provider did not answer with the proof that a block is final".into());
    };
    if claim.chain != *chain {
        return Err("the proof is of another network".into());
    }
    let after = held_after(held, &claim)?;
    let checks = relay_core::check_block(&claim, &proof).map_err(|why| Refused(format!("the proof that block {} is final does not hold: {why}", claim.checkpoint)))?;
    sig::verify_all(&checks)?;
    let header = first_header(&proof.headers)?;
    Ok((Final { number: claim.checkpoint, id: header.id, event_root: claim.rangeRoot }, after))
}

/// A CHECKPOINT BLOCK IS FINAL (`relay_core::check_checkpoint`): what the
/// follower proves the head by, since every checkpoint block has an event
/// and most blocks have none.
pub fn checkpoint(chain: &[u8; 32], held: &Held, claim: &[u8], proof: &[u8]) -> Result<(Final, Held), Refused> {
    let (RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)) = (claim_of(claim)?, proof_of(proof)?) else {
        return Err("the provider did not answer with the proof of a checkpoint".into());
    };
    if claim.chain != *chain {
        return Err("the proof is of another network".into());
    }
    let after = held_after(held, &claim)?;
    let checks = relay_core::check_checkpoint(&claim, &proof).map_err(|why| Refused(format!("the proof of checkpoint {} does not hold: {why}", claim.checkpoint)))?;
    sig::verify_all(&checks)?;
    let header = first_header(&proof.headers)?;
    Ok((Final { number: claim.checkpoint, id: header.id, event_root: header.eventMerkleRoot }, after))
}

/// AN EVENT IS IN A FINAL BLOCK: the leaf (emitter, key, value) is one of
/// the claim's leaves, and they are under `block`'s event root by their
/// paths (`relay_core::check_block_events`). Hashes only.
pub fn event(chain: &[u8; 32], block: &Final, claim: &[u8], proof: &[u8], emitter: &str, key: &[u8], value: &[u8]) -> Result<(), Refused> {
    let (RelayClaim::BlockEvents(claim), RelayProof::Events(proof)) = (claim_of(claim)?, proof_of(proof)?) else {
        return Err("the provider did not answer with the proof of a block's events".into());
    };
    if claim.chain != *chain {
        return Err("the proof is of another network".into());
    }
    if claim.checkpoint != block.number || claim.rangeRoot != block.event_root {
        return Err("the events proven are not under the event root of the block proven final".into());
    }
    relay_core::check_block_events(&claim, &proof).map_err(|why| Refused(format!("the proof of the event does not hold: {why}")))?;
    let emitter: AccountNumber = emitter.parse().map_err(|_| "not an account name")?;
    let leaf = merkle_core::leaf_hash(&merkle_core::Leaf { emitter, key: key.to_vec(), value: value.to_vec() });
    if !claim.leaves.contains(&leaf) {
        return Err("the event the provider named is not among the events it proved".into());
    }
    Ok(())
}

/// The key of an account's site event and of its code event: the account,
/// 8 bytes, least significant first (`packages/user/Ipfs/APP.md`).
pub fn account_key(account: &str) -> Result<Vec<u8>, Refused> {
    let account: AccountNumber = account.parse().map_err(|_| Refused(format!("{account} is not an account name")))?;
    if account.to_string() != account.to_string().to_ascii_lowercase() || account.value == 0 {
        return Err("not an account name".into());
    }
    Ok(account.value.to_le_bytes().to_vec())
}

/// The folder a `SiteSet` event says is the account's site
/// (`packages/user/Ipfs/service/src/lib.rs`, `SiteSet::packed`: the
/// account, then the folder's hash). All zeros: the account has no site.
pub fn site_set(value: &[u8], account: &str) -> Result<[u8; 32], Refused> {
    let key = account_key(account)?;
    if value.len() != 40 || value[..8] != key[..] {
        return Err("the event proven is not the site of this account".into());
    }
    Ok(value[8..].try_into().expect("32 bytes"))
}
