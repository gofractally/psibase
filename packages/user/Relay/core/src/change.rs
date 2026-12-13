//! A chain's line of producers, checked from headers alone: its first
//! block, and each change of producers since.
//!
//! WHAT THE NODE DOES (rust/node/psinode-native `block_context.rs`,
//! `fork_db.rs`, `fork_db_snapshot.rs`; psinode `snapshot.rs`):
//!
//! - A chain's first block is block 2. Its id is the chain id. Its header
//!   carries `newConsensus`: the first producers. Its `consensusState` is
//!   the hash of {current: the empty consensus, next: {those producers,
//!   block 2}}. From block 3 the hash is of {current: those producers}.
//! - A change starts at a block S whose header carries `newConsensus` =
//!   C1. From S the `consensusState` is the hash of J1 = {current: C0,
//!   next: {C1, S}}. The change ends at the first block E whose
//!   `commitNum` is at or past S. From E + 1 it is the hash of
//!   {current: C1}.
//! - While C0 is BFT, the change is proven by the `BlockConfirm` that E
//!   carries: of a block C of the change, from E's `commitNum` to E, with
//!   the commits of a deciding share of C0, and of C1 (`nextCommits`). A
//!   node refuses E without it, so every node holds it.
//! - While C0 is crash-tolerant there is no confirm: the proof is the
//!   block signature of E by a producer of C0. It is the word of that one
//!   producer. Every chain begins crash-tolerant, so every chain's first
//!   change rests on one signature of a producer of its first set.

use crate::{check_confirm, read_header, BlockConfirm, HeaderRead, SignatureCheck};
use psibase::{Checksum256, Consensus, ConsensusData, JointConsensus, PendingConsensus};

/// One change of producers (relay.md `ProducerChange`): the headers at
/// which it started, was committed and ended, as bytes, and the proof:
/// `confirm` out of a BFT set, `signature` out of a crash-tolerant one.
/// Exactly one of the two.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ProducerChange {
    /// The header that carries `newConsensus`.
    pub started: Vec<u8>,
    /// The header the confirm is for: a block of the change, from
    /// `ended`'s `commitNum` to `ended`. Empty when the outgoing set is
    /// crash-tolerant.
    pub committed: Vec<u8>,
    /// The last header of the change: the first whose `commitNum` is at
    /// or past `started`.
    pub ended: Vec<u8>,
    /// The commits of both sets for `committed`.
    pub confirm: Option<BlockConfirm>,
    /// The block signature of `ended` by its producer.
    pub signature: Option<Vec<u8>>,
    /// That `ended` itself became final, where the node holds it. Not
    /// required: not every node holds it. Checked when present.
    pub finality: Option<ChangeFinality>,
}

/// THAT A CHANGE'S LAST BLOCK E BECAME FINAL (the node's record:
/// `rust/node/psinode-native/LIGHT-RECORDS.md`): a confirm of a block D at
/// or after E. D = E: by both sets, no headers. D after E: by the new set
/// alone, with the headers from E + 1 to D, each naming the one before
/// from E.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ChangeFinality {
    pub blockNum: u32,
    #[psio(max = 256)]
    pub headers: Vec<Vec<u8>>,
    pub confirm: BlockConfirm,
}

/// The hash a header names once a consensus is in force with no change
/// pending.
pub fn settled(consensus: &Consensus) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(&JointConsensus {
        current: consensus.clone(),
        next: None,
    }))
}

/// What a block's producer signs: `00 ce a8 'B'` and the block id; the
/// signature is over the SHA-256 of these 36 bytes.
pub fn block_signing_hash(id: &Checksum256) -> Checksum256 {
    psibase::sha256(psibase::BlockSignatureInfo::new(id).as_ref())
}

/// The verify services the keys of a consensus's producers name, with
/// the code hash the consensus names for each: in order of account, each
/// once. `Err` if a key names a service the consensus does not, or none.
pub fn key_services(
    consensus: &Consensus,
) -> Result<Vec<(psibase::AccountNumber, Checksum256)>, &'static str> {
    let mut out: Vec<(psibase::AccountNumber, Checksum256)> = Vec::new();
    for producer in consensus.data.producers() {
        let service = producer.auth.service;
        if service == psibase::AccountNumber::default() {
            return Err("a producer of the chain has no key: its blocks are not signed");
        }
        let code = consensus
            .services
            .iter()
            .find(|code| code.codeNum == service)
            .ok_or("a producer's key names a verify service the consensus does not")?;
        if !out.iter().any(|(name, _)| *name == service) {
            out.push((service, code.codeHash));
        }
    }
    out.sort_by_key(|(name, _)| name.value);
    Ok(out)
}

/// THE FIRST BLOCK OF A CHAIN: its header's bytes hash to the chain id,
/// and it names the first producers. Gives that first consensus. Nothing
/// is signed: the chain id commits to the header.
pub fn check_first_block(chain: &Checksum256, header: &[u8]) -> Result<Consensus, &'static str> {
    let read = read_header(header).ok_or("the first block's header is not a block header")?;
    if read.id != *chain {
        return Err("the header given is not the chain's first block: its id is not the chain id");
    }
    if read.blockNum != 2 || read.previous != [0u8; 32] {
        return Err("the header given is not a chain's first block");
    }
    let full: psibase::BlockHeader =
        psio::from_pssz(header).map_err(|_| "the first block's header does not unpack")?;
    let first = full
        .newConsensus
        .ok_or("the first block names no producers")?;
    let joint = JointConsensus {
        current: Consensus::default(),
        next: Some(PendingConsensus {
            consensus: first.clone(),
            blockNum: 2,
        }),
    };
    if read.consensusState != psibase::sha256(&psio::to_pssz(&joint)) || read.commitNum != 2 {
        return Err("the first block does not put its producers in force");
    }
    if first.data.producers().is_empty() {
        return Err("the first block names no producers");
    }
    Ok(first)
}

/// CHECKS ONE CHANGE OF PRODUCERS out of the consensus `from`, and gives
/// the consensus it leaves in force. The signatures to check are added to
/// `checks`.
///
/// The verify services the new producers' keys name must be ones the old
/// producers' keys named, with the same code: `relay` checked those
/// against this chain's own when the channel was registered, and a claim
/// does not carry them again.
pub fn check_change(
    from: &Consensus,
    change: &ProducerChange,
    checks: &mut Vec<SignatureCheck>,
) -> Result<Consensus, &'static str> {
    let started = read_header(&change.started)
        .ok_or("a producer change's first header is not a block header")?;
    let full: psibase::BlockHeader = psio::from_pssz(&change.started)
        .map_err(|_| "a producer change's first header does not unpack")?;
    let to = full
        .newConsensus
        .ok_or("a producer change's first header names no new producers")?;
    if to.data.producers().is_empty() {
        return Err("a producer change names no producers");
    }
    let joint = JointConsensus {
        current: from.clone(),
        next: Some(PendingConsensus {
            consensus: to.clone(),
            blockNum: started.blockNum,
        }),
    };
    let state = psibase::sha256(&psio::to_pssz(&joint));
    if started.consensusState != state {
        return Err("a producer change does not start from the consensus held");
    }
    let ended = read_header(&change.ended)
        .ok_or("a producer change's last header is not a block header")?;
    if ended.consensusState != state
        || ended.commitNum < started.blockNum
        || ended.blockNum < started.blockNum
    {
        return Err("a producer change's last header does not end the change");
    }
    match (&from.data, &change.confirm, &change.signature) {
        (ConsensusData::BftConsensus(_), Some(confirm), None) => {
            // WHAT EVERY NODE HOLDS, and the rule the sending chain's own
            // nodes accept the change on: the confirm the change's last
            // block carried, of a block C of the change, from the last
            // block's commitNum to the last block, by a deciding share of
            // both sets. C names the change as pending: a deciding share
            // of the outgoing set vouches, in C's id, for exactly these
            // new producers taking office from the block numbered
            // `started`.
            //
            // WHAT THIS DOES NOT SHOW: that the last header itself became
            // final, or that the change ended as C names it. Nothing
            // signed covers `ended` when C is below it. If the sending
            // chain can replace a pending change (it can today, when a
            // verify service's code changes during one), a confirm of a
            // block before the replacement proves a change that did not
            // end that way, and a channel that took it can follow the
            // chain no further. The decision is open on relay.md.
            let committed: HeaderRead = read_header(&change.committed).ok_or("a producer change's committed header is not a block header")?;
            if committed.consensusState != state || committed.blockNum < started.blockNum || committed.blockNum > ended.blockNum || committed.blockNum < ended.commitNum {
                return Err("a producer change's committed header is not a block of the change that its last block could have confirmed");
            }
            checks.extend(check_confirm(&joint, &committed, confirm)?);
        }
        (ConsensusData::CftConsensus(cft), None, Some(signature)) => {
            if !change.committed.is_empty() {
                return Err("a change out of a crash-tolerant set has no committed header: it is proven by a block signature");
            }
            let signer = cft.producers.iter().find(|producer| producer.name == ended.producer).ok_or("the producer of a producer change's last header is not a producer of the consensus held")?;
            if signer.auth.service == psibase::AccountNumber::default() {
                return Err("a producer of the chain has no key: its blocks are not signed");
            }
            if !from.services.iter().any(|code| code.codeNum == signer.auth.service) {
                return Err("a producer's key names a verify service the consensus does not");
            }
            checks.push(SignatureCheck { hash: block_signing_hash(&ended.id), claim: signer.auth.clone(), signature: signature.clone() });
        }
        (ConsensusData::BftConsensus(_), _, _) => return Err("a change out of a BFT set is proven by a confirm, and by nothing else"),
        (ConsensusData::CftConsensus(_), _, _) => return Err("a change out of a crash-tolerant set is proven by a block signature, and by nothing else"),
    }
    // THAT THE LAST BLOCK ITSELF BECAME FINAL, when the proof carries it:
    // present and wrong refuses the proof.
    if let Some(finality) = &change.finality {
        if finality.blockNum == ended.blockNum {
            if !finality.headers.is_empty() {
                return Err("a confirm of a producer change's last block needs no further header");
            }
            checks.extend(check_confirm(&joint, &ended, &finality.confirm)?);
        } else {
            if finality.blockNum < ended.blockNum
                || finality.headers.len() > 256
                || finality.headers.len() as u64 != finality.blockNum as u64 - ended.blockNum as u64
            {
                return Err("the headers after a producer change's last block do not run to the block confirmed");
            }
            let mut last = ended.clone();
            for bytes in &finality.headers {
                let header = read_header(bytes)
                    .ok_or("a header after a producer change's last block is not a block header")?;
                if header.previous != last.id || header.blockNum != last.blockNum.wrapping_add(1) {
                    return Err(
                        "the headers after a producer change's last block are not a chain from it",
                    );
                }
                last = header;
            }
            // From the block after the last one the new set is in office
            // alone.
            let after = JointConsensus {
                current: to.clone(),
                next: None,
            };
            if last.consensusState != psibase::sha256(&psio::to_pssz(&after)) {
                return Err("the block confirmed after a producer change does not name the new producers alone");
            }
            checks.extend(check_confirm(&after, &last, &finality.confirm)?);
        }
    }
    let before = key_services(from)?;
    for service in key_services(&to)? {
        if !before.contains(&service) {
            return Err("the chain's new producers use a verify service, or a version of one, its old producers did not: register the chain again");
        }
    }
    Ok(to)
}
