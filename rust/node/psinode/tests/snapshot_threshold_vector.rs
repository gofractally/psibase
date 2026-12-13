//! `doc/consensus/vectors/snapshot-signature-threshold.json`: how many
//! distinct current producers must have signed a state checksum for a
//! snapshot to be taken as the chain's, for each algorithm and each number
//! of producers from 1 to 10 (gofractally/psibase#2424). The C++ test
//! `libraries/net/test/test_vectors.cpp` reads the same file against
//! `psibase/SnapshotThreshold.hpp`, which `load-snapshot` uses.
//!
//! Here: the loader (`load_snapshot::weak_threshold`), the snapshot writer
//! (`create_snapshot::create_threshold`) and the node, which counts the
//! signatures of a snapshot it is sent or sends (`ProducerSet`).

use psibase::{BftConsensus, CftConsensus, Consensus, ConsensusData, Producer};
use psinode_native::fork_db::ProducerSet;

#[test]
fn the_loader_the_writer_and_the_node_ask_for_what_the_vector_says() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/snapshot-signature-threshold.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let cases: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let (mut bft, mut cft) = (0, 0);
    for case in &cases {
        let n = case["producers"].as_u64().unwrap() as usize;
        let expected = case["threshold"].as_u64().unwrap() as usize;
        // distinct names: the node's set is by name
        let producers: Vec<Producer> = (0..n)
            .map(|i| Producer {
                name: psibase::AccountNumber::new(i as u64 + 1),
                ..Producer::default()
            })
            .collect();
        let data = match case["algorithm"].as_str().unwrap() {
            "bft" => {
                bft += 1;
                // one honest signer: one more than the faulty that a
                // quorum of n * 2 / 3 + 1 tolerates
                assert_eq!(expected, n - (n * 2 / 3 + 1) + 1, "{case}");
                ConsensusData::BftConsensus(BftConsensus { producers })
            }
            "cft" => {
                cft += 1;
                ConsensusData::CftConsensus(CftConsensus { producers })
            }
            other => panic!("algorithm {other}"),
        };
        let consensus = Consensus {
            data: data.clone(),
            ..Default::default()
        };
        assert_eq!(
            psinode::load_snapshot::weak_threshold(&consensus),
            expected,
            "the loader: {case}"
        );
        assert_eq!(
            psinode::create_snapshot::create_threshold(&data),
            expected,
            "the writer: {case}"
        );
        assert_eq!(
            ProducerSet::new(&data).weak_threshold(),
            expected,
            "the node: {case}"
        );
    }
    assert_eq!((bft, cft), (10, 10));
}
