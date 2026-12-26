//! WHAT THE STANDARD CHECKERS USE, IN THE GAS OF A CLAIM'S RUN
//! (`doc/consensus/claims.md`, section 7; `claims-build.md`, 4.1): one
//! accepted and one refused check of each stored checker, run by the node
//! as it runs verify code, on the engines that count one for every
//! operator. The counts are printed and pinned: the chain's limit for a
//! transaction's proofs and what a signer states are set from them.
//!
//! The modules are `tests/data/verify-{k1,r1,bls,384}-service.wasm`, the
//! Rust builds of the four verify services as this tree stores them. ANOTHER
//! BUILD OF A CHECKER IS OTHER CODE, with another id and perhaps another
//! count: a build measures the modules of its own packages by naming them
//! in the environment (`CLAIM_GAS_VERIFY_K1`, `_R1`, `_BLS`, `_384`: each
//! the path of a module that takes the stored one's place; `_BR1`: the
//! module of verify-br1, which has no Rust build and is measured only so).
//! Nothing is pinned for a module that was named, and what a signer states
//! must cover it all the same. A count is the engine's: the
//! module's `start` export, `psibase_alloc` for the arguments, and the
//! check itself. It holds nothing for the calls to the node (4.1: 500 and
//! the bytes, which the node does not charge yet); an accepted check makes
//! one, `setRetval` with one byte, and a refused one aborts, which costs
//! nothing.
//!
//! `cargo test -p psinode-native --test claim_gas_checkers -- --nocapture`
//! prints the table, with times. The times are of this build and this
//! machine and are pinned nowhere.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;
use std::time::{Duration, Instant};

const VERIFY_K1_WASM: &[u8] = include_bytes!("data/verify-k1-service.wasm");
const VERIFY_R1_WASM: &[u8] = include_bytes!("data/verify-r1-service.wasm");
const VERIFY_BLS_WASM: &[u8] = include_bytes!("data/verify-bls-service.wasm");
const VERIFY_384_WASM: &[u8] = include_bytes!("data/verify-384-service.wasm");
/// The P-384 signatures these checks are given: the vectors of
/// verify-384's signer module, as the tree has them. Each has a key (a DER
/// SubjectPublicKeyInfo), the 32 bytes that were signed (`txid`) and the
/// proof, in hexadecimal; the file says how they were made. Read where the
/// test runs: nothing is added to what this crate's tests depend on.
const P384_VECTORS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../packages/system/VerifyP384/listing/signer-vectors.json"
);
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

/// What a key signs in these checks.
const HASH: [u8; 32] = [0x5a; 32];
/// Another hash: a signature over [`HASH`] is no signature over it.
const OTHER_HASH: [u8; 32] = [0x5b; 32];

/// More gas than any check uses.
const AMPLE: u64 = 1 << 40;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// A module that is measured.
struct Module {
    bytes: Vec<u8>,
    /// Whether it is the module stored with these tests, whose counts are
    /// pinned; not where the environment named another.
    stored: bool,
}

/// The module `variable` names in the environment (the path of a file), or
/// the stored one where it names none.
fn module(variable: &str, stored: Option<&'static [u8]>) -> Option<Module> {
    match std::env::var_os(variable) {
        Some(path) => {
            let path = std::path::PathBuf::from(path);
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|e| panic!("{variable}={}: {e}", path.display()));
            println!("{variable}: {} bytes, not the stored module", bytes.len());
            Some(Module {
                bytes,
                stored: false,
            })
        }
        None => stored.map(|bytes| Module {
            bytes: bytes.to_vec(),
            stored: true,
        }),
    }
}

/// What a signer would state for a check whose largest count seen, with
/// its call to the node, is `largest`, BY THE RULE new numbers are made
/// with: 30% more, to the next 500,000 above (claims-build.md, 4.1, "The
/// numbers").
fn need_by_the_rule(largest: u64) -> u64 {
    (largest + (largest * 3).div_ceil(10)).div_ceil(500_000) * 500_000
}

/// A chain whose first block stored the verify services, and a second
/// system context over the same state whose modules count gas.
struct Chain {
    _scratch: Scratch,
    /// Its module cache is [`WasmCache::for_claims`].
    counting: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    /// `checkers`: the account and the module of each verify service.
    fn new(name: &str, checkers: &[(&str, &[u8])]) -> Chain {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let plain = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let counting = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::for_claims(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut services = vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &wat::parse_str(TRANSACT_WAT).unwrap(),
        )];
        for (name, code) in checkers {
            services.push(GenesisService::of_module(
                account(name),
                CodeRow::IS_VERIFY,
                1,
                code,
            ));
        }
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services,
        };
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data).into(),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        // The first block is made on the engines that count nothing, as
        // every block is.
        let bc = BlockContext::new(&plain, revision, writer.clone(), true).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let (_, result) = bc.push_transaction(trx, false, true);
        result.map_err(|e| e.what()).expect("genesis");
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        Chain {
            _scratch: scratch,
            counting,
            writer,
            revision,
        }
    }

    /// One check, as the node runs verify code (`BlockContext::
    /// verify_proof_of`: a context of its own in this mode, the action by
    /// itself), with gas counted: in a context of its own, and then once
    /// more in the same context, where the instance is already made.
    fn check(&self, mode: DbMode, action: Action) -> Check {
        let bc = BlockContext::new(
            &self.counting,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        tc.fuel.set(Some(AMPLE));
        let began = Instant::now();
        let result = tc.exec_non_trx_action(0, action.clone());
        let time = began.elapsed();
        let gas = AMPLE - tc.fuel.get().unwrap();
        let trace = tc.take_trace();
        let answer = match result {
            Ok(()) => Ok(trace.action_traces[0].raw_retval.clone().into()),
            Err(e) => Err(e.what()),
        };
        let (instantiate, start) = (tc.instantiate_time.get(), tc.start_time.get());
        // Again on the instance the first run made: the check without the
        // instance's `start`.
        let again = answer.is_ok().then(|| {
            tc.exec_again(AMPLE, action)
                .map_err(|e| e.what())
                .expect("the same check again");
            AMPLE - tc.fuel.get().unwrap()
        });
        drop(session);
        // The context holds the instance: this is its end.
        let began = Instant::now();
        drop(tc);
        let end = began.elapsed();
        Check {
            answer,
            gas,
            again,
            time,
            instantiate,
            start,
            end,
        }
    }
}

/// What one check did.
struct Check {
    /// The return value, or the text it was refused with.
    answer: Result<Vec<u8>, String>,
    /// What the run used, from the first operator of the instance's
    /// `start` to the end of the check.
    gas: u64,
    /// What the same check uses on the instance once it is made (an
    /// accepted check only).
    again: Option<u64>,
    /// The whole run, the making of the instance included; the first run
    /// of a module in the process compiles it.
    time: Duration,
    instantiate: Duration,
    start: Duration,
    /// Dropping the context, and the instance with it.
    end: Duration,
}

const K1_ALGORITHM: &[u8] = &[
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
const R1_ALGORITHM: &[u8] = &[
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];

fn spki(algorithm: &[u8], point: &[u8]) -> Vec<u8> {
    let mut key = vec![0x30, (algorithm.len() + 3 + point.len()) as u8];
    key.extend_from_slice(algorithm);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

/// The number a claim names the code of this module by: the id of the code
/// the first block stored for it.
fn checker(module: &[u8]) -> AccountNumber {
    let hash = psibase::CodeByHashRow::of_module(module, 0, 1).codeHash;
    AccountNumber::new(u64::from_le_bytes(psibase::code_id(&hash)))
}

/// `verifySys` of the code a claim names by its id, as a transaction's
/// claim is checked: what was signed, the claim, the proof.
fn verify_sys(named: AccountNumber, hash: &[u8; 32], key: &[u8], proof: &[u8]) -> Action {
    Action {
        sender: AccountNumber::default(),
        service: named,
        method: MethodNumber::from("verifySys"),
        rawData: psio::to_pssz(&(
            *hash,
            Claim {
                service: named,
                rawData: key.to_vec().into(),
            },
            proof.to_vec(),
        ))
        .into(),
    }
}

/// The bytes a string of hexadecimal digits stands for.
fn hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "{text}");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The vectors of [`P384_VECTORS`]: for each, what was signed, the key and
/// the proof.
fn p384_signatures() -> Vec<([u8; 32], Vec<u8>, Vec<u8>)> {
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(P384_VECTORS).expect(P384_VECTORS)).unwrap();
    assert_eq!(file["verifier"], "verify-384");
    file["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|vector| {
            let of = |member: &str| hex(vector[member].as_str().unwrap());
            (of("txid").try_into().unwrap(), of("publicKey"), of("proof"))
        })
        .collect()
}

/// One line of the table: the checks of one action of one checker.
struct Line<'a> {
    name: &'static str,
    module: &'a Module,
    mode: DbMode,
    accepted: Action,
    /// What an accepted check returns.
    returns: Vec<u8>,
    refused: Action,
    /// What the run of an accepted check uses, with the instance's
    /// `start`; the same check on the instance once it is made; what the
    /// run of the refused check uses. Of the stored module.
    pinned: [u64; 3],
}

#[test]
fn what_the_stored_checkers_use() {
    use blst::min_pk::SecretKey;
    const SIGNATURE_TAG: &[u8] = b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
    const POSSESSION_TAG: &[u8] = b"BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";

    let (k1_key, k1_proof) = {
        use k256::ecdsa::signature::hazmat::PrehashSigner;
        use k256::ecdsa::{Signature, SigningKey};
        let key = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let signature: Signature = key.sign_prehash(&HASH).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        (
            spki(
                K1_ALGORITHM,
                key.verifying_key().to_encoded_point(true).as_bytes(),
            ),
            signature.to_bytes().to_vec(),
        )
    };
    let (r1_key, r1_proof) = {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        use p256::ecdsa::{Signature, SigningKey};
        let key = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let signature: Signature = key.sign_prehash(&HASH).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        (
            spki(
                R1_ALGORITHM,
                key.verifying_key().to_encoded_point(true).as_bytes(),
            ),
            signature.to_bytes().to_vec(),
        )
    };
    let bls_secret = SecretKey::key_gen(&[1u8; 32], &[]).unwrap();
    let bls_key = bls_secret.sk_to_pk().compress().to_vec();
    let bls_proof = bls_secret
        .sign(&HASH, SIGNATURE_TAG, &[])
        .compress()
        .to_vec();
    let who = account("alice");
    let mut possessed = who.value.to_le_bytes().to_vec();
    possessed.extend_from_slice(&bls_key);
    let possession = bls_secret
        .sign(&possessed, POSSESSION_TAG, &[])
        .compress()
        .to_vec();
    let verify_pop = |who: AccountNumber| Action {
        sender: AccountNumber::default(),
        service: account("verify-bls"),
        method: MethodNumber::from("verifyPop"),
        rawData: psio::to_pssz(&(who, bls_key.clone(), possession.clone())).into(),
    };

    let p384_signed = p384_signatures();
    assert_eq!(p384_signed.len(), 8);
    let (p384_hash, p384_key, p384_proof) = p384_signed[0].clone();
    // (what the second vector's key signed: no signature of the first's)
    let p384_other_hash = p384_signed[1].0;

    let k1_module = module("CLAIM_GAS_VERIFY_K1", Some(VERIFY_K1_WASM)).unwrap();
    let r1_module = module("CLAIM_GAS_VERIFY_R1", Some(VERIFY_R1_WASM)).unwrap();
    let bls_module = module("CLAIM_GAS_VERIFY_BLS", Some(VERIFY_BLS_WASM)).unwrap();
    let p384_module = module("CLAIM_GAS_VERIFY_384", Some(VERIFY_384_WASM)).unwrap();
    // verify-br1 takes the keys and the proofs verify-r1 takes. It has no
    // Rust build and no stored module: it is measured where one is named.
    let br1_module = module("CLAIM_GAS_VERIFY_BR1", None);
    let k1 = checker(&k1_module.bytes);
    let r1 = checker(&r1_module.bytes);
    let bls = checker(&bls_module.bytes);
    let p384 = checker(&p384_module.bytes);
    let br1 = br1_module.as_ref().map(|module| checker(&module.bytes));
    let mut lines = vec![
        Line {
            name: "K1 verifySys",
            module: &k1_module,
            mode: DbMode::verify(),
            accepted: verify_sys(k1, &HASH, &k1_key, &k1_proof),
            returns: vec![1],
            refused: verify_sys(k1, &OTHER_HASH, &k1_key, &k1_proof),
            pinned: PINNED[0],
        },
        Line {
            name: "R1 verifySys",
            module: &r1_module,
            mode: DbMode::verify(),
            accepted: verify_sys(r1, &HASH, &r1_key, &r1_proof),
            returns: vec![1],
            refused: verify_sys(r1, &OTHER_HASH, &r1_key, &r1_proof),
            pinned: PINNED[1],
        },
        Line {
            name: "BLS verifySys",
            module: &bls_module,
            mode: DbMode::verify(),
            accepted: verify_sys(bls, &HASH, &bls_key, &bls_proof),
            returns: vec![1],
            refused: verify_sys(bls, &OTHER_HASH, &bls_key, &bls_proof),
            pinned: PINNED[2],
        },
        // The proof of possession is no claim's check: a service calls
        // the verify service for it, by its account.
        Line {
            name: "BLS verifyPop",
            module: &bls_module,
            mode: DbMode::verify_listed(),
            accepted: verify_pop(who),
            returns: vec![1],
            refused: verify_pop(account("bob")),
            pinned: PINNED[3],
        },
        Line {
            name: "P-384 verifySys",
            module: &p384_module,
            mode: DbMode::verify(),
            accepted: verify_sys(p384, &p384_hash, &p384_key, &p384_proof),
            returns: vec![1],
            refused: verify_sys(p384, &p384_other_hash, &p384_key, &p384_proof),
            pinned: PINNED[4],
        },
    ];
    if let (Some(module), Some(br1)) = (&br1_module, br1) {
        lines.push(Line {
            name: "BR1 verifySys",
            module,
            mode: DbMode::verify(),
            accepted: verify_sys(br1, &HASH, &r1_key, &r1_proof),
            returns: vec![1],
            refused: verify_sys(br1, &OTHER_HASH, &r1_key, &r1_proof),
            // (not stored: nothing is pinned for it)
            pinned: [0; 3],
        });
    }

    let mut checkers = vec![
        ("verify-k1", &k1_module.bytes[..]),
        ("verify-r1", &r1_module.bytes),
        ("verify-bls", &bls_module.bytes),
        ("verify-384", &p384_module.bytes),
    ];
    if let Some(module) = &br1_module {
        checkers.push(("verify-br1", &module.bytes));
    }
    let chain = Chain::new("claim-gas-checkers", &checkers);
    let mut measured = Vec::new();
    println!(
        "{:<14} {:>9} {:>13} {:>13} {:>13} {:>7} | {:>9} {:>9} {:>9} {:>9} {:>7}",
        "check",
        "module",
        "accepted",
        "on its inst.",
        "refused",
        "start",
        "inst. us",
        "start us",
        "end us",
        "run ms",
        "ns/gas"
    );
    for line in &lines {
        // The first run of a module here compiles it: its time is the
        // compiler's. The runs after it are the ones that are timed: the
        // median of each time over 21 runs.
        let cold = chain.check(line.mode, line.accepted.clone());
        let mut timed: Vec<Check> = (0..21)
            .map(|_| chain.check(line.mode, line.accepted.clone()))
            .collect();
        let median = |timed: &mut Vec<Check>, of: fn(&Check) -> Duration| {
            timed.sort_by_key(of);
            of(&timed[timed.len() / 2])
        };
        let instantiate = median(&mut timed, |check| check.instantiate);
        let start = median(&mut timed, |check| check.start);
        let end = median(&mut timed, |check| check.end);
        let run = median(&mut timed, |check| {
            check.time - check.instantiate - check.start
        });
        for check in &timed {
            assert_eq!(check.gas, cold.gas, "{}", line.name);
        }
        let accepted = timed.pop().unwrap();
        let refused = chain.check(line.mode, line.refused.clone());
        assert_eq!(accepted.answer, Ok(line.returns.clone()), "{}", line.name);
        assert_eq!(
            refused.answer,
            Err("signature invalid".to_string()),
            "{}",
            line.name
        );
        // The same count every time, whether or not the module was
        // compiled for this run
        assert_eq!(cold.gas, accepted.gas, "{}", line.name);
        assert_eq!(cold.again, accepted.again, "{}", line.name);
        let again = accepted.again.unwrap();
        println!(
            "{:<14} {:>9} {:>13} {:>13} {:>13} {:>7} | {:>9.1} {:>9.1} {:>9.1} {:>9.3} {:>7.3}   (compiled in {:.0} ms)",
            line.name,
            line.module.bytes.len(),
            accepted.gas,
            again,
            refused.gas,
            accepted.gas as i64 - again as i64,
            instantiate.as_secs_f64() * 1e6,
            start.as_secs_f64() * 1e6,
            end.as_secs_f64() * 1e6,
            run.as_secs_f64() * 1e3,
            run.as_secs_f64() * 1e9 / accepted.gas as f64,
            cold.time.as_secs_f64() * 1e3,
        );
        measured.push([accepted.gas, again, refused.gas]);
    }
    println!("measured: {measured:?}");

    // HOW FAR THE COUNT MOVES WITH THE KEY AND WITH WHAT IS SIGNED: other
    // keys over other hashes, each accepted. What a signer is told a
    // check needs has to cover the largest, not the one check above.
    let other_hash = |seed: u8| -> [u8; 32] {
        std::array::from_fn(|i| {
            seed.wrapping_mul(31)
                .wrapping_add((i as u8).wrapping_mul(7))
        })
    };
    // (for each: its name, the least and the most, and whether the module
    // is the stored one)
    let mut spread: Vec<(&str, u64, u64, bool)> = Vec::new();
    let mut over_keys = vec![
        ("K1", k1, 32u8, k1_module.stored),
        ("R1", r1, 32, r1_module.stored),
        ("BLS", bls, 8, bls_module.stored),
    ];
    if let Some(br1) = br1 {
        // (the keys and the signatures of R1)
        over_keys.push(("BR1", br1, 32, false));
    }
    for (name, named, keys, stored) in over_keys {
        let mut used = Vec::new();
        for seed in 1..=keys {
            let hash = other_hash(seed);
            let (key, proof) = match name {
                "K1" => {
                    use k256::ecdsa::signature::hazmat::PrehashSigner;
                    use k256::ecdsa::{Signature, SigningKey};
                    let key = SigningKey::from_slice(&[seed; 32]).unwrap();
                    let signature: Signature = key.sign_prehash(&hash).unwrap();
                    let signature = signature.normalize_s().unwrap_or(signature);
                    (
                        spki(
                            K1_ALGORITHM,
                            key.verifying_key().to_encoded_point(true).as_bytes(),
                        ),
                        signature.to_bytes().to_vec(),
                    )
                }
                "R1" | "BR1" => {
                    use p256::ecdsa::signature::hazmat::PrehashSigner;
                    use p256::ecdsa::{Signature, SigningKey};
                    let key = SigningKey::from_slice(&[seed; 32]).unwrap();
                    let signature: Signature = key.sign_prehash(&hash).unwrap();
                    let signature = signature.normalize_s().unwrap_or(signature);
                    (
                        spki(
                            R1_ALGORITHM,
                            key.verifying_key().to_encoded_point(true).as_bytes(),
                        ),
                        signature.to_bytes().to_vec(),
                    )
                }
                _ => {
                    let secret = SecretKey::key_gen(&[seed; 32], &[]).unwrap();
                    (
                        secret.sk_to_pk().compress().to_vec(),
                        secret.sign(&hash, SIGNATURE_TAG, &[]).compress().to_vec(),
                    )
                }
            };
            let check = chain.check(DbMode::verify(), verify_sys(named, &hash, &key, &proof));
            assert_eq!(check.answer, Ok(vec![1]), "{name}, key {seed}");
            used.push(check.gas);
        }
        let (least, most) = (*used.iter().min().unwrap(), *used.iter().max().unwrap());
        println!(
            "{name}: {keys} other keys and hashes, accepted: {least} to {most} ({:+.2}% around the middle)",
            (most - least) as f64 * 50.0 / ((most + least) / 2) as f64
        );
        spread.push((name, least, most, stored));
    }
    // P-384: the eight signatures of the vector file, each by its own
    // key over its own 32 bytes.
    let used: Vec<u64> = p384_signed
        .iter()
        .enumerate()
        .map(|(i, (hash, key, proof))| {
            let check = chain.check(DbMode::verify(), verify_sys(p384, hash, key, proof));
            assert_eq!(check.answer, Ok(vec![1]), "P-384, vector {i}");
            check.gas
        })
        .collect();
    let (least, most) = (*used.iter().min().unwrap(), *used.iter().max().unwrap());
    println!(
        "P-384: {} keys and hashes of the vector file, accepted: {least} to {most} ({:+.2}% around the middle)",
        used.len(),
        (most - least) as f64 * 50.0 / ((most + least) / 2) as f64
    );
    spread.push(("P-384", least, most, p384_module.stored));
    println!("spread: {spread:?}");
    // (after everything is printed: a module built again shows all its
    // numbers in one run)
    // THE COUNTS OF THE STORED MODULES ARE PINNED. A module the
    // environment named is another build: nothing is pinned for it.
    for (line, measured) in lines.iter().zip(&measured) {
        if line.module.stored {
            assert_eq!(*measured, line.pinned, "{}", line.name);
        } else {
            println!("{}: not the stored module, nothing pinned", line.name);
        }
    }
    for (name, least, most, stored) in &spread {
        if *stored {
            let pinned = SPREAD.iter().find(|pinned| pinned.0 == *name).unwrap();
            assert_eq!((*least, *most), (pinned.1, pinned.2), "{name}");
        }
    }

    // WHAT A SIGNER STATES FOR A CHECK BY EACH OF THE FOUR
    // (`psibase::check_need`, the library's table of verifiers) covers the
    // largest seen, with the one call to the node an accepted check makes
    // (500 and a byte). A checker that is built again and uses more than
    // its number fails here, before a signer states too little: the stored
    // module, and as much a module the environment named, which is what a
    // build's own packages hold. (One figure for every check, as it was,
    // does not cover BLS.)
    let need = |most: u64| most + 501;
    for (name, _, most, _) in &spread {
        let largest = need(*most);
        let verifier = match *name {
            "K1" => psibase::VERIFY_K1,
            "R1" => psibase::VERIFY_R1,
            "BLS" => psibase::VERIFY_BLS,
            "P-384" => psibase::VERIFY_384,
            _ => {
                // verify-br1: the library has no number for it. What the
                // rule makes of this measurement, for whoever gives it one.
                assert!(psibase::check_need(psibase::VERIFY_BR1).is_err());
                println!(
                    "{name}: the largest seen with its call is {largest}; by the rule a signer would state {}",
                    need_by_the_rule(largest)
                );
                continue;
            }
        };
        let stated = psibase::check_need(verifier).unwrap();
        assert!(
            stated >= largest,
            "{name}: a signer states {stated}, and a check used {largest}"
        );
        println!(
            "{name}: a signer states {stated}, {:.0}% above the largest seen with its call, {largest}; by the rule {}",
            (stated - largest) as f64 * 100.0 / largest as f64,
            need_by_the_rule(largest)
        );
    }
}

/// The least and the most an accepted `verifySys` of each stored module
/// used over the other keys and hashes: K1, R1, BLS; and P-384 over the
/// vector file's eight.
const SPREAD: [(&str, u64, u64); 4] = [
    ("K1", 4_958_923, 5_051_021),
    ("R1", 9_407_844, 9_488_019),
    ("BLS", 299_540_318, 299_540_318),
    ("P-384", 96_332_783, 96_332_783),
];

/// What each line of the table used when this was last measured: an
/// accepted check with the instance's `start`, the same check on the
/// instance once made, the refused check. A stored module that is built
/// again changes them.
const PINNED: [[u64; 3]; 5] = [
    [4_993_608, 4_992_021, 4_992_408],
    [9_449_153, 9_447_566, 9_447_956],
    [299_540_318, 299_538_731, 299_539_091],
    [299_539_544, 299_537_957, 299_538_193],
    [96_332_783, 96_331_196, 96_331_607],
];
