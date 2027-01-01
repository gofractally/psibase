//! THE MAKER OF `doc/consensus/vectors/inclusion-proof.json`: the proof
//! that a transaction is in a block (gofractally/psibase#3278), on blocks
//! put together here by hand.
//!
//! Every value of every step is built here from the rule's text, with
//! SHA-256 and nothing else of the tree: the leaves, the nodes and each
//! step of the fold are hashed in this file, and none of it is asked of the
//! library's tree. Only two things are the library's: the packing of a
//! header and of the record, and a block's id. `tests/inclusion_proof.rs`
//! is the file's reader, and it makes nothing of what it expects.
//!
//! ONE REFUSED CASE HAS A HEADER THE LIBRARY DOES NOT PACK: a claim of its
//! consensus record has a longer fixed part, which a transaction's reader
//! takes and a header's does not (doc/consensus/header-v2.md, L3). Its
//! bytes are the format's packer's too, of the same records declared here
//! with one member more in that claim (`longer`).
//!
//! The file is this test's text, and the test requires the file to be it:
//!
//! ```sh
//! PSIBASE_WRITE_INCLUSION_PROOF_VECTORS=1 cargo test --offline --locked -p psibase --test inclusion_proof_vectors
//! ```
//!
//! A CASE WITH A CONSENSUS RECORD names the code of a producer's claims by
//! the 32 bytes of its hash (doc/consensus/claims-build.md, H.2), and its
//! record keeps the claims rule (5.2): `services` lists the code of both
//! kinds of key, a producer's `auth` names the first, and its `finality`
//! and the record's `aggregateFinality` name the second.
#![allow(non_snake_case)]

use psibase::{
    block_id, sha256, AccountNumber, BftConsensus, BlockHeader, BlockHeaderAuthAccount, BlockTime,
    CftConsensus, Checksum256, Claim, Consensus, ConsensusData, DeltaSetRef, InclusionProof,
    Producer, StateDeltaRef,
};

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../doc/consensus/vectors/inclusion-proof.json")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_of(text: &str) -> Checksum256 {
    sha256(text.as_bytes())
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// The half of a range of leaves that is its left node, and the node's
/// level: the largest power of two that is less than the range.
fn split(a: u32, b: u32) -> (u32, u32) {
    let (mut k, mut level) = (1, 1);
    while k * 2 < b - a {
        k *= 2;
        level += 1;
    }
    (k, level)
}

/// The tree of the rule's text over the leaves [a, b), plainly.
fn plain_tree(previous: &Checksum256, leaves: &[Checksum256], a: u32, b: u32) -> Vec<u8> {
    if b - a == 1 {
        return leaves[a as usize].to_vec();
    }
    let (k, level) = split(a, b);
    let mut pre = vec![0x01];
    pre.extend_from_slice(&previous[..]);
    put32(&mut pre, level);
    put32(&mut pre, a >> level);
    pre.extend_from_slice(&plain_tree(previous, leaves, a, a + k));
    pre.extend_from_slice(&plain_tree(previous, leaves, a + k, b));
    sha256(&pre)[..16].to_vec()
}

/// One step of a fold, as a reader makes it: the node over what it has.
struct FoldStep {
    level: u32,
    index: u32,
    /// What the reader has is the node's left.
    left: bool,
    other: Vec<u8>,
    value: Vec<u8>,
}

/// A block of `count` transactions, with or without the two sections, and
/// everything about the transaction at `place`.
struct Case {
    name: String,
    header: BlockHeader,
    header_bytes: Vec<u8>,
    block_id: Checksum256,
    transaction_id: Checksum256,
    subjective: Vec<Vec<u8>>,
    subjective_list: Vec<u8>,
    leaf: Checksum256,
    steps: Vec<FoldStep>,
    root: Vec<u8>,
    proof_hash: Checksum256,
    trx_preimage: Vec<u8>,
    expected: InclusionProof,
}

fn transaction_of(i: u32) -> Vec<u8> {
    // (any bytes do: the tree takes a transaction's id, not its form)
    format!("transaction {i}").into_bytes()
}

fn subjective_of(i: u32) -> Vec<Vec<u8>> {
    // 20 bytes, as a billed transaction has, and for some another item
    let billed: Vec<u8> = (0..20u32).map(|j| (i * 7 + j) as u8).collect();
    let mut result = vec![billed];
    if i % 3 == 1 {
        result.push(vec![b'x', i as u8]);
    }
    result
}

/// The optional members a header can have. `authCode` is never in the
/// bytes that are hashed, so never in a proof's header. `deploymentRoot`
/// is in every header (a block without it is no block), so it is no shape
/// of its own: `make_case` sets it in all of them.
#[derive(Clone, Copy, PartialEq)]
enum Header {
    /// `previousDelta` where the count is odd, as the first cases
    Plain,
    /// `newConsensus`: producers of the CFT kind, one with a finality key
    Producers,
    /// `newConsensus`: the BFT alternative
    Bft,
    /// `newConsensus` with `aggregateFinality`
    Aggregate,
    /// `deltaSet` alone
    DeltaSet,
    /// `previousDelta` and `deltaSet`
    Deltas,
    /// `newConsensus`, `previousDelta` and `deltaSet`
    All,
}

/// The hash of the code that checks a producer's signature, and of the
/// code that checks its finality key: both listed by the record.
fn signature_code() -> Checksum256 {
    hash_of("code")
}
fn finality_code() -> Checksum256 {
    hash_of("finality code")
}

fn consensus_of(shape: Header) -> Consensus {
    let producers = vec![
        Producer {
            name: account("alice"),
            auth: Claim {
                verifier: signature_code(),
                rawData: vec![1, 2, 3],
            },
            finality: None,
        },
        Producer {
            name: account("bob"),
            auth: Claim {
                verifier: signature_code(),
                rawData: vec![4, 5],
            },
            finality: Some(Claim {
                verifier: finality_code(),
                rawData: vec![6, 7, 8, 9],
            }),
        },
    ];
    let listed = |name: &str, codeHash: Checksum256| BlockHeaderAuthAccount {
        codeNum: account(name),
        codeHash,
        vmType: 0,
        vmVersion: 0,
    };
    let mut services = vec![
        listed("verify-sig", signature_code()),
        listed("verify-bls", finality_code()),
    ];
    services.sort_by_key(|entry| entry.codeNum.value);
    Consensus {
        data: if shape == Header::Bft {
            ConsensusData::BftConsensus(BftConsensus { producers })
        } else {
            ConsensusData::CftConsensus(CftConsensus { producers })
        },
        services,
        wasmConfig: Default::default(),
        aggregateFinality: (shape == Header::Aggregate || shape == Header::All).then(finality_code),
    }
}

/// `list(v)`: the number of items in four bytes, then each item after its
/// length in four, low byte first. What a leaf hashes of the subjective
/// data.
fn counted_list(items: &[Vec<u8>]) -> Vec<u8> {
    let mut list = Vec::new();
    put32(&mut list, items.len() as u32);
    for item in items {
        put32(&mut list, item.len() as u32);
        list.extend_from_slice(item);
    }
    list
}

fn make_case(name: &str, count: u32, place: u32, sections: bool, shape: Header) -> Case {
    let block_num = 0x0102_0304 + count;
    let has_consensus = matches!(
        shape,
        Header::Producers | Header::Bft | Header::Aggregate | Header::All
    );
    let has_previous_delta = if shape == Header::Plain {
        count % 2 == 1
    } else {
        shape == Header::Deltas || shape == Header::All
    };
    let mut header = BlockHeader {
        previous: hash_of(&format!("the block before {name}")),
        blockNum: block_num,
        time: BlockTime::from_ticks(1_900_000_000),
        producer: account("prod"),
        term: 7,
        commitNum: block_num - 2,
        consensusState: hash_of("consensus"),
        trxHash: [0; 32].into(),
        eventMerkleRoot: hash_of("events"),
        newConsensus: has_consensus.then(|| consensus_of(shape)),
        // (never in the hashed bytes; the members after it are, so that
        // the place of authCode is in them and holds nothing)
        authCode: None,
        previousDelta: has_previous_delta.then(|| StateDeltaRef {
            id: hash_of("delta"),
            size: 4096,
        }),
        deltaSet: matches!(shape, Header::DeltaSet | Header::Deltas | Header::All).then(|| {
            DeltaSetRef {
                through: block_num - 3,
                id: hash_of("delta set"),
            }
        }),
        // Every block's header has the root of the deployment tree. Here
        // it is the hash of a text and the root of no tree: a proof says
        // which block a transaction is in, and its reader checks the root
        // against nothing (it is 32 of the bytes the block's id is the
        // hash of).
        deploymentRoot: Some(hash_of("deployment root")),
    };
    let proof_hash = hash_of(&format!("proofs of {name}"));

    let mut leaves: Vec<Checksum256> = Vec::new();
    let mut at_place = None;
    for i in 0..count {
        let trx = transaction_of(i);
        let subjective = subjective_of(i);
        let list = counted_list(&subjective);
        let mut pre = vec![0x00];
        pre.extend_from_slice(&sha256(&trx)[..]);
        pre.extend_from_slice(&sha256(&list)[..]);
        leaves.push(sha256(&pre));
        if i == place {
            at_place = Some((sha256(&trx), subjective, list, sha256(&pre)));
        }
    }
    let (transaction_id, subjective, subjective_list, leaf) = at_place.unwrap();
    if sections {
        leaves.push(sha256(b"\x02failed"));
        leaves.push(sha256(b"\x03commits"));
    }
    let n = leaves.len() as u32;
    let root = plain_tree(&header.previous, &leaves, 0, n);

    // The fold, from the leaf up: walk down to the leaf, then back
    let mut steps = Vec::new();
    let (mut a, mut b) = (0, n);
    while b - a > 1 {
        let (k, level) = split(a, b);
        let left = place < a + k;
        steps.push(FoldStep {
            level,
            index: a >> level,
            left,
            other: if left {
                plain_tree(&header.previous, &leaves, a + k, b)
            } else {
                plain_tree(&header.previous, &leaves, a, a + k)
            },
            value: plain_tree(&header.previous, &leaves, a, b),
        });
        if left {
            b = a + k;
        } else {
            a += k;
        }
    }
    steps.reverse();

    let trx_preimage = [&root[..], &proof_hash[..]].concat();
    header.trxHash = sha256(&trx_preimage);
    let header_bytes = psio::to_pssz(&header);
    let expected = InclusionProof {
        place,
        leaves: n,
        subjective: subjective.clone(),
        siblings: steps.iter().flat_map(|step| step.other.clone()).collect(),
        proofHash: proof_hash,
        header: header_bytes.clone(),
    };
    Case {
        name: name.to_string(),
        block_id: block_id(&header),
        header,
        header_bytes,
        transaction_id,
        subjective,
        subjective_list,
        leaf,
        steps,
        root,
        proof_hash,
        trx_preimage,
        expected,
    }
}

const THE_REFUSED_ARE_OF: &str = "the middle of five (an odd number of leaves)";

fn cases() -> Vec<Case> {
    use Header::*;
    [
        ("the only transaction of its block", 1, 0, false, Plain),
        ("the second of two", 2, 1, false, Plain),
        (THE_REFUSED_ARE_OF, 5, 2, false, Plain),
        ("the last of seven", 7, 6, false, Plain),
        ("the first of nine (the longest path)", 9, 0, false, Plain),
        ("the last of nine (a path of one hash)", 9, 8, false, Plain),
        (
            "the only transaction, with both sections after it",
            1,
            0,
            true,
            Plain,
        ),
        (
            "the fourth of six, with both sections after them",
            6,
            3,
            true,
            Plain,
        ),
        // larger trees: an index above 0 above the second level
        ("place 37 of 40", 40, 37, false, Plain),
        (
            "place 20 of 33 (just past a power of two)",
            33,
            20,
            false,
            Plain,
        ),
        ("the last of 33 (a path of one hash)", 33, 32, false, Plain),
        ("the first of 33 (the longest path)", 33, 0, false, Plain),
        // every optional member a hashed header can have
        (
            "header with new producers, one with a finality key",
            3,
            1,
            false,
            Producers,
        ),
        (
            "header with new producers of the BFT kind",
            3,
            2,
            false,
            Bft,
        ),
        (
            "header with new producers and aggregateFinality",
            4,
            0,
            false,
            Aggregate,
        ),
        ("header with deltaSet alone", 4, 3, false, DeltaSet),
        (
            "header with previousDelta and deltaSet",
            2,
            0,
            false,
            Deltas,
        ),
        (
            "header with newConsensus, previousDelta and deltaSet",
            5,
            4,
            true,
            All,
        ),
    ]
    .into_iter()
    .map(|(name, count, place, sections, shape)| make_case(name, count, place, sections, shape))
    .collect()
}

/// The record's packing, written out. The fixed part is 52 bytes: place,
/// leaves, where the subjective data begins, where the path begins,
/// proofHash, where the header begins (each "where" counted from the
/// record's first byte). Then the three in that order, with nothing
/// between them. No length leads the record: it is declared never to
/// change. A list of byte lists is, for each item, le32 of where it begins
/// (counted from the list's first byte), then the items.
const RECORD_FIXED: u32 = 52;

fn list_by_hand(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 4 * items.len() as u32;
    for item in items {
        put32(&mut out, at);
        at += item.len() as u32;
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn packed_by_hand(proof: &InclusionProof) -> Vec<u8> {
    let list = list_by_hand(&proof.subjective);
    let mut out = Vec::new();
    put32(&mut out, proof.place);
    put32(&mut out, proof.leaves);
    put32(&mut out, RECORD_FIXED);
    put32(&mut out, RECORD_FIXED + list.len() as u32);
    out.extend_from_slice(&proof.proofHash[..]);
    put32(
        &mut out,
        RECORD_FIXED + (list.len() + proof.siblings.len()) as u32,
    );
    out.extend_from_slice(&list);
    out.extend_from_slice(&proof.siblings);
    out.extend_from_slice(&proof.header);
    out
}

fn set32(bytes: &mut [u8], at: usize, v: u32) {
    bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// One more in the four bytes at `at`.
fn one_more(bytes: &mut [u8], at: usize) {
    let v = get32(bytes, at);
    set32(bytes, at, v + 1);
}

/// The header and its records down to a producer's finality claim, as the
/// library declares them, with THE TYPE OF THAT ONE CLAIM LEFT OPEN.
/// `plain` has the library's claim there, and is held to the library's own
/// packing of a header. `longer` has a claim with one member more, and is
/// how the header of the last refused case is made: every length and
/// every offset around that claim is the packer's own.
macro_rules! header_with_finality_claim {
    ($family:ident, $claim:ty) => {
        mod $family {
            use super::*;

            #[derive(psio::PsszPack)]
            pub struct Producer {
                pub name: AccountNumber,
                pub auth: Claim,
                pub finality: Option<$claim>,
            }
            #[derive(psio::PsszPack)]
            pub struct Producers {
                pub producers: Vec<Producer>,
            }
            #[derive(psio::PsszPack)]
            pub enum Data {
                CftConsensus(Producers),
                BftConsensus(Producers),
            }
            #[derive(psio::PsszPack)]
            pub struct Record {
                pub data: Data,
                pub services: Vec<BlockHeaderAuthAccount>,
                pub wasmConfig: psibase::BlockHeaderWasmConfig,
                pub aggregateFinality: Option<Checksum256>,
            }
            #[derive(psio::PsszPack)]
            pub struct PackedHeader {
                pub previous: Checksum256,
                pub blockNum: u32,
                pub time: BlockTime,
                pub producer: AccountNumber,
                pub term: u32,
                pub commitNum: u32,
                pub consensusState: Checksum256,
                pub trxHash: Checksum256,
                pub eventMerkleRoot: Checksum256,
                pub newConsensus: Option<Record>,
                pub authCode: Option<Vec<psibase::BlockHeaderCode>>,
                pub previousDelta: Option<StateDeltaRef>,
                pub deltaSet: Option<DeltaSetRef>,
                pub deploymentRoot: Option<Checksum256>,
            }

            /// The library's header, with each finality claim as `claim`
            /// makes it.
            pub fn of(header: &BlockHeader, claim: impl Fn(&Claim) -> $claim) -> PackedHeader {
                let producers = |producers: &Vec<psibase::Producer>| Producers {
                    producers: producers
                        .iter()
                        .map(|producer| Producer {
                            name: producer.name,
                            auth: producer.auth.clone(),
                            finality: producer.finality.as_ref().map(&claim),
                        })
                        .collect(),
                };
                PackedHeader {
                    previous: header.previous,
                    blockNum: header.blockNum,
                    time: header.time,
                    producer: header.producer,
                    term: header.term,
                    commitNum: header.commitNum,
                    consensusState: header.consensusState,
                    trxHash: header.trxHash,
                    eventMerkleRoot: header.eventMerkleRoot,
                    newConsensus: header.newConsensus.as_ref().map(|record| Record {
                        data: match &record.data {
                            ConsensusData::CftConsensus(cft) => {
                                Data::CftConsensus(producers(&cft.producers))
                            }
                            ConsensusData::BftConsensus(bft) => {
                                Data::BftConsensus(producers(&bft.producers))
                            }
                        },
                        services: record.services.clone(),
                        wasmConfig: record.wasmConfig.clone(),
                        aggregateFinality: record.aggregateFinality,
                    }),
                    authCode: header.authCode.clone(),
                    previousDelta: header.previousDelta.clone(),
                    deltaSet: header.deltaSet.clone(),
                    deploymentRoot: header.deploymentRoot,
                }
            }
        }
    };
}

/// A claim as a program would pack it whose claim had one member more: a
/// fixed part of 40 where a claim's is 36.
#[derive(psio::PsszPack)]
pub struct LongerClaim {
    verifier: Checksum256,
    rawData: Vec<u8>,
    more: Vec<u8>,
}

header_with_finality_claim!(plain, Claim);
header_with_finality_claim!(longer, LongerClaim);

const THE_LONGER_CLAIM_IS_OF: &str = "header with new producers, one with a finality key";

/// THE PROOF OF A CASE WITH A CONSENSUS RECORD, WITH ONE CLAIM OF THAT
/// RECORD IN A LONGER FORM, and the id of those bytes. The claim is the
/// record's one finality claim: 40, the 32 bytes, 40, 44 and its four
/// bytes of rawData, where it was 36, the 32 bytes, 36 and the four
/// bytes. The second place names nothing, at the claim's end, and nothing
/// of rawData is lost. A TRANSACTION's claim of this shape is taken
/// (`takenLonger` of signed-transaction.json: "a fixed part of 40, places
/// 40 and 42 (the end)"). A header is held to exactness
/// (doc/consensus/header-v2.md, L3), and a proof's header is a header: so
/// the record is refused, though every hash of it holds. The id given
/// with it is the id of the bytes as they are: SHA-256 of them with the
/// block's number over the first four bytes. Nothing else of the proof is
/// changed, so nothing but exactness refuses it.
fn a_proof_whose_header_holds_a_longer_claim() -> (InclusionProof, Checksum256) {
    let c = make_case(THE_LONGER_CLAIM_IS_OF, 3, 1, false, Header::Producers);
    // The frame made here is the library's header: with the library's
    // claim it packs to the library's bytes.
    assert_eq!(
        hex(&psio::to_pssz(&plain::of(&c.header, Claim::clone))),
        hex(&c.header_bytes)
    );
    let bytes = psio::to_pssz(&longer::of(&c.header, |claim| LongerClaim {
        verifier: claim.verifier,
        rawData: claim.rawData.clone(),
        more: Vec::new(),
    }));
    // Four bytes more, and they are that one claim's: its fixed part says
    // 40, and a second place stands after the first.
    let claim_in = |code: Checksum256, fixed: u32, places: &[u32], raw: &[u8]| {
        let mut claim = fixed.to_le_bytes().to_vec();
        claim.extend_from_slice(&code[..]);
        for place in places {
            claim.extend_from_slice(&place.to_le_bytes());
        }
        claim.extend_from_slice(raw);
        claim
    };
    let was = claim_in(finality_code(), 36, &[36], &[6, 7, 8, 9]);
    let is = claim_in(finality_code(), 40, &[40, 44], &[6, 7, 8, 9]);
    let count = |all: &[u8], part: &[u8]| all.windows(part.len()).filter(|w| *w == part).count();
    assert_eq!(bytes.len(), c.header_bytes.len() + 4);
    assert_eq!((count(&c.header_bytes, &was), count(&bytes, &was)), (1, 0));
    assert_eq!((count(&c.header_bytes, &is), count(&bytes, &is)), (0, 1));
    // (the two producers' `auth` are as they were)
    for auth in [
        claim_in(signature_code(), 36, &[36], &[1, 2, 3]),
        claim_in(signature_code(), 36, &[36], &[4, 5]),
    ] {
        assert_eq!(
            (count(&c.header_bytes, &auth), count(&bytes, &auth)),
            (1, 1)
        );
    }
    let mut id = sha256(&bytes);
    id[..4].copy_from_slice(&c.header.blockNum.to_be_bytes());
    let mut proof = c.expected.clone();
    proof.header = bytes;
    (proof, id)
}

/// Bytes that must not prove the transaction to be in the block.
struct Refused {
    name: &'static str,
    transaction_id: Checksum256,
    block_id: Checksum256,
    proof: InclusionProof,
    packed: Vec<u8>,
}

fn refused_cases() -> Vec<Refused> {
    let c = make_case(THE_REFUSED_ARE_OF, 5, 2, false, Header::Plain);
    let fixed = RECORD_FIXED as usize;
    let mut result = Vec::new();

    // The record changed, and packed after it
    let changed: [(&'static str, fn(&mut Refused, &Case)); 10] = [
        ("one bit of the path changed", |r, _| {
            r.proof.siblings[40] ^= 1
        }),
        ("another place", |r, _| r.proof.place = 3),
        ("what it was billed changed", |r, _| {
            r.proof.subjective[0][0] ^= 1
        }),
        ("another number of leaves", |r, _| r.proof.leaves = 6),
        ("another transaction's id", |r, _| r.transaction_id[31] ^= 1),
        ("another hash of the proofs", |r, _| {
            r.proof.proofHash[0] ^= 1
        }),
        ("one bit of the header changed", |r, _| {
            r.proof.header[41] ^= 1
        }),
        ("a byte too few in the path", |r, _| {
            r.proof.siblings.pop();
        }),
        ("the id of another block", |r, _| r.block_id[31] ^= 1),
        // The header is the hashed one: with the code of auth services,
        // even an empty list of it, it is another byte string
        ("a header that has authCode, an empty list", |r, c| {
            let mut with = c.header.clone();
            with.authCode = Some(Vec::new());
            r.proof.header = psio::to_pssz(&with);
        }),
    ];
    for (name, change) in changed {
        let mut r = Refused {
            name,
            transaction_id: c.transaction_id,
            block_id: c.block_id,
            proof: c.expected.clone(),
            packed: Vec::new(),
        };
        change(&mut r, &c);
        r.packed = packed_by_hand(&r.proof);
        result.push(r);
    }

    // Not exactly the record's packing: the record's own bytes, changed
    // after they were packed
    let list_bytes = (get32(&packed_by_hand(&c.expected), 12) - RECORD_FIXED) as usize;
    let mut add_bytes = |name: &'static str, change: &dyn Fn(&mut Vec<u8>)| {
        let mut packed = packed_by_hand(&c.expected);
        change(&mut packed);
        result.push(Refused {
            name,
            transaction_id: c.transaction_id,
            block_id: c.block_id,
            proof: c.expected.clone(),
            packed,
        });
    };
    add_bytes("the older form: a length before the record", &|b| {
        b.splice(0..0, RECORD_FIXED.to_le_bytes());
    });
    add_bytes("a byte between the fixed part and the first member", &|b| {
        for at in [8, 12, 48] {
            one_more(b, at);
        }
        b.insert(fixed, 0);
    });
    add_bytes(
        "the path before the subjective data: offsets out of order",
        &|b| {
            let path = (get32(b, 48) - get32(b, 12)) as usize;
            let list: Vec<u8> = b.drain(fixed..fixed + list_bytes).collect();
            b.splice(fixed + path..fixed + path, list);
            set32(b, 12, RECORD_FIXED);
            set32(b, 8, RECORD_FIXED + path as u32);
        },
    );
    add_bytes("the header said to begin past the end", &|b| {
        let past_the_end = b.len() as u32 + 1;
        set32(b, 48, past_the_end);
    });
    add_bytes(
        "the subjective data's list with a byte between its offsets and its items",
        &|b| {
            let items = (get32(b, fixed) / 4) as usize;
            for i in 0..items {
                one_more(b, fixed + 4 * i);
            }
            b.insert(fixed + 4 * items, 0);
            for at in [12, 48] {
                one_more(b, at);
            }
        },
    );
    add_bytes(
        "a byte after the record, which is one more byte of the header",
        &|b| b.push(0),
    );
    add_bytes("cut one byte short", &|b| {
        b.pop();
    });
    add_bytes("the fixed part alone", &|b| b.truncate(fixed));
    add_bytes("no bytes", &|b| b.clear());

    // A header that is not exactly packed INSIDE its consensus record: of
    // another case, the one named in the name. Every hash of it holds.
    let of = make_case(THE_LONGER_CLAIM_IS_OF, 3, 1, false, Header::Producers);
    let (proof, block_id) = a_proof_whose_header_holds_a_longer_claim();
    result.push(Refused {
        name: "of the case `header with new producers, one with a finality key`: in the \
               header's record one claim has a fixed part of 40 where a claim's is 36, \
               and the id is of the header's bytes as they are given",
        transaction_id: of.transaction_id,
        block_id,
        packed: packed_by_hand(&proof),
        proof,
    });
    result
}

const ABOUT: &str = "The proof that a transaction is in a block (gofractally/psibase#3278). \
Written by rust/psibase/tests/inclusion_proof_vectors.rs, which hashes every leaf, \
node and step by hand; a header and the record are packed by the format's packer. \
Hashes and bytes are lower-case hex. `packed` is the PSSZ of the \
record { place: u32, leaves: u32, subjective: list of byte lists, siblings: bytes, \
proofHash: 32 bytes, header: bytes }, which is declared never to change: no length \
leads it, its fixed part is 52 bytes, and a reader refuses bytes that are not \
exactly this packing (the cases of `refused` from the eleventh on). `header` is the \
block's header as it is hashed, exactly packed and without authCode; EXACTLY PACKED \
REACHES INTO ITS CONSENSUS RECORD: the last case of `refused` is a proof of another \
case with one claim of the record in the longer form that a transaction's reader \
takes (a fixed part of 40), and it is refused though every hash of it holds. Every header here has \
deploymentRoot, as every block's has: the same 32 bytes in all of them, \
SHA-256('deployment root'), the root of no tree; a reader of a proof checks it \
against nothing. A reader: leaf = SHA-256(00, transactionId, \
SHA-256(subjectiveList)); for each step, value = the first 16 bytes of SHA-256(01, \
previous, le32(level), le32(index), left, right), where what it has is on `side` and \
`other` is the other one; the last value (or the leaf, with no step) is the root; \
trxHash = SHA-256(trxPreimage) = SHA-256(root, proofHash) must be the header's; the \
block's id is SHA-256(header) with the block's number, high byte first, over its \
first four bytes.";

/// The file's text, byte for byte.
fn vectors_text() -> String {
    use std::fmt::Write;
    let text = |s: &str| format!("\"{s}\"");
    let mut out = String::new();
    out += "{\n";
    writeln!(out, " \"about\": {},", text(ABOUT)).unwrap();
    out += " \"proves\": [\n";
    let all = cases();
    for (i, c) in all.iter().enumerate() {
        out += "  {\n";
        writeln!(out, "   \"name\": {},", text(&c.name)).unwrap();
        writeln!(
            out,
            "   \"transactionId\": {},",
            text(&hex(&c.transaction_id[..]))
        )
        .unwrap();
        writeln!(out, "   \"blockId\": {},", text(&hex(&c.block_id[..]))).unwrap();
        writeln!(
            out,
            "   \"packed\": {},",
            text(&hex(&psio::to_pssz(&c.expected)))
        )
        .unwrap();
        writeln!(out, "   \"place\": {},", c.expected.place).unwrap();
        writeln!(out, "   \"leaves\": {},", c.expected.leaves).unwrap();
        let subjective: Vec<String> = c.subjective.iter().map(|item| text(&hex(item))).collect();
        writeln!(out, "   \"subjective\": [{}],", subjective.join(", ")).unwrap();
        writeln!(
            out,
            "   \"siblings\": {},",
            text(&hex(&c.expected.siblings))
        )
        .unwrap();
        writeln!(out, "   \"proofHash\": {},", text(&hex(&c.proof_hash[..]))).unwrap();
        writeln!(out, "   \"header\": {},", text(&hex(&c.header_bytes))).unwrap();
        writeln!(
            out,
            "   \"headerPrevious\": {},",
            text(&hex(&c.header.previous[..]))
        )
        .unwrap();
        writeln!(out, "   \"headerBlockNum\": {},", c.header.blockNum).unwrap();
        writeln!(
            out,
            "   \"headerTrxHash\": {},",
            text(&hex(&c.header.trxHash[..]))
        )
        .unwrap();
        writeln!(
            out,
            "   \"subjectiveList\": {},",
            text(&hex(&c.subjective_list))
        )
        .unwrap();
        writeln!(
            out,
            "   \"subjectiveHash\": {},",
            text(&hex(&sha256(&c.subjective_list)[..]))
        )
        .unwrap();
        writeln!(out, "   \"leaf\": {},", text(&hex(&c.leaf[..]))).unwrap();
        let steps: Vec<String> = c
            .steps
            .iter()
            .map(|s| {
                format!(
                    "{{\"level\": {}, \"index\": {}, \"side\": {}, \"other\": {}, \"value\": {}}}",
                    s.level,
                    s.index,
                    text(if s.left { "left" } else { "right" }),
                    text(&hex(&s.other)),
                    text(&hex(&s.value)),
                )
            })
            .collect();
        writeln!(out, "   \"steps\": [{}],", steps.join(",\n             ")).unwrap();
        writeln!(out, "   \"root\": {},", text(&hex(&c.root))).unwrap();
        writeln!(out, "   \"trxPreimage\": {}", text(&hex(&c.trx_preimage))).unwrap();
        writeln!(out, "  }}{}", if i + 1 < all.len() { "," } else { "" }).unwrap();
    }
    out += " ],\n";
    out += " \"refused\": [\n";
    let refused = refused_cases();
    for (i, r) in refused.iter().enumerate() {
        writeln!(
            out,
            "  {{\"name\": {},\n   \"transactionId\": {},\n   \"blockId\": {},\n   \"packed\": {}}}{}",
            text(r.name),
            text(&hex(&r.transaction_id[..])),
            text(&hex(&r.block_id[..])),
            text(&hex(&r.packed)),
            if i + 1 < refused.len() { "," } else { "" }
        )
        .unwrap();
    }
    out += " ]\n}\n";
    out
}

/// The file is what this test writes: told to write, it writes; and either
/// way the file is held to the text made here.
#[test]
fn the_vector_file_of_inclusion_proofs_is_what_this_test_writes() {
    let made = vectors_text();
    if std::env::var_os("PSIBASE_WRITE_INCLUSION_PROOF_VECTORS").is_some() {
        std::fs::write(path(), &made).unwrap();
    }
    let file = std::fs::read_to_string(path()).unwrap();
    assert!(
        file == made,
        "doc/consensus/vectors/inclusion-proof.json is not what this test writes: run with \
         PSIBASE_WRITE_INCLUSION_PROOF_VECTORS=1 and read what changed"
    );
}

/// What is written holds together by the maker's own hand: the record the
/// library packs is the record packed here byte by byte, the block's id is
/// the hash of the header's bytes under the block's number, and a record
/// that is changed and packed again is another byte string.
#[test]
fn every_case_is_the_record_packed_by_hand() {
    let all = cases();
    assert_eq!(all.len(), 18);
    for c in &all {
        assert_eq!(
            hex(&psio::to_pssz(&c.expected)),
            hex(&packed_by_hand(&c.expected)),
            "{}",
            c.name
        );
        let mut id = sha256(&c.header_bytes);
        id[..4].copy_from_slice(&c.header.blockNum.to_be_bytes());
        assert_eq!(hex(&c.block_id[..]), hex(&id[..]), "{}", c.name);
        assert_eq!(
            c.expected.siblings.len(),
            c.steps.iter().map(|s| s.other.len()).sum::<usize>()
        );
    }
    let refused = refused_cases();
    assert_eq!(refused.len(), 20);
    let whole = all.iter().find(|c| c.name == THE_REFUSED_ARE_OF).unwrap();
    let whole_packed = packed_by_hand(&whole.expected);
    for r in &refused {
        assert!(
            r.packed != whole_packed
                || r.transaction_id != whole.transaction_id
                || r.block_id != whole.block_id,
            "{}: nothing was changed",
            r.name
        );
        // (the record is carried so that a case can be read here; the
        // file gives its bytes alone)
        let _ = &r.proof;
    }
}

/// A CONSENSUS RECORD OF THE FILE KEEPS THE CLAIMS RULE: every producer's
/// `auth`, every `finality` and `aggregateFinality` names code the same
/// record lists, by all 32 bytes of its hash, and no 32 bytes of the record
/// that name code are zero. Four cases have a record.
#[test]
fn a_record_of_the_file_names_only_code_it_lists() {
    let mut records = 0;
    for c in cases() {
        let Some(record) = &c.header.newConsensus else {
            continue;
        };
        records += 1;
        let producers = match &record.data {
            ConsensusData::CftConsensus(cft) => &cft.producers,
            ConsensusData::BftConsensus(bft) => &bft.producers,
        };
        let mut named: Vec<Checksum256> = Vec::new();
        for producer in producers {
            named.push(producer.auth.verifier);
            named.extend(producer.finality.iter().map(|claim| claim.verifier));
        }
        named.extend(record.aggregateFinality);
        for hash in named {
            assert!(
                record.listed(&hash).is_some(),
                "{}: {} is listed by no entry",
                c.name,
                hex(&hash[..])
            );
        }
    }
    assert_eq!(records, 4);
}
