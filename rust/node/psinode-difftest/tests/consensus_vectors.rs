//! Writes and checks `doc/consensus/vectors/consensus-finality.json`: what
//! the two members that say how finality is proved (`Producer::finality`,
//! `Consensus::aggregateFinality`, gofractally/psibase#2399) do to the bytes
//! and the hashes of a consensus and of a block header. The C++ reader is
//! `libraries/net/test/test_vectors.cpp`.
//!
//! The point of the file: a consensus without the two members has the bytes,
//! the consensus state and the block id that it had before they existed. It
//! is shown here against the declarations as they were (`before`, below),
//! which this test keeps for that purpose, and pinned in the file for both
//! languages.
//!
//! Run with `PSIBASE_WRITE_CONSENSUS_VECTORS=1` to rewrite the file.
#![allow(non_snake_case)]

#[path = "../../psinode-net/tests/vectors/mod.rs"]
mod vectors;

use psibase::*;
use vectors::{bls, hex, unhex, J};

/// The declarations as they were before the two members existed.
mod before {
    use psibase::*;

    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct Producer {
        pub name: AccountNumber,
        pub auth: Claim,
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct CftConsensus {
        pub producers: Vec<Producer>,
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct BftConsensus {
        pub producers: Vec<Producer>,
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub enum ConsensusData {
        CftConsensus(CftConsensus),
        BftConsensus(BftConsensus),
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct Consensus {
        pub data: ConsensusData,
        pub services: Vec<BlockHeaderAuthAccount>,
        pub wasmConfig: BlockHeaderWasmConfig,
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct PendingConsensus {
        pub consensus: Consensus,
        pub blockNum: BlockNum,
    }
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct JointConsensus {
        pub current: Consensus,
        pub next: Option<PendingConsensus>,
    }

    pub fn consensus(c: &psibase::Consensus) -> Consensus {
        assert!(c.aggregateFinality.is_none());
        let producers = |list: &[psibase::Producer]| -> Vec<Producer> {
            list.iter()
                .map(|p| {
                    assert!(p.finality.is_none());
                    Producer {
                        name: p.name,
                        auth: p.auth.clone(),
                    }
                })
                .collect()
        };
        Consensus {
            data: match &c.data {
                psibase::ConsensusData::CftConsensus(c) => {
                    ConsensusData::CftConsensus(CftConsensus {
                        producers: producers(&c.producers),
                    })
                }
                psibase::ConsensusData::BftConsensus(c) => {
                    ConsensusData::BftConsensus(BftConsensus {
                        producers: producers(&c.producers),
                    })
                }
            },
            services: c.services.clone(),
            wasmConfig: c.wasmConfig.clone(),
        }
    }
}

struct Case {
    name: &'static str,
    /// (name, has a finality key)
    producers: Vec<(&'static str, bool)>,
    bft: bool,
    aggregate: bool,
    /// A change of consensus is pending, to the same consensus, from this block
    pending: Option<BlockNum>,
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// The hash that stands for the code of the verify service of each case.
fn k1_code() -> Checksum256 {
    sha256(b"psibase consensus vector: code of verify-k1")
}

/// A producer's block key: 33 bytes that stand for one (nothing verifies it)
fn auth(name: &str) -> Claim {
    let mut key =
        sha256(format!("psibase consensus vector: block key of {}", name).as_bytes()).to_vec();
    key.insert(0, 0x02);
    Claim {
        verifier: k1_code(),
        rawData: key.into(),
    }
}

fn finality(name: &str) -> Claim {
    Claim {
        verifier: vectors::bls_code(),
        rawData: bls::public(&bls::secret(name)).to_vec().into(),
    }
}

/// The verify services of a case: the code its block keys are under, and
/// the code its finality keys are under where it has any. EVERY CLAIM OF A
/// CASE NAMES CODE OF THE CASE'S OWN LIST (header-v2.md, L5): no case is a
/// consensus a node refuses.
fn services_of(case: &Case) -> Vec<BlockHeaderAuthAccount> {
    let entry = |name: &str, code: Checksum256| BlockHeaderAuthAccount {
        codeNum: account(name),
        codeHash: code,
        vmType: 0,
        vmVersion: 0,
    };
    let mut services = vec![entry("verify-k1", k1_code())];
    if case.aggregate || case.producers.iter().any(|(_, key)| *key) {
        services.push(entry("verify-bls", vectors::bls_code()));
    }
    services.sort_by_key(|service| service.codeNum);
    services
}

fn consensus_of(case: &Case) -> Consensus {
    let producers: Vec<Producer> = case
        .producers
        .iter()
        .map(|(name, key)| Producer {
            name: account(name),
            auth: auth(name),
            finality: key.then(|| finality(name)),
        })
        .collect();
    Consensus {
        data: if case.bft {
            ConsensusData::BftConsensus(BftConsensus { producers })
        } else {
            ConsensusData::CftConsensus(CftConsensus { producers })
        },
        services: services_of(case),
        wasmConfig: BlockHeaderWasmConfig::default(),
        aggregateFinality: case.aggregate.then(vectors::bls_code),
    }
}

fn joint_of(case: &Case, consensus: &Consensus) -> JointConsensus {
    JointConsensus {
        current: consensus.clone(),
        next: case.pending.map(|blockNum| PendingConsensus {
            consensus: consensus.clone(),
            blockNum,
        }),
    }
}

/// A header that starts this consensus and commits to the state.
fn header_of(consensus: &Consensus, state: Checksum256) -> BlockHeader {
    let mut previous = sha256(b"psibase consensus vector: previous block");
    previous[..4].copy_from_slice(&4u32.to_be_bytes());
    BlockHeader {
        previous,
        blockNum: 5,
        producer: account("a"),
        term: 3,
        commitNum: 2,
        consensusState: state,
        newConsensus: Some(consensus.clone()),
        ..Default::default()
    }
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "without the members",
            producers: vec![("a", false), ("b", false)],
            bft: true,
            aggregate: false,
            pending: None,
        },
        Case {
            name: "without the members, a change pending",
            producers: vec![("a", false), ("b", false), ("c", false)],
            bft: false,
            aggregate: false,
            pending: Some(4),
        },
        Case {
            name: "one producer with a finality key",
            producers: vec![("a", false), ("b", true)],
            bft: true,
            aggregate: false,
            pending: None,
        },
        Case {
            name: "finality by one aggregated signature",
            producers: vec![("a", true), ("b", true)],
            bft: true,
            aggregate: true,
            pending: None,
        },
        Case {
            name: "finality by one aggregated signature, a change pending",
            producers: vec![("a", true), ("b", true), ("c", true), ("d", true)],
            bft: true,
            aggregate: true,
            pending: Some(4),
        },
    ]
}

fn claim(c: &Claim) -> J {
    vectors::claim(c)
}

fn document() -> J {
    let mut out = Vec::new();
    let mut plain_state = None;
    for case in cases() {
        let consensus = consensus_of(&case);
        let joint = joint_of(&case, &consensus);
        let packed = psio::to_pssz(&consensus);
        let joint_packed = psio::to_pssz(&joint);
        let state = sha256(&joint_packed);
        let header = header_of(&consensus, state);
        let header_packed = psio::to_pssz(&header);
        let id = block_id(&header);

        // Read back and written again
        assert_eq!(
            psio::from_pssz::<Consensus>(&packed).unwrap(),
            consensus,
            "{}",
            case.name
        );
        assert_eq!(
            psio::to_pssz(&psio::from_pssz::<BlockHeader>(&header_packed).unwrap()),
            header_packed
        );

        let has_members = case.aggregate || case.producers.iter().any(|(_, key)| *key);
        if !has_members {
            // The same bytes, state and id as with the declarations as they were
            let old = before::consensus(&consensus);
            assert_eq!(psio::to_pssz(&old), packed, "{}", case.name);
            let old_joint = before::JointConsensus {
                current: old.clone(),
                next: case.pending.map(|blockNum| before::PendingConsensus {
                    consensus: old.clone(),
                    blockNum,
                }),
            };
            assert_eq!(psio::to_pssz(&old_joint), joint_packed, "{}", case.name);
            // And what was written before the members existed reads as a
            // consensus without them
            assert_eq!(
                psio::from_pssz::<Consensus>(&psio::to_pssz(&old)).unwrap(),
                consensus
            );
            if case.pending.is_none() {
                plain_state = Some(state);
            }
        } else {
            // The members are part of what the state and the id commit to
            assert_ne!(Some(state), plain_state, "{}", case.name);
        }

        out.push(J::Obj(vec![
            ("name", J::str(case.name)),
            ("algorithm", J::str(if case.bft { "bft" } else { "cft" })),
            (
                "producers",
                J::Arr(
                    producers_of(&consensus)
                        .iter()
                        .map(|p| {
                            J::Obj(vec![
                                ("name", J::account(p.name)),
                                ("auth", claim(&p.auth)),
                                ("finality", p.finality.as_ref().map_or(J::Null, claim)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "services",
                J::Arr(
                    consensus
                        .services
                        .iter()
                        .map(|s| {
                            J::Obj(vec![
                                ("codeNum", J::account(s.codeNum)),
                                ("codeHash", J::hex(&s.codeHash[..])),
                                ("vmType", J::Num(s.vmType as u64)),
                                ("vmVersion", J::Num(s.vmVersion as u64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "aggregateFinality",
                consensus
                    .aggregateFinality
                    .map_or(J::Null, |code| J::hex(&code[..])),
            ),
            (
                "pending",
                case.pending.map_or(J::Null, |n| J::Num(n as u64)),
            ),
            ("hasMembers", J::Bool(has_members)),
            ("consensus", J::hex(&packed)),
            ("jointConsensus", J::hex(&joint_packed)),
            ("consensusState", J::hex(&state[..])),
            (
                "header",
                J::Obj(vec![
                    ("previous", J::hex(&header.previous[..])),
                    ("blockNum", J::Num(header.blockNum as u64)),
                    ("producer", J::account(header.producer)),
                    ("term", J::Num(header.term as u64)),
                    ("commitNum", J::Num(header.commitNum as u64)),
                    ("packed", J::hex(&header_packed)),
                    ("blockId", J::hex(&id[..])),
                ]),
            ),
        ]));
    }
    J::Arr(out)
}

fn producers_of(consensus: &Consensus) -> &Vec<Producer> {
    match &consensus.data {
        ConsensusData::CftConsensus(c) => &c.producers,
        ConsensusData::BftConsensus(c) => &c.producers,
    }
}

#[test]
fn consensus_vectors_are_current() {
    let path = vectors::consensus_finality_path();
    let mut expected = String::new();
    document().write(0, &mut expected);
    expected.push('\n');
    if std::env::var_os("PSIBASE_WRITE_CONSENSUS_VECTORS").is_some() {
        std::fs::write(&path, &expected).unwrap();
        println!("wrote {}", path.display());
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text == expected,
        "{} is not what tests/consensus_vectors.rs gives; see doc/consensus/vectors/README.md",
        path.display()
    );
}

/// The file as a reader sees it: each consensus built from the members the
/// file lists, and compared with the bytes and hashes it pins.
#[test]
fn consensus_vectors_read() {
    let text = std::fs::read_to_string(vectors::consensus_finality_path()).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let hash_of = |v: &serde_json::Value| -> Checksum256 {
        unhex(v.as_str().expect("a hash is 64 hex digits"))
            .try_into()
            .expect("a hash is 32 bytes")
    };
    let claim_of = |v: &serde_json::Value| Claim {
        verifier: hash_of(&v["verifier"]),
        rawData: unhex(v["rawData"].as_str().unwrap()).into(),
    };
    let mut seen = 0;
    let mut without_its_code = 0;
    for case in doc.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let producers: Vec<Producer> = case["producers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Producer {
                name: account(p["name"].as_str().unwrap()),
                auth: claim_of(&p["auth"]),
                finality: (!p["finality"].is_null()).then(|| claim_of(&p["finality"])),
            })
            .collect();
        let consensus = Consensus {
            data: match case["algorithm"].as_str().unwrap() {
                "bft" => ConsensusData::BftConsensus(BftConsensus { producers }),
                "cft" => ConsensusData::CftConsensus(CftConsensus { producers }),
                other => panic!("{}", other),
            },
            services: case["services"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| BlockHeaderAuthAccount {
                    codeNum: account(s["codeNum"].as_str().unwrap()),
                    codeHash: unhex(s["codeHash"].as_str().unwrap()).try_into().unwrap(),
                    vmType: s["vmType"].as_u64().unwrap() as u8,
                    vmVersion: s["vmVersion"].as_u64().unwrap() as u8,
                })
                .collect(),
            wasmConfig: BlockHeaderWasmConfig::default(),
            aggregateFinality: (!case["aggregateFinality"].is_null())
                .then(|| hash_of(&case["aggregateFinality"])),
        };
        let packed = psio::to_pssz(&consensus);
        assert_eq!(
            hex(&packed),
            case["consensus"].as_str().unwrap(),
            "{}",
            name
        );
        assert_eq!(
            psio::from_pssz::<Consensus>(&packed).unwrap(),
            consensus,
            "{}",
            name
        );
        // NO CASE IS A CONSENSUS A NODE REFUSES: every claim of it names
        // code of its own list. The rule is the library's, and a node asks
        // it of a header's record by this call. And the rule sees the
        // case: without the entry of the code its finality keys are under,
        // the same consensus is refused.
        assert!(consensus.claims_are_listed(), "{}", name);
        if consensus.claimed_code().contains(&vectors::bls_code()) {
            let mut without = consensus.clone();
            without
                .services
                .retain(|service| service.codeHash != vectors::bls_code());
            assert_eq!(without.services.len() + 1, consensus.services.len());
            assert!(!without.claims_are_listed(), "{}", name);
            without_its_code += 1;
        }
        let joint = JointConsensus {
            current: consensus.clone(),
            next: case["pending"].as_u64().map(|n| PendingConsensus {
                consensus: consensus.clone(),
                blockNum: n as BlockNum,
            }),
        };
        let joint_packed = psio::to_pssz(&joint);
        assert_eq!(
            hex(&joint_packed),
            case["jointConsensus"].as_str().unwrap(),
            "{}",
            name
        );
        let state = sha256(&joint_packed);
        assert_eq!(
            hex(&state[..]),
            case["consensusState"].as_str().unwrap(),
            "{}",
            name
        );
        let h = &case["header"];
        let header = BlockHeader {
            previous: unhex(h["previous"].as_str().unwrap()).try_into().unwrap(),
            blockNum: h["blockNum"].as_u64().unwrap() as BlockNum,
            producer: account(h["producer"].as_str().unwrap()),
            term: h["term"].as_u64().unwrap() as TermNum,
            commitNum: h["commitNum"].as_u64().unwrap() as BlockNum,
            consensusState: state,
            newConsensus: Some(consensus.clone()),
            ..Default::default()
        };
        assert_eq!(
            hex(&psio::to_pssz(&header)),
            h["packed"].as_str().unwrap(),
            "{}",
            name
        );
        assert_eq!(
            hex(&block_id(&header)[..]),
            h["blockId"].as_str().unwrap(),
            "{}",
            name
        );
        let has_members = consensus.aggregateFinality.is_some()
            || producers_of(&consensus)
                .iter()
                .any(|p| p.finality.is_some());
        assert_eq!(
            has_members,
            case["hasMembers"].as_bool().unwrap(),
            "{}",
            name
        );
        if !has_members {
            assert_eq!(
                psio::to_pssz(&before::consensus(&consensus)),
                packed,
                "{}",
                name
            );
        }
        seen += 1;
    }
    assert_eq!(seen, 5);
    assert_eq!(without_its_code, 3);
}
