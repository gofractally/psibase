//! Relay: the message, the claims, the claim proofs and their check
//! (gofractally/psibase#2448; the design book's `services/relay.md`).
//!
//! Nothing here reads a chain. `relay` forms a message and its leaf with
//! this crate; `verify-relay` checks a claim proof against its claim with
//! it; the carrier and the tests build claims and proofs with it.
//!
//! The types are relay.md's ("A proof"). Where a member is another
//! chain's header or consensus, it is declared here as bytes: the same
//! bytes on the wire as the node's type in that place, read as carried and
//! never encoded again (RL-R21).
#![allow(non_snake_case)]

use merkle_core::range::{range_fold, range_root_leaf_hash};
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

/// The account of the verify service that checks a relay claim proof. A
/// relay claim names the CODE this account holds on the receiving chain,
/// by its hash ([`RelayClaim::to_claim`]); the account itself is in no
/// claim.
pub const VERIFY_RELAY: AccountNumber = AccountNumber::new(psibase::account_raw!("verify-rly"));

/// HOW LONG AFTER ITS EXPIRY A MESSAGE CAN BE VOIDED, in seconds: seven
/// days. Both chains use it: the receiving chain opens the void window
/// for this long, and the sending chain keeps the message's proof this
/// much longer than the message lives. A constant of `relay`, the same
/// on every chain, so that the two agree with no member in a message.
pub const VOID_WINDOW: i64 = 7 * 86_400;

/// HOW FAR THE TWO CHAINS' CLOCKS MAY DIFFER, as far as keeping a proof
/// goes, in seconds: one day. The sending chain keeps a proof this much
/// longer again than `expires + VOID_WINDOW`, which are judged on the
/// receiving chain's clock. Nothing about what is accepted depends on it.
pub const CLOCK_MARGIN: i64 = 86_400;

/// The longest a proof is kept on a sending chain, in days (the merkle
/// service's).
pub const PROOF_DAYS: u16 = 30;

/// THE LONGEST A MESSAGE LIVES, in days: what is left of the proof's 30
/// days after the void window and the clock margin: 22.
pub const MAX_DAYS: u16 = PROOF_DAYS - ((VOID_WINDOW + CLOCK_MARGIN) / 86_400) as u16;

/// THE BODY OF A VOID NOTICE: the message `relay` on a chain sends back
/// when a message that chain was to receive expired there and was
/// voided. The notice is a [`Record`] like any other, sent by `relay` in
/// its own name (`fromService` is `relay`, which no other service can
/// make it) to the service that sent the voided message; its `bodyHash`
/// is the SHA-256 of the pssz of this. `relay` holds no body, and this
/// one needs no keeping: ANYONE REBUILDS IT from the voided message's
/// number and its body hash, and the service that is told is handed it
/// like any body. The chain that voided is the notice's `fromChain`.
///
/// A CLOSED TYPE: these two members and no more, so its pssz is exactly
/// their 40 bytes, the number least significant byte first and then the
/// hash, with no size before them.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct Voided {
    /// The voided message's number among those from its chain to the
    /// chain that voided it.
    pub seq: u64,
    /// The voided message's `bodyHash`.
    pub bodyHash: Checksum256,
}

impl Voided {
    /// The notice's body: these bytes hash to the notice's `bodyHash`.
    pub fn body(&self) -> Vec<u8> {
        psio::to_pssz(self)
    }
}

/// THE RECORD OF ONE MESSAGE (relay.md): what the sending chain's
/// `relay` asserts of it, and all `relay` ever holds of it. Its pssz
/// bytes are the value of one merkle event emitted by `relay`. THE BODY
/// IS NOT HERE: `relay` is given the hash of a body, never the body. The
/// service that receives is handed the body by whoever calls it, and
/// checks it against `bodyHash` itself.
///
/// The same size for every message today: 129 bytes (a byte that says
/// how many bytes of members follow, 0x80, then the 128). THE LEAF AND
/// EVERY HASH OF A RECORD ARE OVER THOSE 129 BYTES, the first one
/// included. NOT A SETTLED TYPE: whether a record
/// also names the channels it counts on (two more members) is open, and
/// nothing may depend on these being all its members.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Record {
    /// The sending chain.
    pub fromChain: ChainId,
    /// The chain the message is for. It is refused on any other.
    pub toChain: ChainId,
    /// Count of messages from `fromChain` to `toChain`, from 0. It
    /// keeps two messages with the same body apart.
    pub seq: u64,
    /// The service that asked `relay` to send: set by `relay` from its
    /// caller, never by the caller. `relay` itself for a notice.
    pub fromService: AccountNumber,
    /// The service that is to receive: the only one that can accept it.
    pub toService: AccountNumber,
    /// WHEN THE MESSAGE EXPIRES: seconds since 1970, set by the sending
    /// chain's `relay` from its block time. The RECEIVING chain compares
    /// it with its own block time: before it the message can be
    /// accepted; from it, for [`VOID_WINDOW`] seconds, it can be voided.
    pub expires: i64,
    /// SHA-256 of the message's body, as the sending service gave it.
    pub bodyHash: Checksum256,
}

/// ONE MESSAGE (relay.md "A message"). Its pssz bytes are the value of
/// one merkle event emitted by `relay`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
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
    /// WHEN THE MESSAGE EXPIRES: seconds since 1970, set by the sending
    /// chain's `relay` from its block time. The RECEIVING chain compares
    /// it with its own block time: before it the message can be
    /// accepted; from it, for [`VOID_WINDOW`] seconds, it can be voided.
    pub expires: i64,
    /// Bytes the two services agree on. `relay` does not read them. At
    /// most 1024 from a service ([`MAX_PAYLOAD`]); a notice, which only
    /// `relay` makes, holds a voided message's payload and 16 bytes
    /// more ([`MAX_NOTICE`]).
    #[psio(max = 1040)]
    pub payload: Vec<u8>,
}

/// THE KEY OF A MESSAGE'S MERKLE EVENT on the sending chain: the pssz
/// bytes of (`toChain`, `seq`): 41 bytes, the byte 40 (the size of the
/// record's fixed part), the chain id, and the number little-endian. A carrier computes it from what
/// the receiving chain says (RL-R20).
pub fn message_key(toChain: &ChainId, seq: u64) -> Vec<u8> {
    psio::to_pssz(&(*toChain, seq))
}

/// The leaf hash a message has under its block's event root: emitter
/// `relay`, the key above, the message's bytes as emitted.
pub fn message_leaf(toChain: &ChainId, seq: u64, message: &[u8]) -> Checksum256 {
    leaf_hash(&Leaf {
        emitter: RELAY,
        key: message_key(toChain, seq),
        value: message.to_vec(),
    })
}

/// THE ACCOUNT THAT SAYS WHAT A CHAIN CALLS ITSELF: the Branding service,
/// a system service under this name on a chain that wants a name on
/// other chains (as `relay` is `relay`). A chain without it proves no
/// name.
pub const BRANDING: AccountNumber = AccountNumber::new(psibase::account_raw!("branding"));

/// The key of branding's name event: the four bytes `name`.
pub const NAME_KEY: &[u8] = b"name";

/// The most bytes a network's name has: it is an account name.
pub const MAX_NAME: usize = psibase::MAX_ACCOUNT_NAME_LENGTH as usize;

/// THE VALUE OF BRANDING'S NAME EVENT (the Branding service's
/// `NameEvent`, member for member): what a chain calls itself.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NameEvent {
    /// A count of these events on the emitting chain, from 1: a higher
    /// one is later. What orders two of them.
    pub serial: u32,
    /// The emitting block's time, seconds since 1970, by the emitting
    /// chain's own clock. SHOWN ("as of"), never used to decide anything.
    pub time: i64,
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes
    /// ([`is_content_id`]); empty: it has none. The document is pjson in
    /// that chain's content store (the Branding service's `PROFILE.md`);
    /// whoever fetches it checks it against this.
    pub profile: Vec<u8>,
}

/// The first four bytes of the content id of one raw chunk: CIDv1, codec
/// `raw`, sha2-256, 32 bytes of digest. The SHA-256 of the content follows.
pub const RAW_LEAF: [u8; 4] = [0x01, 0x55, 0x12, 0x20];

/// Whether `id` is the content id of one raw chunk: 36 bytes that begin
/// [`RAW_LEAF`]. The only form a profile or an icon is named by here, so
/// that content is checked against its id by ONE hash.
pub fn is_content_id(id: &[u8]) -> bool {
    id.len() == 36 && id[..4] == RAW_LEAF
}

/// The content id of these bytes as one raw chunk.
pub fn content_id(content: &[u8]) -> Vec<u8> {
    [&RAW_LEAF[..], &psibase::sha256(content)[..]].concat()
}

/// The most bytes a profile document has, and an icon it names.
pub const MAX_PROFILE: usize = 16 * 1024;
pub const MAX_ICON: usize = 32 * 1024;

/// The leaf hash a name event has under its block's event root: emitter
/// `branding`, the key `name`, the pssz of the event.
pub fn name_leaf(event: &NameEvent) -> Checksum256 {
    leaf_hash(&Leaf {
        emitter: BRANDING,
        key: NAME_KEY.to_vec(),
        value: psio::to_pssz(event),
    })
}

/// WHICH CHANNEL A PROOF IS MADE FOR, by whoever fetches one (a carrier,
/// the relay app's plugin): the one named; else the one the message's
/// service has declared (`relay.listen`); else the one this chain
/// endorsed for the sending chain. Nothing: none of the three. A PROOF
/// NEEDS NO DECLARATION: a service may declare its channel in the very
/// action that accepts, and the chain refuses an accept on any channel
/// but the declared one.
pub fn channel_to_prove_for(
    named: Option<ChannelId>,
    declared: Option<ChannelId>,
    endorsed: Option<ChannelId>,
) -> Option<ChannelId> {
    named.or(declared).or(endorsed)
}

/// The channel a registration makes.
pub fn channel_id(chain: &ChainId, consensusState: &Checksum256) -> ChannelId {
    psibase::sha256(&psio::to_pssz(&(*chain, *consensusState)))
}

/// CLAIM: the range root of one checkpoint of a chain, reached from a
/// known consensus (relay.md `CheckpointClaim`).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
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
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct EventsClaim {
    pub chain: ChainId,
    pub checkpoint: BlockNum,
    pub rangeRoot: Checksum256,
    /// Leaf hashes, in the order of the proof's paths.
    #[psio(max = 255)]
    pub leaves: Vec<Checksum256>,
}

/// A verify service a chain's producers' keys name, and its code hash in
/// that chain's consensus. A signature of that chain is checked by the
/// local service of the same name, which must have the same code.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Verifier {
    pub service: AccountNumber,
    pub codeHash: Checksum256,
}

/// CLAIM: these producers descend from this chain id: what a registration
/// stands on (relay.md "Registering a chain": the first block names the
/// first producers, and each change since is made final by the set before
/// it).
///
/// NOT IN relay.md, which has `register` check the chain of changes from
/// its arguments: `relay` reads claims only, so the chain of changes is a
/// claim proof like the others, and this is its claim.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DescentClaim {
    pub chain: ChainId,
    /// The consensusState in force after the changes, none pending.
    pub consensus: Checksum256,
    /// Producer changes since the first block.
    pub changes: u32,
    /// That consensus is crash-tolerant: a proof from it is the word of
    /// any one of its producers.
    pub anyOneProducer: bool,
    /// The verify services its producers' keys name.
    #[psio(max = 16)]
    pub verifiers: Vec<Verifier>,
}

/// CLAIM PROOF for a [`DescentClaim`]: the header of the chain's first
/// block, as bytes, and every change of producers since.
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
pub struct DescentProof {
    pub first: Vec<u8>,
    #[psio(max = 255)]
    pub changes: Vec<ProducerChange>,
}

/// WHAT RELAY CLAIMS, one of three kinds.
///
/// A TRANSACTION'S CLAIM IS ITS DIGEST: `Claim { verifier: the hash of
/// the code `verify-rly` holds, rawData: sha256(pssz(RelayClaim)) }`, 32
/// bytes of data. The claim itself travels twice beside it: as an argument of the relay action that
/// stands on it, which computes the digest and requires the transaction
/// to carry it; and inside the claim proof ([`ClaimProof`]), where
/// `verify-rly` computes the same digest before it checks the proof. So
/// everything a transaction asserts is in an action's arguments, and
/// stays there after the proof is pruned.
///
/// NO DOMAIN BYTE is put before the bytes hashed: the pssz of this
/// variant begins with the index of its kind, so a claim of one kind
/// never has the bytes of another; and the digest means something only
/// as a claim for `verify-rly`, which hashes nothing else.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum RelayClaim {
    Checkpoint(CheckpointClaim),
    Events(EventsClaim),
    Descent(DescentClaim),
    /// THE EVENT ROOT OF ONE FINAL BLOCK (`RECENT-PROOF.md`): the claim
    /// is a checkpoint's, with the block's number as `checkpoint` and the
    /// block's own event root as `rangeRoot`. Proven by a [`BlockProof`].
    Block(CheckpointClaim),
    /// THESE LEAVES LIE UNDER THE EVENT ROOT OF ONE BLOCK: the claim is
    /// an events claim, with the block's number as `checkpoint` and its
    /// event root as `rangeRoot`. Proven by an [`EventsProof`] with no
    /// path in a range.
    BlockEvents(EventsClaim),
}

impl RelayClaim {
    /// The 32 bytes a transaction's claim holds.
    pub fn digest(&self) -> Checksum256 {
        psibase::sha256(&psio::to_pssz(self))
    }

    /// The claim as a transaction carries it. `checker`: the hash of the
    /// code the account [`VERIFY_RELAY`] holds on the chain the
    /// transaction is for, read there by whoever forms the transaction
    /// (doc/consensus/claims-build.md, 5.6, place 1).
    pub fn to_claim(&self, checker: &Checksum256) -> psibase::Claim {
        psibase::Claim {
            verifier: *checker,
            rawData: self.digest().to_vec().into(),
        }
    }

    /// Whether a transaction's claims hold this one as a claim for the
    /// code `checker` names: all 32 bytes of the hash, and the digest.
    /// `checker`: the hash of the code the account [`VERIFY_RELAY`] holds
    /// when this is asked (place 2 of the same). The node ran the code a
    /// claim names, so a claim that names the code held now was checked
    /// by it; one formed before the account's code was replaced names
    /// other code and is not among.
    pub fn is_among(&self, claims: &[psibase::Claim], checker: &Checksum256) -> bool {
        let digest = self.digest();
        claims
            .iter()
            .any(|claim| claim.verifier == *checker && claim.rawData[..] == digest[..])
    }
}

/// WHAT A CLAIM PROOF HOLDS: the pssz bytes of this. The claim, whose
/// digest must be the transaction's claim, and the proof of it, whose
/// kind must be the claim's kind.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ClaimProof {
    pub claim: RelayClaim,
    pub proof: RelayProof,
}

impl ClaimProof {
    /// The bytes that go beside the transaction for `claim`.
    pub fn pack(claim: &RelayClaim, proof: &RelayProof) -> Vec<u8> {
        psio::to_pssz(&ClaimProof {
            claim: claim.clone(),
            proof: proof.clone(),
        })
    }
}

/// ONE MESSAGE WITH ITS WHOLE PROOF, as bytes that may be handed from the
/// sending chain's page to the receiving chain's (the pssz of this):
/// the record, the claim of its leaf with its proof, and the claim of the
/// root that leaf is under with its proof (a block's own event root while
/// the message is recent, its checkpoint's range root after). Nothing in
/// it is trusted by whoever takes it: the receiving chain's `verify-rly`
/// checks each claim against its proof, and `relay` the claims against
/// what it holds.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MessageProof {
    pub record: Record,
    /// `RelayClaim::Checkpoint` or `RelayClaim::Block`, with its proof.
    pub root: ClaimProof,
    /// `RelayClaim::Events` or `RelayClaim::BlockEvents`, with its proof.
    pub events: ClaimProof,
}

/// WHAT A CHAIN CALLS ITSELF WITH ITS WHOLE PROOF, as bytes that may be
/// handed from that chain's page to another chain's (the pssz of this):
/// the name event of its Branding service, the claim of its leaf with
/// its proof, and the claim of the root that leaf is under with its
/// proof. As a [`MessageProof`]: nothing in it is trusted by whoever
/// takes it, and it is at most [`MAX_MESSAGE_PROOF`] bytes.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NameProof {
    pub event: NameEvent,
    /// `RelayClaim::Checkpoint` or `RelayClaim::Block`, with its proof.
    pub root: ClaimProof,
    /// `RelayClaim::Events` or `RelayClaim::BlockEvents`, with its proof.
    pub events: ClaimProof,
}

/// The most bytes a [`MessageProof`] may be when it is handed over.
pub const MAX_MESSAGE_PROOF: usize = 32 * 1024;

/// THE PROOF OF A CLAIM, by kind: the second member of a [`ClaimProof`].
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum RelayProof {
    Checkpoint(CheckpointProof),
    Events(EventsProof),
    Descent(DescentProof),
    Block(BlockProof),
}

/// The place of one leaf in its block (relay.md `EventPath`). `count` is
/// the number of leaves in the partition's tree: with `event` it fixes
/// which levels have a sibling. It is not trusted: a wrong one makes the
/// path fail. What a path shows is that the leaf is under the root.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 65535)]
pub struct EventPath {
    /// Number in the block's partition.
    pub event: u16,
    /// Index thread. There is one today: 0.
    pub partition: u8,
    /// How many leaves the partition's tree has in this block.
    pub count: u32,
    /// Leaf to the partition's root.
    #[psio(max = 16)]
    pub siblings: Vec<Checksum256>,
}

/// One producer's signature in a confirm (the node's `ProducerConfirm`).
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
pub struct ProducerConfirm {
    pub producer: AccountNumber,
    pub signature: Vec<u8>,
}

/// One signature for many producers (the node's `AggregateConfirm`). Not
/// accepted yet (RL-O15).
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
pub struct AggregateConfirm {
    pub signers: Vec<u8>,
    pub signature: Vec<u8>,
}

/// THE PROOF THAT A BLOCK IS IRREVERSIBLE (the node's `BlockConfirm`,
/// `libraries/net/include/psibase/bft.hpp`): the commits of a deciding
/// share of the producers, and during a change of producers of the
/// incoming set as well.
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
pub struct BlockConfirm {
    pub blockNum: BlockNum,
    pub commits: Vec<ProducerConfirm>,
    pub nextCommits: Option<Vec<ProducerConfirm>>,
    pub aggregate: Option<AggregateConfirm>,
    pub nextAggregate: Option<AggregateConfirm>,
}

/// What a producer signs to commit a block (the node's `CommitMessage`):
/// the signature is over the SHA-256 of the byte 39 and these bytes.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct CommitMessage {
    pub block_id: Checksum256,
    pub producer: AccountNumber,
    pub signer: psibase::Claim,
}

/// The type byte of a commit message on the wire.
pub const COMMIT_TYPE: u8 = 39;

/// The hash a producer's commit signature is over.
pub fn commit_signing_hash(
    block_id: &Checksum256,
    producer: AccountNumber,
    signer: &psibase::Claim,
) -> Checksum256 {
    let mut bytes = vec![COMMIT_TYPE];
    bytes.extend_from_slice(&psio::to_pssz(&CommitMessage {
        block_id: *block_id,
        producer,
        signer: signer.clone(),
    }));
    psibase::sha256(&bytes)
}

/// CLAIM PROOF for a [`CheckpointClaim`] (relay.md `CheckpointProof`).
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
pub struct CheckpointProof {
    /// Since the claim's `fromConsensus`.
    pub changes: Vec<ProducerChange>,
    /// The pssz bytes of the sending chain's `JointConsensus`. Must hash
    /// to the claim's `toConsensus`.
    pub consensus: Vec<u8>,
    /// Checkpoint block to its finality point: each header's bytes, packed
    /// without `authCode`.
    #[psio(max = 255)]
    pub headers: Vec<Vec<u8>>,
    /// For the last header.
    pub confirm: BlockConfirm,
    /// Of the checkpoint block.
    #[psio(max = 255)]
    pub partitionRoots: Vec<Checksum256>,
    /// Of the range-root leaf.
    pub path: EventPath,
    /// The pssz bytes of the `JointConsensus` the claim starts from, which
    /// must hash to its `fromConsensus`. Absent when the proof follows no
    /// change: a change is checked against the producers before it, and a
    /// claim holds only their hash.
    pub from: Option<Vec<u8>>,
}

/// CLAIM PROOF for a [`RelayClaim::Block`]: that a block is final and
/// what its header carries. A [`CheckpointProof`] less the range-root
/// leaf's place: the claim's root is the header's own event root.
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
pub struct BlockProof {
    /// Since the claim's `fromConsensus`.
    pub changes: Vec<ProducerChange>,
    /// The pssz bytes of the sending chain's `JointConsensus`, as the
    /// last header names it.
    pub consensus: Vec<u8>,
    /// The block to its finality point: each header's bytes, packed
    /// without `authCode`. One header when the block's own commits are
    /// given; more when the producers committed a later block.
    #[psio(max = 255)]
    pub headers: Vec<Vec<u8>>,
    /// The producers' commits of the last header.
    pub confirm: BlockConfirm,
    /// As a [`CheckpointProof`]'s.
    pub from: Option<Vec<u8>>,
}

/// CLAIM PROOF for an [`EventsClaim`] (relay.md `EventsProof`).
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

/// THE EVENT ROOT A HEADER CARRIES for these partition roots. There is
/// one partition today, and the header's event root is its root as it is.
/// When there are more, how they hash to the event root is this function.
pub fn event_root(partition_roots: &[Checksum256]) -> Option<Checksum256> {
    match partition_roots {
        [only] => Some(*only),
        _ => None,
    }
}

/// The root a leaf folds up to in its partition's tree. `None` when the
/// path does not fit the place.
pub fn partition_root_of(leaf: Checksum256, path: &EventPath) -> Option<Checksum256> {
    let folded = root_from_path(leaf, path.event as u64, path.count as u64, &path.siblings)?;
    Some(merkle_core::partition_root(path.count as u64, folded))
}

/// THE MEMBERS OF ANOTHER CHAIN'S HEADER THAT ARE READ, from its bytes as
/// carried (relay.md: `previous`, the block number, `commitNum`,
/// `consensusState`, the event and deployment roots). Nothing else is read here; whatever
/// else the bytes hold is hashed with the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderRead {
    pub previous: Checksum256,
    pub blockNum: BlockNum,
    /// Read only where a block signature is checked: a change out of a
    /// crash-tolerant set.
    pub producer: AccountNumber,
    pub commitNum: BlockNum,
    pub consensusState: Checksum256,
    pub eventMerkleRoot: Checksum256,
    pub deploymentRoot: Option<Checksum256>,
    /// sha256 of the bytes, with the block number over the first four.
    pub id: Checksum256,
}

// Where the members read lie in a packed header: a four-byte size of the
// fixed part, then the fixed-size members in order: previous 32, blockNum
// 4, time 4, producer 8, term 4, commitNum 4, consensusState 32,
// trxHash 32, eventMerkleRoot 32 (152 bytes; the places of the optional
// members follow; the exact reader supplies the optional deployment root).
// (`tests::the_header_is_read_where_the_node_puts_it`
// pins this against the node's own type.)
const HEADER_FIXED: usize = 152;

fn word32(bytes: &[u8], at: usize) -> Checksum256 {
    bytes[at..at + 32].try_into().unwrap()
}

/// Reads a header's bytes. `None` if they are not a header: too short, or
/// NOT EXACTLY THE PACKING of the header read from them (a place the
/// header does not have, a place at the end that holds nothing, a byte
/// packing would not write). The rule every node applies to the bytes it
/// hashes (`psibase::exact_pssz`; doc/consensus/header-v2.md, L2 and L3):
/// the other chain's own nodes refuse such bytes, so no producer ever
/// signed an id made from them, and one header has one byte string here
/// as there.
pub fn read_header(bytes: &[u8]) -> Option<HeaderRead> {
    if bytes.len() < 4 + HEADER_FIXED {
        return None;
    }
    let header = psibase::exact_pssz::<psibase::BlockHeader>(bytes).ok()?;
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
        producer: AccountNumber::new(u64::from_le_bytes(bytes[44..52].try_into().unwrap())),
        commitNum: u32::from_le_bytes(bytes[56..60].try_into().unwrap()),
        consensusState: word32(bytes, 60),
        eventMerkleRoot: word32(bytes, 124),
        deploymentRoot: header.deploymentRoot,
        id,
    })
}

/// ONE SIGNATURE TO CHECK: by the code `claim` names by its hash, which
/// is asked whether `signature` is the key's over `hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureCheck {
    pub hash: Checksum256,
    pub claim: psibase::Claim,
    pub signature: Vec<u8>,
}

/// The most commit signatures one claim proof may ask to be checked: a
/// proof is checked within the node's time limit for one proof.
pub const MAX_SIGNATURES: usize = 256;

/// How many of `n` BFT producers must commit: more than two thirds.
pub fn bft_threshold(n: usize) -> usize {
    n * 2 / 3 + 1
}

/// How many of `n` crash-tolerant producers must agree: more than half.
pub fn cft_threshold(n: usize) -> usize {
    n / 2 + 1
}

/// The commits of one set of producers for a block, as signatures to
/// check: a deciding share of the set, each named once, in ascending
/// order of account number, each with its own key and the code its claim
/// names, which the consensus's own list must hold under that hash
/// (`Consensus::listed`: all 32 bytes, and no account). `incoming`: the
/// set is the one taking office in a change, which may be crash-tolerant;
/// the set in office must be BFT.
fn commits_of(
    consensus: &psibase::Consensus,
    incoming: bool,
    block_id: &Checksum256,
    commits: &[ProducerConfirm],
    out: &mut Vec<SignatureCheck>,
) -> Result<(), &'static str> {
    let (producers, threshold) = match &consensus.data {
        psibase::ConsensusData::BftConsensus(bft) => {
            (&bft.producers, bft_threshold(bft.producers.len()))
        }
        psibase::ConsensusData::CftConsensus(cft) if incoming => {
            (&cft.producers, cft_threshold(cft.producers.len()))
        }
        psibase::ConsensusData::CftConsensus(_) => {
            return Err(
                "the chain is crash-tolerant: it gives no proof that a block is irreversible",
            )
        }
    };
    if consensus.aggregateFinality.is_some() {
        return Err(
            "a chain that proves finality with one aggregated signature is not accepted yet",
        );
    }
    if commits.len() < threshold {
        return Err("the confirm has not the commits of a deciding share of the producers");
    }
    let mut last: Option<AccountNumber> = None;
    for commit in commits {
        if last.is_some_and(|last| last.value >= commit.producer.value) {
            return Err("the confirm's commits are not in order of producer, each once");
        }
        last = Some(commit.producer);
        let producer = producers
            .iter()
            .find(|producer| producer.name == commit.producer)
            .ok_or("a commit is by an account that is not a producer of the consensus")?;
        // The key the node checks a commit with: the producer's `auth`.
        let key = &producer.auth;
        if key.names_no_code() {
            return Err("a producer of the chain has no key: its commits are not signed");
        }
        if consensus.listed(&key.verifier).is_none() {
            return Err("a producer's key names a verify service the consensus does not");
        }
        out.push(SignatureCheck {
            hash: commit_signing_hash(block_id, producer.name, key),
            claim: key.clone(),
            signature: commit.signature.clone(),
        });
    }
    Ok(())
}

/// A CONFIRM AGAINST A BLOCK ID UNDER A CONSENSUS, as the signatures to
/// check. During a change of producers both sets must have committed.
pub fn check_confirm(
    consensus: &psibase::JointConsensus,
    block: &HeaderRead,
    confirm: &BlockConfirm,
) -> Result<Vec<SignatureCheck>, &'static str> {
    if confirm.blockNum != block.blockNum {
        return Err("the confirm is for another block than the last header");
    }
    if confirm.aggregate.is_some() || confirm.nextAggregate.is_some() {
        return Err(
            "a chain that proves finality with one aggregated signature is not accepted yet",
        );
    }
    let mut checks = Vec::new();
    commits_of(
        &consensus.current,
        false,
        &block.id,
        &confirm.commits,
        &mut checks,
    )?;
    match (&consensus.next, &confirm.nextCommits) {
        (Some(next), Some(commits)) => {
            commits_of(&next.consensus, true, &block.id, commits, &mut checks)?
        }
        (Some(_), None) => {
            return Err("during a change of producers the incoming set must have committed as well")
        }
        (None, Some(_)) => return Err(
            "the confirm has commits of an incoming set, and no change of producers is under way",
        ),
        (None, None) => {}
    }
    if checks.len() > MAX_SIGNATURES {
        return Err("the proof asks for more signatures to be checked than one proof may");
    }
    Ok(checks)
}

/// Reads a consensus from its bytes and gives its hash: the
/// `consensusState` a header names.
pub fn read_consensus(
    bytes: &[u8],
) -> Result<(Checksum256, psibase::JointConsensus), &'static str> {
    let consensus: psibase::JointConsensus =
        psio::from_pssz(bytes).map_err(|_| "the consensus given does not unpack")?;
    if consensus.current.data.producers().is_empty() {
        return Err("the consensus given names no producer");
    }
    Ok((psibase::sha256(bytes), consensus))
}

/// THE PART A CHECKPOINT AND A BLOCK HAVE IN COMMON: from the consensus
/// `claim.fromConsensus`, by `claim.changes` changes of producers, the
/// chain reached `claim.toConsensus`; and a deciding share of that
/// consensus's producers committed a block that descends from block
/// `claim.checkpoint` through the headers given. Returns the signatures
/// to check and the first header: block `claim.checkpoint`'s.
fn check_final(
    claim: &CheckpointClaim,
    changes: &[ProducerChange],
    from: &Option<Vec<u8>>,
    consensus: &[u8],
    headers: &[Vec<u8>],
    confirm: &BlockConfirm,
) -> Result<(Vec<SignatureCheck>, HeaderRead), &'static str> {
    let mut checks = Vec::new();

    // The producer changes, in order, from fromConsensus.
    if changes.len() != claim.changes as usize {
        return Err("the proof has not the number of producer changes the claim names");
    }
    let mut held = claim.fromConsensus;
    if changes.is_empty() != from.is_none() {
        return Err("the proof carries the consensus it starts from when it follows a change, and only then");
    }
    if let Some(from) = from {
        let (state, from) = read_consensus(from)?;
        if state != claim.fromConsensus || from.next.is_some() {
            return Err("the consensus the proof starts from is not the one the claim names");
        }
        let mut current = from.current;
        for change in changes {
            current = check_change(&current, change, &mut checks)?;
        }
        held = settled(&current);
    }
    // The consensus is what the last change left in force. It hashes to
    // what the last header names; with no change pending in it, to
    // toConsensus. (A checkpoint that falls during a change of producers
    // is confirmed by both sets, and the consensus held stays the one
    // before the change until the change itself is posted.)
    if held != claim.toConsensus {
        return Err("the producer changes do not lead to the consensus the claim names");
    }
    let (state, consensus) = read_consensus(consensus)?;
    if settled(&consensus.current) != claim.toConsensus {
        return Err("the consensus given is not the one the claim names");
    }

    // The headers: each names the one before; the first is the checkpoint
    // block.
    if headers.is_empty() {
        return Err("the proof has no header");
    }
    let mut read = Vec::with_capacity(headers.len());
    for bytes in headers {
        read.push(read_header(bytes).ok_or("a header of the proof is not a block header")?);
    }
    let headers = read;
    let first = &headers[0];
    if first.blockNum != claim.checkpoint {
        return Err("the proof's first header is not the checkpoint block");
    }
    for pair in headers.windows(2) {
        if pair[1].previous != pair[0].id || pair[1].blockNum != pair[0].blockNum.wrapping_add(1) {
            return Err("the proof's headers are not a chain: one does not name the one before");
        }
    }
    // The confirm, against the id of the last header, under that
    // consensus: the one the last header itself names.
    let last = headers.last().unwrap();
    if last.consensusState != state {
        return Err("the last header names another consensus than the one given");
    }
    checks.extend(check_confirm(&consensus, last, confirm)?);
    if checks.len() > MAX_SIGNATURES {
        return Err("the proof asks for more signatures to be checked than one proof may");
    }
    let first = headers.into_iter().next().unwrap();
    Ok((checks, first))
}

/// CHECKS A CHECKPOINT PROOF AGAINST ITS CLAIM (relay.md, the table
/// "`verify-relay` checks, for a `CheckpointClaim`"), all but the
/// signatures, which it returns for the caller to check, each with the
/// verify service its key names. `Err` says why not, in words for a
/// person.
///
/// What holds when this returns `Ok` and every signature verifies: from
/// the consensus `claim.fromConsensus`, by `claim.changes` changes of
/// producers each made final by the set before it, the chain reached the
/// consensus `claim.toConsensus`; a deciding share of that consensus's
/// producers committed a block that descends from block
/// `claim.checkpoint` through the headers given; and the leaf (emitter
/// `merkle`, key `claim.checkpoint`, value `claim.rangeRoot`) is under
/// the event root of block `claim.checkpoint`.
pub fn check_checkpoint(
    claim: &CheckpointClaim,
    proof: &CheckpointProof,
) -> Result<Vec<SignatureCheck>, &'static str> {
    let (checks, first) = check_final(
        claim,
        &proof.changes,
        &proof.from,
        &proof.consensus,
        &proof.headers,
        &proof.confirm,
    )?;

    // The range root: the leaf with emitter merkle, key checkpoint and
    // value rangeRoot is under the event root of the first header.
    let leaf = range_root_leaf_hash(claim.checkpoint, &claim.rangeRoot);
    if proof.path.partition != 0 || proof.partitionRoots.len() != 1 {
        return Err("there is one partition: 0");
    }
    if partition_root_of(leaf, &proof.path) != Some(proof.partitionRoots[0]) {
        return Err("the range-root leaf is not under its partition's root by its path");
    }
    if event_root(&proof.partitionRoots) != Some(first.eventMerkleRoot)
        || first.eventMerkleRoot == [0u8; 32]
    {
        return Err("the range-root leaf is not under the event root of the checkpoint block");
    }
    Ok(checks)
}

/// CHECKS A BLOCK PROOF AGAINST ITS CLAIM (`RelayClaim::Block`), all
/// but the signatures, as [`check_checkpoint`].
///
/// What holds when this returns `Ok` and every signature verifies: what
/// [`check_checkpoint`] says of the consensus and of block
/// `claim.checkpoint` being final; and that block's header carries the
/// event root `claim.rangeRoot`, which is not zero.
pub fn check_block(
    claim: &CheckpointClaim,
    proof: &BlockProof,
) -> Result<Vec<SignatureCheck>, &'static str> {
    let (checks, first) = check_final(
        claim,
        &proof.changes,
        &proof.from,
        &proof.consensus,
        &proof.headers,
        &proof.confirm,
    )?;
    if first.eventMerkleRoot != claim.rangeRoot || first.eventMerkleRoot == [0u8; 32] {
        return Err("the block's header does not carry the event root the claim names");
    }
    Ok(checks)
}

/// CHECKS AN EVENTS PROOF AGAINST A CLAIM OF ONE BLOCK
/// (`RelayClaim::BlockEvents`). Hashes only.
///
/// What holds when this returns `Ok`: every hash of `claim.leaves` is a
/// leaf of an event tree whose root is `claim.rangeRoot`. The proof has
/// no path in a range, and names the claim's block.
pub fn check_block_events(claim: &EventsClaim, proof: &EventsProof) -> Result<(), &'static str> {
    if claim.leaves.is_empty() {
        return Err("the claim names no leaf");
    }
    if claim.leaves.len() != proof.paths.len() {
        return Err("the proof has not one path for each leaf claimed");
    }
    if !proof.siblings.is_empty() || proof.block != claim.checkpoint {
        return Err("a proof of one block's events has no path in a range and names that block");
    }
    for (leaf, path) in claim.leaves.iter().zip(&proof.paths) {
        let root = proof
            .partitionRoots
            .get(path.partition as usize)
            .ok_or("a path names a partition the block has not")?;
        if partition_root_of(*leaf, path) != Some(*root) {
            return Err("a leaf claimed is not under its partition's root by its path");
        }
    }
    if event_root(&proof.partitionRoots) != Some(claim.rangeRoot) {
        return Err("the leaves are not under the event root the claim names");
    }
    Ok(())
}

/// CHECKS AN EVENTS PROOF AGAINST ITS CLAIM (relay.md, the table
/// "`verify-relay` checks, for an `EventsClaim`"). Hashes only.
///
/// What holds when this returns `Ok`: every hash of `claim.leaves` is a
/// leaf of a block's event tree whose root is a leaf of the range tree
/// with root `claim.rangeRoot`.
pub fn check_events(claim: &EventsClaim, proof: &EventsProof) -> Result<(), &'static str> {
    if claim.leaves.is_empty() {
        return Err("the claim names no leaf");
    }
    if claim.leaves.len() != proof.paths.len() {
        return Err("the proof has not one path for each leaf claimed");
    }
    // Each leaf, by its path, is under its partition's root.
    for (leaf, path) in claim.leaves.iter().zip(&proof.paths) {
        let root = proof
            .partitionRoots
            .get(path.partition as usize)
            .ok_or("a path names a partition the block has not")?;
        if partition_root_of(*leaf, path) != Some(*root) {
            return Err("a leaf claimed is not under its partition's root by its path");
        }
    }
    // The partitions' roots hash to an event root.
    let root = event_root(&proof.partitionRoots).ok_or("there is one partition: 0")?;
    // That event root, by siblings, is the leaf for `block` in the range
    // tree whose root is rangeRoot; `block` is in the range that ends
    // before `checkpoint`. A range is 2^siblings blocks.
    if proof.siblings.is_empty() || proof.siblings.len() > 16 {
        return Err("a range is 2 to 65536 blocks");
    }
    let length = 1u64 << proof.siblings.len();
    let (block, checkpoint) = (proof.block as u64, claim.checkpoint as u64);
    if checkpoint % length != 0
        || checkpoint < length
        || block >= checkpoint
        || block < checkpoint - length
    {
        return Err("the events' block is not in the range that ends before the checkpoint");
    }
    if range_fold(root, block - (checkpoint - length), &proof.siblings) != Some(claim.rangeRoot) {
        return Err("the block's event root is not under the range root by its path");
    }
    Ok(())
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

mod change;
pub use change::{
    block_signing_hash, check_change, check_first_block, key_services, settled, ChangeFinality,
    ProducerChange,
};

/// CHECKS A DESCENT PROOF AGAINST ITS CLAIM, all but the signatures,
/// which it returns.
///
/// What holds when this returns `Ok` and every signature verifies: the
/// chain whose first block has the id `claim.chain` named its first
/// producers in that block, and by `claim.changes` changes, each proven
/// by the set before it, reached the consensus `claim.consensus`.
pub fn check_descent(
    claim: &DescentClaim,
    proof: &DescentProof,
) -> Result<Vec<SignatureCheck>, &'static str> {
    let mut checks = Vec::new();
    if proof.changes.len() != claim.changes as usize {
        return Err("the proof has not the number of producer changes the claim names");
    }
    let mut current = check_first_block(&claim.chain, &proof.first)?;
    for change in &proof.changes {
        current = check_change(&current, change, &mut checks)?;
    }
    if settled(&current) != claim.consensus {
        return Err("the producer changes do not lead to the consensus the claim names");
    }
    if claim.anyOneProducer != matches!(current.data, psibase::ConsensusData::CftConsensus(_)) {
        return Err("the claim does not say what kind of consensus the chain has");
    }
    let services: Vec<Verifier> = key_services(&current)?
        .into_iter()
        .map(|(service, codeHash)| Verifier { service, codeHash })
        .collect();
    if services != claim.verifiers {
        return Err("the claim does not name the verify services the producers' keys use");
    }
    if checks.len() > MAX_SIGNATURES {
        return Err("the proof asks for more signatures to be checked than one proof may");
    }
    Ok(checks)
}

#[cfg(test)]
mod tests;
