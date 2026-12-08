//! Relay: the message, the claims, the claim proofs and their check
//! (gofractally/psibase#2448; the design book's `services/relay.md`).
//!
//! Nothing here reads a chain. `relay` forms a message and its leaf with
//! this crate; `verify-relay` checks a claim proof against its claim with
//! it; the carrier and the tests build claims and proofs with it.
//!
//! THE FIRST FORM OF THE PROOF (see `../INTERFACE.md`, "The first form").
//! The types are relay.md's. Where the node does not yet supply what the
//! page's proof needs, a member is carried with its degenerate value, and
//! every such place is marked FIRST FORM below.
#![allow(non_snake_case)]

use merkle_core::{leaf_hash, root_from_path, Leaf};
use psibase::{AccountNumber, BlockNum, Checksum256};

/// A chain's identity: the id of its first block (relay.md `ChainId`,
/// transparent: 32 bytes on the wire).
pub type ChainId = Checksum256;

/// A channel: one registration of a sending chain on a receiving chain,
/// named by the chain id and the consensus it was registered with:
/// `sha256(pssz((chain, consensusState)))`.
pub type ChannelId = Checksum256;

/// The account `relay` has on every chain (RL-R15). The emitter a
/// message's leaf must have.
pub const RELAY: AccountNumber = AccountNumber::new(psibase::account_raw!("relay"));

/// The verify service that checks a relay claim proof.
pub const VERIFY_RELAY: AccountNumber = AccountNumber::new(psibase::account_raw!("verify-rly"));

/// The longest payload (relay.md RL-O7).
pub const MAX_PAYLOAD: usize = 1024;

/// ONE MESSAGE (relay.md "A message"). Its pssz bytes are the value of
/// one merkle event emitted by `relay`.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[pssz(max_dynamic_data = 65535)]
pub struct Message {
    /// The sending chain.
    pub fromChain: ChainId,
    /// The chain the message is for. It is refused on any other.
    pub toChain: ChainId,
    /// Count of messages from `fromChain` to `toChain`, from 0.
    pub seq: u64,
    /// The service that asked `relay` to send: set by `relay` from its
    /// caller, never by the caller.
    pub fromService: AccountNumber,
    /// The service that is to receive.
    pub toService: AccountNumber,
    /// Bytes the two services agree on. `relay` does not read them.
    #[psio(max = 1024)]
    pub payload: Vec<u8>,
}

/// THE KEY OF A MESSAGE'S MERKLE EVENT on the sending chain: the pssz
/// bytes of (`toChain`, `seq`), 40 bytes. A carrier computes it from what
/// the receiving chain says (RL-R20).
pub fn message_key(toChain: &ChainId, seq: u64) -> Vec<u8> {
    psio::to_pssz(&(*toChain, seq))
}

/// The leaf hash a message has under its block's event root: emitter
/// `relay`, the key above, the message's bytes as emitted.
pub fn message_leaf(toChain: &ChainId, seq: u64, message: &[u8]) -> Checksum256 {
    leaf_hash(&Leaf { emitter: RELAY, key: message_key(toChain, seq), value: message.to_vec() })
}

/// The channel a registration makes.
pub fn channel_id(chain: &ChainId, consensusState: &Checksum256) -> ChannelId {
    psibase::sha256(&psio::to_pssz(&(*chain, *consensusState)))
}

/// CLAIM: the range root of one checkpoint of a chain, reached from a
/// known consensus (relay.md `CheckpointClaim`).
///
/// FIRST FORM: a range is ONE block. `checkpoint` is that block's number,
/// `rangeRoot` is that block's event root (a range tree of one leaf is the
/// leaf), `changes` is 0 and `toConsensus` equals `fromConsensus`.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct CheckpointClaim {
    pub chain: ChainId,
    /// The consensusState the proof starts from.
    pub fromConsensus: Checksum256,
    /// The consensusState at the checkpoint.
    pub toConsensus: Checksum256,
    /// Producer changes the proof followed.
    pub changes: u32,
    pub checkpoint: BlockNum,
    pub rangeRoot: Checksum256,
}

/// CLAIM: these leaves lie under this range root, in one block (relay.md
/// `EventsClaim`).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct EventsClaim {
    pub chain: ChainId,
    pub checkpoint: BlockNum,
    pub rangeRoot: Checksum256,
    /// Leaf hashes, in the order of the proof's paths.
    #[psio(max = 255)]
    pub leaves: Vec<Checksum256>,
}

/// WHAT A TRANSACTION'S CLAIM HOLDS: `Claim { service: verify-relay,
/// rawData: pssz(RelayClaim) }`. relay.md has the two claim types and does
/// not say how a claim tells which it is; this variant does.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub enum RelayClaim {
    Checkpoint(CheckpointClaim),
    Events(EventsClaim),
}

impl RelayClaim {
    /// The claim as a transaction carries it.
    pub fn to_claim(&self) -> psibase::Claim {
        psibase::Claim { service: VERIFY_RELAY, rawData: psio::to_pssz(self).into() }
    }

    /// Reads a transaction's claim. `None` if it is not one of relay's.
    pub fn from_claim(claim: &psibase::Claim) -> Option<RelayClaim> {
        if claim.service != VERIFY_RELAY {
            return None;
        }
        psio::from_pssz::<RelayClaim>(&claim.rawData).ok()
    }
}

/// The place of one leaf (relay.md `EventPath`).
///
/// DIFFERS FROM relay.md by `count`: the tree a block's events form today
/// (RFC 6962's shape) cannot be folded from a place and its siblings
/// without the number of leaves, and the root does not commit to that
/// number (events.md PB-E-O30, not decided). The count is not trusted: a
/// wrong one makes the path fail. What a path shows is that the leaf is
/// under the root, not where.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[pssz(max_dynamic_data = 65535)]
pub struct EventPath {
    /// Number in the block's partition.
    pub event: u16,
    /// Index thread. There is one today: 0.
    pub partition: u8,
    /// Leaf to the partition's root.
    #[psio(max = 16)]
    pub siblings: Vec<Checksum256>,
    /// How many leaves the partition's tree has in this block.
    pub count: u32,
}

/// One change of producers (relay.md `ProducerChange`). FIRST FORM: none
/// is followed; a proof that carries one is refused. The headers are bytes
/// as carried.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct ProducerChange {
    pub started: Vec<u8>,
    pub committed: Vec<u8>,
    pub ended: Vec<u8>,
    pub confirm: Finality,
}

/// One producer's signature (the node's `ProducerConfirm`).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct ProducerSignature {
    pub producer: AccountNumber,
    pub signature: Vec<u8>,
}

/// WHAT MAKES THE LAST HEADER OF A CHECKPOINT PROOF FINAL under the
/// consensus the proof carries. It stands where relay.md has the node's
/// `BlockConfirm`.
///
/// FIRST FORM: `blockSignature`, for a chain whose consensus is CFT
/// (relay.md "Consensus of the sending chain", the CFT row): the signature
/// of the last header's producer over that block, on a header whose
/// `commitNum` is at or past the checkpoint. It shows that ONE producer of
/// the consensus held says the checkpoint block is irreversible. `commits`
/// is where a BFT quorum's commit signatures go; a proof for a BFT
/// consensus is refused until the node supplies them for these blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Finality {
    pub blockSignature: Vec<u8>,
    pub commits: Vec<ProducerSignature>,
}

/// CLAIM PROOF for a [`CheckpointClaim`] (relay.md `CheckpointProof`).
///
/// A header is its bytes exactly as the sending chain's node holds them,
/// packed without `authCode`: what the block id is the hash of. It is
/// hashed as carried and never encoded again (RL-R21).
///
/// FIRST FORM: `changes` is empty; `consensus` is the pssz bytes of the
/// sending chain's `JointConsensus`, with no change pending; `headers` run
/// from the checkpoint block to the signed header; `confirm` is that
/// header's producer's signature; `partitionRoots` and `path` (the place
/// of the range-root leaf) are empty, the range root being the checkpoint
/// block's event root itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct CheckpointProof {
    pub changes: Vec<ProducerChange>,
    /// Must hash to the claim's `toConsensus`.
    pub consensus: Vec<u8>,
    /// Checkpoint block to its finality point.
    #[psio(max = 255)]
    pub headers: Vec<Vec<u8>>,
    /// For the last header.
    pub confirm: Finality,
    #[psio(max = 255)]
    pub partitionRoots: Vec<Checksum256>,
    pub path: EventPath,
}

/// CLAIM PROOF for an [`EventsClaim`] (relay.md `EventsProof`).
///
/// FIRST FORM: `block` is the claim's `checkpoint`, `siblings` is empty
/// and there is one partition root, which is the range root.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct EventsProof {
    /// The events' block.
    pub block: BlockNum,
    /// Its event root to the range root.
    #[psio(max = 32)]
    pub siblings: Vec<Checksum256>,
    /// Of the events' block.
    #[psio(max = 255)]
    pub partitionRoots: Vec<Checksum256>,
    /// One a leaf.
    #[psio(max = 255)]
    pub paths: Vec<EventPath>,
}

/// THE MEMBERS OF ANOTHER CHAIN'S HEADER THAT ARE READ, from its bytes as
/// carried (relay.md: `previous`, the block number, `commitNum`,
/// `consensusState`, the event root; and here the producer, whose
/// signature is checked). Nothing else is read; whatever else the bytes
/// hold is hashed with the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderRead {
    pub previous: Checksum256,
    pub blockNum: BlockNum,
    pub producer: AccountNumber,
    pub commitNum: BlockNum,
    pub consensusState: Checksum256,
    pub eventMerkleRoot: Checksum256,
    /// sha256 of the bytes, with the block number over the first four.
    pub id: Checksum256,
}

// Where the members read lie in a packed header: a four-byte size of the
// fixed part, then the fixed-size members in order: previous 32, blockNum
// 4, time 8, producer 8, term 4, commitNum 4, consensusState 32,
// trxMerkleRoot 32, eventMerkleRoot 32. (`tests::the_header_is_read_where_the_node_puts_it`
// pins this against the node's own type.)
const HEADER_FIXED: usize = 156;

fn word32(bytes: &[u8], at: usize) -> Checksum256 {
    bytes[at..at + 32].try_into().unwrap()
}

/// Reads a header's bytes. `None` if they are too short to be one.
pub fn read_header(bytes: &[u8]) -> Option<HeaderRead> {
    if bytes.len() < 4 + HEADER_FIXED {
        return None;
    }
    let fixed = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    if fixed < HEADER_FIXED || 4 + fixed > bytes.len() {
        return None;
    }
    let blockNum = u32::from_le_bytes(bytes[36..40].try_into().unwrap());
    let mut id = psibase::sha256(bytes);
    id[..4].copy_from_slice(&blockNum.to_be_bytes());
    Some(HeaderRead {
        previous: word32(bytes, 4),
        blockNum,
        producer: AccountNumber::new(u64::from_le_bytes(bytes[48..56].try_into().unwrap())),
        commitNum: u32::from_le_bytes(bytes[60..64].try_into().unwrap()),
        consensusState: word32(bytes, 64),
        eventMerkleRoot: word32(bytes, 132),
        id,
    })
}

/// What a block's producer signs: `00 ce a8 'B'` and the block id; the
/// signature is over the SHA-256 of these 36 bytes.
pub fn block_signing_hash(id: &Checksum256) -> Checksum256 {
    psibase::sha256(psibase::BlockSignatureInfo::new(id).as_ref())
}

/// ONE SIGNATURE TO CHECK: by the local verify service `claim.service`,
/// `verifySys(hash, claim, signature)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureCheck {
    pub hash: Checksum256,
    pub claim: psibase::Claim,
    pub signature: Vec<u8>,
}

/// CHECKS A CHECKPOINT PROOF AGAINST ITS CLAIM, all but the signature,
/// which it returns for the caller to check with the verify service the
/// key names. `Err` says why not, in words for a person.
///
/// What holds when this returns `Ok` and the signature verifies: a
/// producer of the consensus that hashes to `claim.toConsensus` signed a
/// block that descends from block `claim.checkpoint` through the headers
/// given and whose `commitNum` is at or past it, every one of those
/// headers names that consensus, and `claim.rangeRoot` is the event root
/// of block `claim.checkpoint`.
pub fn check_checkpoint(claim: &CheckpointClaim, proof: &CheckpointProof) -> Result<SignatureCheck, &'static str> {
    // FIRST FORM: no change of producers is followed.
    if claim.changes != 0 || !proof.changes.is_empty() {
        return Err("a proof that follows a change of producers is not accepted yet");
    }
    if claim.fromConsensus != claim.toConsensus {
        return Err("a proof that follows no change of producers must end at the consensus it starts from");
    }
    if psibase::sha256(&proof.consensus) != claim.toConsensus {
        return Err("the consensus given is not the one the claim names");
    }
    let consensus: psibase::JointConsensus = psio::from_pssz(&proof.consensus).map_err(|_| "the consensus given does not unpack")?;
    if consensus.next.is_some() {
        return Err("a proof made during a change of producers is not accepted yet");
    }

    if proof.headers.is_empty() {
        return Err("the proof has no header");
    }
    let mut headers = Vec::with_capacity(proof.headers.len());
    for bytes in &proof.headers {
        headers.push(read_header(bytes).ok_or("a header of the proof is not a block header")?);
    }
    let first = &headers[0];
    if first.blockNum != claim.checkpoint {
        return Err("the proof's first header is not the checkpoint block");
    }
    for pair in headers.windows(2) {
        if pair[1].previous != pair[0].id || pair[1].blockNum != pair[0].blockNum.wrapping_add(1) {
            return Err("the proof's headers are not a chain: one does not name the one before");
        }
    }
    for header in &headers {
        if header.consensusState != claim.toConsensus {
            return Err("a header of the proof names another consensus than the one held: a change of producers is not followed yet");
        }
    }
    // FIRST FORM: the range is this one block, so its root is the block's
    // event root, and there is no range-root leaf to place.
    if !proof.partitionRoots.is_empty() || proof.path != EventPath::default() {
        return Err("the first form of the proof has no range-root leaf");
    }
    if first.eventMerkleRoot != claim.rangeRoot {
        return Err("the range root claimed is not the event root of the checkpoint block");
    }
    if claim.rangeRoot == [0u8; 32] {
        return Err("the checkpoint block has no merkle event");
    }

    let last = headers.last().unwrap();
    match &consensus.current.data {
        psibase::ConsensusData::CftConsensus(cft) => {
            // relay.md's CFT row: one producer's signature on a header
            // whose commitNum is at or past the block.
            if last.commitNum < claim.checkpoint {
                return Err("the signed header does not say the checkpoint block is irreversible");
            }
            if !proof.confirm.commits.is_empty() {
                return Err("a crash-tolerant chain's proof is one block signature");
            }
            let producer = cft.producers.iter().find(|producer| producer.name == last.producer).ok_or("the signed header's producer is not a producer of the consensus held")?;
            if !consensus.current.services.iter().any(|service| service.codeNum == producer.auth.service) {
                return Err("the producer's key names a verify service the consensus does not");
            }
            Ok(SignatureCheck { hash: block_signing_hash(&last.id), claim: producer.auth.clone(), signature: proof.confirm.blockSignature.clone() })
        }
        psibase::ConsensusData::BftConsensus(_) => Err("a proof for a BFT chain is not accepted yet: the node does not supply the commit signatures for these blocks"),
    }
}

/// CHECKS AN EVENTS PROOF AGAINST ITS CLAIM. Hashes only.
///
/// What holds when this returns `Ok`: every hash of `claim.leaves` is a
/// leaf under `claim.rangeRoot`.
pub fn check_events(claim: &EventsClaim, proof: &EventsProof) -> Result<(), &'static str> {
    // FIRST FORM: the events' block is the checkpoint block, and its one
    // partition's root is the range root.
    if proof.block != claim.checkpoint || !proof.siblings.is_empty() {
        return Err("the first form of the proof has the events in the checkpoint block");
    }
    if proof.partitionRoots.len() != 1 || proof.partitionRoots[0] != claim.rangeRoot {
        return Err("the block's one partition root is not the range root claimed");
    }
    if claim.leaves.is_empty() {
        return Err("the claim names no leaf");
    }
    if claim.leaves.len() != proof.paths.len() {
        return Err("the proof has not one path for each leaf claimed");
    }
    for (leaf, path) in claim.leaves.iter().zip(&proof.paths) {
        if path.partition != 0 {
            return Err("there is one partition: 0");
        }
        if root_from_path(*leaf, path.event as u64, path.count as u64, &path.siblings) != Some(claim.rangeRoot) {
            return Err("a leaf claimed is not under the range root by its path");
        }
    }
    Ok(())
}

/// WHAT `relay` MUST BE GIVEN TO REGISTER A CHAIN in the first form: the
/// pssz bytes of its `JointConsensus`. What it stores is their hash.
/// Returns the consensusState and whether the chain is one that trusts
/// any one producer (CFT).
pub fn read_consensus(bytes: &[u8]) -> Result<(Checksum256, psibase::JointConsensus), &'static str> {
    let consensus: psibase::JointConsensus = psio::from_pssz(bytes).map_err(|_| "the consensus given does not unpack")?;
    if consensus.current.data.producers().is_empty() {
        return Err("the consensus given names no producer");
    }
    Ok((psibase::sha256(bytes), consensus))
}

pub fn hex(bytes: &[u8]) -> String {
    merkle_core::hex(bytes)
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    merkle_core::unhex(text)
}

pub fn unhex32(text: &str) -> Option<Checksum256> {
    unhex(text)?.try_into().ok()
}

#[cfg(test)]
mod tests;
