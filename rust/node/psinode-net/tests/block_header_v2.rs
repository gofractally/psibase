//! `doc/consensus/vectors/block-header-v2.json`: the block header with
//! `trxHash` and `previousDelta`, the bytes its id is the hash of, and the
//! id, for each combination of its optional members
//! (`doc/consensus/header-v2.md`).
//!
//! `refused`: bytes that are not a header at all, by exactness alone.
//!
//! The file is made here from fixed values:
//!
//! ```sh
//! PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1 cargo test --offline --locked -p psinode-net --test block_header_v2
//! ```
//!
//! Without the variable the test reads the file, requires it to be what
//! the fixed values give, and holds every case to the id rule from the
//! file's bytes alone.
#![allow(non_snake_case)]

use psibase::{
    block_id, sha256, AccountNumber, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode,
    BlockInfo, BlockTime, CftConsensus, Claim, Consensus, ConsensusData, Producer, StateDeltaRef,
};
use serde_json::{json, Value};

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/block-header-v2.json")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// The hash of the code the record lists: what the producer's claim
/// names, all 32 bytes of it (doc/consensus/claims-build.md, 5.2), and the
/// hash of the code `auth_code` carries.
fn listed_code() -> psibase::Checksum256 {
    sha256(b"psibase header v2 vector code")
}

fn new_consensus() -> Consensus {
    Consensus {
        data: ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("prod"),
                auth: Claim {
                    verifier: listed_code(),
                    rawData: vec![0xa1, 0xa2, 0xa3],
                },
                finality: None,
            }],
        }),
        services: vec![BlockHeaderAuthAccount {
            codeNum: account("verify-sig"),
            codeHash: listed_code(),
            vmType: 0,
            vmVersion: 0,
        }],
        wasmConfig: Default::default(),
        aggregateFinality: None,
    }
}

fn auth_code() -> Vec<BlockHeaderCode> {
    vec![BlockHeaderCode {
        vmType: 0,
        vmVersion: 0,
        code: b"psibase header v2 vector code".to_vec(),
    }]
}

fn previous_delta() -> StateDeltaRef {
    StateDeltaRef {
        id: sha256(b"psibase header v2 vector delta"),
        size: 0x0102_0304_0506,
    }
}

/// The cases: a name, and which of `newConsensus`, `authCode` and
/// `previousDelta` the header has. The first has the members of a chain's
/// first block (block 2); the others are block 7 and differ in nothing
/// but these members.
const CASES: [(&str, bool, bool, bool); 7] = [
    ("neither", false, false, false),
    ("authCode", false, true, false),
    ("previousDelta", false, false, true),
    ("both", false, true, true),
    ("newConsensus", true, false, false),
    ("newConsensusAndPreviousDelta", true, false, true),
    ("all", true, true, true),
];

fn header_of(name: &str, consensus: bool, code: bool, delta: bool) -> BlockHeader {
    let first = name == "neither";
    BlockHeader {
        previous: if first {
            [0; 32].into()
        } else {
            let mut id = sha256(b"psibase header v2 vector");
            id[..4].copy_from_slice(&6u32.to_be_bytes());
            id
        },
        blockNum: if first { 2 } else { 7 },
        time: BlockTime::from_ticks(1_800_000_000),
        producer: account("prod"),
        term: if first { 0 } else { 3 },
        commitNum: if first { 0 } else { 5 },
        consensusState: sha256(b"psibase header v2 vector consensus"),
        // (of a block without transactions: no root, and the hash of no
        // proofs; doc/consensus/block-sections.md, section 2)
        trxHash: sha256(&sha256(b"")[..]),
        // (of the block before. A chain's first block commits to an empty state
        // and no events: two roots of 20 zero bytes;
        // doc/consensus/provable-state.md, section 4)
        merkleRoot: if first {
            sha256(&[&[0x55][..], &[0; 40]].concat())
        } else {
            merkle_root()
        },
        newConsensus: consensus.then(new_consensus),
        authCode: code.then(auth_code),
        previousDelta: delta.then(previous_delta),
        deltaSet: None,
    }
}

/// The packed header with more places after its own: each of `extra` is
/// the bytes of one more place (none: a place that holds nothing). What a
/// writer that knew more members would make, or one that left the place
/// of an absent last member in.
fn with_places(packed: &[u8], extra: &[&[u8]]) -> Vec<u8> {
    let le32 = |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap()) as usize;
    let fixed = le32(0);
    let more = 4 * extra.len();
    let mut out = ((fixed + more) as u32).to_le_bytes().to_vec();
    // the fixed members, then the offsets there are, each that much later
    out.extend_from_slice(&packed[4..4 + 152]);
    for at in (4 + 152..4 + fixed).step_by(4) {
        out.extend_from_slice(&((le32(at) + more) as u32).to_le_bytes());
    }
    let mut end = packed.len() - 4 + more;
    for place in extra {
        out.extend_from_slice(&(end as u32).to_le_bytes());
        end += place.len();
    }
    out.extend_from_slice(&packed[4 + fixed..]);
    for place in extra {
        out.extend_from_slice(place);
    }
    out
}

/// Bytes that are NOT taken as a header (doc/consensus/header-v2.md, L3):
/// (name, what they are, the header they are made from: its bytes and the
/// places added). Written by hand; nothing here asks the node.
fn refused_forms() -> Vec<(&'static str, &'static str, Vec<u8>, Vec<u8>)> {
    let three = psio::to_pssz(&header_of("previousDelta", false, false, true));
    let four = psio::to_pssz(&header_with_a_delta_set());
    let none = psio::to_pssz(&header_of("neither", false, false, false));
    let form = |name, what, base: &Vec<u8>, extra: &[&[u8]]| {
        (name, what, base.clone(), with_places(base, extra))
    };
    let longer_claim = a_header_whose_claim_has_a_longer_fixed_part();
    vec![
        form("fourPlacesFourthEmpty",
             "the header `previousDelta` with four places: the fourth (deltaSet) holds nothing, and a member that is absent at the end has no place",
             &three, &[b""]),
        // A fifth place is a member no node knows.
        form("fivePlacesLastTwoEmpty",
             "the header `previousDelta` with five places: the fourth (deltaSet) and the unknown fifth hold nothing",
             &three, &[b"", b""]),
        form("unknownFifthAfterAnEmptyFourth",
             "the same, the fifth holds the one byte 2a",
             &three, &[b"", b"\x2a"]),
        form("unknownFifthHoldsANumber",
             "the same, the fifth holds the number 7 in four bytes",
             &three, &[b"", &[7, 0, 0, 0]]),
        form("unknownFifthHolds32Bytes",
             "the same, the fifth holds 32 bytes: the header as it was when a deployment root had that place",
             &three, &[b"", &[0x44; 32]]),
        form("unknownFifthHoldsANumberAfterDeltaSet",
             "the header `deltaSet` with a fifth place that holds the number 7 in four bytes",
             &four, &[&[7, 0, 0, 0]]),
        form("unknownFifthHolds32BytesAfterDeltaSet",
             "the same, the fifth holds 32 bytes",
             &four, &[&[0x44; 32]]),
        form("fifthEmptyAfterDeltaSet",
             "the same with a fifth place that holds nothing",
             &four, &[b""]),
        form("onePlaceEmpty",
             "the header `neither` with one place (newConsensus) that holds nothing",
             &none, &[b""]),
        // A claim inside a header is held to exactness with the header.
        ("producersClaimWithALongerFixedPart",
         "the header `newConsensus` whose producer's claim has a fixed part of 40 where a claim's is 36: one place more, which names nothing at the claim's end (the claim is 40, the 32 bytes, 40, 43, rawData). Every length and offset around the claim is the right one, and a reader that skips reads the same header. A TRANSACTION's claim of this shape is taken (signed-transaction.json, `takenLonger`); a header is held to exactness (L3), and this is refused",
         longer_claim.0, longer_claim.1),
    ]
}

/// The header and the records down to a producer's claim, as the library
/// declares them, with the claim's type left open. `plain` has the
/// library's claim, and is held to the library's own packing of a header;
/// `longer` has a claim with one member more, and is how the bytes of the
/// refused form `producersClaimWithALongerFixedPart` are made: every length
/// and every offset around the claim is the packer's own.
macro_rules! header_with_claim {
    ($family:ident, $claim:ty) => {
        mod $family {
            use super::*;

            #[derive(psio::PsszPack)]
            pub struct Producer {
                pub name: AccountNumber,
                pub auth: $claim,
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
                pub aggregateFinality: Option<psibase::Checksum256>,
            }
            #[derive(psio::PsszPack)]
            pub struct Header {
                pub previous: psibase::Checksum256,
                pub blockNum: u32,
                pub time: BlockTime,
                pub producer: AccountNumber,
                pub term: u32,
                pub commitNum: u32,
                pub consensusState: psibase::Checksum256,
                pub trxHash: psibase::Checksum256,
                pub merkleRoot: psibase::Checksum256,
                pub newConsensus: Option<Record>,
                pub authCode: Option<Vec<BlockHeaderCode>>,
                pub previousDelta: Option<StateDeltaRef>,
                pub deltaSet: Option<psibase::DeltaSetRef>,
            }

            /// The library's header, with each claim as `claim` makes it.
            pub fn of(header: &BlockHeader, claim: impl Fn(&Claim) -> $claim) -> Header {
                let producers = |producers: &Vec<psibase::Producer>| Producers {
                    producers: producers
                        .iter()
                        .map(|producer| Producer {
                            name: producer.name,
                            auth: claim(&producer.auth),
                            finality: producer.finality.as_ref().map(&claim),
                        })
                        .collect(),
                };
                Header {
                    previous: header.previous,
                    blockNum: header.blockNum,
                    time: header.time,
                    producer: header.producer,
                    term: header.term,
                    commitNum: header.commitNum,
                    consensusState: header.consensusState,
                    trxHash: header.trxHash,
                    merkleRoot: header.merkleRoot,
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
                }
            }
        }
    };
}

/// A claim as a program would pack it whose claim had one member more: a
/// fixed part of 40 where a claim's is 36.
#[derive(psio::PsszPack)]
pub struct LongerClaim {
    verifier: psibase::Checksum256,
    rawData: Vec<u8>,
    more: Vec<u8>,
}

header_with_claim!(plain, Claim);
header_with_claim!(longer, LongerClaim);

/// THE HEADER `newConsensus` WHOSE PRODUCER'S CLAIM HAS A LONGER FIXED PART,
/// and the header it is made from. The claim is 40, the 32 bytes, 40, 43,
/// and its three bytes of rawData: the second place names nothing, at the
/// claim's end, and nothing of rawData is lost. A TRANSACTION's claim of
/// this shape is taken (`takenLonger` of signed-transaction.json: "a fixed
/// part of 40, places 40 and 42 (the end)"); a header is held to exactness
/// (doc/consensus/header-v2.md, L3), so here it is refused.
fn a_header_whose_claim_has_a_longer_fixed_part() -> (Vec<u8>, Vec<u8>) {
    let header = header_of("newConsensus", true, false, false);
    let of = psio::to_pssz(&header);
    // The frame made here is the library's header: with the library's
    // claim it packs to the library's bytes.
    assert_eq!(
        hex(&psio::to_pssz(&plain::of(&header, Claim::clone))),
        hex(&of)
    );
    let bytes = psio::to_pssz(&longer::of(&header, |claim| LongerClaim {
        verifier: claim.verifier,
        rawData: claim.rawData.clone(),
        more: Vec::new(),
    }));
    // Four bytes more, and they are the claim's: its fixed part says 40,
    // and a second place stands after the first.
    let claim_in = |fixed: u32, places: &[u32]| {
        let mut claim = fixed.to_le_bytes().to_vec();
        claim.extend_from_slice(&listed_code()[..]);
        for place in places {
            claim.extend_from_slice(&place.to_le_bytes());
        }
        claim.extend_from_slice(&[0xa1, 0xa2, 0xa3]);
        claim
    };
    let (was, is) = (claim_in(36, &[36]), claim_in(40, &[40, 43]));
    let at = |all: &[u8], part: &[u8]| all.windows(part.len()).position(|w| w == part);
    assert_eq!(bytes.len(), of.len() + 4);
    assert!(at(&of, &was).is_some() && at(&bytes, &was).is_none());
    assert!(at(&bytes, &is).is_some());
    (of, bytes)
}

fn delta_set() -> psibase::DeltaSetRef {
    psibase::DeltaSetRef {
        through: 255,
        id: sha256(b"psibase header v2 vector delta set"),
    }
}

fn merkle_root() -> psibase::Checksum256 {
    sha256(b"psibase header v2 vector merkle root")
}

/// The header `previousDelta` that names a delta set too: the case
/// `deltaSet`, with every place but `newConsensus` and `authCode` in use.
fn header_with_a_delta_set() -> BlockHeader {
    BlockHeader {
        deltaSet: Some(delta_set()),
        ..header_of("deltaSet", false, false, true)
    }
}

/// A case of the file: the header's members, its bytes, the bytes its id
/// is the hash of, and the id.
fn case(name: &str, header: &BlockHeader) -> Value {
    let mut without_code = header.clone();
    without_code.authCode = None;
    let hashed = psio::to_pssz(&without_code);
    let mut id = sha256(&hashed);
    id[..4].copy_from_slice(&header.blockNum.to_be_bytes());
    json!({
        "name": name,
        "blockNum": header.blockNum,
        "hasNewConsensus": header.newConsensus.is_some(),
        "hasAuthCode": header.authCode.is_some(),
        "hasPreviousDelta": header.previousDelta.is_some(),
        "hasDeltaSet": header.deltaSet.is_some(),
        "members": {
            "previous": hex(&header.previous[..]),
            "blockNum": header.blockNum,
            "timeSeconds": header.time.ticks(),
            "producer": header.producer.to_string(),
            "term": header.term,
            "commitNum": header.commitNum,
            "consensusState": hex(&header.consensusState[..]),
            "trxHash": hex(&header.trxHash[..]),
            "merkleRoot": hex(&header.merkleRoot[..]),
            "newConsensus": header.newConsensus.as_ref().map(|c| hex(&psio::to_pssz(c))),
            "authCode": header.authCode.as_ref().map(|codes| codes
                .iter()
                .map(|c| json!({"vmType": c.vmType, "vmVersion": c.vmVersion, "code": hex(&c.code)}))
                .collect::<Vec<_>>()),
            "previousDelta": header.previousDelta.map(|d| json!({"id": hex(&d.id[..]), "size": d.size})),
            "deltaSet": header.deltaSet.map(|d| json!({"through": d.through, "id": hex(&d.id[..])})),
        },
        "header": hex(&psio::to_pssz(header)),
        "hashed": hex(&hashed),
        "id": hex(&id[..]),
    })
}

fn made() -> Value {
    let mut cases: Vec<Value> = CASES
        .iter()
        .map(|&(name, consensus, code, delta)| case(name, &header_of(name, consensus, code, delta)))
        .collect();
    cases.push(case("deltaSet", &header_with_a_delta_set()));
    json!({
        "comment": "doc/consensus/header-v2.md. header: the PSSZ of the BlockHeader. hashed: the PSSZ of the same header with authCode absent and every other member kept (previousDelta and deltaSet too). id: SHA-256(hashed) with blockNum, most significant byte first, over its first four bytes. members.newConsensus is the PSSZ of the Consensus (one CFT producer `prod`, one service verify-sig, the default wasmConfig, no aggregateFinality; the producer's claim names the code of that service by the 32 bytes of its hash, with rawData a1a2a3). Made by rust/node/psinode-net/tests/block_header_v2.rs.",
        "cases": cases,
        "refusedNote": "L3 of doc/consensus/header-v2.md: bytes are a header only if they are exactly the packing of the header read from them. Each of `refused` is NOT a header: a node that is given it, as a header or inside a block, a record or a proof, refuses it before it takes any hash. `of` is the packed header it was made from by adding places. A fifth place is a member no node knows. The last form adds its place INSIDE the header, in a producer's claim of `newConsensus`: a claim in a header is exact with the header, though a transaction's claim of that shape is taken (signed-transaction.json, `takenLonger`). `aReaderThatSkipsReadsIt`: whether a PSSZ reader that skips places it does not know (psio's plain decode) reads these bytes, and then it reads the header `of`: two byte strings for one header, which is why they are refused. That member is a fact about such a reader, not a rule. `why` is the Rust node's text and is not consensus.",
        "refused": refused_forms().into_iter().map(|(name, what, of, bytes)| {
            let skipped = psio::from_pssz::<BlockHeader>(&bytes).ok();
            json!({
                "name": name,
                "what": what,
                "of": hex(&of),
                "bytes": hex(&bytes),
                "aReaderThatSkipsReadsIt": skipped.is_some(),
                "why": psibase::header_without_auth_code(&bytes).err().map(|e| e.0),
            })
        }).collect::<Vec<_>>(),
    })
}

#[test]
fn headers_and_their_ids_are_as_the_vectors_say() {
    if std::env::var_os("PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    assert_eq!(
        file,
        made(),
        "run with PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1"
    );

    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), CASES.len() + 1);
    let field = |case: &Value, name: &str| unhex(case[name].as_str().unwrap());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let header_bytes = field(case, "header");
        let hashed = field(case, "hashed");
        let id = field(case, "id");

        // The id rule, from the file's bytes alone.
        let block_num = case["blockNum"].as_u64().unwrap() as u32;
        let mut expected = sha256(&hashed);
        expected[..4].copy_from_slice(&block_num.to_be_bytes());
        assert_eq!(id, expected[..], "{name}");

        // The header reads back, and packs to the same bytes.
        let header: BlockHeader = psio::from_pssz(&header_bytes).unwrap();
        assert_eq!(psio::to_pssz(&header), header_bytes, "{name}");
        assert_eq!(header.blockNum, block_num, "{name}");
        assert_eq!(
            header.newConsensus.is_some(),
            case["hasNewConsensus"].as_bool().unwrap(),
            "{name}"
        );
        assert_eq!(
            header.authCode.is_some(),
            case["hasAuthCode"].as_bool().unwrap(),
            "{name}"
        );
        assert_eq!(
            header.previousDelta.is_some(),
            case["hasPreviousDelta"].as_bool().unwrap(),
            "{name}"
        );
        assert_eq!(
            header.deltaSet.is_some(),
            case["hasDeltaSet"].as_bool().unwrap(),
            "{name}"
        );
        // merkleRoot is the last 32 bytes of the fixed members, and it is
        // in the id: with another the id is another.
        assert_eq!(header_bytes[4 + 120..4 + 152], header.merkleRoot[..]);
        assert_eq!(
            unhex(case["members"]["merkleRoot"].as_str().unwrap()),
            header.merkleRoot.to_vec(),
            "{name}"
        );
        let mut other = header.clone();
        other.merkleRoot[31] ^= 1;
        assert_ne!(block_id(&other).to_vec(), id, "{name}");

        // What is hashed is the header without authCode and nothing else
        // changed: previousDelta stays.
        let read: BlockHeader = psio::from_pssz(&hashed).unwrap();
        assert!(read.authCode.is_none(), "{name}");
        let mut without_code = header.clone();
        without_code.authCode = None;
        assert_eq!(read, without_code, "{name}");
        assert_eq!(read.previousDelta, header.previousDelta, "{name}");
        assert_eq!(read.deltaSet, header.deltaSet, "{name}");
        if header.authCode.is_none() {
            assert_eq!(hashed, header_bytes, "{name}");
        } else {
            assert_ne!(hashed, header_bytes, "{name}");
        }

        // The node's functions.
        assert_eq!(block_id(&header).to_vec(), id, "{name}");
        assert_eq!(
            BlockInfo::new(header.clone()).blockId.to_vec(),
            id,
            "{name}"
        );
        assert_eq!(block_id(&without_code).to_vec(), id, "{name}");
    }

    let by_name = |name: &str| cases.iter().find(|c| c["name"] == name).unwrap();
    // authCode is not in the id; previousDelta and newConsensus are.
    assert_eq!(by_name("both")["id"], by_name("previousDelta")["id"]);
    assert_eq!(
        by_name("both")["hashed"],
        by_name("previousDelta")["header"]
    );
    assert_eq!(
        by_name("all")["id"],
        by_name("newConsensusAndPreviousDelta")["id"]
    );
    assert_ne!(by_name("authCode")["id"], by_name("both")["id"]);
    assert_ne!(
        by_name("previousDelta")["id"],
        by_name("newConsensusAndPreviousDelta")["id"]
    );
    assert_ne!(
        by_name("newConsensus")["id"],
        by_name("newConsensusAndPreviousDelta")["id"]
    );

    // A header with neither trailing optional has the bytes of a header
    // from before previousDelta existed: nothing of the members is there.
    let neither = field(by_name("neither"), "header");
    let fixed = u32::from_le_bytes(neither[..4].try_into().unwrap()) as usize;
    assert_eq!(neither.len(), 4 + fixed);
    // previous 32, blockNum 4, time 4, producer 8, term 4, commitNum 4,
    // consensusState 32, trxHash 32, merkleRoot 32
    assert_eq!(fixed, 152);
    // trxHash is where trxMerkleRoot was: 32 bytes from byte 88 of the
    // fixed part (byte 92 of the packed header).
    assert_eq!(
        neither[4 + 88..4 + 120],
        unhex(by_name("neither")["members"]["trxHash"].as_str().unwrap())[..]
    );
    // previousDelta present: three offsets more in the fixed part, and the
    // 40 bytes of the reference (id, then size least significant first)
    // are the header's last.
    let delta = field(by_name("previousDelta"), "header");
    let fixed = u32::from_le_bytes(delta[..4].try_into().unwrap()) as usize;
    assert_eq!(fixed, 152 + 12);
    let reference = previous_delta();
    let mut tail = reference.id.to_vec();
    tail.extend_from_slice(&reference.size.to_le_bytes());
    assert_eq!(delta[delta.len() - 40..], tail[..]);
    let both = field(by_name("both"), "header");
    assert_eq!(both[both.len() - 40..], tail[..]);
}

/// L3: the forms of `refused` are not headers. The file says so; the node
/// is held to it at each function that takes a header's bytes.
#[test]
fn bytes_that_are_not_exactly_a_packed_header_are_refused() {
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    let refused = file["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 10);
    let mut skipped = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for form in refused {
        let name = form["name"].as_str().unwrap();
        assert!(names.insert(name), "{name}: twice");
        let bytes = unhex(form["bytes"].as_str().unwrap());
        let of = unhex(form["of"].as_str().unwrap());
        assert_ne!(bytes, of, "{name}");
        // The header it was made from is one.
        let header: BlockHeader = psibase::exact_pssz(&of).unwrap();
        assert!(psibase::header_without_auth_code(&of).is_ok(), "{name}");
        // The form is not: no bytes to hash, no id, no header.
        let why = form["why"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: the file says no refusal"));
        assert_eq!(
            psibase::header_without_auth_code(&bytes).err().map(|e| e.0),
            Some(why),
            "{name}"
        );
        assert!(psibase::packed_header_block_id(&bytes).is_err(), "{name}");
        assert!(
            psibase::exact_pssz::<BlockHeader>(&bytes).is_err(),
            "{name}"
        );
        // What makes it dangerous: a reader that skips reads the same
        // header from other bytes, whose hash is another.
        if form["aReaderThatSkipsReadsIt"].as_bool().unwrap() {
            skipped.push(name);
            let read: BlockHeader = psio::from_pssz(&bytes).unwrap();
            assert_eq!(read, header, "{name}");
            assert_ne!(sha256(&bytes), sha256(&psio::to_pssz(&read)), "{name}");
            // The exact reader's own words for bytes a plain reader takes.
            assert_eq!(
                psibase::exact_pssz::<BlockHeader>(&bytes)
                    .unwrap_err()
                    .message(),
                "its bytes are not exactly the packing of what they hold",
                "{name}"
            );
        } else {
            assert!(psio::from_pssz::<BlockHeader>(&bytes).is_err(), "{name}");
        }
    }
    // The forms with a fifth place, which nobody knows, are the ones a
    // plain reader takes. The fourth is that of deltaSet: such a reader
    // knows it and does not take an empty one at the end. WHICH they are
    // is written here and not left to the
    // file: the file's member is what a plain reader did when the file
    // was made, and the loop above holds today's reader to the file. A
    // plain reader that came to take other forms, with the file made
    // again, would pass the loop; it does not pass this. The last is
    // the claim with a longer fixed part inside a record: a plain reader
    // takes it as it takes such a claim in a transaction.
    assert_eq!(
        skipped,
        [
            "fivePlacesLastTwoEmpty",
            "unknownFifthAfterAnEmptyFourth",
            "unknownFifthHoldsANumber",
            "unknownFifthHolds32Bytes",
            "unknownFifthHoldsANumberAfterDeltaSet",
            "unknownFifthHolds32BytesAfterDeltaSet",
            "fifthEmptyAfterDeltaSet",
            "producersClaimWithALongerFixedPart",
        ]
    );
}

/// What the rule costs on a block of 1,000 transactions (a transfer's
/// size, one signature each): the block is read, packed again and
/// compared, against read alone. Printed; `--ignored --nocapture`.
#[test]
#[ignore]
fn the_cost_of_exactness_on_a_block_of_a_thousand_transactions() {
    use psibase::{Action, Block, MethodNumber, SignedBlock, Transaction};
    let transaction = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender: account("alice"),
            service: account("tokens"),
            method: MethodNumber::from("credit"),
            rawData: vec![7; 48],
        }],
        claims: vec![psibase::Claim {
            verifier: listed_code(),
            rawData: vec![3; 91],
        }],
    };
    let mut block = Block {
        header: header_of("previousDelta", false, false, true),
        transactions: (0..1000)
            .map(|_| psio::pssz::Nested::new(&transaction).unwrap())
            .collect(),
        subjectiveData: vec![Vec::new(); 1000],
        proofs: Some(vec![vec![vec![5u8; 64]]; 1000]),
        ..Default::default()
    };
    block.proofHash = psibase::proof_hash(block.proofs.as_ref().unwrap());
    block.header.trxHash = psibase::trx_hash(&block).unwrap();
    let packed = psio::to_pssz(&SignedBlock {
        block,
        signature: vec![1; 64],
        auxConsensusData: None,
    });
    let rounds = 200;
    let time = |f: &dyn Fn()| {
        let start = std::time::Instant::now();
        for _ in 0..rounds {
            f();
        }
        start.elapsed().as_secs_f64() / rounds as f64 * 1e6
    };
    let read = time(&|| {
        drop(std::hint::black_box(
            psio::from_pssz::<SignedBlock>(&packed).unwrap(),
        ))
    });
    let exact = time(&|| {
        drop(std::hint::black_box(
            psibase::exact_pssz::<SignedBlock>(&packed).unwrap(),
        ))
    });
    let hash = time(&|| {
        let _ = std::hint::black_box(sha256(&packed));
    });
    println!(
        "a block of 1,000 transactions, {} bytes: read {read:.0} us, read and held to its packing {exact:.0} us (+{:.0} us); sha256 of its bytes for scale {hash:.0} us",
        packed.len(),
        exact - read
    );
}

/// A packed record with one more place after its own, as a later program
/// that knew one more member would pack it. `offsets`: where in the fixed
/// part the record's own offsets lie (each is four bytes later then).
fn with_a_place(packed: &[u8], offsets: &[usize], tail: &[u8]) -> Vec<u8> {
    let fixed = u32::from_le_bytes(packed[..4].try_into().unwrap()) as usize;
    let mut out = ((fixed + 4) as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&packed[4..4 + fixed]);
    for &at in offsets {
        assert!(at + 4 <= fixed);
        let n = u32::from_le_bytes(out[4 + at..8 + at].try_into().unwrap()) + 4;
        out[4 + at..8 + at].copy_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(&((packed.len() - 4 + 4) as u32).to_le_bytes());
    out.extend_from_slice(&packed[4 + fixed..]);
    out.extend_from_slice(tail);
    out
}

/// L3 around the header: a block, a signed block and peer messages with a
/// place no node knows after their own, holding a number, bytes or
/// nothing. A reader that skips reads each as the object without the
/// place; the node refuses each, and a message with such an object inside
/// is refused whole (one function reads every native message).
#[test]
fn a_block_a_signed_block_and_a_message_with_a_place_nobody_knows_are_refused() {
    use psibase::{Block, SignedBlock};
    use psinode_net::{BlockMessage, Message, PrepareMessage};
    let tails: [(&str, &[u8]); 3] = [
        ("a number", &[7, 0, 0, 0]),
        ("bytes", &[1, 1, 2, 3, 4]),
        ("nothing", &[]),
    ];
    let header = header_of("previousDelta", false, false, true);
    // (every member the node knows is there, so that the place added is
    // one it does not know)
    let block = Block {
        header,
        proofs: Some(Vec::new()),
        failedEvents: Some(vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        deltaCommits: Some(vec![psibase::DeltaCommit {
            producer: account("prod"),
            through: 255,
            commit: sha256(b"a commit"),
            proof: vec![9, 8, 7],
        }]),
        ..Default::default()
    };
    let signed = SignedBlock {
        block: block.clone(),
        signature: vec![1, 2, 3],
        auxConsensusData: Some(vec![9]),
    };
    let packed_block = psio::to_pssz(&block);
    let packed_signed = psio::to_pssz(&signed);
    // the offsets of a Block: header, transactions, subjectiveData, then
    // proofHash (32 bytes), then the places there are
    let fixed = |packed: &[u8]| u32::from_le_bytes(packed[..4].try_into().unwrap()) as usize;
    let block_offsets: Vec<usize> = [0, 4, 8]
        .into_iter()
        .chain((44..fixed(&packed_block)).step_by(4))
        .collect();
    // of a SignedBlock: block, signature, auxConsensusData
    let signed_offsets: Vec<usize> = (0..fixed(&packed_signed)).step_by(4).collect();
    let frame = |type_: u8, body: &[u8]| {
        let mut out = vec![type_];
        out.extend_from_slice(body);
        out
    };
    let refused_frame = |f: &[u8], what: &str| {
        assert!(
            matches!(
                psinode_net::decode_frame(f),
                Err(psinode_net::DecodeError::Malformed { .. })
            ),
            "{what}"
        );
    };
    let block_message = Message::Block(BlockMessage {
        block: psio::pssz::Nested::new(&signed).unwrap(),
    })
    .encode();
    assert_eq!(block_message[0], 34);
    let prepare = PrepareMessage {
        block_id: sha256(b"a block"),
        producer: account("prod"),
        signer: psibase::Claim {
            verifier: listed_code(),
            rawData: vec![0xa1, 0xa2],
        },
    };
    let prepare_body = psio::to_pssz(&prepare);
    let mut count = 0;
    for (name, tail) in tails {
        // a Block
        let bytes = with_a_place(&packed_block, &block_offsets, tail);
        assert_eq!(
            psio::from_pssz::<Block>(&bytes).unwrap(),
            block,
            "a block, {name}"
        );
        assert!(
            psibase::exact_pssz::<Block>(&bytes).is_err(),
            "a block, {name}"
        );
        // a SignedBlock, and one whose Block has the place
        let outer = with_a_place(&packed_signed, &signed_offsets, tail);
        let inner = psio::to_pssz(&SignedBlock {
            block: block.clone(),
            ..signed.clone()
        });
        assert_eq!(inner, packed_signed);
        for (what, bytes) in [("a signed block", &outer)] {
            assert_eq!(
                psio::from_pssz::<SignedBlock>(bytes).unwrap(),
                signed,
                "{what}, {name}"
            );
            assert!(
                psibase::exact_pssz::<SignedBlock>(bytes).is_err(),
                "{what}, {name}"
            );
            // (Message 34 carries the signed block as bytes, so that its
            // id is of them: the message is read, and `ForkDb::insert`
            // holds those bytes to their packing, with this function.)
            count += 1;
        }
        // message 34 itself with the place
        refused_frame(
            &frame(34, &with_a_place(&block_message[1..], &[0], tail)),
            &format!("message 34, {name}"),
        );
        // a prepare (38), which travels as bytes with a signature over
        // them: block_id 32, producer 8, then the offset of signer. The
        // frame is read; the message inside is not taken.
        let bytes = with_a_place(&prepare_body, &[40], tail);
        assert_eq!(
            psio::from_pssz::<PrepareMessage>(&bytes).unwrap(),
            prepare,
            "a prepare, {name}"
        );
        let signed_message = psinode_net::SignedMessage::<PrepareMessage> {
            data: psio::pssz::Nested::unchecked(bytes),
            signature: vec![5; 64],
        };
        assert!(signed_message.unpack().is_err(), "message 38, {name}");
        // (and as it is packed it is the message)
        assert_eq!(
            psinode_net::SignedMessage::new(&prepare, vec![5; 64])
                .unpack()
                .unwrap(),
            prepare
        );
        count += 3;
    }
    assert!(psinode_net::decode_frame(&block_message).is_ok());
    assert_eq!(count, 12);
}
