//! `doc/consensus/vectors/delta-attest-rules.json`: the rules a block is
//! held to when it attests delta sets
//! (`doc/consensus/delta-set-attestation.md`, section 9, "The rules, as a
//! block is applied"), as cases a second implementation runs: a state, a
//! block, and whether the block is accepted (with exactly which rows
//! after) or refused.
//!
//! The file is not made by this test. Its outcomes come from a model of
//! the rules written from the document; this test holds the node's rules
//! (`delta_attest::note_block`, `delta_attest::apply_received`, which
//! `BlockContext::start` calls for a block it was given) to the file.
//!
//! C1: the file says with which key each commit's proof is to verify and
//! whether it does. The test checks that with secp256k1 itself, and takes
//! a commit that does not verify as refusing the block. That the node
//! asks the producer's verify service, with the key the file's note
//! names, is `fork_db::validate_delta_commit_signature`, shown on a live
//! chain with keys (the phase `keys` of `delta_attest_live.py`).

use psibase::{
    AccountNumber, Checksum256, DeltaAttestRow, DeltaCommit, DeltaCommitRow, DeltaSetRef,
    ProducerChangeBlocks,
};
use psinode_native::delta_attest::{self as attest, Rows};
use psinode_native::error::Result;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct Mem(RefCell<BTreeMap<Vec<u8>, Vec<u8>>>);

impl Rows for Mem {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.0.borrow().get(key).cloned())
    }
    fn put(&self, key: &[u8], value: &[u8]) -> Result<()> {
        self.0.borrow_mut().insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn remove(&self, key: &[u8]) -> Result<()> {
        self.0.borrow_mut().remove(key);
        Ok(())
    }
    fn at_or_after(&self, key: &[u8], prefix: usize) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .0
            .borrow()
            .range(key.to_vec()..)
            .next()
            .filter(|(found, _)| found.len() >= prefix && found[..prefix] == key[..prefix])
            .map(|(k, v)| (k.clone(), v.clone())))
    }
}

fn account(value: &Value) -> AccountNumber {
    value.as_str().unwrap().parse().unwrap()
}

fn number(value: &Value) -> u32 {
    value.as_u64().unwrap() as u32
}

fn bytes(value: &Value) -> Vec<u8> {
    psio::hex::from_hex(value.as_str().unwrap()).unwrap()
}

fn checksum(value: &Value) -> Checksum256 {
    bytes(value).try_into().unwrap()
}

fn set_ref(value: &Value) -> Option<DeltaSetRef> {
    (!value.is_null()).then(|| DeltaSetRef {
        through: number(&value["through"]),
        id: checksum(&value["id"]),
    })
}

fn commit_row(value: &Value) -> DeltaCommitRow {
    DeltaCommitRow {
        producer: account(&value["producer"]),
        through: number(&value["through"]),
        commit: checksum(&value["commit"]),
    }
}

fn attest_row(value: &Value) -> Option<DeltaAttestRow> {
    (!value.is_null()).then(|| DeltaAttestRow {
        revealed: set_ref(&value["revealed"]),
        revealedAt: number(&value["revealedAt"]),
        attested: set_ref(&value["attested"]),
        attestedAt: number(&value["attestedAt"]),
        changes: value["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|range| ProducerChangeBlocks {
                first: number(&range[0]),
                last: number(&range[1]),
            })
            .collect(),
    })
}

/// The rows of a `state` or an `after`.
fn rows_of(value: &Value) -> (Vec<DeltaCommitRow>, Option<DeltaAttestRow>) {
    (
        value["commits"]
            .as_array()
            .unwrap()
            .iter()
            .map(commit_row)
            .collect(),
        attest_row(&value["attest"]),
    )
}

fn names(value: &Value) -> Vec<AccountNumber> {
    value.as_array().unwrap().iter().map(account).collect()
}

/// Whether `proof` is a signature of sha256(`signed`) by the key `public`
/// (33 bytes), with a low s.
fn verifies(public: &[u8], signed: &[u8], proof: &[u8]) -> bool {
    use k256::ecdsa::signature::Verifier;
    let Ok(key) = k256::ecdsa::VerifyingKey::from_sec1_bytes(public) else {
        return false;
    };
    let Ok(signature) = k256::ecdsa::Signature::from_slice(proof) else {
        return false;
    };
    signature.normalize_s().is_none() && key.verify(signed, &signature).is_ok()
}

#[test]
fn the_rules_as_a_block_is_applied() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/delta-attest-rules.json");
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("delta-attest-rules.json"))
            .unwrap();
    // The names and their numbers.
    for (name, value) in file["producers"].as_object().unwrap() {
        let parsed: AccountNumber = name.parse().unwrap();
        assert_eq!(parsed.value.to_string(), value.as_str().unwrap(), "{name}");
    }
    // The signatures, each once.
    let public = |key: &Value| bytes(&file["keys"][key.as_str().unwrap()]["public"]);
    let mut signatures = 0;
    for signature in file["signatures"].as_array().unwrap() {
        assert_eq!(
            verifies(
                &public(&signature["key"]),
                &bytes(&signature["signed"]),
                &bytes(&signature["proof"])
            ),
            signature["verifies"].as_bool().unwrap(),
            "the signature {signature}"
        );
        signatures += 1;
    }
    let (mut accepted, mut refused) = (0, 0);
    let mut wrong = Vec::new();
    for case in file["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let rows = Mem::default();
        let (commits, row) = rows_of(&case["state"]);
        for commit in &commits {
            rows.put(
                &psio::to_key(&psibase::delta_commit_key(commit.through, commit.producer)),
                &psio::to_pssz(commit),
            )
            .unwrap();
        }
        if let Some(row) = &row {
            rows.put(
                &psio::to_key(&psibase::delta_attest_key()),
                &psio::to_pssz(row),
            )
            .unwrap();
        }
        // (the state is as the file gives it: in key order)
        assert_eq!(
            attest::commits(&rows).unwrap(),
            commits,
            "{name}: the state's commits are in key order"
        );
        let block = &case["block"];
        let current = names(&block["producers"]);
        let next = (!block["nextProducers"].is_null()).then(|| names(&block["nextProducers"]));
        let producers = attest::Producers {
            current: &current,
            next: next.as_deref(),
        };
        let mut signed = true;
        let block_commits: Option<Vec<DeltaCommit>> =
            (!block["deltaCommits"].is_null()).then(|| {
                block["deltaCommits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| {
                        let commit = DeltaCommit {
                            producer: account(&value["producer"]),
                            through: number(&value["through"]),
                            commit: checksum(&value["commit"]),
                            proof: bytes(&value["proof"]),
                        };
                        // The commit is of the set the file says, and its
                        // proof verifies with the key the file says, or not.
                        assert_eq!(
                            commit.commit,
                            psibase::delta_commit_hash(
                                &checksum(&value["set"]),
                                commit.producer,
                                commit.through
                            ),
                            "{name}"
                        );
                        let message = psibase::delta_commit_signed(
                            commit.producer,
                            commit.through,
                            &commit.commit,
                        );
                        let good = verifies(&public(&value["key"]), &message, &commit.proof);
                        assert_eq!(
                            good,
                            value["verifies"].as_bool().unwrap(),
                            "{name}: the proof of {}",
                            commit.producer
                        );
                        signed &= good;
                        commit
                    })
                    .collect()
            });
        let reveal = set_ref(&block["deltaSet"]);
        let (num, irreversible) = (number(&block["num"]), number(&block["irreversible"]));
        let result = if signed {
            attest::note_block(
                &rows,
                num,
                irreversible,
                block["previousWithinChange"].as_bool().unwrap(),
            )
            .and_then(|()| {
                attest::apply_received(
                    &rows,
                    num,
                    irreversible,
                    &producers,
                    block_commits.as_deref(),
                    reveal.as_ref(),
                )
            })
        } else {
            Err(psinode_native::error::Error::msg(
                "a commit's signature does not verify",
            ))
        };
        match (case["outcome"].as_str().unwrap(), result) {
            ("accepted", Ok(())) => {
                accepted += 1;
                let after = rows_of(&case["after"]);
                let has_row = rows
                    .get(&psio::to_key(&psibase::delta_attest_key()))
                    .unwrap()
                    .is_some();
                let now = (
                    attest::commits(&rows).unwrap(),
                    has_row.then(|| attest::state(&rows).unwrap()),
                );
                if now != after {
                    wrong.push(format!(
                        "{name}: the rows after are {now:?}, the file says {after:?}"
                    ));
                }
                // Nothing else was written.
                assert_eq!(
                    rows.0.borrow().len(),
                    now.0.len() + has_row as usize,
                    "{name}"
                );
            }
            ("refused", Err(_)) => refused += 1,
            ("accepted", Err(e)) => {
                wrong.push(format!("{name}: refused ({e}), the file says accepted"))
            }
            ("refused", Ok(())) => wrong.push(format!(
                "{name}: accepted, the file says refused ({})",
                case["why"]
            )),
            other => panic!("{name}: {other:?}"),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        accepted >= 30 && refused >= 30,
        "{accepted} accepted, {refused} refused"
    );
    println!("delta-attest-rules: {accepted} accepted, {refused} refused, {signatures} signatures");
}
