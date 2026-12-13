//! Every message a peer sends, as declared in the C++ sources named beside
//! each. Field names and order are the C++ ones: the order is the encoding.
//!
//! Message type 0 is reserved, so that a message signature can never be a
//! block signature (whose preimage begins with a zero byte). Types 1-31 are
//! routing messages, 32-63 consensus messages (`routing_base.hpp:20-23`).
//! Types 64 and above on a socket belong to the `x-peers` service.
#![allow(non_snake_case)]

use psibase::{
    block_id, AccountNumber, BlockHeader, BlockNum, Checksum256, Claim, SignedBlock, StateChecksum,
    StateSignature, TermNum,
};
use psio::pssz::Nested;

/// C++ `producer_id` (`net_base.hpp`).
pub type ProducerId = AccountNumber;
/// C++ `RouterId` (`shortest_path_routing.hpp`).
pub type RouterId = u64;

/// C++ `loggers::to_string(const Checksum256&)`: upper-case hex.
pub fn checksum_to_string(c: &Checksum256) -> String {
    const XDIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut result = String::with_capacity(64);
    for ch in c {
        result.push(XDIGITS[(ch >> 4) as usize] as char);
        result.push(XDIGITS[(ch & 0xf) as usize] as char);
    }
    result
}

/// C++ `psio::to_hex`: upper-case hex too (the C++ node's log shows it for
/// the keys of a snapshot part).
fn to_hex(bytes: &[u8]) -> String {
    const XDIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut result = String::with_capacity(bytes.len() * 2);
    for ch in bytes {
        result.push(XDIGITS[(ch >> 4) as usize] as char);
        result.push(XDIGITS[(ch & 0xf) as usize] as char);
    }
    result
}

/// A message with a type byte. `log_string` is the form the C++ node logs
/// ("Sending message: ..." / "Received message: ..." on the `p2p` channel).
pub trait NetMessage:
    psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>
{
    const TYPE: u8;
    /// The C++ `to_string()` of the message.
    fn log_string(&self) -> String;
}

/// A message that is sent inside a [`SignedMessage`] (C++ concept
/// `NeedsSignature`: it has a `signer` member).
pub trait NeedsSignature: NetMessage {
    fn signer(&self) -> &Claim;
}

macro_rules! net_message {
    ($name:ident, $type:expr, |$self:ident| $text:expr) => {
        impl NetMessage for $name {
            const TYPE: u8 = $type;
            fn log_string(&$self) -> String {
                $text
            }
        }
    };
}
macro_rules! needs_signature {
    ($name:ident) => {
        impl NeedsSignature for $name {
            fn signer(&self) -> &Claim {
                &self.signer
            }
        }
    };
}

// ---------------------------------------------------------------------------
// routing_base.hpp
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct InitMessage {
    pub version: u32,
    /// Whether the node has the proofs sections of blocks
    /// (doc/consensus/block-sections.md, section 4). `true`: it is sent
    /// blocks with the section and sends them with it. `false`: it is sent
    /// blocks without the section, and sends blocks, which it has without
    /// it, only to a peer that says `false` too.
    pub proofs: bool,
    /// Whether the node asks to be sent blocks in compressed parts
    /// (section 12): `true`, it is sent `BlockPartsMessage`; `false`, it
    /// is sent `BlockMessage`, as before. What a node sends is decided by
    /// what its peer said, not by what it said itself.
    pub compressed: bool,
}
net_message!(InitMessage, 1, |self| format!(
    "init: version={} proofs={} compressed={}",
    self.version, self.proofs, self.compressed
));

/// The only protocol version (C++ `routing_base::protocol_version`): 2
/// since `InitMessage` has `compressed` and there is `BlockPartsMessage`
/// (1: blocks have sections and `InitMessage` has `proofs`). A node of an
/// earlier version does not decode this message (it is longer) and a node
/// of this version does not decode theirs: each drops the connection.
pub const PROTOCOL_VERSION: u32 = 2;

// ---------------------------------------------------------------------------
// SignedMessage.hpp
// ---------------------------------------------------------------------------

/// A message and its signature. `data` is the message as it was signed and
/// as it is sent: the signature is over `[T::TYPE] || data`, the bytes as
/// carried, never a re-encoding.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct SignedMessage<T: NeedsSignature> {
    pub data: Nested<T>,
    pub signature: Vec<u8>,
}

impl<T: NeedsSignature> SignedMessage<T> {
    pub const TYPE: u8 = T::TYPE;

    /// Packs the message.
    pub fn new(msg: &T, signature: Vec<u8>) -> Self {
        SignedMessage {
            data: Nested::unchecked(psio::to_pssz(msg)),
            signature,
        }
    }

    /// What is signed and verified: the type byte, then `data` as carried
    /// (C++ `routing_base::verify_signature`).
    pub fn signed_bytes(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(self.data.len() + 1);
        raw.push(T::TYPE);
        raw.extend_from_slice(self.data.bytes());
        raw
    }

    /// The message, if `data` is exactly its packing
    /// (`psibase::exact_pssz`, L3 of doc/consensus/header-v2.md). The
    /// signature is over `data` as carried; a prepare or a commit is
    /// verified again inside a `BlockConfirm` over the message packed
    /// from its members, so the two must be the same bytes: a message
    /// with a place no node knows is not taken here.
    pub fn unpack(&self) -> psio::pssz::PsszResult<T> {
        psibase::exact_pssz(self.data.bytes())
    }

    /// C++ `SignedMessage::to_string`: that of the message.
    pub fn log_string(&self) -> String {
        match self.unpack() {
            Ok(msg) => msg.log_string(),
            Err(e) => format!("undecodable signed message: {}", e),
        }
    }
}

/// What a message's signature covers, for a message that is to be signed:
/// the type byte then its PSSZ (C++ `serialize_unsigned_message`).
pub fn signature_preimage<T: NetMessage>(msg: &T) -> Vec<u8> {
    crate::serializer::serialize_unsigned_message(msg)
}

// ---------------------------------------------------------------------------
// direct_routing.hpp (not used by psinode, whose routing is shortest-path)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ProducerMessage {
    pub producer: ProducerId,
}
net_message!(ProducerMessage, 2, |self| format!(
    "producer: {}",
    self.producer
));

// ---------------------------------------------------------------------------
// shortest_path_routing.hpp
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct SequenceNumber {
    pub value: u16,
}

impl SequenceNumber {
    /// Not even a partial ordering, because it is cyclic (C++ `operator<`).
    pub fn less(&self, rhs: &SequenceNumber) -> bool {
        self.value != rhs.value && (rhs.value.wrapping_sub(self.value) & 0x8000) == 0
    }
    pub fn add(&self, i: u16) -> SequenceNumber {
        SequenceNumber {
            value: self.value.wrapping_add(i),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct RouteMetric {
    pub value: u16,
}

impl RouteMetric {
    pub const INFINITE: RouteMetric = RouteMetric { value: 0xffff };
    /// Saturating at `INFINITE` (C++ `operator+`).
    pub fn add(&self, rhs: &RouteMetric) -> RouteMetric {
        RouteMetric {
            value: self.value.saturating_add(rhs.value),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RoutingEnvelope {
    pub destination: ProducerId,
    /// A complete framed message: its type byte, then its body.
    pub data: Vec<u8>,
}
net_message!(RoutingEnvelope, 3, |self| {
    // C++ takes the serializer to print the content.
    format!(
        "to {}: {}",
        self.destination,
        crate::serializer::message_to_string(&self.data)
    )
});

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RouteUpdateMessage {
    pub producer: ProducerId,
    pub seqno: SequenceNumber,
    pub metric: RouteMetric,
    pub router: RouterId,
}
net_message!(RouteUpdateMessage, 4, |self| format!(
    "route update: {} seqno={} metric={}",
    self.producer, self.seqno.value, self.metric.value
));

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RouteSeqnoRequest {
    pub producer: ProducerId,
    pub seqno: SequenceNumber,
    /// 64 when a node originates the request.
    pub ttl: u16,
}
net_message!(RouteSeqnoRequest, 5, |self| format!(
    "seqno request: {} seqno={} ttl={}",
    self.producer, self.seqno.value, self.ttl
));

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RequestRoutesMessage {}
net_message!(RequestRoutesMessage, 6, |self| "request routes".to_string());

// ---------------------------------------------------------------------------
// blocknet.hpp, ForkDb.hpp
// ---------------------------------------------------------------------------

/// C++ `ExtendedBlockId` (`ForkDb.hpp`); the member names are the C++ ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ExtendedBlockId {
    pub _id: Checksum256,
    pub _num: BlockNum,
}

impl ExtendedBlockId {
    pub fn id(&self) -> Checksum256 {
        self._id
    }
    pub fn num(&self) -> BlockNum {
        self._num
    }
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct HelloRequest {
    pub xid: ExtendedBlockId,
    pub committed: bool,
}
net_message!(HelloRequest, 32, |self| format!(
    "hello: id={} blocknum={}",
    checksum_to_string(&self.xid._id),
    self.xid._num
));

/// The text both block messages log: what the C++ reads through a view of
/// the packed block. Here the block is decoded; if it does not decode, the
/// C++ would have refused the frame already.
fn block_to_string(kind: &str, block: &Nested<SignedBlock>) -> String {
    match block.decode() {
        Ok(signed) => {
            let header: &BlockHeader = &signed.block.header;
            format!(
                "{}: term={} leader={} id={} blocknum={} irreversible={}{}",
                kind,
                header.term,
                header.producer,
                checksum_to_string(&block_id(header)),
                header.blockNum,
                header.commitNum,
                if signed.auxConsensusData.is_some() {
                    " auxConsensusData"
                } else {
                    ""
                }
            )
        }
        Err(e) => format!("{}: undecodable: {}", kind, e),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct BlockMessage {
    /// The packed block as it was received: a block id never depends on a
    /// re-encoding of the transactions.
    pub block: Nested<SignedBlock>,
}
net_message!(BlockMessage, 34, |self| block_to_string(
    "block",
    &self.block
));

/// A signed block with its sections as parts, each as it is or deflated
/// (doc/consensus/block-sections.md, section 12). Sent in place of
/// `BlockMessage` to a peer whose `InitMessage` said `compressed`.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct BlockPartsMessage {
    /// `SignedBlock::block` in the stored block form (section 11): the
    /// header plain, `proofHash`, and the three parts.
    pub block: Vec<u8>,
    /// `SignedBlock::signature`
    pub signature: Vec<u8>,
    /// `SignedBlock::auxConsensusData`
    pub auxConsensusData: Option<Vec<u8>>,
}
net_message!(
    BlockPartsMessage,
    47,
    |self| match psibase::stored_header(&self.block) {
        Ok(header) => format!(
            "block parts: num={} id={} bytes={}{}",
            header.blockNum,
            checksum_to_string(&psibase::block_id(&header)),
            self.block.len(),
            if self.auxConsensusData.is_some() {
                " auxConsensusData"
            } else {
                ""
            }
        ),
        Err(e) => format!("block parts: undecodable: {}", e),
    }
);

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct StateChecksumMessage {
    pub blockId: Checksum256,
    pub state: StateChecksum,
    pub signature: StateSignature,
}
net_message!(StateChecksumMessage, 42, |self| format!(
    "state checksum: id={} producer={} service={} native={}",
    checksum_to_string(&self.blockId),
    self.signature.account,
    checksum_to_string(&self.state.serviceRoot),
    checksum_to_string(&self.state.nativeRoot)
));

/// A producer's commit to the delta set it has at a checkpoint, for the
/// leaders to put in a block (doc/consensus/delta-set-attestation.md,
/// section 3). It is not signed as a message: the commit carries the
/// producer's signature, which the block it is put in is held to.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct DeltaCommitMessage {
    pub commit: psibase::DeltaCommit,
}
net_message!(DeltaCommitMessage, 48, |self| format!(
    "delta commit: producer={} through={} commit={}",
    self.commit.producer,
    self.commit.through,
    checksum_to_string(&self.commit.commit)
));

/// `DeltaReveal`: the id of the set at a checkpoint, from a producer that
/// holds it, when two thirds have committed (C7). Unsigned: whoever uses
/// it checks it against the commits in the chain by hashing.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct DeltaRevealMessage {
    pub through: psibase::BlockNum,
    pub id: Checksum256,
}
net_message!(DeltaRevealMessage, 49, |self| format!(
    "delta reveal: through={} id={}",
    self.through,
    checksum_to_string(&self.id)
));

/// A row of a snapshot part (C++ `SnapshotItem`, `ForkDb.hpp`).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct SnapshotItem {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct SnapshotPartMessage {
    pub blockId: Checksum256,
    /// A `DbId` as its number. The C++ decoder accepts any number here and
    /// the handler refuses all but `service` and `native`; keeping the
    /// number keeps that order of checks.
    pub db: u32,
    pub lowKey: Vec<u8>,
    /// Empty means the end of the database.
    pub highKey: Vec<u8>,
    pub rows: Vec<SnapshotItem>,
}
net_message!(SnapshotPartMessage, 43, |self| format!(
    "snapshot part: blockid={} nrows={} db={} [{},{})",
    checksum_to_string(&self.blockId),
    self.rows.len(),
    self.db,
    to_hex(&self.lowKey),
    to_hex(&self.highKey)
));

impl SnapshotPartMessage {
    pub fn db_id(&self) -> Option<psibase::DbId> {
        psibase::DbId::from_u32(self.db)
    }
}

/// A signed block with an empty transaction list.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct BlockHeaderMessage {
    pub block: Nested<SignedBlock>,
}
net_message!(BlockHeaderMessage, 44, |self| block_to_string(
    "block header",
    &self.block
));

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct SnapshotVerifyMessage {
    pub blockId: Checksum256,
    pub hash: StateChecksum,
    pub signatures: Vec<StateSignature>,
}
net_message!(SnapshotVerifyMessage, 45, |self| format!(
    "snapshot verify: block={} nsig={}",
    checksum_to_string(&self.blockId),
    self.signatures.len()
));

/// A producer-to-producer message with contents completely defined by
/// services. Never sent bare: a bare frame of type 64 goes to `x-peers`
/// (it is its `IdMessage`). It travels inside a [`RoutingEnvelope`].
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct WasmProducerMessage {
    pub data: Vec<u8>,
    pub producer: AccountNumber,
    pub signer: Claim,
}
net_message!(WasmProducerMessage, 64, |self| format!(
    "wasm prod: producer={}",
    self.producer
));
needs_signature!(WasmProducerMessage);

// ---------------------------------------------------------------------------
// cft.hpp
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ConfirmMessage {
    pub term: TermNum,
    pub follower_id: ProducerId,
    pub head_num: BlockNum,
    pub signer: Claim,
}
net_message!(ConfirmMessage, 35, |self| format!(
    "confirm: term={} follower={} blocknum={}",
    self.term, self.follower_id, self.head_num
));
needs_signature!(ConfirmMessage);

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RequestVoteRequest {
    pub term: TermNum,
    pub candidate_id: ProducerId,
    pub last_log_index: BlockNum,
    pub last_log_term: TermNum,
    pub signer: Claim,
}
net_message!(RequestVoteRequest, 36, |self| format!(
    "request vote: term={} candidate={}",
    self.term, self.candidate_id
));
needs_signature!(RequestVoteRequest);

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RequestVoteResponse {
    pub term: TermNum,
    pub candidate_id: ProducerId,
    pub voter_id: ProducerId,
    pub vote_granted: bool,
    pub signer: Claim,
}
net_message!(RequestVoteResponse, 37, |self| format!(
    "vote: term={} candidate={} voter={} vote granted={}",
    self.term,
    self.candidate_id,
    self.voter_id,
    // C++ std::to_string(bool) prints the integer.
    self.vote_granted as u8
));
needs_signature!(RequestVoteResponse);

// ---------------------------------------------------------------------------
// leaving (doc/consensus/leaving.md): cft and bft
// ---------------------------------------------------------------------------

/// A leader that stops cleanly says so: the block `head` is the last it
/// produces in `term`. Sent as the prepares are, behind the block.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct LeaveMessage {
    pub term: TermNum,
    pub producer: AccountNumber,
    pub head: Checksum256,
    pub signer: Claim,
}
net_message!(LeaveMessage, 46, |self| format!(
    "leave: term={} producer={} head={}",
    self.term,
    self.producer,
    checksum_to_string(&self.head)
));
needs_signature!(LeaveMessage);

// ---------------------------------------------------------------------------
// bft.hpp
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PrepareMessage {
    pub block_id: Checksum256,
    pub producer: AccountNumber,
    pub signer: Claim,
}
net_message!(PrepareMessage, 38, |self| format!(
    "prepare: id={} producer={}",
    checksum_to_string(&self.block_id),
    self.producer
));
needs_signature!(PrepareMessage);

/// To save space, irreversibility proofs carry only `(producer, signature)`
/// and the verifier rebuilds this message and re-encodes it, assuming the
/// signature remains valid. Its encoding must therefore never change.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct CommitMessage {
    pub block_id: Checksum256,
    pub producer: AccountNumber,
    pub signer: Claim,
}
net_message!(CommitMessage, 39, |self| format!(
    "commit: id={} producer={}",
    checksum_to_string(&self.block_id),
    self.producer
));
needs_signature!(CommitMessage);

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ProducerConfirm {
    pub producer: AccountNumber,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ViewChangeMessage {
    pub term: TermNum,
    pub producer: AccountNumber,
    pub signer: Claim,

    // This is the best block which is prepared in a previous term. This
    // is sufficient to guarantee the properties that we require
    // - The block must be prepared
    // - We must not commit a better block in a previous term
    pub best_prepared: Checksum256,
    pub best_prepared_term: TermNum,
    pub prepares: Vec<ProducerConfirm>,
    pub nextPrepares: Option<Vec<ProducerConfirm>>,
}
net_message!(ViewChangeMessage, 40, |self| format!(
    "view change: term={} producer={} prepared={}",
    self.term,
    self.producer,
    checksum_to_string(&self.best_prepared)
));
needs_signature!(ViewChangeMessage);

impl ViewChangeMessage {
    /// C++ `by_best_prepared`: the order view changes are compared in.
    pub fn by_best_prepared(&self) -> (TermNum, Checksum256) {
        (self.best_prepared_term, self.best_prepared)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct RequestViewMessage {}
net_message!(RequestViewMessage, 41, |self| "request view".to_string());

/// One signature for the commits of several producers (C++
/// `AggregateConfirm`, gofractally/psibase#2399).
///
/// `signers` is a bitmap over the producers in ascending order of their
/// account numbers (the value of the `AccountNumber`, not the text of the
/// name; they differ for sub-accounts: prod+9 is before prod+10): producer i signed if bit (i % 8) of byte (i / 8) is set, the least
/// significant bit first. Exactly ceil(n / 8) bytes for n producers, the
/// bits past the last producer zero.
///
/// `signature` is the sum of the signatures the producers named each made,
/// with their finality keys, of the SHA-256 of
/// [`aggregate_commit_preimage`]: the same bytes for all of them.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct AggregateConfirm {
    pub signers: Vec<u8>,
    pub signature: Vec<u8>,
}

/// The content of `SignedBlock::auxConsensusData` under BFT: the proof that
/// a block is irreversible, in one of two forms (C++ `BlockConfirm`). One
/// signature of each producer that committed: `commits` and `nextCommits`,
/// the two last members absent (and the bytes those the record had before
/// they existed). Or one signature in all: `aggregate` and `nextAggregate`,
/// `commits` empty.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView)]
pub struct BlockConfirm {
    pub blockNum: BlockNum,
    pub commits: Vec<ProducerConfirm>,
    pub nextCommits: Option<Vec<ProducerConfirm>>,
    pub aggregate: Option<AggregateConfirm>,
    pub nextAggregate: Option<AggregateConfirm>,
}

/// What every producer signs for a block's finality when the consensus
/// proves it by one aggregated signature (C++ `AggregateCommitInfo`): 36
/// bytes, `00 ce a8 'F'` and the block's id. The verify service is handed
/// the SHA-256 of these bytes.
pub fn aggregate_commit_preimage(block_id: &Checksum256) -> [u8; 36] {
    let mut data = [0u8; 36];
    data[..4].copy_from_slice(&[0x00, 0xce, 0xa8, b'F']);
    data[4..].copy_from_slice(&block_id[..]);
    data
}

// ---------------------------------------------------------------------------
// The messages of the x-peers service (packages/local/XPeers/src/XPeers.cpp).
// They share the socket: a bare frame whose type is 64 or more is theirs.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct IdMessage {
    pub nodeId: u64,
    pub connectionId: i32,
}
impl IdMessage {
    pub const TYPE: u8 = 64;
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct DuplicateConnectionMessage {
    pub connectionId: i32,
    pub secure: bool,
}
impl DuplicateConnectionMessage {
    pub const TYPE: u8 = 65;
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct HostnamesMessage {
    // C++ `std::vector<std::string>` with no utf8 attribute: bytes.
    pub hosts: Vec<psio::pssz::RawString>,
}
impl HostnamesMessage {
    pub const TYPE: u8 = 66;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct CheckDuplicatesMessage {}
impl CheckDuplicatesMessage {
    pub const TYPE: u8 = 67;
}
