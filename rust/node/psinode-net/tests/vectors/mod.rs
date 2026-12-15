//! The shared vectors of `doc/consensus/vectors/peer-messages.json`: what
//! the reader (`../golden.rs`) and the generator
//! (`psinode-difftest/tests/peer_vectors.rs`) have in common. The C++ reader
//! is `libraries/net/test/test_vectors.cpp`; the format is described in
//! `doc/consensus/vectors/README.md`.
#![allow(dead_code)]
#![allow(non_snake_case)]

pub mod bls;

use psibase::{sha256, AccountNumber, Checksum256, Claim, SignedBlock};
use psinode_net::*;

// These five numbers are part of the signed December 9 capture. Never
// re-encode a captured signer using today's model. Only the fixture readers
// use this table, which can go away when the capture is replaced.
const CAPTURED_ACCOUNTS: [(&str, u64); 5] = [
    ("a", 0x0498_1ee2_fdb9_5b00),
    ("b", 0x050d_bb93_4a4b_e400),
    ("c", 0x0583_5843_96de_6d00),
    ("d", 0x05f8_f4f3_e370_f600),
    ("verify-k1", 0x0e70_0e81_4705_fc00),
];

pub fn captured_account(label: &str) -> AccountNumber {
    let (_, id) = CAPTURED_ACCOUNTS
        .iter()
        .find(|(name, _)| *name == label)
        .expect("unknown account in the peer capture");
    AccountNumber::new(*id)
}

pub fn captured_label(id: AccountNumber) -> String {
    CAPTURED_ACCOUNTS
        .iter()
        .find(|(_, n)| *n == id.value)
        .map_or_else(|| id.to_string(), |(label, _)| (*label).to_owned())
}

// Only the labels in the old diagnostic text have changed. Compare the
// full log using today's rendering. The separate field comparison still
// distinguishes every captured producer, even for unprintable numbers.
pub fn rendered_capture_log(log: &str) -> String {
    let mut result = log.to_owned();
    for (prefix, label) in [
        ("leader=", "a"),
        ("producer=", "a"),
        ("producer=", "b"),
        ("follower=", "b"),
        ("candidate=", "a"),
        ("voter=", "c"),
        ("seqno request: ", "d"),
        ("route update: ", "a"),
        ("to ", "a"),
    ] {
        result = result.replace(
            &format!("{prefix}{label}"),
            &format!("{prefix}{}", captured_account(label)),
        );
    }
    result
}

pub fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/peer-messages.json")
}

/// `doc/consensus/vectors/consensus-finality.json`
pub fn consensus_finality_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/consensus-finality.json")
}

/// `doc/consensus/vectors/bls.json`
pub fn bls_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../doc/consensus/vectors/bls.json")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// A JSON value whose objects keep the order they were built in, so that
/// the file is the same whatever features `serde_json` was built with.
#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(u64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(&'static str, J)>),
}

impl J {
    pub fn str(text: impl Into<String>) -> J {
        J::Str(text.into())
    }
    pub fn hex(bytes: &[u8]) -> J {
        J::Str(hex(bytes))
    }
    pub fn account(account: AccountNumber) -> J {
        J::Str(captured_label(account))
    }

    pub fn to_value(&self) -> serde_json::Value {
        match self {
            J::Null => serde_json::Value::Null,
            J::Bool(b) => (*b).into(),
            J::Num(n) => (*n).into(),
            J::Str(s) => s.clone().into(),
            J::Arr(a) => serde_json::Value::Array(a.iter().map(J::to_value).collect()),
            J::Obj(o) => serde_json::Value::Object(
                o.iter()
                    .map(|(k, v)| (k.to_string(), v.to_value()))
                    .collect(),
            ),
        }
    }

    /// The text of the file: two spaces a level, one member a line.
    pub fn write(&self, indent: usize, out: &mut String) {
        let pad = |n: usize, out: &mut String| out.push_str(&"  ".repeat(n));
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) => out.push_str(&n.to_string()),
            J::Str(s) => out.push_str(&serde_json::to_string(s).unwrap()),
            J::Arr(a) if a.is_empty() => out.push_str("[]"),
            J::Arr(a) => {
                out.push_str("[\n");
                for (i, v) in a.iter().enumerate() {
                    pad(indent + 1, out);
                    v.write(indent + 1, out);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                pad(indent, out);
                out.push(']');
            }
            J::Obj(o) if o.is_empty() => out.push_str("{}"),
            J::Obj(o) => {
                out.push_str("{\n");
                for (i, (k, v)) in o.iter().enumerate() {
                    pad(indent + 1, out);
                    out.push_str(&serde_json::to_string(k).unwrap());
                    out.push_str(": ");
                    v.write(indent + 1, out);
                    out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
                }
                pad(indent, out);
                out.push('}');
            }
        }
    }
}

pub fn claim(claim: &Claim) -> J {
    J::Obj(vec![
        ("service", J::account(claim.service)),
        ("rawData", J::hex(&claim.rawData)),
    ])
}

fn confirms(list: &[ProducerConfirm]) -> J {
    J::Arr(
        list.iter()
            .map(|c| {
                J::Obj(vec![
                    ("producer", J::account(c.producer)),
                    ("signature", J::hex(&c.signature)),
                ])
            })
            .collect(),
    )
}

fn state_signature(s: &psibase::StateSignature) -> J {
    J::Obj(vec![
        ("account", J::account(s.account)),
        ("claim", claim(&s.claim)),
        ("rawData", J::hex(&s.rawData)),
    ])
}

fn block(block: &psio::pssz::Nested<SignedBlock>) -> J {
    let signed = block.decode().unwrap();
    let header = &signed.block.header;
    J::Obj(vec![
        ("blockId", J::hex(&psibase::block_id(header))),
        ("previous", J::hex(&header.previous)),
        ("blockNum", J::Num(header.blockNum as u64)),
        ("producer", J::account(header.producer)),
        ("term", J::Num(header.term as u64)),
        ("commitNum", J::Num(header.commitNum as u64)),
        (
            "transactions",
            J::Num(signed.block.transactions.len() as u64),
        ),
        ("signature", J::hex(&signed.signature)),
        (
            "auxConsensusData",
            signed.auxConsensusData.as_deref().map_or(J::Null, J::hex),
        ),
    ])
}

/// What a signed frame adds: the unsigned message's bytes as carried, the
/// bytes that were signed and the signature.
pub struct Signed {
    pub preimage: Vec<u8>,
    pub signer: Claim,
    pub signature: Vec<u8>,
}

pub struct Decoded {
    /// The C++ struct name.
    pub message: &'static str,
    pub type_: u8,
    /// The C++ log text; empty for a message of the `x-peers` service.
    pub log: String,
    pub encoded: Vec<u8>,
    pub fields: J,
    pub signed: Option<Signed>,
}

fn signed<T: NeedsSignature>(m: &SignedMessage<T>) -> (T, Option<Signed>) {
    let value = m.unpack().unwrap();
    // What the receiver verifies is `data` as carried; what the sender
    // signed is the message packed. They are the same bytes.
    assert_eq!(serialize_unsigned_message(&value), m.signed_bytes());
    let signed = Signed {
        preimage: m.signed_bytes(),
        signer: value.signer().clone(),
        signature: m.signature.clone(),
    };
    (value, Some(signed))
}

/// The members of a message as plain JSON: account names as text, bytes
/// and checksums as lower-case hex, 64-bit integers as decimal text.
fn native_fields(message: &Message) -> (J, Option<Signed>) {
    match message {
        Message::Init(m) => (J::Obj(vec![("version", J::Num(m.version as u64))]), None),
        Message::RoutingEnvelope(m) => (
            J::Obj(vec![
                ("destination", J::account(m.destination)),
                ("data", J::hex(&m.data)),
            ]),
            None,
        ),
        Message::RouteUpdate(m) => (
            J::Obj(vec![
                ("producer", J::account(m.producer)),
                ("seqno", J::Num(m.seqno.value as u64)),
                ("metric", J::Num(m.metric.value as u64)),
                ("router", J::str(m.router.to_string())),
            ]),
            None,
        ),
        Message::RouteSeqnoRequest(m) => (
            J::Obj(vec![
                ("producer", J::account(m.producer)),
                ("seqno", J::Num(m.seqno.value as u64)),
                ("ttl", J::Num(m.ttl as u64)),
            ]),
            None,
        ),
        Message::RequestRoutes(_) | Message::RequestView(_) => (J::Obj(vec![]), None),
        Message::Hello(m) => (
            J::Obj(vec![
                ("id", J::hex(&m.xid._id)),
                ("num", J::Num(m.xid._num as u64)),
                ("committed", J::Bool(m.committed)),
            ]),
            None,
        ),
        Message::Block(m) => (block(&m.block), None),
        Message::BlockHeader(m) => (block(&m.block), None),
        Message::BlockParts(m) => (
            J::Obj(vec![
                ("block", J::hex(&m.block)),
                ("signature", J::hex(&m.signature)),
                (
                    "auxConsensusData",
                    m.auxConsensusData.as_ref().map_or(J::Null, |d| J::hex(d)),
                ),
            ]),
            None,
        ),
        Message::Confirm(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("term", J::Num(v.term as u64)),
                    ("follower_id", J::account(v.follower_id)),
                    ("head_num", J::Num(v.head_num as u64)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::RequestVoteRequest(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("term", J::Num(v.term as u64)),
                    ("candidate_id", J::account(v.candidate_id)),
                    ("last_log_index", J::Num(v.last_log_index as u64)),
                    ("last_log_term", J::Num(v.last_log_term as u64)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::RequestVoteResponse(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("term", J::Num(v.term as u64)),
                    ("candidate_id", J::account(v.candidate_id)),
                    ("voter_id", J::account(v.voter_id)),
                    ("vote_granted", J::Bool(v.vote_granted)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::Prepare(m) => {
            let (v, s) = signed(m);
            assert_eq!(
                prepare_signed_bytes(&v.block_id, v.producer, &v.signer),
                m.signed_bytes()
            );
            (
                J::Obj(vec![
                    ("block_id", J::hex(&v.block_id)),
                    ("producer", J::account(v.producer)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::Commit(m) => {
            let (v, s) = signed(m);
            assert_eq!(
                commit_signed_bytes(&v.block_id, v.producer, &v.signer),
                m.signed_bytes()
            );
            (
                J::Obj(vec![
                    ("block_id", J::hex(&v.block_id)),
                    ("producer", J::account(v.producer)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::ViewChange(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("term", J::Num(v.term as u64)),
                    ("producer", J::account(v.producer)),
                    ("signer", claim(&v.signer)),
                    ("best_prepared", J::hex(&v.best_prepared)),
                    ("best_prepared_term", J::Num(v.best_prepared_term as u64)),
                    ("prepares", confirms(&v.prepares)),
                    (
                        "nextPrepares",
                        v.nextPrepares.as_deref().map_or(J::Null, confirms),
                    ),
                ]),
                s,
            )
        }
        Message::Leave(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("term", J::Num(v.term as u64)),
                    ("producer", J::account(v.producer)),
                    ("head", J::hex(&v.head)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
        Message::DeltaCommit(m) => (
            J::Obj(vec![
                ("producer", J::account(m.commit.producer)),
                ("through", J::Num(m.commit.through as u64)),
                ("commit", J::hex(&m.commit.commit)),
                ("proof", J::hex(&m.commit.proof)),
            ]),
            None,
        ),
        Message::DeltaReveal(m) => (
            J::Obj(vec![
                ("through", J::Num(m.through as u64)),
                ("id", J::hex(&m.id)),
            ]),
            None,
        ),
        Message::StateChecksum(m) => (
            J::Obj(vec![
                ("blockId", J::hex(&m.blockId)),
                ("serviceRoot", J::hex(&m.state.serviceRoot)),
                ("nativeRoot", J::hex(&m.state.nativeRoot)),
                state_checksum_extras(&m.state)[0].clone(),
                state_checksum_extras(&m.state)[1].clone(),
                ("signature", state_signature(&m.signature)),
            ]),
            None,
        ),
        Message::SnapshotPart(m) => (
            J::Obj(vec![
                ("blockId", J::hex(&m.blockId)),
                ("db", J::Num(m.db as u64)),
                ("lowKey", J::hex(&m.lowKey)),
                ("highKey", J::hex(&m.highKey)),
                ("rows", J::Num(m.rows.len() as u64)),
            ]),
            None,
        ),
        Message::SnapshotVerify(m) => (
            J::Obj(vec![
                ("blockId", J::hex(&m.blockId)),
                ("serviceRoot", J::hex(&m.hash.serviceRoot)),
                ("nativeRoot", J::hex(&m.hash.nativeRoot)),
                state_checksum_extras(&m.hash)[0].clone(),
                state_checksum_extras(&m.hash)[1].clone(),
                (
                    "signatures",
                    J::Arr(m.signatures.iter().map(state_signature).collect()),
                ),
            ]),
            None,
        ),
        Message::WasmProducer(m) => {
            let (v, s) = signed(m);
            (
                J::Obj(vec![
                    ("data", J::hex(&v.data)),
                    ("producer", J::account(v.producer)),
                    ("signer", claim(&v.signer)),
                ]),
                s,
            )
        }
    }
}

fn service_fields(message: &ServiceMessage) -> J {
    match message {
        ServiceMessage::Id(m) => J::Obj(vec![
            ("nodeId", J::str(m.nodeId.to_string())),
            ("connectionId", J::str(m.connectionId.to_string())),
        ]),
        ServiceMessage::DuplicateConnection(m) => J::Obj(vec![
            ("connectionId", J::str(m.connectionId.to_string())),
            ("secure", J::Bool(m.secure)),
        ]),
        ServiceMessage::Hostnames(m) => J::Obj(vec![(
            "hosts",
            J::Arr(
                m.hosts
                    .iter()
                    .map(|h| J::str(h.to_str().unwrap()))
                    .collect(),
            ),
        )]),
        ServiceMessage::CheckDuplicates(_) => J::Obj(vec![]),
    }
}

/// The members of a state checksum that a chain may not have
/// (`StateChecksum::eventsRoots`, `headDelta`): each `null` when absent.
pub fn state_checksum_extras(state: &psibase::StateChecksum) -> [(&'static str, J); 2] {
    [
        (
            "eventsRoots",
            state.eventsRoots.as_ref().map_or(J::Null, |r| {
                J::Obj(vec![
                    ("events1", J::hex(&r.events1)),
                    ("events2", J::hex(&r.events2)),
                    ("events3", J::hex(&r.events3)),
                ])
            }),
        ),
        (
            "headDelta",
            state.headDelta.as_ref().map_or(J::Null, |d| {
                J::Obj(vec![("id", J::hex(&d.id)), ("size", J::Num(d.size))])
            }),
        ),
    ]
}

/// Decodes a frame the way a node does: the content of a routing envelope
/// through the native table whatever its type, anything else by its type
/// (below 64 native, the rest the `x-peers` service's).
pub fn decode(frame: &[u8], enveloped: bool) -> Decoded {
    let native = |message: Message| {
        let (fields, signed) = native_fields(&message);
        assert_eq!(message.is_signed(), signed.is_some());
        Decoded {
            message: message.name(),
            type_: message.type_(),
            log: message.to_log_string(),
            encoded: message.encode(),
            fields,
            signed,
        }
    };
    if enveloped {
        return native(decode_native(frame).unwrap().unwrap());
    }
    match decode_frame(frame).unwrap() {
        Frame::Native(message) => native(message),
        Frame::Service(message) => Decoded {
            message: message.name(),
            type_: message.type_(),
            log: String::new(),
            encoded: message.encode(),
            fields: service_fields(&message),
            signed: None,
        },
        Frame::Ignored(type_) => panic!("type {} ignored", type_),
    }
}

/// The DER prefix of a SubjectPublicKeyInfo holding a compressed secp256k1
/// point: SEQUENCE { SEQUENCE { id-ecPublicKey, secp256k1 }, BIT STRING }.
const K1_SPKI_PREFIX: [u8; 23] = [
    0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
    0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
];

/// Verifies a signature the C++ node's software prover made for the
/// `verify-k1` service: ECDSA over secp256k1 of the SHA-256 of `data`, as
/// 64 bytes `r || s`; the claim's `rawData` is the key's
/// SubjectPublicKeyInfo. `None` when the claim is of another kind.
pub fn verify_k1(claim: &Claim, data: &[u8], signature: &[u8]) -> Option<bool> {
    verify_k1_for(
        AccountNumber::from_exact("verify-k1").unwrap(),
        claim,
        data,
        signature,
    )
}

pub fn verify_captured_k1(claim: &Claim, data: &[u8], signature: &[u8]) -> Option<bool> {
    verify_k1_for(captured_account("verify-k1"), claim, data, signature)
}

fn verify_k1_for(
    service: AccountNumber,
    claim: &Claim,
    data: &[u8],
    signature: &[u8],
) -> Option<bool> {
    if claim.service != service
        || claim.rawData.len() != 56
        || claim.rawData[..23] != K1_SPKI_PREFIX
        || signature.len() != 64
    {
        return None;
    }
    let Ok(key) = secp256k1::PublicKey::from_slice(&claim.rawData[23..]) else {
        return Some(false);
    };
    let Ok(sig) = secp256k1::ecdsa::Signature::from_compact(signature) else {
        return Some(false);
    };
    let digest: Checksum256 = sha256(data);
    let message = secp256k1::Message::from_slice(&digest).unwrap();
    Some(
        secp256k1::SECP256K1
            .verify_ecdsa(&message, &sig, &key)
            .is_ok(),
    )
}
