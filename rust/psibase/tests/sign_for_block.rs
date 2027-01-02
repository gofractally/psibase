//! What a key signs (`doc/consensus/claims.md`, section 3;
//! gofractally/psibase#3275): not the transaction's id but the hash of the
//! tag, the WHOLE id of the block the transaction names, and its id. Held
//! here against the rule a secp256k1 checker applies to the 32 bytes it is
//! given.
#![cfg(not(target_family = "wasm"))]

use psibase::*;
use std::str::FromStr;

/// The hash these tests give a key's claim (what it is, and where a tool
/// reads it, is tests/claim_hashes.rs).
const CHECKER: Checksum256 = Checksum256([
    0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21, 0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1, 0x43,
    0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62, 0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f, 0x94, 0x76,
]);

/// The keys as they sign: each with the hash its claim names.
fn signing(keys: &[AnyPrivateKey]) -> Vec<CheckedKey> {
    keys.iter().map(|key| key.checked_by(CHECKER)).collect()
}

/// What verify code does with a claim, the 32 bytes and a proof.
fn verifies(key: &AnyPrivateKey, hash: &Checksum256, proof: &[u8]) -> bool {
    // The claim's data is a DER SubjectPublicKeyInfo; the point is its tail.
    let spki = &key.public_key();
    let Ok(public) = secp256k1::PublicKey::from_slice(&spki[spki.len() - 33..]) else {
        return false;
    };
    let Ok(signature) = secp256k1::ecdsa::Signature::from_compact(proof) else {
        return false;
    };
    let message = secp256k1::Message::from_slice(&hash[..]).unwrap();
    secp256k1::SECP256K1
        .verify_ecdsa(&message, &signature, &public)
        .is_ok()
}

fn a_key() -> AnyPrivateKey {
    let key = generate_k1_private_key();
    let wif = wif_encode(&key.secret, key.compressed, key.network).unwrap();
    AnyPrivateKey::from_str(&wif).unwrap()
}

/// The id of a block `number`, its other 28 bytes `fill`.
fn block_id(number: u32, fill: u8) -> Checksum256 {
    let mut id = [fill; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id.into()
}

fn head_at(id: &Checksum256) -> SigningHead {
    SigningHead::of_block(
        u32::from_be_bytes(id[..4].try_into().unwrap()),
        id,
        TimePointSec::from_ticks(1_800_000_000),
        claim_gas::DEFAULT_PAIR,
    )
}

fn a_transaction(head: &SigningHead) -> Transaction {
    Transaction {
        tapos: head.hash_tapos(),
        actions: vec![login_action(
            AccountNumber::from_str("alice").unwrap(),
            AccountNumber::from_str("tokens").unwrap(),
            "not a login: any action",
            0,
        )],
        claims: vec![],
    }
}

/// A program that packs by itself is given the bytes to sign only for a
/// header that names the head's block: a signature for one block under a
/// header that names another is one every node refuses.
#[test]
fn the_bytes_to_sign_are_given_only_under_a_header_that_names_the_heads_block() {
    let head = head_at(&block_id(387, 0x11));
    let packed = psio::to_pssz(&a_transaction(&head));
    let id = sha256(&packed);
    assert_eq!(packed[..4], [0x15, 0, 0, 0]);
    assert_eq!(
        head.bytes_to_sign(&packed),
        Some(signed_hash_preimage(&head.refBlockId, &id))
    );
    assert_eq!(
        sha256(&head.bytes_to_sign(&packed).unwrap()),
        head.signed_hash(&id)
    );
    // The same transaction with the index of another block
    let mut other = a_transaction(&head);
    other.tapos.refBlockIndex ^= 1;
    assert_eq!(head.bytes_to_sign(&psio::to_pssz(&other)), None);
    // A head of another block whose index is not this one
    let later = head_at(&block_id(388, 0x11));
    assert_eq!(later.bytes_to_sign(&packed), None);
    // Not a transaction at all
    assert_eq!(head.bytes_to_sign(&packed[..10]), None);
    assert_eq!(head.bytes_to_sign(&[]), None);
}

#[test]
fn a_signature_is_for_one_block_and_no_other() {
    let key = a_key();
    let head = head_at(&block_id(387, 0x11));
    let signed = sign_transaction(
        a_transaction(&head),
        &head,
        &signing(std::slice::from_ref(&key)),
    )
    .unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    let id = sha256(signed.transaction.bytes());
    let proof: Vec<u8> = signed.proofs[0].clone().into();

    // The header names the head's block; the claim is the key's.
    assert_eq!(transaction.tapos.refBlockIndex, (387u32 & 0x7f) as u8);
    assert_eq!(
        named_block(head.headNum, transaction.tapos.refBlockIndex),
        Some(387)
    );
    assert_eq!(
        transaction.claims,
        vec![key_claim(&CHECKER, &key.public_key())]
    );
    assert_eq!(signed.proofs.len(), 1);

    // What the node's verify code is given, and accepts
    assert!(verifies(&key, &signed_hash(&head.refBlockId, &id), &proof));
    assert!(verifies(&key, &head.signed_hash(&id), &proof));

    // Not the transaction's id: what a key signed before this change
    assert!(!verifies(&key, &id, &proof));
    // Not another block of the same number with an id that ends in the same 4
    // bytes: all the old header's 4 bytes could tell apart.
    let mut other = block_id(387, 0x22);
    other[28..].copy_from_slice(&head.refBlockId[28..]);
    assert_ne!(other, head.refBlockId);
    assert!(!verifies(&key, &signed_hash(&other, &id), &proof));
    // Not "no block": it is no sign-in
    assert!(!verifies(&key, &signed_hash(&NO_BLOCK_ID, &id), &proof));

    // The same transaction signed for that other block has the same id
    // and another signature's hash.
    let on_fork = sign_transaction(
        a_transaction(&head),
        &head_at(&other),
        &signing(std::slice::from_ref(&key)),
    )
    .unwrap();
    assert_eq!(on_fork.transaction.bytes(), signed.transaction.bytes());
    let fork_proof: Vec<u8> = on_fork.proofs[0].clone().into();
    assert!(verifies(&key, &signed_hash(&other, &id), &fork_proof));
    assert!(!verifies(
        &key,
        &signed_hash(&head.refBlockId, &id),
        &fork_proof
    ));
}

/// A P-256 key in a file, as a tool is given one.
fn an_r1_key(dir: &std::path::Path, name: &str) -> AnyPrivateKey {
    let (_public, private) = generate_keypair().unwrap();
    let path = dir.join(name);
    std::fs::write(&path, private).unwrap();
    AnyPrivateKey::from_str(path.to_str().unwrap()).unwrap()
}

/// A P-384 key in a file. The library uses such a key through its
/// verifier's signer module; here a stand-in made of the `p384` crate does
/// the module's two jobs (tests/p384.rs runs the module the build made).
fn a_p384_key(dir: &std::path::Path, name: &str) -> AnyPrivateKey {
    use p384::ecdsa::signature::Signer;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let module = std::sync::Arc::new(SignerModule {
            public_key_of_secret: Box::new(|secret| {
                let key = p384::ecdsa::SigningKey::from_slice(secret)?;
                let point = key.verifying_key().to_encoded_point(true);
                // SEQUENCE { AlgorithmIdentifier { id-ecPublicKey,
                // secp384r1 }, BIT STRING point }
                let mut spki = vec![
                    0x30, 0x46, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
                    0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22, 0x03, 0x32, 0x00,
                ];
                spki.extend_from_slice(point.as_bytes());
                Ok(spki)
            }),
            sign_with_secret: Box::new(|secret, id| {
                let key = p384::ecdsa::SigningKey::from_slice(secret)?;
                let signature: p384::ecdsa::Signature = key.sign(id);
                Ok(signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec())
            }),
        });
        assert!(set_signer_modules(Box::new(move |verifier| {
            assert_eq!(verifier, VERIFY_384);
            Ok(module.clone())
        })));
    });
    let path = dir.join(name);
    std::fs::write(&path, p384_private_key_pem(&[0x5a; 48], true).unwrap()).unwrap();
    AnyPrivateKey::from_str(path.to_str().unwrap()).unwrap()
}

/// The budget a signer states: for each key a setup and what the check of
/// a key of its type needs (`psibase::key_check_need`: the need of the
/// type's default verifier), in the smallest pattern that covers them,
/// whatever code each claim names. (The faults: one figure for every type
/// of key; a budget the keys' checks do not need; a need that goes by the
/// claim's hash, which names code and no account.)
#[test]
fn the_budget_stated_covers_what_each_keys_verifier_needs_and_no_more() {
    let head = head_at(&block_id(1_000, 0x33));
    let pair = head.pair();
    let dir = tempfile::tempdir().unwrap();
    let k1 = a_key();
    let r1 = an_r1_key(dir.path(), "r1.pem");
    let p384 = a_p384_key(dir.path(), "p384.pem");
    assert_eq!(verifier_for(&k1.public_key()), Some(VERIFY_K1));
    assert_eq!(verifier_for(&r1.public_key()), Some(VERIFY_R1));
    assert_eq!(verifier_for(&p384.public_key()), Some(VERIFY_384));
    /// What the check of a P-384 signature needs (`VERIFY_384_NEED`).
    const P384_NEED: u64 = 167_000_000;
    let budget_of = |keys: &[CheckedKey]| {
        let signed = sign_transaction(a_transaction(&head), &head, keys).unwrap();
        assert_eq!(signed.proofs.len(), keys.len());
        let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
        transaction.tapos.claimBudget
    };
    let pattern_of = |keys: &[AnyPrivateKey]| budget_of(&signing(keys));
    // A transaction with no claim states 0
    assert_eq!(pattern_of(&[]), 0);
    for (keys, needs) in [
        (vec![k1.clone()], vec![VERIFY_K1_NEED]),
        (vec![r1.clone()], vec![VERIFY_R1_NEED]),
        (vec![k1.clone(), a_key(), a_key()], vec![VERIFY_K1_NEED; 3]),
        (
            vec![r1.clone(), k1.clone()],
            vec![VERIFY_R1_NEED, VERIFY_K1_NEED],
        ),
        (
            vec![k1.clone(), r1.clone(), an_r1_key(dir.path(), "other.pem")],
            vec![VERIFY_K1_NEED, VERIFY_R1_NEED, VERIFY_R1_NEED],
        ),
        (vec![p384.clone()], vec![P384_NEED]),
        (
            vec![k1.clone(), p384.clone(), r1.clone()],
            vec![VERIFY_K1_NEED, P384_NEED, VERIFY_R1_NEED],
        ),
    ] {
        let pattern = pattern_of(&keys);
        // Every run may use what a check by its verifier needs...
        assert!(
            claim_gas::settle(pair, pattern, &needs).is_ok(),
            "{needs:?}"
        );
        // ...and the next smaller pattern would not cover them.
        assert!(
            claim_gas::settle(pair, pattern - 1, &needs).is_err(),
            "{needs:?}"
        );
        assert_eq!(Some(pattern), claim_gas::budget(pair, &needs), "{needs:?}");
    }
    // The check of a P-256 key is stated as more than that of a K1 key,
    // and that of a P-384 key as more again.
    assert!(pattern_of(std::slice::from_ref(&r1)) > pattern_of(std::slice::from_ref(&k1)));
    assert!(pattern_of(std::slice::from_ref(&p384)) > pattern_of(std::slice::from_ref(&r1)));
    // A sign-in is signed by the same rule.
    let sign_in = sign_login(
        a_transaction(&head),
        pair,
        &signing(&[k1.clone(), p384.clone()]),
    )
    .unwrap();
    let transaction: Transaction = psio::from_pssz(sign_in.transaction.bytes()).unwrap();
    assert_eq!(
        Some(transaction.tapos.claimBudget),
        claim_gas::budget(pair, &[VERIFY_K1_NEED, P384_NEED])
    );

    // By the key's type, whatever code its claim names and wherever the
    // hash was read: a claim holds the hash of its code, and no number
    // goes by one.
    let other_code: Checksum256 = [0x4f; 32].into();
    // (Which accounts `auth-sig` was asked about is for what a person is
    // told; no number goes by it either.)
    let asked = SignsFor::of_accounts(&[], &[]);
    for key in [&k1, &r1, &p384] {
        let stated = pattern_of(std::slice::from_ref(key));
        assert_eq!(budget_of(&[key.checked_by(other_code)]), stated);
        assert_eq!(
            budget_of(&[key.checked_by_the_list(other_code, &asked)]),
            stated
        );
        assert_eq!(
            budget_of(&[key.checked_by_the_list(CHECKER, &asked)]),
            stated
        );
    }

    // More signatures than the chain's whole limit pays for: refused here,
    // not signed with a budget the chain would refuse.
    let small = SigningHead {
        claimGasLimit: 3 * VERIFY_K1_NEED,
        ..head
    };
    let keys: Vec<AnyPrivateKey> = (0..3).map(|_| a_key()).collect();
    assert!(sign_transaction(a_transaction(&small), &small, &signing(&keys[..2])).is_ok());
    let refused = sign_transaction(a_transaction(&small), &small, &signing(&keys)).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "3 signatures need more than the chain allows one transaction's proofs"
    );
}

/// A caller that knows what its checks need states it itself: a claim
/// that is no signature of a key of a known type, or a key whose code it
/// knows to need another number than its type's. One need for each key in
/// the keys' order; the budget covers those, and the library's table is
/// not asked.
#[test]
fn a_caller_states_what_its_checks_need_itself() {
    let head = head_at(&block_id(1_000, 0x33));
    let pair = head.pair();
    let dir = tempfile::tempdir().unwrap();
    let k1 = a_key();
    let p384 = a_p384_key(dir.path(), "p384.pem");
    let keys = signing(&[k1.clone(), p384.clone()]);
    let needs = [VERIFY_K1_NEED, 20_000_000];
    assert_ne!(key_check_need(&p384.public_key()), Ok(needs[1]));
    let signed = sign_transaction_stating(a_transaction(&head), &head, &keys, &needs).unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    assert_eq!(
        transaction.claims,
        vec![
            key_claim(&CHECKER, &k1.public_key()),
            key_claim(&CHECKER, &p384.public_key())
        ]
    );
    assert_eq!(
        Some(transaction.tapos.claimBudget),
        claim_gas::budget(pair, &needs)
    );
    assert_eq!(signed.proofs.len(), 2);
    let id = sha256(signed.transaction.bytes());
    let proof: Vec<u8> = signed.proofs[0].clone().into();
    assert!(verifies(&k1, &head.signed_hash(&id), &proof));
    // (a need under what the table has for the key is stated as it is)
    let signed = sign_transaction_stating(a_transaction(&head), &head, &keys[..1], &[1]).unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    assert_eq!(
        Some(transaction.tapos.claimBudget),
        claim_gas::budget(pair, &[1])
    );
    assert!(claim_gas::budget(pair, &[1]) < claim_gas::budget(pair, &[VERIFY_K1_NEED]));

    // Not one need for each key: nothing is signed.
    for needs in [&[][..], &[1, 2, 3]] {
        let refused =
            sign_transaction_stating(a_transaction(&head), &head, &keys, needs).unwrap_err();
        assert_eq!(
            refused.to_string(),
            format!("{} needs are stated for 2 keys", needs.len())
        );
    }
}

#[test]
fn a_sign_in_names_no_block_and_is_no_transaction() {
    let key = a_key();
    let head = head_at(&block_id(128, 0x44));
    // Its header may say anything in the index: a sign-in's is 0.
    let mut trx = a_transaction(&head);
    trx.tapos.flags = Tapos::DO_NOT_BROADCAST_FLAG;
    let signed = sign_login(trx, head.pair(), &signing(std::slice::from_ref(&key))).unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    assert_eq!(transaction.tapos.refBlockIndex, 0);
    assert_eq!(transaction.tapos.flags, Tapos::DO_NOT_BROADCAST_FLAG);
    assert_ne!(transaction.tapos.claimBudget, 0);
    let id = sha256(signed.transaction.bytes());
    let proof: Vec<u8> = signed.proofs[0].clone().into();
    assert!(verifies(&key, &signed_hash(&NO_BLOCK_ID, &id), &proof));
    // Block 128 is the block index 0 names on this chain: a node that
    // took the sign-in for a transaction would check it against that
    // block's id, and refuse.
    assert_eq!(named_block(head.headNum, 0), Some(128));
    assert!(!verifies(&key, &signed_hash(&head.refBlockId, &id), &proof));
    assert!(!verifies(&key, &id, &proof));
}

#[test]
fn two_sign_ins_of_one_second_differ_by_their_own_number() {
    let alice = AccountNumber::from_str("alice").unwrap();
    let app = AccountNumber::from_str("transact").unwrap();
    let one = login_action(alice, app, "psibase.io", 1);
    let two = login_action(alice, app, "psibase.io", 2);
    assert_ne!(one.rawData, two.rawData);
    // The data is the host and the number, in that order
    let (host, nonce): (String, u32) = psio::from_pssz(&two.rawData).unwrap();
    assert_eq!((host.as_str(), nonce), ("psibase.io", 2));
}

/// THE LIBRARY'S OWN SIGNER STATES WHAT THE HEAD STATES. A transaction
/// signed by [`psibase::sign_transaction`] for a head, and a sign-in
/// signed by [`psibase::sign_login`] under a pair, carry the budget that
/// covers the costliest check measured for the key's type AS IT IS
/// CHARGED UNDER THAT PAIR: what the head states for the key
/// ([`psibase::SigningHead::key_signature_budget`]). (The fault: the
/// signer asking the need with its pages at the default `setup`,
/// 250,000 a page, whatever the head's. Under a larger `setup` that is
/// less than the check is charged, and past the setups of the test
/// above a node refuses what the key signed; under a smaller one it is
/// more than the check needs.)
///
/// UNDER THE DEFAULT PAIR EVERY BYTE IS PINNED: the header, the
/// transaction's id and the proof (the key's signature, which is of
/// that id and the block's) are the ones a signer gives that asks
/// the need by the default page.
#[test]
fn the_librarys_signer_states_the_pages_of_a_check_at_the_heads_setup() {
    use psibase::claim_gas::{self, Pair, Refusal, DEFAULT_PAIR};
    // One key, one block, one transaction: nothing here is drawn, and
    // a K1 signature is the same each time it is made.
    let wif = psibase::wif_encode(&[0x11; 32], true, psibase::WifNetwork::Mainnet).unwrap();
    let key = psibase::AnyPrivateKey::from_str(&wif).unwrap();
    let keys = [key.checked_by([0x93; 32].into())];
    let public = key.public_key();
    assert_eq!(verifier_for(&public), Some(VERIFY_K1));
    let head_under = |pair: Pair| {
        psibase::SigningHead::of_block(
            77,
            &[7; 32].into(),
            psibase::TimePointSec::from_ticks(1_700_000_000),
            pair,
        )
    };
    let under = |setup: u64| Pair {
        limit: claim_gas::DEFAULT_LIMIT,
        setup,
    };
    let a_transaction = |tapos: psibase::Tapos| psibase::Transaction {
        tapos,
        actions: vec![psibase::login_action(
            "alice".parse().unwrap(),
            "tokens".parse().unwrap(),
            "any action",
            0,
        )],
        claims: vec![],
    };
    // What was signed for a head that carries `pair`, as a transaction
    // and as a sign-in: the packed transaction and the one proof.
    let signed_under = |pair: Pair| {
        let head = head_under(pair);
        let sent = a_transaction(head.hash_tapos());
        [
            psibase::sign_transaction(sent.clone(), &head, &keys).unwrap(),
            psibase::sign_login(sent, pair, &keys).unwrap(),
        ]
        .map(|signed| {
            assert_eq!(signed.proofs.len(), 1);
            let proof: Vec<u8> = signed.proofs[0].clone().into();
            (signed.transaction.bytes().to_vec(), proof)
        })
    };
    let header_of = |packed: &[u8]| {
        psio::from_pssz::<psibase::Transaction>(packed)
            .unwrap()
            .tapos
    };
    // The costliest run measured for a check by verify-k1, as a node
    // charges it under a pair.
    let run = check_measured_run(VERIFY_K1).unwrap();
    let charged = |pair: Pair| u64::try_from(run.used(pair)).unwrap();

    // UNDER THE DEFAULT PAIR EVERY BYTE IS PINNED. The header: the
    // head's, with the pattern of one K1 check.
    let head = head_under(DEFAULT_PAIR);
    let [(sent, proof), (login, login_proof)] = signed_under(DEFAULT_PAIR);
    assert_eq!(
        header_of(&sent),
        psibase::Tapos {
            claimBudget: 4639,
            ..head.hash_tapos()
        }
    );
    assert_eq!(
        header_of(&login),
        psibase::Tapos {
            refBlockIndex: 0,
            claimBudget: 4639,
            ..head.hash_tapos()
        }
    );
    // Its 13 bytes as they are packed, after the 4 of the size: the
    // expiration, the flags, the index (77, and 0 in a sign-in) and
    // the budget (4639).
    let hex = |bytes: &[u8]| psio::to_hex_lower(bytes);
    assert_eq!(hex(&sent[4..17]), "08f153650000000000004d1f12");
    assert_eq!(hex(&login[4..17]), "08f15365000000000000001f12");
    // The transaction's id, which with the block's id is all a key
    // signs (the hash of the tag, the block's id and this id), and
    // the proof: the key's signature of those bytes.
    let id = psibase::sha256(&sent);
    assert_eq!(
        hex(&id[..]),
        "0c91a6fd995914476503a6763e09e83e589d538352ab5dcd19ffba8e5950a2a1"
    );
    assert_eq!(
        hex(&proof),
        "b7a6e2052e7936762ad1aee47bd86d527c7ee79c15ee907e8e77af5a90e32da1\
         08c9f95fad0df33fe9d61cf28d8439de356026e4375cb6c75fc3d66451550cbe"
    );
    // The sign-in: the same transaction but for the block it names,
    // signed with no block in the block's place.
    let login_id = psibase::sha256(&login);
    assert_eq!(
        hex(&login_id[..]),
        "50cd63cf10e5a5769a95fb08e6642d1073a276d66d89228f8cc23327dc12821b"
    );
    assert_eq!(
        hex(&login_proof),
        "5a8065408aa3d292333e4a2a1b0ad677798e5313e1b95dab066f86f124d13678\
         5514f433ee1a41b673fc9359a2209e6010786fb74bd40e0558a28833ab930781"
    );

    // UNDER A `setup` PAST THE ONES AT WHICH THE NEED BY THE DEFAULT
    // PAGE STOPS HOLDING THE CHECK (the test above has the first):
    // that statement is refused here, and what the signer states is
    // not. It is what the head states for the key.
    for setup in [20_000_000, 32_000_000, 400_000_000] {
        let pair = under(setup);
        let by_default = claim_gas::budget(pair, &[key_check_need(&public).unwrap()]).unwrap();
        assert_eq!(
            claim_gas::settle(pair, by_default, &[charged(pair)]),
            Err(Refusal::RunOver),
            "a setup of {setup}"
        );
        let stated = head_under(pair).key_signature_budget([&public]).unwrap();
        for (packed, _) in signed_under(pair) {
            let header = header_of(&packed);
            assert!(
                claim_gas::settle(pair, header.claimBudget, &[charged(pair)]).is_ok(),
                "a setup of {setup}: {} is stated",
                header.claimBudget
            );
            assert_eq!(header.claimBudget, stated, "a setup of {setup}");
        }
    }
    // Under a smaller `setup` a page costs less: the signer states
    // what the head states, which is less than by the default page.
    let pair = under(300_000);
    let stated = head_under(pair).key_signature_budget([&public]).unwrap();
    assert!(Some(stated) < claim_gas::budget(pair, &[key_check_need(&public).unwrap()]));
    for (packed, _) in signed_under(pair) {
        assert_eq!(header_of(&packed).claimBudget, stated);
        assert!(claim_gas::settle(pair, stated, &[charged(pair)]).is_ok());
    }
    // A caller that states the need itself is taken at its word under
    // every pair: the table is not asked, and nothing is added. (What
    // is stated here is under what the table has for the key.)
    let pair = under(16_000_000);
    let head = head_under(pair);
    let sent = a_transaction(head.hash_tapos());
    let signed = psibase::sign_transaction_stating(sent, &head, &keys, &[7_000_000]).unwrap();
    assert_eq!(
        Some(header_of(signed.transaction.bytes()).claimBudget),
        claim_gas::budget(pair, &[7_000_000])
    );
}
