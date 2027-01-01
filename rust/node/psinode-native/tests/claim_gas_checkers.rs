//! WHAT THE STANDARD CHECKERS USE, IN THE GAS OF A CLAIM'S RUN
//! (`doc/consensus/claims.md`, section 7; `claims-build.md`, 4.1): one
//! accepted and one refused check of each stored checker, run by the node
//! as it runs verify code, on the engines that count a claim's gas (every
//! operator the code executes, at 1 or at its weight); and then, for each
//! checker, other keys in both forms a key has and every kind of refusal.
//! The counts are printed and pinned: the chain's limit for a
//! transaction's proofs is set from them, and what a signer states for a
//! check is made from the largest by one rule
//! (`psibase::need_by_the_rule`).
//!
//! The modules are `tests/data/verify-{k1,r1,bls,384}-service.wasm`, the
//! Rust builds of the four verify services as this tree stores them. ANOTHER
//! BUILD OF A CHECKER IS OTHER CODE, with another hash and perhaps another
//! count: a build measures the modules of its own packages by naming them
//! in the environment (`CLAIM_GAS_VERIFY_K1`, `_R1`, `_BLS`, `_384`: each
//! the path of a module that takes the stored one's place; `_BR1`: the
//! module of verify-br1, which has no Rust build and no stored module).
//! A NAMED MODULE IS HELD TO THE RULE FOR A CLAIM'S CODE LIKE ANY OTHER. A
//! module of verify-br1 that holds a vector type or operator (as its
//! build makes it while that build asks for vector instructions) is
//! refused before anything of it runs, and this test fails at its first
//! check with the rule's words; one that holds none is measured.
//! Nothing is pinned for a module that was named, and what a signer states
//! must cover it all the same. A count is the engine's (the module's
//! `start` export, `psibase_alloc` for the arguments, and the check
//! itself) and what the node takes for the check's calls to it (4.1: 500
//! and the bytes): an accepted check makes one, `setRetval` with one byte,
//! and a refused one aborts, which costs nothing. BESIDE THE COUNT THE
//! NODE DRAWS A PAGE for each 64 KiB of memory the checker's instance
//! holds (4.1, "Memory"; a quarter of the chain's `setup`, 250,000 under
//! the default pair): the pages of each checker are pinned too, and what
//! a signer states is made from the whole of what the node drew.
//!
//! `cargo test -p psinode-native --test claim_gas_checkers -- --nocapture`
//! prints the table, with times. The times are of this build and this
//! machine and are pinned nowhere.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Checksum256, Claim, CodeRow, GenesisActionData, GenesisService,
    MethodNumber, SignedTransaction, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::{ClaimDraws, TransactionContext};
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

/// What the node draws for each page of a check's instance under the
/// default pair: a quarter of its setup.
const PAGE: u64 = 250_000;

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
    /// verify_proofs`: a context of its own in this mode, the action by
    /// itself), counted as the node counts a claim's run under the default
    /// pair: in a context of its own, and then once more in the same
    /// context, where the instance is already made. (The proof of
    /// possession is no claim. A service asks the code for it by the
    /// code's hash, and the code is then run as a claim's code is: on the
    /// same engines, with a page drawn for each page of its instance.)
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
        if mode.verify_by_hash() {
            tc.count_claim(AMPLE, ClaimDraws::of(psibase::claim_gas::DEFAULT_PAIR));
        } else {
            tc.fuel.set(Some(AMPLE));
        }
        let began = Instant::now();
        let result = tc.exec_non_trx_action(0, action.clone());
        let time = began.elapsed();
        let drawn = AMPLE - tc.fuel.get().unwrap();
        let pages = tc.claim_pages.get();
        // (no checker here calls other code: nothing but pages is drawn
        // beside the count)
        assert_eq!(tc.claim_called.get(), 0);
        let gas = drawn - pages * PAGE;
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
            pages,
            again,
            time,
            instantiate,
            start,
            end,
        }
    }

    /// One run of `action` as a claim's code is run, counted under the
    /// default pair, for a measuring test: how long the whole of it took,
    /// and everything the node drew for it (its count, the `setup` of
    /// each code it called, its pages).
    fn timed(&self, action: Action) -> (Duration, u64) {
        let bc = BlockContext::new(
            &self.counting,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let tc =
            TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
        tc.count_claim(AMPLE, ClaimDraws::of(psibase::claim_gas::DEFAULT_PAIR));
        let began = Instant::now();
        let result = tc.exec_non_trx_action(0, action);
        let time = began.elapsed();
        result.map_err(|e| e.what()).expect("the run ends");
        (time, AMPLE - tc.fuel.get().unwrap())
    }
}

/// What one check did.
struct Check {
    /// The return value, or the text it was refused with.
    answer: Result<Vec<u8>, String>,
    /// What the run counted, from the first operator of the instance's
    /// `start` to the end of the check, with its calls to the node.
    gas: u64,
    /// The 64 KiB pages of memory the check's instance held: the node drew
    /// a page for each, beside the count.
    pages: u64,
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

/// What a claim names the code of this module by: the hash of the code
/// the first block stored for it.
fn checker(module: &[u8]) -> Checksum256 {
    psibase::CodeByHashRow::of_module(module, 0, 1).codeHash
}

/// `verifySys` of the code a claim names by its hash, as a transaction's
/// claim is checked: what was signed, the claim, the proof. Formed where
/// every entry of a claim's code is formed (`psibase::make_verify`).
fn verify_sys(named: Checksum256, hash: &[u8; 32], key: &[u8], proof: &[u8]) -> Action {
    let claim = Claim {
        verifier: named,
        rawData: key.to_vec(),
    };
    psibase::make_verify(&(*hash).into(), &claim, proof)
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

/// The order of each curve's group, most significant byte first: `order -
/// s` is the other `s` of a signature (r, s), the high one where `s` is
/// the low.
const K1_ORDER: &str = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";
const R1_ORDER: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
const P384_ORDER: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973";

const INVALID: &str = "signature invalid";
const NO_KEY: &str = "invalid public key";

/// `order - s`, most significant byte first.
fn order_less(order: &[u8], s: &[u8]) -> Vec<u8> {
    assert_eq!(order.len(), s.len());
    let mut less = vec![0u8; s.len()];
    let mut borrow = 0i16;
    for i in (0..s.len()).rev() {
        let digit = i16::from(order[i]) - i16::from(s[i]) - borrow;
        less[i] = digit.rem_euclid(256) as u8;
        borrow = i16::from(digit < 0);
    }
    assert_eq!(borrow, 0, "s is below the order");
    less
}

/// The key of a P-384 vector with its point uncompressed. The vectors have
/// the compressed form; `y` is found from `x` by the curve's equation, y^2
/// = x^3 - 3x + b: the prime is 3 above a multiple of 4, so a square root
/// is the power (p + 1) / 4. (The checker tells whether it is right: it
/// takes the key only where the point is on the curve and the signature is
/// its.)
fn p384_uncompressed(key: &[u8]) -> Vec<u8> {
    use p256::elliptic_curve::bigint::modular::runtime_mod::{DynResidue, DynResidueParams};
    use p256::elliptic_curve::bigint::{Encoding, U384};
    const PRIME: &str = "fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff";
    const B: &str = "b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef";
    let header = key.len() - 49;
    let (sign, x) = (key[header], &key[header + 1..]);
    let prime = U384::from_be_hex(PRIME);
    let params = DynResidueParams::new(&prime);
    let of = |number: U384| DynResidue::new(&number, params);
    let x_in = of(U384::from_be_slice(x));
    let square = x_in * x_in * x_in - of(U384::from_u8(3)) * x_in + of(U384::from_be_hex(B));
    let root = square.pow(&prime.wrapping_add(&U384::ONE).shr_vartime(2));
    assert_eq!(root * root, square, "x is of a point of the curve");
    let mut y = root.retrieve();
    if y.to_be_bytes()[47] & 1 != sign & 1 {
        y = prime.wrapping_sub(&y);
    }
    let mut point = vec![0x04];
    point.extend_from_slice(x);
    point.extend_from_slice(&y.to_be_bytes());
    spki(&key[2..header - 3], &point)
}

/// One more check that is measured: what it is given, and what it must
/// answer.
struct Input {
    /// The kind of input it is: the inputs of one kind make one line.
    kind: &'static str,
    hash: [u8; 32],
    key: Vec<u8>,
    proof: Vec<u8>,
    /// What it is refused with; `None`: it is accepted.
    refused: Option<&'static str>,
}

/// A signature the inputs of an ECDSA checker are made from: what was
/// signed, the key as a DER SubjectPublicKeyInfo with its point compressed
/// and uncompressed, and the proof, r || s with the low s.
struct Signed {
    hash: [u8; 32],
    compressed: Vec<u8>,
    uncompressed: Vec<u8>,
    proof: Vec<u8>,
}

/// The inputs of an ECDSA checker, from signatures by several keys: each
/// accepted with its key in either form; each refused by the whole
/// arithmetic (another hash, another key, the key in either form); and what
/// is refused before the arithmetic, once (the high `s`, an `s` that is out
/// of range, a proof of another length, a key that is no point).
fn ecdsa_inputs(signed: &[Signed], order: &[u8]) -> Vec<Input> {
    let mut inputs = Vec::new();
    let mut add = |kind, hash: &[u8; 32], key: &[u8], proof: &[u8], refused| {
        inputs.push(Input {
            kind,
            hash: *hash,
            key: key.to_vec(),
            proof: proof.to_vec(),
            refused,
        })
    };
    for (i, one) in signed.iter().enumerate() {
        let other = &signed[(i + 1) % signed.len()];
        let (hash, proof) = (&one.hash, &one.proof[..]);
        add(
            "accepted, key compressed",
            hash,
            &one.compressed,
            proof,
            None,
        );
        add(
            "accepted, key uncompressed",
            hash,
            &one.uncompressed,
            proof,
            None,
        );
        let no = Some(INVALID);
        add(
            "refused: another hash, key compressed",
            &other.hash,
            &one.compressed,
            proof,
            no,
        );
        add(
            "refused: another hash, key uncompressed",
            &other.hash,
            &one.uncompressed,
            proof,
            no,
        );
        add(
            "refused: another key, compressed",
            hash,
            &other.compressed,
            proof,
            no,
        );
        add(
            "refused: another key, uncompressed",
            hash,
            &other.uncompressed,
            proof,
            no,
        );
    }
    let one = &signed[0];
    let (r, s) = one.proof.split_at(one.proof.len() / 2);
    let high = [r, &order_less(order, s)[..]].concat();
    add(
        "refused: the high s",
        &one.hash,
        &one.compressed,
        &high,
        Some(INVALID),
    );
    let zero = [r, &vec![0; s.len()][..]].concat();
    add(
        "refused: an s of zero",
        &one.hash,
        &one.compressed,
        &zero,
        Some(INVALID),
    );
    let short = &one.proof[..one.proof.len() - 1];
    add(
        "refused: a proof one byte short",
        &one.hash,
        &one.compressed,
        short,
        Some(INVALID),
    );
    // (an x of all ones is not below the field's prime)
    let mut no_point = one.compressed.clone();
    let x = no_point.len() - s.len();
    no_point[x..].fill(0xff);
    add(
        "refused: a key that is no point",
        &one.hash,
        &no_point,
        &one.proof,
        Some(NO_KEY),
    );
    inputs
}

/// `1_234_567` for 1234567: a number as the pins are written.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push('_');
        }
        text.push(digit);
    }
    text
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

const SIGNATURE_TAG: &[u8] = b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
const POSSESSION_TAG: &[u8] = b"BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";

/// The 32 bytes the key made from `seed` signs in the inputs.
fn other_hash(seed: u8) -> [u8; 32] {
    std::array::from_fn(|i| {
        seed.wrapping_mul(31)
            .wrapping_add((i as u8).wrapping_mul(7))
    })
}

/// K1: 32 keys, each over its own 32 bytes.
fn k1_signed() -> Vec<Signed> {
    (1..=32u8)
        .map(|seed| {
            use k256::ecdsa::signature::hazmat::PrehashSigner;
            use k256::ecdsa::{Signature, SigningKey};
            let hash = other_hash(seed);
            let key = SigningKey::from_slice(&[seed; 32]).unwrap();
            let signature: Signature = key.sign_prehash(&hash).unwrap();
            let signature = signature.normalize_s().unwrap_or(signature);
            let form = |compress: bool| {
                let point = key.verifying_key().to_encoded_point(compress);
                spki(K1_ALGORITHM, point.as_bytes())
            };
            Signed {
                hash,
                compressed: form(true),
                uncompressed: form(false),
                proof: signature.to_bytes().to_vec(),
            }
        })
        .collect()
}

/// R1: 32 keys, each over its own 32 bytes.
fn r1_signed() -> Vec<Signed> {
    (1..=32u8)
        .map(|seed| {
            use p256::ecdsa::signature::hazmat::PrehashSigner;
            use p256::ecdsa::{Signature, SigningKey};
            let hash = other_hash(seed);
            let key = SigningKey::from_slice(&[seed; 32]).unwrap();
            let signature: Signature = key.sign_prehash(&hash).unwrap();
            let signature = signature.normalize_s().unwrap_or(signature);
            let form = |compress: bool| {
                let point = key.verifying_key().to_encoded_point(compress);
                spki(R1_ALGORITHM, point.as_bytes())
            };
            Signed {
                hash,
                compressed: form(true),
                uncompressed: form(false),
                proof: signature.to_bytes().to_vec(),
            }
        })
        .collect()
}

/// P-384: the eight signatures of the vector file, each by its own key
/// over its own 32 bytes.
fn p384_signed() -> Vec<Signed> {
    p384_signatures()
        .iter()
        .map(|(hash, key, proof)| Signed {
            hash: *hash,
            compressed: key.clone(),
            uncompressed: p384_uncompressed(key),
            proof: proof.clone(),
        })
        .collect()
}

/// The inputs of the BLS checker, from signatures by eight keys. A key has
/// one form (48 bytes); the other is refused as no key.
fn bls_inputs() -> Vec<Input> {
    use blst::min_pk::{PublicKey, SecretKey, Signature};
    let signed: Vec<([u8; 32], Vec<u8>, Vec<u8>)> = (1..=8u8)
        .map(|seed| {
            let hash = other_hash(seed);
            let secret = SecretKey::key_gen(&[seed; 32], &[]).unwrap();
            (
                hash,
                secret.sk_to_pk().compress().to_vec(),
                secret.sign(&hash, SIGNATURE_TAG, &[]).compress().to_vec(),
            )
        })
        .collect();
    let mut inputs = Vec::new();
    let mut add = |kind, hash: &[u8; 32], key: &[u8], proof: &[u8], refused| {
        inputs.push(Input {
            kind,
            hash: *hash,
            key: key.to_vec(),
            proof: proof.to_vec(),
            refused,
        })
    };
    for (i, (hash, key, proof)) in signed.iter().enumerate() {
        let other = &signed[(i + 1) % signed.len()];
        add("accepted", hash, key, proof, None);
        add("refused: another hash", &other.0, key, proof, Some(INVALID));
        add("refused: another key", hash, &other.1, proof, Some(INVALID));
    }
    let (hash, key, proof) = &signed[0];
    let uncompressed = SecretKey::key_gen(&[1u8; 32], &[])
        .unwrap()
        .sk_to_pk()
        .serialize();
    add(
        "refused: the key uncompressed",
        hash,
        &uncompressed,
        proof,
        Some(NO_KEY),
    );
    add(
        "refused: a proof one byte short",
        hash,
        key,
        &proof[..95],
        Some(INVALID),
    );
    // A point of the curve that is outside the group of prime order: the
    // first small x that is of a point (about one in two is), and almost
    // no point of the curve is in the group.
    let outside = |size: usize, in_group: &dyn Fn(&[u8]) -> Option<bool>| {
        (1..=255u8)
            .find_map(|x| {
                let mut point = vec![0u8; size];
                point[0] = 0x80;
                point[size - 1] = x;
                (in_group(&point) == Some(false)).then_some(point)
            })
            .expect("a point outside the group")
    };
    let no_proof = outside(96, &|bytes| {
        let point = Signature::uncompress(bytes).ok()?;
        Some(point.validate(true).is_ok())
    });
    add(
        "refused: a proof outside the group",
        hash,
        key,
        &no_proof,
        Some(INVALID),
    );
    let no_key = outside(48, &|bytes| {
        let point = PublicKey::uncompress(bytes).ok()?;
        Some(point.validate().is_ok())
    });
    add(
        "refused: a key outside the group",
        hash,
        &no_key,
        proof,
        Some(NO_KEY),
    );
    inputs
}

#[test]
fn what_the_stored_checkers_use() {
    use blst::min_pk::SecretKey;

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
    let verify_pop = |named: Checksum256, who: AccountNumber| {
        psibase::action_by_hash(
            &named,
            MethodNumber::from("verifyPop"),
            &psio::to_pssz(&(who, bls_key.clone(), possession.clone())),
        )
    };

    let p384_vectors = p384_signatures();
    assert_eq!(p384_vectors.len(), 8);
    let (p384_hash, p384_key, p384_proof) = p384_vectors[0].clone();
    // (what the second vector's key signed: no signature of the first's)
    let p384_other_hash = p384_vectors[1].0;

    let k1_module = module("CLAIM_GAS_VERIFY_K1", Some(VERIFY_K1_WASM)).unwrap();
    let r1_module = module("CLAIM_GAS_VERIFY_R1", Some(VERIFY_R1_WASM)).unwrap();
    let bls_module = module("CLAIM_GAS_VERIFY_BLS", Some(VERIFY_BLS_WASM)).unwrap();
    let p384_module = module("CLAIM_GAS_VERIFY_384", Some(VERIFY_384_WASM)).unwrap();
    // verify-br1 takes the keys and the proofs verify-r1 takes. It has no
    // Rust build and no stored module: it is run where one is named, and
    // measured if the rule for a claim's code admits the module.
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
        // The proof of possession is no claim's check: a service asks
        // the code for it, by the code's hash, and the node runs the code
        // as it runs a claim's.
        Line {
            name: "BLS verifyPop",
            module: &bls_module,
            mode: DbMode::verify(),
            accepted: verify_pop(bls, who),
            returns: vec![1],
            refused: verify_pop(bls, account("bob")),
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
        assert_eq!(
            (cold.pages, refused.pages),
            (accepted.pages, accepted.pages),
            "{}",
            line.name
        );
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

    // WHAT A CHECK CAN USE: other keys over other hashes, each key in both
    // of its forms, and every kind of refusal: the ones the whole
    // arithmetic finds (another hash, another key) and the ones found
    // before it (the high s, an s out of range, a proof of another length,
    // a key that is no point). What a signer states for a check is made
    // from the largest of them all, not from the one check of the table.
    let signed_k1 = k1_signed();
    let signed_r1 = r1_signed();
    // (the high s these orders make is the other s of the signature: the
    // curve's library turns it back into the low one)
    {
        let (r, s) = signed_k1[0].proof.split_at(32);
        let high = [r, &order_less(&hex(K1_ORDER), s)[..]].concat();
        let high = k256::ecdsa::Signature::from_slice(&high).unwrap();
        assert_eq!(
            high.normalize_s().unwrap().to_bytes().to_vec(),
            signed_k1[0].proof
        );
        let (r, s) = signed_r1[0].proof.split_at(32);
        let high = [r, &order_less(&hex(R1_ORDER), s)[..]].concat();
        let high = p256::ecdsa::Signature::from_slice(&high).unwrap();
        assert_eq!(
            high.normalize_s().unwrap().to_bytes().to_vec(),
            signed_r1[0].proof
        );
    }
    let signed_p384 = p384_signed();
    let bls_inputs = bls_inputs();

    let mut sets = vec![
        (
            "K1",
            k1,
            &k1_module,
            ecdsa_inputs(&signed_k1, &hex(K1_ORDER)),
        ),
        (
            "R1",
            r1,
            &r1_module,
            ecdsa_inputs(&signed_r1, &hex(R1_ORDER)),
        ),
        ("BLS", bls, &bls_module, bls_inputs),
        (
            "P-384",
            p384,
            &p384_module,
            ecdsa_inputs(&signed_p384, &hex(P384_ORDER)),
        ),
    ];
    if let (Some(module), Some(br1)) = (&br1_module, br1) {
        // (the keys and the signatures of R1)
        sets.push(("BR1", br1, module, ecdsa_inputs(&signed_r1, &hex(R1_ORDER))));
    }
    // For each checker: its kinds of input in the order they are given,
    // each with the least and the most it counted; the pages its instance
    // held; and the most the node drew for one check, the count and the
    // pages.
    let mut seen: Vec<Vec<(&str, u64, u64)>> = Vec::new();
    let mut largest: Vec<u64> = Vec::new();
    let mut held: Vec<u64> = Vec::new();
    for (name, named, _, inputs) in &sets {
        let mut kinds: Vec<(&str, usize, u64, u64)> = Vec::new();
        let mut most = (0u64, "");
        let mut pages = (u64::MAX, 0u64);
        for input in inputs {
            let action = verify_sys(*named, &input.hash, &input.key, &input.proof);
            let check = chain.check(DbMode::verify(), action);
            let expected = match input.refused {
                None => Ok(vec![1]),
                Some(text) => Err(text.to_string()),
            };
            assert_eq!(check.answer, expected, "{name}, {}", input.kind);
            match kinds.iter_mut().find(|kind| kind.0 == input.kind) {
                Some(kind) => {
                    kind.1 += 1;
                    kind.2 = kind.2.min(check.gas);
                    kind.3 = kind.3.max(check.gas);
                }
                None => kinds.push((input.kind, 1, check.gas, check.gas)),
            }
            // (an accepted check makes one call to the node, `setRetval`
            // with a byte: its 500 and the byte are in the count; a
            // refused one aborts, which costs nothing)
            pages = (pages.0.min(check.pages), pages.1.max(check.pages));
            let drawn = check.gas + check.pages * PAGE;
            if drawn > most.0 {
                most = (drawn, input.kind);
            }
        }
        // (the same for every input: none of these checkers grows its
        // memory by what it is given)
        assert_eq!(pages.0, pages.1, "{name}: the pages of its instance");
        held.push(pages.1);
        println!("    (\"{name}\", &[");
        for (kind, count, least, most) in &kinds {
            println!(
                "        (\"{kind}\", {}, {}), // {count}",
                grouped(*least),
                grouped(*most)
            );
        }
        println!("    ]),");
        println!(
            "{name}: {} pages; the most drawn for a check, the count and the pages: {} ({})",
            pages.1, most.0, most.1
        );
        seen.push(kinds.iter().map(|kind| (kind.0, kind.2, kind.3)).collect());
        largest.push(most.0);
    }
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
    for (((name, _, module, _), seen), held) in sets.iter().zip(&seen).zip(&held) {
        if module.stored {
            let pinned = SEEN.iter().find(|pinned| pinned.0 == *name).unwrap();
            assert_eq!(seen[..], *pinned.1, "{name}");
            let pages = PAGES.iter().find(|pinned| pinned.0 == *name).unwrap();
            assert_eq!(*held, pages.1, "{name}: the pages of its instance");
        }
    }

    // WHAT A SIGNER STATES FOR A CHECK BY EACH OF THE FOUR
    // (`psibase::check_need`, the library's table of verifiers) IS MADE BY
    // ONE RULE FROM THE MOST THE NODE DREW FOR A CHECK HERE, the count
    // with its call and the pages of the instance
    // (`psibase::need_by_the_rule`: 30% more, up to a multiple of 500,000).
    // The library records that figure beside each need
    // (`psibase::check_measured`), and for a stored module it is this
    // measurement's, to the unit: a checker that is built again and counts
    // otherwise fails here until the figure, and with it the need, follows.
    // A module the environment named is what a build's own packages hold:
    // the need must cover it all the same, and what the rule makes of it is
    // printed.
    for ((name, _, module, _), largest) in sets.iter().zip(&largest) {
        let by_the_rule = psibase::need_by_the_rule(*largest);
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
                    "{name}: the most drawn for a check is {largest}; by the rule a signer would state {by_the_rule}"
                );
                continue;
            }
        };
        let stated = psibase::check_need(verifier).unwrap();
        if module.stored {
            assert_eq!(psibase::check_measured(verifier), Ok(*largest), "{name}");
            assert_eq!(stated, by_the_rule, "{name}");
        }
        assert!(
            stated >= *largest,
            "{name}: a signer states {stated}, and a check used {largest}"
        );
        println!(
            "{name}: a signer states {stated}, {:.0}% above the most drawn for a check, {largest}; by the rule {by_the_rule}",
            (stated - largest) as f64 * 100.0 / *largest as f64,
        );
    }
}

/// THE VERIFY-K1 A BUILD NAMES IS ADMITTED AND ANSWERS: the entry by which
/// a build holds the module of its own wasm project (the C++ verify-k1,
/// `VerifyK1.wasm`) to what [`what_the_stored_checkers_use`] holds a named
/// module to. That is: the node admits it as a claim's code (a module that
/// holds a float is refused at its first check, in the rule's words); an
/// accepted check answers the one byte 01; and every input of the K1 set,
/// keys in both forms and each kind of refusal, gets the answer or the
/// refusal text that the stored Rust build gets. No figure is pinned for
/// it: its counts are printed, and what a signer states must cover them.
///
/// WITHOUT A MODULE NAMED THIS FAILS: it does not pass on the stored
/// module. A name of a file that is not there fails too, where the module
/// is read.
#[test]
#[ignore = "names a module: CLAIM_GAS_VERIFY_K1=<a build's VerifyK1.wasm>, pass --ignored"]
fn the_verify_k1_that_is_named_is_admitted_and_answers() {
    assert!(
        std::env::var_os("CLAIM_GAS_VERIFY_K1").is_some(),
        "no module is named: this test is of the verify-k1 a build makes, and \
         CLAIM_GAS_VERIFY_K1 names its file"
    );
    what_the_stored_checkers_use();
}

/// The unsigned number at `at` of a module's bytes, in its coding of 7
/// bits a byte; `at` is moved past it.
fn leb(bytes: &[u8], at: &mut usize) -> u64 {
    let (mut value, mut shift) = (0u64, 0);
    loop {
        let byte = bytes[*at];
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            return value;
        }
    }
}

/// The 64 KiB pages the one memory of `module` is made with.
fn memory_pages(module: &[u8]) -> u64 {
    assert_eq!(module[..8], *b"\0asm\x01\0\0\0");
    let mut at = 8;
    while at < module.len() {
        let id = module[at];
        at += 1;
        let size = leb(module, &mut at) as usize;
        if id == 5 {
            assert_eq!(leb(module, &mut at), 1, "one memory");
            // (its flags: whether it names a maximum)
            at += 1;
            return leb(module, &mut at);
        }
        at += size;
    }
    panic!("the module has no memory");
}

/// The global section of `module` (where it lies in the module, from its
/// id to its end) and what its one global starts as.
///
/// A Rust build of a checker has ONE global, its stack pointer: a mutable
/// i32 that starts at the top of the stack, as a constant, and goes down.
/// The stack is first in the memory, the data after it: the stack's top is
/// also its size. Anything else stops here.
fn stack_pointer(module: &[u8]) -> (std::ops::Range<usize>, u32) {
    assert_eq!(module[..8], *b"\0asm\x01\0\0\0");
    let mut at = 8;
    while at < module.len() {
        let begins = at;
        let id = module[at];
        at += 1;
        let size = leb(module, &mut at) as usize;
        let ends = at + size;
        if id == 6 {
            // one global; i32; mutable; `i32.const`
            assert_eq!(
                module[at..at + 4],
                [1, 0x7f, 1, 0x41],
                "one global, a mutable i32 that starts as a constant"
            );
            at += 4;
            let top = leb(module, &mut at);
            // (`end`, and the section ends; and the constant is not
            // negative: its last byte has no sign bit)
            assert_eq!((module[at], at + 1), (0x0b, ends));
            assert_eq!(module[at - 1] & 0x40, 0);
            return (begins..ends, u32::try_from(top).unwrap());
        }
        at = ends;
    }
    panic!("the module has no global");
}

/// `module` with its stack pointer starting at `top`: the same code with a
/// stack of that many bytes. What the stack had above `top` is not used.
fn with_stack(module: &[u8], top: u32) -> Vec<u8> {
    let (section, _) = stack_pointer(module);
    let mut content = vec![1, 0x7f, 1, 0x41];
    let mut rest = top;
    loop {
        let byte = (rest & 0x7f) as u8;
        rest >>= 7;
        if rest == 0 && byte & 0x40 == 0 {
            content.push(byte);
            break;
        }
        content.push(byte | 0x80);
    }
    content.push(0x0b);
    let mut patched = module[..section.start].to_vec();
    patched.extend_from_slice(&[6, content.len() as u8]);
    patched.extend_from_slice(&content);
    patched.extend_from_slice(&module[section.end..]);
    assert_eq!(stack_pointer(&patched).1, top);
    patched
}

/// The cases a file holds for a checker that has no signer here: a JSON
/// array, of each case its `kind`, the `hash` that was signed, the `key`
/// and the `proof` in hexadecimal, and `refused`, the text it is refused
/// with or null. (The packages of verify-fn5 and verify-mld write theirs:
/// `core/tests/claim_cases.rs` of each.)
fn cases_of(file: &std::path::Path) -> Vec<Input> {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let cases: serde_json::Value = serde_json::from_str(&text).unwrap();
    cases
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let text = |member: &str| case[member].as_str().unwrap();
            Input {
                kind: text("kind").to_string().leak(),
                hash: hex(text("hash")).try_into().unwrap(),
                key: hex(text("key")),
                proof: hex(text("proof")),
                refused: case["refused"]
                    .as_str()
                    .map(|text| &*text.to_string().leak()),
            }
        })
        .collect()
}

/// What [`stack_depth`] found of one checker.
struct Depth {
    /// The 64 KiB pages its instance held, the same for every input.
    pages: u64,
    /// The bytes its stack has as it is built.
    built: u32,
    /// How deep its stack goes over the inputs: the smallest stack, in
    /// steps of 16 bytes, with which every input is answered as it is with
    /// the stack it is built with.
    deep: u32,
    /// With 16 bytes less: the kind of the first input that is answered
    /// otherwise, and the answer.
    out: (&'static str, String),
    /// The kinds of input in the order they are given: of each, how many
    /// inputs, and the least and the most one counted.
    counted: Vec<(&'static str, usize, u64, u64)>,
}

/// HOW DEEP THE STACK OF A CHECKER GOES over `inputs`, found with copies
/// of `module` that differ in where the stack pointer starts and in
/// nothing else ([`with_stack`]).
///
/// The stack is first in the memory and goes down: a run that needs more
/// than it has takes its stack pointer below 0, which is an address above
/// the memory, and the first frame it reads or writes there is a trap.
/// (Nothing can be written over instead: there is nothing under the
/// stack.) So a stack is deep enough for an input where the run answers
/// as it does with the stack the module is built with and counts the
/// same, and the depth is the smallest such stack: a search between none
/// and the stack as built. A step is 16 bytes, what the Rust builds keep
/// their stack pointer a multiple of.
fn stack_depth(name: &str, module: &[u8], inputs: &[Input]) -> Depth {
    // What each input is answered and counts with a stack of `top` bytes.
    let answers = |top: Option<u32>, until: &dyn Fn(usize, &Check) -> bool| {
        let module = match top {
            Some(top) => with_stack(module, top),
            None => module.to_vec(),
        };
        let chain = Chain::new("claim-gas-stack", &[("verify", &module[..])]);
        let named = checker(&module);
        let mut checks = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            let action = verify_sys(named, &input.hash, &input.key, &input.proof);
            let check = chain.check(DbMode::verify(), action);
            let stop = until(i, &check);
            checks.push(check);
            if stop {
                break;
            }
        }
        checks
    };
    let (_, built) = stack_pointer(module);
    assert_eq!(built % 16, 0);
    let as_built = answers(None, &|_, _| false);
    let mut counted: Vec<(&'static str, usize, u64, u64)> = Vec::new();
    for (input, check) in inputs.iter().zip(&as_built) {
        let expected = match input.refused {
            None => Ok(vec![1]),
            Some(text) => Err(text.to_string()),
        };
        assert_eq!(check.answer, expected, "{name}, {}", input.kind);
        assert_eq!(check.pages, as_built[0].pages, "{name}, {}", input.kind);
        match counted.iter_mut().find(|kind| kind.0 == input.kind) {
            Some(kind) => {
                kind.1 += 1;
                kind.2 = kind.2.min(check.gas);
                kind.3 = kind.3.max(check.gas);
            }
            None => counted.push((input.kind, 1, check.gas, check.gas)),
        }
    }
    // The first input that a stack of `top` bytes answers otherwise.
    let out = |top: u32| -> Option<(&'static str, String)> {
        let differs = |i: usize, check: &Check| {
            (&check.answer, check.gas) != (&as_built[i].answer, as_built[i].gas)
        };
        let checks = answers(Some(top), &differs);
        let last = checks.len() - 1;
        differs(last, &checks[last]).then(|| {
            let answer = match &checks[last].answer {
                Ok(returned) => format!("returned {returned:?}"),
                Err(text) => text.clone(),
            };
            (inputs[last].kind, answer)
        })
    };
    // (in steps of 16 bytes) `shallow` is not enough, `deep` is
    let (mut shallow, mut deep) = (0, built / 16);
    let mut ran_out = out(0).expect("no stack at all is not enough");
    assert_eq!(out(built), None, "{name}: the stack it is built with");
    while deep - shallow > 1 {
        let middle = shallow + (deep - shallow) / 2;
        match out(16 * middle) {
            Some(found) => {
                shallow = middle;
                ran_out = found;
            }
            None => deep = middle,
        }
    }
    Depth {
        pages: as_built[0].pages,
        built,
        deep: 16 * deep,
        out: ran_out,
        counted,
    }
}

/// HOW DEEP THE STACK OF EACH CHECKER GOES, AND WHAT RUNNING OUT OF IT
/// DOES ([`stack_depth`]): for each of the stored modules over the inputs
/// of `what_the_stored_checkers_use`, and for each other checker the
/// environment names. What a checker is built with is then chosen from
/// the depth: a stack of at least twice what its cases reach.
///
/// A MEASURING TEST: it holds no rule and pins nothing; not in the set.
/// The depths are of the modules, the same on every host.
/// `cargo test -p psinode-native --test claim_gas_checkers measure_how_deep_each_checkers_stack_goes -- --ignored --nocapture`
///
/// The environment names a module in place of a stored one as for
/// `what_the_stored_checkers_use` (`CLAIM_GAS_VERIFY_K1`, `_R1`, `_BLS`,
/// `_384`), and the checkers that have no stored module and no signer
/// here by a module and a file of cases ([`cases_of`]):
/// `CLAIM_GAS_VERIFY_FN5` with `CLAIM_GAS_VERIFY_FN5_CASES`, and
/// `CLAIM_GAS_VERIFY_MLD` with `CLAIM_GAS_VERIFY_MLD_CASES`.
#[test]
#[ignore]
fn measure_how_deep_each_checkers_stack_goes() {
    let stored = |variable: &str, stored: &'static [u8]| module(variable, Some(stored)).unwrap();
    let mut sets = vec![
        (
            "K1",
            stored("CLAIM_GAS_VERIFY_K1", VERIFY_K1_WASM),
            ecdsa_inputs(&k1_signed(), &hex(K1_ORDER)),
        ),
        (
            "R1",
            stored("CLAIM_GAS_VERIFY_R1", VERIFY_R1_WASM),
            ecdsa_inputs(&r1_signed(), &hex(R1_ORDER)),
        ),
        (
            "BLS",
            stored("CLAIM_GAS_VERIFY_BLS", VERIFY_BLS_WASM),
            bls_inputs(),
        ),
        (
            "P-384",
            stored("CLAIM_GAS_VERIFY_384", VERIFY_384_WASM),
            ecdsa_inputs(&p384_signed(), &hex(P384_ORDER)),
        ),
    ];
    for (name, variable) in [
        ("FN-DSA-512", "CLAIM_GAS_VERIFY_FN5"),
        ("ML-DSA", "CLAIM_GAS_VERIFY_MLD"),
    ] {
        let Some(named) = module(variable, None) else {
            println!("{name}: no module named ({variable}), not measured");
            continue;
        };
        let cases = format!("{variable}_CASES");
        let file = std::env::var_os(&cases).unwrap_or_else(|| panic!("{cases} names its cases"));
        sets.push((name, named, cases_of(std::path::Path::new(&file))));
    }
    println!(
        "{:<11} {:>7} {:>6} {:>6} {:>10} {:>10} {:>10} {:>9}   with 16 bytes less",
        "checker", "module", "inputs", "pages", "stack", "deep", "twice", "of KiB"
    );
    let mut counted = Vec::new();
    for (name, module, inputs) in &sets {
        let depth = stack_depth(name, &module.bytes, inputs);
        // The smallest of the sizes a checker is built with that leaves
        // twice the depth.
        let twice = 2 * u64::from(depth.deep);
        let of = [16u64, 32, 64, 128, 256, 512, 1024]
            .into_iter()
            .find(|size| size * 1024 >= twice)
            .expect("a stack of at most 1 MiB");
        println!(
            "{name:<11} {:>7} {:>6} {:>6} {:>10} {:>10} {twice:>10} {of:>9}   {:?}: {}",
            module.bytes.len(),
            inputs.len(),
            depth.pages,
            depth.built,
            depth.deep,
            depth.out.0,
            depth.out.1,
        );
        counted.push((name, depth.pages, depth.counted));
    }
    // What each kind of input counted with the stack the module is built
    // with (for a stored module, what `what_the_stored_checkers_use` pins),
    // and the most the node drew for one check, the count and the pages.
    for (name, pages, counted) in &counted {
        println!("{name}:");
        for (kind, inputs, least, most) in counted {
            println!(
                "    (\"{kind}\", {}, {}), // {inputs}",
                grouped(*least),
                grouped(*most)
            );
        }
        let most = counted.iter().max_by_key(|kind| kind.3).unwrap();
        println!(
            "    {pages} pages; the most drawn for a check, the count and the pages: {} ({})",
            most.3 + pages * PAGE,
            most.0
        );
    }
}

/// WHAT A UNIT BUYS IN THE NODE'S CALLS A CLAIM'S CODE MAY MAKE
/// (doc/consensus/claims-build.md, 4.1, "The node's calls": 500 for a
/// call, 1 for a byte copied, 20 for a byte `sha256` hashes, and a `setup`
/// for each code a run makes). The rows the engine crate's
/// `measure_what_a_counted_unit_buys` cannot have: they are run by the
/// node as it runs verify code, counted under the default pair.
///
/// A MEASURING TEST: it holds no rule and pins nothing. The times are of
/// this build and this machine. Run by hand on a host that is to be
/// measured; not in the set. It is told what a unit of the costliest
/// standard checker takes on that host, in nanoseconds, as the engine
/// crate's test is, and prints beside it what a unit of the stored P-384
/// checker took in this run:
/// `COSTLIEST_CHECKER_UNIT_NS=0.046 cargo test --release -p psinode-native --test claim_gas_checkers measure_what_a_unit_of_the_nodes_calls_buys -- --ignored --nocapture`.
///
/// A row is one module whose `called` makes as many rounds as the number
/// it is handed as its method. It is run with few rounds and with many,
/// and a round is the difference: what is drawn and taken once for a run
/// (making the instances, the `setup` of a code that is called, the
/// pages) is in neither figure.
#[test]
#[ignore]
fn measure_what_a_unit_of_the_nodes_calls_buys() {
    const RUNS: usize = 11;
    const UNIT: &str = "COSTLIEST_CHECKER_UNIT_NS";
    let checker_unit: f64 = std::env::var(UNIT)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "{UNIT}: what a unit of the costliest standard checker takes on this host, \
                 in nanoseconds (`what_the_stored_checkers_use` prints it, `ns/gas`)"
            )
        });
    // A module whose `called` makes `body` as often as its method says,
    // and accepts. At address 0 its memory holds the byte 01, and at 2048
    // the 32 bytes `at_2048` (the hash of code it calls, or nothing).
    let rounds_of = |at_2048: &[u8], body: &str| {
        let at_2048: String = at_2048.iter().map(|byte| format!("\\{byte:02x}")).collect();
        wat::parse_str(format!(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "sha256" (func $sha256 (param i32 i32 i32)))
  (memory (export "memory") 17)
  (data (i32.const 0) "\01")
  (data (i32.const 2048) "{at_2048}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (local $n i32)
    (local.set $n (i32.wrap_i64 (local.get $method)))
    (loop $next
      {body}
      (br_if $next (local.tee $n (i32.sub (local.get $n) (i32.const 1)))))
    (call $setRetval (i32.const 0) (i32.const 1))))"#
        ))
        .unwrap()
    };
    // Code that is called and returns at once.
    let callee = wat::parse_str(
        r#"(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))"#,
    )
    .unwrap();
    let hashes_much = rounds_of(
        &[],
        "(call $sha256 (i32.const 65536) (i32.const 1048576) (i32.const 64))",
    );
    let hashes_nothing = rounds_of(
        &[],
        "(call $sha256 (i32.const 128) (i32.const 0) (i32.const 64))",
    );
    let returns_nothing = rounds_of(&[], "(call $setRetval (i32.const 0) (i32.const 0))");
    // (a call by verify code: no sender, no service, the callee's hash as
    // the action's data)
    let calls = rounds_of(
        &checker(&callee)[..],
        "(drop (call $call (i64.const 0) (i64.const 0) (i64.const 1) (i32.const 2048) \
         (i32.const 32) (i64.const 0) (i32.const 512) (i32.const 16)))",
    );
    let p384_module = module("CLAIM_GAS_VERIFY_384", Some(VERIFY_384_WASM)).unwrap();
    let chain = Chain::new(
        "claim-gas-node-calls",
        &[
            ("verify-384", &p384_module.bytes[..]),
            ("hashes-much", &hashes_much),
            ("hashes-none", &hashes_nothing),
            ("returns-none", &returns_nothing),
            ("calls", &calls),
            ("callee", &callee),
        ],
    );

    // What a unit of the stored P-384 checker takes here: the run of an
    // accepted check without the making of its instance, as
    // `what_the_stored_checkers_use` has it.
    let (hash, key, proof) = p384_signatures().swap_remove(0);
    let accepted = verify_sys(checker(&p384_module.bytes), &hash, &key, &proof);
    let _compiles = chain.check(DbMode::verify(), accepted.clone());
    let mut units: Vec<f64> = (0..RUNS)
        .map(|_| {
            let check = chain.check(DbMode::verify(), accepted.clone());
            assert_eq!(check.answer, Ok(vec![1]));
            (check.time - check.instantiate - check.start).as_secs_f64() * 1e9 / check.gas as f64
        })
        .collect();
    units.sort_by(f64::total_cmp);
    println!(
        "the costliest standard checker's unit here ({UNIT}): {checker_unit} ns; \
         a unit of the stored P-384 checker in this run: {:.3} ns",
        units[units.len() / 2]
    );

    // A run of `rounds` rounds: what the node drew for the whole of it,
    // and the median of the times.
    let measure = |code: &[u8], rounds: u64| {
        let action = psibase::action_by_hash(&checker(code), MethodNumber::new(rounds), &[]);
        let (_, drawn) = chain.timed(action.clone());
        let mut times: Vec<Duration> = (0..RUNS)
            .map(|_| {
                let (time, again) = chain.timed(action.clone());
                // The same every time
                assert_eq!(again, drawn);
                time
            })
            .collect();
        times.sort();
        (drawn, times[times.len() / 2])
    };
    println!(
        "{:<76} {:>13} {:>13} {:>9} {:>9} {:>12}",
        "what a round is", "units a round", "ns a round", "ns a unit", "times it", "2^32 units s"
    );
    for (name, code, few, many) in [
        ("sha256 of 1 MiB", &hashes_much, 1u64, 17u64),
        ("sha256 of nothing", &hashes_nothing, 1_000, 101_000),
        (
            "setRetval of nothing (a call to the node and no more)",
            &returns_nothing,
            1_000,
            101_000,
        ),
        (
            "call of code that is made, which returns at once",
            &calls,
            1_000,
            101_000,
        ),
    ] {
        let (few_drawn, few_time) = measure(code, few);
        let (many_drawn, many_time) = measure(code, many);
        let rounds = (many - few) as f64;
        let drawn = (many_drawn - few_drawn) as f64 / rounds;
        let nanoseconds = (many_time.as_secs_f64() - few_time.as_secs_f64()) * 1e9 / rounds;
        let unit = nanoseconds / drawn;
        println!(
            "{name:<76} {drawn:>13.2} {nanoseconds:>13.1} {unit:>9.4} {:>9.1} {:>12.1}",
            unit / checker_unit,
            unit * (1u64 << 32) as f64 / 1e9,
        );
    }
}

/// The 64 KiB pages the instance of each stored module holds: what its
/// memory is made with (none of them grows it in a check).
const PAGES: [(&str, u64); 4] = [("K1", 1), ("R1", 1), ("BLS", 1), ("P-384", 1)];

/// HOW EACH STORED CHECKER IS BUILT: the folder of its crate under
/// `packages/system`, and the size of the stack its manifest names there
/// (`[package.metadata.psibase] stack-size`, which cargo-psibase gives to
/// the linker of the module): the smallest power of two that holds twice
/// the deepest a check was measured to go
/// (`measure_how_deep_each_checkers_stack_goes`).
const STACKS: [(&str, &str, u32); 4] = [
    ("K1", "VerifyK1/service-rs", 32_768),
    ("R1", "VerifyR1/service-rs", 16_384),
    ("BLS", "VerifyBls/service-rs", 32_768),
    ("P-384", "VerifyP384/service", 16_384),
];

/// THE STORED CHECKERS ARE BUILT WITH THE STACKS THEIR MANIFESTS NAME, AND
/// HOLD THE PAGES PINNED HERE. The stack lies first in a module's memory
/// and the stack pointer starts at its top: where it starts is the size of
/// the stack. A checker built without its key gets the linker's stack of
/// 1 MiB and is made with 17 pages or more, which is more than the default
/// limits for proofs give a claim's code (`claims-build.md`, 4.1,
/// "Memory"); a manifest whose key was changed without the module being
/// built and stored again fails here too.
#[test]
fn the_stored_checkers_have_the_stacks_their_manifests_name() {
    let stored = [
        VERIFY_K1_WASM,
        VERIFY_R1_WASM,
        VERIFY_BLS_WASM,
        VERIFY_384_WASM,
    ];
    let system = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/system");
    for (((name, folder, stack), (paged, pages)), module) in STACKS.iter().zip(&PAGES).zip(stored) {
        assert_eq!(name, paged);
        let manifest = system.join(folder).join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest)
            .unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        let named: Vec<u32> = text
            .lines()
            .filter_map(|line| line.strip_prefix("stack-size = "))
            .map(|bytes| bytes.trim().parse().unwrap())
            .collect();
        assert_eq!(named, [*stack], "{name}: the stack its manifest names");
        assert_eq!(
            stack_pointer(module).1,
            *stack,
            "{name}: where the stored module's stack pointer starts"
        );
        assert_eq!(
            memory_pages(module),
            *pages,
            "{name}: the pages its memory is made with"
        );
    }
}

/// What every kind of input counted when this was last measured, for each
/// stored module: the kinds in the order they are given, each with the
/// least and the most. An accepted check has its one call to the node in
/// it (501). (The run prints these lines, with how many inputs of the
/// kind there were.)
#[rustfmt::skip]
const SEEN: [(&str, &[(&str, u64, u64)]); 4] = [
    ("K1", &[
        ("accepted, key compressed", 12_949_271, 13_222_016), // 32
        ("accepted, key uncompressed", 12_686_589, 12_959_334), // 32
        ("refused: another hash, key compressed", 12_943_745, 13_216_490), // 32
        ("refused: another hash, key uncompressed", 12_681_063, 12_953_808), // 32
        ("refused: another key, compressed", 12_943_745, 13_216_490), // 32
        ("refused: another key, uncompressed", 12_681_063, 12_953_808), // 32
        ("refused: the high s", 351_156, 351_156), // 1
        ("refused: an s of zero", 349_196, 349_196), // 1
        ("refused: a proof one byte short", 55_550, 55_550), // 1
        ("refused: a key that is no point", 339_894, 339_894), // 1
    ]),
    ("R1", &[
        ("accepted, key compressed", 27_494_171, 27_741_395), // 32
        ("accepted, key uncompressed", 27_294_435, 27_541_659), // 32
        ("refused: another hash, key compressed", 27_488_616, 27_735_840), // 32
        ("refused: another hash, key uncompressed", 27_288_762, 27_535_986), // 32
        ("refused: another key, compressed", 27_488_616, 27_735_840), // 32
        ("refused: another key, uncompressed", 27_288_762, 27_535_986), // 32
        ("refused: the high s", 60_981, 60_981), // 1
        ("refused: an s of zero", 293_727, 293_727), // 1
        ("refused: a proof one byte short", 56_163, 56_163), // 1
        ("refused: a key that is no point", 284_421, 284_421), // 1
    ]),
    ("BLS", &[
        ("accepted", 866_957_013, 866_957_013), // 8
        ("refused: another hash", 866_951_158, 866_951_158), // 8
        ("refused: another key", 866_951_158, 866_951_158), // 8
        ("refused: the key uncompressed", 70_964, 70_964), // 1
        ("refused: a proof one byte short", 31_378_899, 31_378_899), // 1
        ("refused: a proof outside the group", 74_399_129, 74_399_129), // 1
        ("refused: a key outside the group", 31_378_550, 31_378_550), // 1
    ]),
    ("P-384", &[
        ("accepted, key compressed", 127_950_131, 127_950_131), // 8
        ("accepted, key uncompressed", 125_511_434, 125_511_434), // 8
        ("refused: another hash, key compressed", 127_944_715, 127_944_715), // 8
        ("refused: another hash, key uncompressed", 125_506_018, 125_506_018), // 8
        ("refused: another key, compressed", 127_944_715, 127_944_715), // 8
        ("refused: another key, uncompressed", 125_506_018, 125_506_018), // 8
        ("refused: the high s", 2_590_182, 2_590_182), // 1
        ("refused: an s of zero", 2_576_117, 2_576_117), // 1
        ("refused: a proof one byte short", 65_277, 65_277), // 1
        ("refused: a key that is no point", 2_564_077, 2_564_077), // 1
    ]),
];

/// What each line of the table counted when this was last measured: an
/// accepted check with the instance's `start`, the same check on the
/// instance once made (each with its one call to the node, 501), the
/// refused check. A stored module that is built
/// again changes them.
const PINNED: [[u64; 3]; 5] = [
    [13_050_856, 13_044_253, 13_045_330],
    [27_618_289, 27_611_686, 27_612_734],
    [866_957_013, 866_950_410, 866_951_158],
    [866_944_739, 866_938_136, 866_938_322],
    [127_950_131, 127_943_962, 127_944_715],
];
