//! What a key signs (`doc/consensus/claims.md`, section 3;
//! gofractally/psibase#3275): not the transaction's id but the hash of the
//! tag, the WHOLE id of the block the transaction names, and its id. Held
//! here against the rule a secp256k1 checker applies to the 32 bytes it is
//! given.
#![cfg(not(target_family = "wasm"))]

use psibase::*;
use std::str::FromStr;

/// The id these tests give a key's claim (what it is, and where a tool
/// reads it, is tests/claim_ids.rs).
const CHECKER: CodeId = [0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21];

/// The keys as they sign: each with the id its claim names.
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
    let message = secp256k1::Message::from_slice(hash).unwrap();
    secp256k1::SECP256K1.verify_ecdsa(&message, &signature, &public).is_ok()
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
    id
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
    assert_eq!(sha256(&head.bytes_to_sign(&packed).unwrap()), head.signed_hash(&id));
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
    let signed =
        sign_transaction(a_transaction(&head), &head, &signing(std::slice::from_ref(&key)))
            .unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    let id = sha256(signed.transaction.bytes());
    let proof: Vec<u8> = signed.proofs[0].clone().into();

    // The header names the head's block; the claim is the key's.
    assert_eq!(transaction.tapos.refBlockIndex, (387u32 & 0x7f) as u8);
    assert_eq!(named_block(head.headNum, transaction.tapos.refBlockIndex), Some(387));
    assert_eq!(transaction.claims, vec![key_claim(CHECKER, &key.public_key())]);
    assert_eq!(signed.proofs.len(), 1);

    // What the node's verify code is given, and accepts
    assert!(verifies(&key, &signed_hash(&head.refBlockId, &id), &proof));
    assert!(verifies(&key, &head.signed_hash(&id), &proof));

    // Not the transaction's id: what a key signed before this change
    assert!(!verifies(&key, &id, &proof));
    // Not another block of the same number whose id ends in the same 4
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
    assert!(!verifies(&key, &signed_hash(&head.refBlockId, &id), &fork_proof));
}

#[test]
fn the_budget_stated_covers_each_signature_and_no_more_than_needed() {
    let head = head_at(&block_id(1_000, 0x33));
    let pair = head.pair();
    for signatures in 0..4usize {
        let keys: Vec<AnyPrivateKey> = (0..signatures).map(|_| a_key()).collect();
        let signed = sign_transaction(a_transaction(&head), &head, &signing(&keys)).unwrap();
        let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
        let pattern = transaction.tapos.claimBudget;
        assert_eq!(signed.proofs.len(), signatures);
        if signatures == 0 {
            // A transaction with no claim states 0
            assert_eq!(pattern, 0);
            continue;
        }
        // Every run may use what one signature check needs...
        let run = claim_gas::run_limit(pair, pattern, signatures).unwrap();
        assert!(run >= signatures as u64 * claim_gas::SIGNATURE_CHECK, "{signatures}: {run}");
        let used = vec![claim_gas::SIGNATURE_CHECK; signatures];
        assert!(claim_gas::settle(pair, pattern, &used).is_ok());
        // ...and the next smaller pattern would not cover them.
        assert!(claim_gas::settle(pair, pattern - 1, &used).is_err(), "{signatures}");
    }
    // More signatures than the chain's whole limit pays for: refused here,
    // not signed with a budget the chain would refuse.
    let small = SigningHead {
        claimGasLimit: 3 * claim_gas::SIGNATURE_CHECK,
        ..head
    };
    let keys: Vec<AnyPrivateKey> = (0..3).map(|_| a_key()).collect();
    assert!(sign_transaction(a_transaction(&small), &small, &signing(&keys[..2])).is_ok());
    let refused = sign_transaction(a_transaction(&small), &small, &signing(&keys)).unwrap_err();
    assert!(
        refused.to_string().contains("more than the chain allows one transaction's proofs"),
        "{refused}"
    );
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
