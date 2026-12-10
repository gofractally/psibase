//! Framing and dispatch (C++ `message_serializer.hpp`, and the dispatch of
//! `routing_base.hpp:102-133`).
//!
//! One protocol message is one WebSocket message. Byte 0 is the message
//! type; the rest is the PSSZ of the message, or of `SignedMessage<T>` for a
//! message with a `signer`.
//!
//! What a receiver does with a frame, and how each case is reported here:
//!
//! | frame | C++ node | [`decode_frame`] |
//! |---|---|---|
//! | empty | goes to `x-peers`, which fails "Invalid message" | `Err(Empty)` |
//! | type >= 64 | goes to the `x-peers` service | `Ok(Frame::Service(..))` or `Err` |
//! | type < 64, in the dispatch table, body decodes | handled | `Ok(Frame::Native(..))` |
//! | type < 64, in the table, body does not decode | peer disconnected | `Err(Malformed)` |
//! | type < 64, not in the table (0, 2, 7-31, 33, 46-63) | silently ignored | `Ok(Frame::Ignored(type))` |
//!
//! Nothing here panics on any input.

use crate::messages::*;
use psio::pssz::PsszError;

/// Types below this are native; this and above belong to the `x-peers`
/// service (`websocket.cpp`, `WebSocket::handleP2P`).
pub const FIRST_SERVICE_TYPE: u8 = 64;

/// The largest WebSocket message a C++ node reads (Boost.Beast's default
/// `read_message_max`; nothing sets it).
pub const MAX_MESSAGE_SIZE: usize = 16 * 1024 * 1024;

/// The type byte, then the PSSZ of the message
/// (C++ `message_serializer::serialize_unsigned_message`).
pub fn serialize_unsigned_message<T: NetMessage>(msg: &T) -> Vec<u8> {
    let mut result = Vec::with_capacity(psio::pssz::pssz_size(msg) + 1);
    result.push(T::TYPE);
    result.extend_from_slice(&psio::to_pssz(msg));
    result
}

/// The type byte, then the PSSZ of the signed message
/// (C++ `serialize_unsigned_message(SignedMessage<Msg>)`).
pub fn serialize_signed_message<T: NeedsSignature>(msg: &SignedMessage<T>) -> Vec<u8> {
    let mut result = vec![T::TYPE];
    result.extend_from_slice(&psio::to_pssz(msg));
    result
}

/// Signs and frames a message. `sign` is given `[type] || pssz(msg)` and the
/// claim (C++ `message_serializer::sign_message`, where it is
/// `chain().sign`).
pub fn sign_message<T: NeedsSignature>(
    msg: &T,
    sign: impl FnOnce(&[u8], &psibase::Claim) -> Vec<u8>,
) -> SignedMessage<T> {
    let raw = serialize_unsigned_message(msg);
    let signature = sign(&raw, msg.signer());
    SignedMessage {
        data: psio::pssz::Nested::unchecked(raw[1..].to_vec()),
        signature,
    }
}

/// Every message the native dispatch table of `psinode` holds: the
/// consensus messages (blocknet, CFT, BFT), the shortest-path routing
/// messages and `InitMessage`. `ProducerMessage` (type 2) belongs to
/// `direct_routing`, which `psinode` does not use, so it is not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Init(InitMessage),
    RoutingEnvelope(RoutingEnvelope),
    RouteUpdate(RouteUpdateMessage),
    RouteSeqnoRequest(RouteSeqnoRequest),
    RequestRoutes(RequestRoutesMessage),
    Hello(HelloRequest),
    Block(BlockMessage),
    /// Type 47 (`doc/consensus/block-sections.md`, section 12).
    BlockParts(BlockPartsMessage),
    Confirm(SignedMessage<ConfirmMessage>),
    RequestVoteRequest(SignedMessage<RequestVoteRequest>),
    RequestVoteResponse(SignedMessage<RequestVoteResponse>),
    Prepare(SignedMessage<PrepareMessage>),
    Commit(SignedMessage<CommitMessage>),
    ViewChange(SignedMessage<ViewChangeMessage>),
    RequestView(RequestViewMessage),
    StateChecksum(StateChecksumMessage),
    SnapshotPart(SnapshotPartMessage),
    BlockHeader(BlockHeaderMessage),
    SnapshotVerify(SnapshotVerifyMessage),
    /// Type 46 (`doc/consensus/leaving.md`).
    Leave(SignedMessage<LeaveMessage>),
    DeltaCommit(DeltaCommitMessage),
    DeltaReveal(DeltaRevealMessage),
    /// Type 64. Reached only through a [`RoutingEnvelope`].
    WasmProducer(SignedMessage<WasmProducerMessage>),
}

/// The types of the native dispatch table, in ascending order.
pub const NATIVE_MESSAGE_TYPES: [u8; 23] = [
    1, 3, 4, 5, 6, 32, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 64,
];

/// A message of the `x-peers` service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceMessage {
    Id(IdMessage),
    DuplicateConnection(DuplicateConnectionMessage),
    Hostnames(HostnamesMessage),
    CheckDuplicates(CheckDuplicatesMessage),
}

/// A frame as a node receives it from a socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Native(Message),
    Service(ServiceMessage),
    /// A native type with no handler. The C++ node ignores the frame and
    /// keeps the connection.
    Ignored(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// An empty frame ("Invalid message").
    Empty,
    /// The body is not the PSSZ of the message its type byte names. The C++
    /// node disconnects the peer.
    Malformed { type_: u8, error: PsszError },
    /// A type of 64 or more that `x-peers` does not know ("Unknown message
    /// type"). The service call fails; the connection stays.
    UnknownService(u8),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Empty => f.write_str("Invalid message"),
            DecodeError::Malformed { type_, error } => {
                write!(f, "message type {}: {}", type_, error)
            }
            DecodeError::UnknownService(type_) => write!(f, "Unknown message type: {}", type_),
        }
    }
}
impl std::error::Error for DecodeError {}

impl DecodeError {
    /// Whether the C++ node closes the connection for this.
    pub fn disconnects(&self) -> bool {
        matches!(self, DecodeError::Malformed { type_, .. } if *type_ < FIRST_SERVICE_TYPE)
    }
}

fn body<T>(type_: u8, bytes: &[u8]) -> Result<T, DecodeError>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    // Exactly the packing of the message (`psibase::exact_pssz`): what a
    // node signs, hashes and hands on has one byte string.
    psibase::exact_pssz::<T>(bytes).map_err(|error| DecodeError::Malformed { type_, error })
}

/// Decodes a frame with the native dispatch table, whatever its type: this
/// is what the C++ `routing_base::recv` does with a frame the socket gave
/// it, and with the content of a [`RoutingEnvelope`] addressed to this
/// node. `Ok(None)` is a type with no handler (ignored).
pub fn decode_native(frame: &[u8]) -> Result<Option<Message>, DecodeError> {
    let Some((&type_, rest)) = frame.split_first() else {
        return Err(DecodeError::Empty);
    };
    Ok(Some(match type_ {
        1 => Message::Init(body(type_, rest)?),
        3 => Message::RoutingEnvelope(body(type_, rest)?),
        4 => Message::RouteUpdate(body(type_, rest)?),
        5 => Message::RouteSeqnoRequest(body(type_, rest)?),
        6 => Message::RequestRoutes(body(type_, rest)?),
        32 => Message::Hello(body(type_, rest)?),
        34 => Message::Block(body(type_, rest)?),
        35 => Message::Confirm(body(type_, rest)?),
        36 => Message::RequestVoteRequest(body(type_, rest)?),
        37 => Message::RequestVoteResponse(body(type_, rest)?),
        38 => Message::Prepare(body(type_, rest)?),
        39 => Message::Commit(body(type_, rest)?),
        40 => Message::ViewChange(body(type_, rest)?),
        41 => Message::RequestView(body(type_, rest)?),
        42 => Message::StateChecksum(body(type_, rest)?),
        43 => Message::SnapshotPart(body(type_, rest)?),
        44 => Message::BlockHeader(body(type_, rest)?),
        45 => Message::SnapshotVerify(body(type_, rest)?),
        46 => Message::Leave(body(type_, rest)?),
        48 => Message::DeltaCommit(body(type_, rest)?),
        49 => Message::DeltaReveal(body(type_, rest)?),
        47 => Message::BlockParts(body(type_, rest)?),
        64 => Message::WasmProducer(body(type_, rest)?),
        _ => return Ok(None),
    }))
}

/// Decodes a frame of the `x-peers` service (`XPeers::recvP2P`).
pub fn decode_service(frame: &[u8]) -> Result<ServiceMessage, DecodeError> {
    let Some((&type_, rest)) = frame.split_first() else {
        return Err(DecodeError::Empty);
    };
    Ok(match type_ {
        IdMessage::TYPE => ServiceMessage::Id(body(type_, rest)?),
        DuplicateConnectionMessage::TYPE => ServiceMessage::DuplicateConnection(body(type_, rest)?),
        HostnamesMessage::TYPE => ServiceMessage::Hostnames(body(type_, rest)?),
        CheckDuplicatesMessage::TYPE => ServiceMessage::CheckDuplicates(body(type_, rest)?),
        _ => return Err(DecodeError::UnknownService(type_)),
    })
}

/// Decodes a frame as it comes off a peer socket: types below 64 are
/// native, the rest are the service's.
pub fn decode_frame(frame: &[u8]) -> Result<Frame, DecodeError> {
    match frame.first() {
        None => Err(DecodeError::Empty),
        Some(&type_) if type_ < FIRST_SERVICE_TYPE => Ok(match decode_native(frame)? {
            Some(message) => Frame::Native(message),
            None => Frame::Ignored(type_),
        }),
        Some(_) => Ok(Frame::Service(decode_service(frame)?)),
    }
}

impl Message {
    /// The type byte.
    pub fn type_(&self) -> u8 {
        match self {
            Message::Init(_) => 1,
            Message::RoutingEnvelope(_) => 3,
            Message::RouteUpdate(_) => 4,
            Message::RouteSeqnoRequest(_) => 5,
            Message::RequestRoutes(_) => 6,
            Message::Hello(_) => 32,
            Message::Block(_) => 34,
            Message::Confirm(_) => 35,
            Message::RequestVoteRequest(_) => 36,
            Message::RequestVoteResponse(_) => 37,
            Message::Prepare(_) => 38,
            Message::Commit(_) => 39,
            Message::ViewChange(_) => 40,
            Message::RequestView(_) => 41,
            Message::StateChecksum(_) => 42,
            Message::SnapshotPart(_) => 43,
            Message::BlockHeader(_) => 44,
            Message::SnapshotVerify(_) => 45,
            Message::Leave(_) => 46,
            Message::DeltaCommit(_) => 48,
            Message::DeltaReveal(_) => 49,
            Message::BlockParts(_) => 47,
            Message::WasmProducer(_) => 64,
        }
    }

    /// Whether the message travels as a `SignedMessage`.
    pub fn is_signed(&self) -> bool {
        matches!(
            self,
            Message::Confirm(_)
                | Message::RequestVoteRequest(_)
                | Message::RequestVoteResponse(_)
                | Message::Prepare(_)
                | Message::Commit(_)
                | Message::ViewChange(_)
                | Message::Leave(_)
                | Message::WasmProducer(_)
        )
    }

    /// The C++ struct name.
    pub fn name(&self) -> &'static str {
        match self {
            Message::Init(_) => "InitMessage",
            Message::RoutingEnvelope(_) => "RoutingEnvelope",
            Message::RouteUpdate(_) => "RouteUpdateMessage",
            Message::RouteSeqnoRequest(_) => "RouteSeqnoRequest",
            Message::RequestRoutes(_) => "RequestRoutesMessage",
            Message::Hello(_) => "HelloRequest",
            Message::Block(_) => "BlockMessage",
            Message::BlockParts(_) => "BlockPartsMessage",
            Message::Confirm(_) => "ConfirmMessage",
            Message::RequestVoteRequest(_) => "RequestVoteRequest",
            Message::RequestVoteResponse(_) => "RequestVoteResponse",
            Message::Prepare(_) => "PrepareMessage",
            Message::Commit(_) => "CommitMessage",
            Message::ViewChange(_) => "ViewChangeMessage",
            Message::RequestView(_) => "RequestViewMessage",
            Message::StateChecksum(_) => "StateChecksumMessage",
            Message::SnapshotPart(_) => "SnapshotPartMessage",
            Message::BlockHeader(_) => "BlockHeaderMessage",
            Message::SnapshotVerify(_) => "SnapshotVerifyMessage",
            Message::Leave(_) => "LeaveMessage",
            Message::DeltaCommit(_) => "DeltaCommitMessage",
            Message::DeltaReveal(_) => "DeltaRevealMessage",
            Message::WasmProducer(_) => "WasmProducerMessage",
        }
    }

    /// The frame: the type byte, then the body.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Message::Init(m) => serialize_unsigned_message(m),
            Message::RoutingEnvelope(m) => serialize_unsigned_message(m),
            Message::RouteUpdate(m) => serialize_unsigned_message(m),
            Message::RouteSeqnoRequest(m) => serialize_unsigned_message(m),
            Message::RequestRoutes(m) => serialize_unsigned_message(m),
            Message::Hello(m) => serialize_unsigned_message(m),
            Message::Block(m) => serialize_unsigned_message(m),
            Message::BlockParts(m) => serialize_unsigned_message(m),
            Message::Confirm(m) => serialize_signed_message(m),
            Message::RequestVoteRequest(m) => serialize_signed_message(m),
            Message::RequestVoteResponse(m) => serialize_signed_message(m),
            Message::Prepare(m) => serialize_signed_message(m),
            Message::Commit(m) => serialize_signed_message(m),
            Message::ViewChange(m) => serialize_signed_message(m),
            Message::RequestView(m) => serialize_unsigned_message(m),
            Message::StateChecksum(m) => serialize_unsigned_message(m),
            Message::SnapshotPart(m) => serialize_unsigned_message(m),
            Message::BlockHeader(m) => serialize_unsigned_message(m),
            Message::SnapshotVerify(m) => serialize_unsigned_message(m),
            Message::Leave(m) => serialize_signed_message(m),
            Message::DeltaCommit(m) => serialize_unsigned_message(m),
            Message::DeltaReveal(m) => serialize_unsigned_message(m),
            Message::WasmProducer(m) => serialize_signed_message(m),
        }
    }

    /// The form the C++ node logs after "Sending message: " and "Received
    /// message: ".
    pub fn to_log_string(&self) -> String {
        match self {
            Message::Init(m) => m.log_string(),
            Message::RoutingEnvelope(m) => m.log_string(),
            Message::RouteUpdate(m) => m.log_string(),
            Message::RouteSeqnoRequest(m) => m.log_string(),
            Message::RequestRoutes(m) => m.log_string(),
            Message::Hello(m) => m.log_string(),
            Message::Block(m) => m.log_string(),
            Message::BlockParts(m) => m.log_string(),
            Message::Confirm(m) => m.log_string(),
            Message::RequestVoteRequest(m) => m.log_string(),
            Message::RequestVoteResponse(m) => m.log_string(),
            Message::Prepare(m) => m.log_string(),
            Message::Commit(m) => m.log_string(),
            Message::ViewChange(m) => m.log_string(),
            Message::RequestView(m) => m.log_string(),
            Message::StateChecksum(m) => m.log_string(),
            Message::SnapshotPart(m) => m.log_string(),
            Message::BlockHeader(m) => m.log_string(),
            Message::SnapshotVerify(m) => m.log_string(),
            Message::Leave(m) => m.log_string(),
            Message::DeltaCommit(m) => m.log_string(),
            Message::DeltaReveal(m) => m.log_string(),
            Message::WasmProducer(m) => m.log_string(),
        }
    }
}

impl ServiceMessage {
    pub fn type_(&self) -> u8 {
        match self {
            ServiceMessage::Id(_) => IdMessage::TYPE,
            ServiceMessage::DuplicateConnection(_) => DuplicateConnectionMessage::TYPE,
            ServiceMessage::Hostnames(_) => HostnamesMessage::TYPE,
            ServiceMessage::CheckDuplicates(_) => CheckDuplicatesMessage::TYPE,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ServiceMessage::Id(_) => "IdMessage",
            ServiceMessage::DuplicateConnection(_) => "DuplicateConnectionMessage",
            ServiceMessage::Hostnames(_) => "HostnamesMessage",
            ServiceMessage::CheckDuplicates(_) => "CheckDuplicatesMessage",
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut result = vec![self.type_()];
        match self {
            ServiceMessage::Id(m) => result.extend_from_slice(&psio::to_pssz(m)),
            ServiceMessage::DuplicateConnection(m) => result.extend_from_slice(&psio::to_pssz(m)),
            ServiceMessage::Hostnames(m) => result.extend_from_slice(&psio::to_pssz(m)),
            ServiceMessage::CheckDuplicates(m) => result.extend_from_slice(&psio::to_pssz(m)),
        }
        result
    }
}

impl Frame {
    /// The frame's bytes. An ignored frame has none to give back: its body
    /// was never decoded.
    pub fn encode(&self) -> Option<Vec<u8>> {
        match self {
            Frame::Native(m) => Some(m.encode()),
            Frame::Service(m) => Some(m.encode()),
            Frame::Ignored(_) => None,
        }
    }
}

/// The log form of a framed message (C++
/// `routing_base::message_to_string(const std::vector<char>&)`): empty when
/// the type has no handler. The C++ throws if the body does not decode;
/// here the text says so.
pub fn message_to_string(frame: &[u8]) -> String {
    match decode_native(frame) {
        Ok(Some(message)) => message.to_log_string(),
        Ok(None) => String::new(),
        Err(e) => format!("undecodable message: {}", e),
    }
}

/// Rebuilds the `CommitMessage` a `ProducerConfirm` of an irreversibility
/// proof stands for, as the bytes that were signed (C++ `bft.hpp:153-174`,
/// `:376-389`): `[39] || pssz(CommitMessage{block_id, producer, signer})`.
pub fn commit_signed_bytes(
    block_id: &psibase::Checksum256,
    producer: psibase::AccountNumber,
    signer: &psibase::Claim,
) -> Vec<u8> {
    serialize_unsigned_message(&CommitMessage {
        block_id: *block_id,
        producer,
        signer: signer.clone(),
    })
}

/// The same for the `prepares` of a `ViewChangeMessage`.
pub fn prepare_signed_bytes(
    block_id: &psibase::Checksum256,
    producer: psibase::AccountNumber,
    signer: &psibase::Claim,
) -> Vec<u8> {
    serialize_unsigned_message(&PrepareMessage {
        block_id: *block_id,
        producer,
        signer: signer.clone(),
    })
}
