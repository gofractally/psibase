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

/// ONE CHANGE OF PRODUCERS on the way to a leader proof: from the set
/// `current` to the set its announcing header names. The one place such
/// a change is taken, so that the rule can move in one place.
///
/// TODAY'S RULE is `relay_core::check_change`'s: out of a crash-tolerant
/// set, the block E that ends the change is signed by a producer OF THE
/// SET BEFORE IT, and the announcing header S is under E's id by the
/// hash links. So a change whose E was made by a producer of the new set
/// only is refused: not because that is wanted, but because nothing else
/// here says S is the old set's. A legitimate chain can make such a
/// change (a leader elected from the pending set), and the node then has
/// no record of it (gofractally/psibase#2516).
///
/// THE RULE THE NODE'S OWNERS LEAN TO (awaiting the owner): the proof
/// also carries S's OWN block signature. S is always made under the old
/// set alone, so it is checked here against `current`; E may then be
/// signed by a producer of either set. That is one more check at the
/// place marked below, and one more field in `relay_core::ProducerChange`
/// (the signature of `started`, a trailing optional after `finality`;
/// `LeaderProof.changes` carries that type, so its layout does not move).
/// Not added yet.
fn leader_change(current: &psibase::Consensus, change: &relay_core::ProducerChange, checks: &mut Vec<relay_core::SignatureCheck>) -> Result<psibase::Consensus, &'static str> {
    // (#2516, option 1: here, before the rest, verify the signature of
    // `change.started` by its producer's key in `current`, and let the
    // signer of `change.ended` be of `current` or of the announced set.)
    relay_core::check_change(current, change, checks)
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

pub use relay_core::LeaderProof;

/// The most headers one leader proof may carry (as a block proof).
pub const MAX_LEADER_HEADERS: usize = 255;

/// A BLOCK IS FINAL ON A CRASH-TOLERANT CHAIN, BY ITS LEADER'S WORD.
///
/// What holds when this returns `Ok`: from the consensus held, by the
/// changes of producers the proof carries (each proven as on any chain,
/// `relay_core::check_change`), the chain reached a CRASH-TOLERANT
/// consensus; a producer of that consensus signed, with the key the
/// consensus gives it, a block that descends from block
/// `claim.checkpoint` through the headers given and whose `commitNum` is
/// at or past it; and that block's header carries the event root
/// `claim.rangeRoot`.
///
/// It is the rule a node that follows such a chain makes a block
/// irreversible by (`rust/node/psinode/src/cft.rs:372`, and the light
/// check of a snapshot's headers, `snapshot.rs:333`). It is ONE
/// producer's word that a majority acknowledged the block: false if any
/// one producer signs falsely, which is what a crash-tolerant chain
/// itself assumes none does. Whether the chain is crash-tolerant is read
/// from the consensus bytes that hash to what the signed header names,
/// never from what a provider says.
///
/// THE TERM. A crash-tolerant chain's terms never go down along the
/// chain (a leader is elected in a term above every term it has seen,
/// and `term` is in the signed id). `seen` is the highest block this
/// client took a leader's word at, with that block's term: a proof whose
/// signed header is above that block in a LOWER term, or below it in a
/// higher one, is of a chain that is not the one already followed (a
/// deposed leader's late block), and is refused. Gives the block and
/// term of the signed header, for the caller to hold. (Awaiting the node
/// owners' word that this reading of `term` is right.)
pub fn leader_final_block(chain: &[u8; 32], held: &Held, seen: Option<(u32, u32)>, claim: &[u8], proof: &[u8]) -> Result<(Final, Held, (u32, u32)), Refused> {
    let RelayClaim::Block(claim) = claim_of(claim)? else {
        return Err("the provider did not answer with the claim that a block is final".into());
    };
    let proof: LeaderProof = psio::from_pssz(proof).map_err(|_| "the provider's proof does not unpack")?;
    if claim.chain != *chain {
        return Err("the proof is of another network".into());
    }
    if claim.fromConsensus != held.consensus {
        return Err("the proof does not start from the producers this program has followed the network to".into());
    }
    let hold = |why: &'static str| Refused(format!("the proof that block {} is final does not hold: {why}", claim.checkpoint));

    // The changes of producers, in order, from the consensus held (as
    // `relay_core`'s `check_final`).
    let mut checks = Vec::new();
    if proof.changes.len() != claim.changes as usize {
        return Err(hold("the proof has not the number of producer changes the claim names"));
    }
    if proof.changes.is_empty() != proof.from.is_none() {
        return Err(hold("the proof carries the consensus it starts from when it follows a change, and only then"));
    }
    let mut reached = claim.fromConsensus;
    if let Some(from) = &proof.from {
        let (state, from) = relay_core::read_consensus(from).map_err(hold)?;
        if state != claim.fromConsensus || from.next.is_some() {
            return Err(hold("the consensus the proof starts from is not the one the claim names"));
        }
        let mut current = from.current;
        for change in &proof.changes {
            current = leader_change(&current, change, &mut checks).map_err(hold)?;
        }
        reached = relay_core::settled(&current);
    }
    if reached != claim.toConsensus {
        return Err(hold("the producer changes do not lead to the consensus the claim names"));
    }
    let (state, consensus) = relay_core::read_consensus(&proof.consensus).map_err(hold)?;
    if relay_core::settled(&consensus.current) != claim.toConsensus {
        return Err(hold("the consensus given is not the one the claim names"));
    }
    let psibase::ConsensusData::CftConsensus(set) = &consensus.current.data else {
        return Err(hold("the chain is not crash-tolerant there: its blocks are proven final by its producers' commits, and by nothing else"));
    };

    // The headers: each names the one before; the first is the block.
    if proof.headers.is_empty() || proof.headers.len() > MAX_LEADER_HEADERS {
        return Err(hold("the proof has no header, or more than one proof may"));
    }
    let mut headers = Vec::with_capacity(proof.headers.len());
    for bytes in &proof.headers {
        headers.push(relay_core::read_header(bytes).ok_or_else(|| hold("a header of the proof is not a block header"))?);
    }
    let (first, last) = (&headers[0], headers.last().expect("not empty"));
    if first.blockNum != claim.checkpoint {
        return Err(hold("the proof's first header is not the block"));
    }
    for pair in headers.windows(2) {
        if pair[1].previous != pair[0].id || pair[1].blockNum != pair[0].blockNum.wrapping_add(1) {
            return Err(hold("the proof's headers are not a chain: one does not name the one before"));
        }
    }
    if last.consensusState != state {
        return Err(hold("the last header names another consensus than the one given"));
    }
    if last.commitNum < first.blockNum {
        return Err(hold("the last header does not say the block is committed"));
    }
    // (The term is read from the header unpacked: `relay_core` does not
    // read it.)
    let term = psio::from_pssz::<psibase::BlockHeader>(proof.headers.last().expect("not empty")).map_err(|_| hold("the last header does not unpack"))?.term;
    if let Some((block, seen_term)) = seen {
        if (last.blockNum > block && term < seen_term) || (last.blockNum < block && term > seen_term) || (last.blockNum == block && term != seen_term) {
            return Err(hold("its signed header is of a term that cannot be on the chain this program has followed"));
        }
    }
    // Its producer's signature, with the key the consensus gives that
    // producer.
    let signer = set.producers.iter().find(|producer| producer.name == last.producer).ok_or_else(|| hold("the producer of the last header is not a producer of the consensus"))?;
    if signer.auth.service == AccountNumber::default() {
        return Err(hold("a producer of the chain has no key: its blocks are not signed"));
    }
    if !consensus.current.services.iter().any(|code| code.codeNum == signer.auth.service) {
        return Err(hold("a producer's key names a verify service the consensus does not"));
    }
    checks.push(relay_core::SignatureCheck { hash: relay_core::block_signing_hash(&last.id), claim: signer.auth.clone(), signature: proof.signature.clone() });
    sig::verify_all(&checks)?;
    if first.eventMerkleRoot != claim.rangeRoot {
        return Err(hold("the block's header does not carry the event root the claim names"));
    }
    let changes = held.changes.checked_add(claim.changes).ok_or("too many changes of producers")?;
    Ok((Final { number: claim.checkpoint, id: first.id, event_root: first.eventMerkleRoot }, Held { consensus: claim.toConsensus, changes, crash_tolerant: true }, (last.blockNum, term)))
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
