//! The built service, run as the node runs a verify service: `verifySys`
//! in verify mode with the signed hash, the claim and the proof, and
//! nothing else. (The rules themselves are held to the published vectors in
//! ../../core/tests/vectors.rs.)

use p384::ecdsa::signature::Signer;
use p384::ecdsa::{Signature, SigningKey};
use psibase::services::auth_sig::{self, KeySpec, SubjectPublicKeyInfo};
use psibase::{
    account, code_key, AccountNumber, Action, Chain, CodeRow, DbId, MethodNumber, Push, RunMode,
    ServiceWrapper, SignedTransaction, Transaction,
};

const SERVICE: AccountNumber = account!("verify-384");
const ID: [u8; 32] = [0x5a; 32];

// AlgorithmIdentifier { id-ecPublicKey, secp384r1 }
const ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

fn spki(point: &[u8]) -> Vec<u8> {
    let mut key = vec![0x30, (ALGORITHM.len() + 3 + point.len()) as u8];
    key.extend_from_slice(&ALGORITHM);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

/// What the service answered: nothing, or the text it refused with.
///
/// In verify mode the node finds code by its id and never by an account
/// (a claim's code, doc/consensus/claims-build.md, 3.2): so the action and
/// the claim name the id of the code the service's account holds on this
/// chain, read from the chain. The account's number in that place is
/// refused before any code runs.
fn verify(chain: &psibase::Chain, id: &[u8; 32], key: &[u8], proof: &[u8]) -> Option<String> {
    let checker = chain
        .code_id_of(SERVICE)
        .expect("the verify service holds code on this chain");
    let claim = psibase::key_claim(checker, key);
    let trace = chain.run_action(
        RunMode::VERIFY,
        true,
        Action {
            sender: AccountNumber::default(),
            service: claim.service,
            method: MethodNumber::from("verifySys"),
            rawData: psio::to_pssz(&(*id, claim, proof.to_vec())).into(),
        },
    );
    trace
        .error
        .map(|text| String::from_utf8_lossy(text.as_bytes()).into_owned())
}

fn refused(answer: Option<String>, text: &str) {
    let answer = answer.expect("accepted");
    assert!(answer.contains(text), "{answer:?} is not {text:?}");
}

#[psibase::test_case(packages("VerifyP384"))]
fn accepts_the_keys_signature_over_the_id_and_refuses_others(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let signing = SigningKey::from_slice(&[7u8; 48]).unwrap();
    let signature: Signature = signing.sign(&ID);
    let signature = signature.normalize_s().unwrap_or(signature);
    let high = Signature::from_scalars(signature.r(), -*signature.s()).unwrap();
    let proof = signature.to_bytes().to_vec();
    let point = signing.verifying_key().to_encoded_point(false);
    let key = spki(point.as_bytes());
    let compressed = spki(signing.verifying_key().to_encoded_point(true).as_bytes());

    let invalid = "signature invalid";
    let unsupported = "unsupported public key";

    // The key's signature, with either form of the key
    assert_eq!(verify(&chain, &ID, &key, &proof), None);
    assert_eq!(verify(&chain, &ID, &compressed, &proof), None);

    // Another id
    let mut id = ID;
    id[31] ^= 1;
    refused(verify(&chain, &id, &key, &proof), invalid);
    // One bit of the proof: its first byte, and its last
    for at in [0, 95] {
        let mut changed = proof.clone();
        changed[at] ^= 1;
        refused(verify(&chain, &ID, &key, &changed), invalid);
    }
    // The same signature with n - s
    refused(verify(&chain, &ID, &key, &high.to_bytes()), invalid);
    // Too short, too long, none
    refused(verify(&chain, &ID, &key, &proof[..95]), invalid);
    let mut long = proof.clone();
    long.push(0);
    refused(verify(&chain, &ID, &key, &long), invalid);
    refused(verify(&chain, &ID, &key, &[]), invalid);
    // Another key
    let other = SigningKey::from_slice(&[8u8; 48]).unwrap();
    let other = spki(other.verifying_key().to_encoded_point(false).as_bytes());
    refused(verify(&chain, &ID, &other, &proof), invalid);
    // A point that is not on the curve
    let mut off = key.clone();
    *off.last_mut().unwrap() ^= 1;
    refused(verify(&chain, &ID, &off, &proof), "invalid public key");
    // Keys that are not a SubjectPublicKeyInfo of this curve
    refused(verify(&chain, &ID, &key[..119], &proof), unsupported);
    let mut trailing = key.clone();
    trailing.push(0);
    refused(verify(&chain, &ID, &trailing, &proof), unsupported);
    refused(verify(&chain, &ID, point.as_bytes(), &proof), unsupported);
    refused(verify(&chain, &ID, &[], &proof), unsupported);
    Ok(())
}

/// The time of a verification, measured only when asked for: build the
/// tests with VERIFY_BENCH_COUNT=1000 in the environment. Each verification
/// is one `verifySys` run in verify mode in a new instance, as the node runs
/// it, so the figure holds the tester's cost of a run too; verify-r1 and
/// verify-br1 (the C++ services of the tester's packages) are timed the same
/// way beside it, for the proportion.
#[psibase::test_case(packages("VerifyP384"))]
fn time_of_a_verification(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let Some(count) = option_env!("VERIFY_BENCH_COUNT") else {
        return Ok(());
    };
    let count: u32 = count.parse().unwrap();
    let run = |service: AccountNumber, key: &[u8], proof: &[u8]| {
        // (by the id of the service's code, as in `verify`)
        let checker = chain
            .code_id_of(service)
            .expect("the verify service holds code on this chain");
        let action = || {
            let claim = psibase::key_claim(checker, key);
            Action {
                sender: AccountNumber::default(),
                service: claim.service,
                method: MethodNumber::from("verifySys"),
                rawData: psio::to_pssz(&(ID, claim, proof.to_vec())).into(),
            }
        };
        // (the first run compiles or loads the module)
        assert!(chain
            .run_action(RunMode::VERIFY, true, action())
            .error
            .is_none());
        let start = std::time::Instant::now();
        for _ in 0..count {
            assert!(chain
                .run_action(RunMode::VERIFY, true, action())
                .error
                .is_none());
        }
        println!(
            "{service}: {count} verifications, {:.1} us each",
            start.elapsed().as_secs_f64() * 1e6 / count as f64
        );
    };

    let signing = SigningKey::from_slice(&[7u8; 48]).unwrap();
    let signature: Signature = signing.sign(&ID);
    let signature = signature.normalize_s().unwrap_or(signature);
    let point = signing.verifying_key().to_encoded_point(false);
    run(SERVICE, &spki(point.as_bytes()), &signature.to_bytes());

    {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let signing = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap();
        let signature: p256::ecdsa::Signature = signing.sign_prehash(&ID).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        let point = signing.verifying_key().to_encoded_point(false);
        // SubjectPublicKeyInfo { id-ecPublicKey, prime256v1 }
        let mut key = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        key.extend_from_slice(point.as_bytes());
        run(account!("verify-r1"), &key, &signature.to_bytes());
        run(account!("verify-br1"), &key, &signature.to_bytes());
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Which chains have the key type (gofractally/psibase#2554): no package
// names VerifyP384 as a dependency; the DevDefault and ProdDefault sets name
// it themselves, and a chain of the Minimal set is without it. auth-sig
// stores a key only if the chain has the key's verify service.

const REFUSAL: &str = "this chain has no verify-384 service: P-384 keys cannot be used here";
const ALICE: AccountNumber = account!("alice");
const USER: AccountNumber = account!("keyholder");

/// A chain booted with exactly these packages and what they depend on
fn booted(packages: &[&str]) -> Chain {
    let chain = Chain::new();
    let names: Vec<String> = packages.iter().map(|name| name.to_string()).collect();
    chain.boot_with(&Chain::test_registry(), &names).unwrap();
    chain
}

/// Whether the account is a verify service of the chain: it has code, and
/// the node runs that code to check claims
fn is_verify_service(chain: &Chain, service: AccountNumber) -> bool {
    chain
        .kv_get::<CodeRow, _>(DbId::Native, &code_key(service))
        .unwrap()
        .is_some_and(|code| code.codeHash != [0u8; 32] && code.flags & CodeRow::IS_VERIFY != 0)
}

fn exists(chain: &Chain, name: AccountNumber) -> bool {
    psibase::services::accounts::Wrapper::push(chain)
        .exists(name)
        .get()
        .unwrap()
}

fn p384_key(seed: u8) -> (SigningKey, KeySpec) {
    let signing = SigningKey::from_slice(&[seed; 48]).unwrap();
    let key = spki(signing.verifying_key().to_encoded_point(true).as_bytes());
    (signing, KeySpec::of(SubjectPublicKeyInfo(key)))
}

fn r1_key(seed: u8) -> (p256::ecdsa::SigningKey, KeySpec) {
    let signing = p256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap();
    // SubjectPublicKeyInfo { id-ecPublicKey, prime256v1 }, compressed point
    let mut key = vec![
        0x30, 0x39, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x22, 0x00,
    ];
    key.extend_from_slice(signing.verifying_key().to_encoded_point(true).as_bytes());
    (signing, KeySpec::of(SubjectPublicKeyInfo(key)))
}

/// The account's own transaction (auth-sig's `refresh` of itself, which
/// changes nothing) with one claim for `key` and the proof `sign` makes of
/// what a key signs for it: what the chain answered, nothing or its
/// refusal.
///
/// The claim names the code that checks the key by the id of that code,
/// read from the chain (never the checker account's number); the header
/// states the budget for one check by the verifier of the key's type (a
/// need goes by the type of a key, never by an id); and the key signs the
/// hash over the id of the block the header names and the transaction's
/// id.
fn transact_signed(
    chain: &Chain,
    account: AccountNumber,
    key: &KeySpec,
    sign: impl Fn(&[u8; 32]) -> Vec<u8>,
) -> Option<String> {
    transact_stating(chain, account, key, None, sign)
}

/// [`transact_signed`] with the header's budget as given: `None` is the
/// tester's own statement for the key's verifier, under the pair of the
/// chain ([`Chain::signature_budget`]).
fn transact_stating(
    chain: &Chain,
    account: AccountNumber,
    key: &KeySpec,
    budget: Option<u16>,
    sign: impl Fn(&[u8; 32]) -> Vec<u8>,
) -> Option<String> {
    chain.start_block();
    let mut transaction = Transaction {
        tapos: Default::default(),
        actions: vec![auth_sig::Wrapper::pack_from(account).refresh(account)],
        claims: vec![chain.key_claim(&key.key.0)],
    };
    chain.fill_tapos(&mut transaction, 2);
    let verifier = psibase::verifier_for(&key.key.0).expect("a key of a known type");
    transaction.tapos.claimBudget = budget.unwrap_or_else(|| chain.signature_budget(&[verifier]));
    let transaction = psio::to_pssz(&transaction);
    let signed = chain.signed_hash(&transaction);
    chain
        .push(&SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(transaction),
            proofs: vec![sign(&signed).into()],
            ..Default::default()
        })
        .error_text()
}

fn sign_p384(key: &SigningKey) -> impl Fn(&[u8; 32]) -> Vec<u8> + '_ {
    |hash| {
        let signature: Signature = key.sign(hash);
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    }
}

// FAULT: a package of the Minimal set that names VerifyP384 (or a package
// that does) as a dependency, which puts verify-384 into every chain; and
// auth-sig storing a P-384 key by its table of verifiers alone, which leaves
// an account that can never sign. Also: the refusal reaching the key types
// the chain does have.
#[test]
fn a_minimal_chain_has_no_verify_384_and_auth_sig_takes_no_p384_key_there() {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    let chain = booted(&["Minimal"]);
    assert!(!is_verify_service(&chain, SERVICE));
    assert_eq!(
        chain.kv_get_bytes(DbId::Native, &psio::to_key(&code_key(SERVICE))),
        None
    );
    assert!(!exists(&chain, SERVICE));
    // (the chain has auth-sig, and the verifiers of the 256-bit curves)
    for service in ["verify-k1", "verify-r1", "verify-br1"] {
        assert!(is_verify_service(&chain, service.parse().unwrap()));
    }

    chain.new_account(ALICE).unwrap();
    let (_, p384) = p384_key(7);
    let (r1_signing, r1) = r1_key(7);
    let named = KeySpec {
        verifier: Some(SERVICE),
        ..p384.clone()
    };
    let auth = || auth_sig::Wrapper::push_from(&chain, ALICE);
    // As the owner key, as the active key, with the verifier named, and
    // for a new account
    for (owner, active) in [(&p384, &r1), (&r1, &p384), (&r1, &named), (&named, &named)] {
        auth()
            .setKeys(owner.clone(), active.clone())
            .match_error(REFUSAL)
            .unwrap();
        chain.start_block();
        auth()
            .newAccount(USER, owner.clone(), active.clone(), None)
            .match_error(REFUSAL)
            .unwrap();
        chain.start_block();
    }

    // A key of a type the chain verifies is stored, and signs
    auth().setKeys(r1.clone(), r1.clone()).get().unwrap();
    auth()
        .newAccount(USER, r1.clone(), r1.clone(), None)
        .get()
        .unwrap();
    let sign_r1 = |key: &p256::ecdsa::SigningKey, hash: &[u8; 32]| {
        let signature: p256::ecdsa::Signature = key.sign_prehash(hash).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    };
    assert_eq!(
        transact_signed(&chain, USER, &r1, |hash| sign_r1(&r1_signing, hash)),
        None
    );
    let (other, _) = r1_key(8);
    assert!(transact_signed(&chain, USER, &r1, |hash| sign_r1(&other, hash)).is_some());
}

// A TEST SIGNS UNDER THE PAIR ITS CHAIN WROTE
// (doc/consensus/claims-build.md, 4.2). The tester's head
// (`Chain::signing_head`) and its budget (`Chain::signature_budget`) read
// the chain's own claim gas record, and the tester holds a transaction to
// the pair in force at the block it names, as a node does. The pair
// written here is a sixteenth of the default limit and half the default
// setup: what the same check states under the default pair is a sixteenth
// of the gas on this chain, less than any check of a signature uses.
// (In this crate because its tests sign as an account with a key the
// chain's own packages check; the key here is a P-256 one.)
// FAULT: the tester stated every budget under the default pair, so a test
// on a chain that wrote a pair signed what no node takes.
//
// THE PAIR OF THE CHAIN'S OWN ANSWER TO A SIGNER (`transact::signingHead`)
// is compared with the tester's, beside what the two heads name. The
// Transact of the packages is the C++ build, which answered the default
// pair whatever the row said until it read the row
// (gofractally/psibase#3467; the Rust build's answer is held by the Rust
// node's test
// `transact_answers_a_signer_the_pair_in_force_for_the_block_it_names`).
// THAT COMPARISON HAS NOT RUN where it was written, and it fails against
// a set of packages built before that change. Still to do: a transaction
// signed for the chain's own answer.
#[test]
fn a_test_signs_under_the_pair_its_chain_wrote() {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    use psibase::claim_gas::{self, Pair, Record, DEFAULT_PAIR};
    const WRITTEN: Pair = Pair {
        limit: DEFAULT_PAIR.limit / 16,
        setup: DEFAULT_PAIR.setup / 2,
    };
    let mut chain = booted(&["Minimal"]);
    chain.new_account(ALICE).unwrap();
    let (signing, key) = r1_key(7);
    let auth = || auth_sig::Wrapper::push_from(&chain, ALICE);
    auth().setKeys(key.clone(), key.clone()).get().unwrap();
    auth()
        .newAccount(USER, key.clone(), key.clone(), None)
        .get()
        .unwrap();
    let sign = |hash: &[u8; 32]| {
        let signature: p256::ecdsa::Signature = signing.sign_prehash(hash).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    };
    let verifier = psibase::verifier_for(&key.key.0).unwrap();
    let by_default = psibase::signature_budget(DEFAULT_PAIR, &[verifier]).unwrap();

    // No row: the default pair, and the budget stated under it is taken.
    assert_eq!(chain.signing_head().unwrap().pair(), DEFAULT_PAIR);
    assert_eq!(chain.signature_budget(&[verifier]), by_default);
    assert_eq!(transact_signed(&chain, USER, &key, sign), None);

    // THE CHAIN WRITES A PAIR. The row is the record a put the node
    // accepted in block `change` leaves (4.2, G5); the test writes it
    // after that block and before the next (the tester takes no write of
    // `native` while a block is being built), and the next starts on it.
    chain.start_block();
    let change = chain.signing_head().unwrap().headNum + 1;
    chain.finish_block();
    chain.kv_put(
        psibase::ClaimGasRow::DB,
        &psibase::claim_gas_key(),
        &psibase::ClaimGasRow::of_record(&Record {
            current: WRITTEN,
            previous: DEFAULT_PAIR,
            change_block: change,
        }),
    );
    // (a row written between blocks is dropped when the next block starts,
    // unless the tester is told to keep it as the chain's state)
    chain.commit_state();
    chain.start_block();
    let head = chain.signing_head().unwrap();
    assert_eq!((head.headNum, head.refBlockNum), (change, change));
    assert_eq!(head.pair(), WRITTEN);
    let stated = chain.signature_budget(&[verifier]);
    assert_eq!(
        stated,
        psibase::signature_budget(WRITTEN, &[verifier]).unwrap()
    );
    assert_ne!(stated, by_default);

    // The chain's own answer to a signer names what the tester's head
    // names, and carries the pair the chain wrote.
    let own = psibase::services::transact::Wrapper::push(&chain)
        .signingHead()
        .get()
        .unwrap();
    assert_eq!(
        (
            own.headNum,
            own.headTime,
            own.refBlockIndex,
            own.refBlockNum,
            own.refBlockId
        ),
        (
            head.headNum,
            head.headTime,
            head.refBlockIndex,
            head.refBlockNum,
            head.refBlockId
        )
    );
    assert_eq!(own.pair(), WRITTEN);

    // Signed as the tester states: taken.
    assert_eq!(transact_signed(&chain, USER, &key, sign), None);
    // With the budget of the default pair: what it leaves one run on this
    // chain is under what a check of a signature uses, and the
    // transaction is refused for it.
    // (Asked of the library's own figure for this key's checker under
    // the written pair, not of a number: a number written here went
    // stale when the weights of a check's count were frozen.)
    let left = claim_gas::run_limit(WRITTEN, by_default, 1).unwrap();
    let uses = psibase::check_measured_run(verifier).unwrap().used(WRITTEN);
    assert!(
        u128::from(left) < uses,
        "{left} is left for the run, and a check uses {uses}"
    );
    refused(
        transact_stating(&chain, USER, &key, Some(by_default), sign),
        "a run is over the budget",
    );
}

/// On a chain booted with `packages`: verify-384 is a verify service, and
/// an account whose key is a P-384 key transacts signed by that key and by
/// no other. (The account is the tester's producer, which the boot left on
/// `auth-any`: these sets bill for resources, and it is the account that
/// has them.)
fn p384_account_signs(packages: &[&str]) {
    use psibase::services::accounts;
    use psibase::tester::PRODUCER_ACCOUNT;
    let chain = booted(packages);
    assert!(is_verify_service(&chain, SERVICE));

    let (signing, key) = p384_key(7);
    auth_sig::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .setKeys(key.clone(), key.clone())
        .get()
        .unwrap();
    accounts::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .setAuthServ(account!("auth-sig"))
        .get()
        .unwrap();
    assert_eq!(
        transact_signed(&chain, PRODUCER_ACCOUNT, &key, sign_p384(&signing)),
        None
    );
    let (other, _) = p384_key(8);
    assert!(transact_signed(&chain, PRODUCER_ACCOUNT, &key, sign_p384(&other)).is_some());
}

// FAULT: VerifyP384 dropped from a default set's own list (nothing else
// brings it in); a boot that leaves verify-384 out of the first block, where
// every verify service must be; auth-sig refusing a P-384 key on a chain
// that has the verifier.
#[test]
fn a_chain_of_the_development_set_has_p384_account_keys() {
    p384_account_signs(&["DevDefault"]);
}

/// (AuthAny is added to the set as packages/user/Ipfs's store_listings test
/// adds it: the tester's boot gives the producer no key, and the production
/// set has no `auth-any`.)
#[test]
fn a_chain_of_the_production_set_has_p384_account_keys() {
    p384_account_signs(&["ProdDefault", "AuthAny"]);
}
