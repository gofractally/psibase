//! The suite-3 derivation (`psibase_vault::derivation`) against vectors made
//! apart from it: `packages/user/Vault/vectors/derivation-v3.json`, written
//! by a script of Python's standard library alone (hashlib and plain
//! big-integer curve arithmetic), and read by the browser vault's tests too
//! (`packages/user/Vault/ui/src/passkey/derivation-v3.test.ts`). Every
//! public key here is made by a curve library from the private key this
//! crate derives, so a vector that matches holds the hash chain, the
//! reduction and the curve.

use k256::elliptic_curve::bigint::{Encoding, NonZero, U384, U576};
use k256::elliptic_curve::sec1::ToEncodedPoint;
use psibase_vault::derivation::{self as d, signer, verifier};
use serde_json::Value;
use sha2::{Digest, Sha512};

const VECTORS: &str = include_str!("../../../packages/user/Vault/vectors/derivation-v3.json");

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("the vectors are JSON")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(value: &Value) -> Vec<u8> {
    let text = value.as_str().expect("hex text");
    assert!(text.len() % 2 == 0);
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("hex"))
        .collect()
}

fn fixed<const N: usize>(value: &Value) -> [u8; N] {
    unhex(value).try_into().expect("the length")
}

fn number(value: &Value) -> u64 {
    value
        .as_str()
        .expect("a u64 as decimal text")
        .parse()
        .expect("a u64")
}

/// A type seed's private key and its compressed public key, by the type's
/// rule and a curve library.
fn key_of(verifier_name: &str, type_seed: &[u8; 64]) -> (Vec<u8>, Vec<u8>) {
    match verifier_name {
        "verify-k1" => {
            let key = signer::secp256k1_private_key(type_seed);
            let public = k256::SecretKey::from_slice(&key)
                .expect("a secp256k1 private key")
                .public_key()
                .to_encoded_point(true);
            (key.to_vec(), public.as_bytes().to_vec())
        }
        "verify-r1" => {
            let key = signer::p256_private_key(type_seed);
            let public = p256::SecretKey::from_slice(&key)
                .expect("a P-256 private key")
                .public_key()
                .to_encoded_point(true);
            (key.to_vec(), public.as_bytes().to_vec())
        }
        "verify-384" => {
            let key = signer::p384_private_key(type_seed);
            let public = p384::SecretKey::from_slice(&key)
                .expect("a P-384 private key")
                .public_key()
                .to_encoded_point(true);
            (key.to_vec(), public.as_bytes().to_vec())
        }
        other => panic!("no key type {other}"),
    }
}

fn label_of(verifier_name: &str) -> u64 {
    match verifier_name {
        "verify-k1" => verifier::K1,
        "verify-r1" => verifier::R1,
        "verify-384" => verifier::P384,
        other => panic!("no key type {other}"),
    }
}

#[test]
fn the_vectors_are_of_this_suite_and_these_key_types() {
    let v = vectors();
    assert_eq!(d::SUITE, 3);
    assert_eq!(v["suite"], 3);
    assert_eq!(v["prfInput"], d::PRF_INPUT);
    assert_eq!(v["passkeySecretLabel"], d::PASSKEY_SECRET_LABEL);
    assert_eq!(d::PASSKEY_SECRET_LABEL, "psibase/vault/passkey-secret/v1\n");
    let purposes = &v["purposes"];
    for (name, purpose) in [
        ("root", d::purpose::ROOT),
        ("guest", d::purpose::GUEST),
        ("owner", d::purpose::OWNER),
        ("active", d::purpose::ACTIVE),
        ("listLocator", d::purpose::LIST_LOCATOR),
        ("listKey", d::purpose::LIST_KEY),
        ("vaultWrap", d::purpose::VAULT_WRAP),
        ("vaultSecret", d::purpose::VAULT_SECRET),
        ("typeSeed", d::purpose::TYPE_SEED),
    ] {
        assert_eq!(purposes[name], purpose, "{name}");
    }
    assert_eq!(purposes.as_object().unwrap().len(), 9);
    // A key type's label is the account number of its verify service, as
    // every other program computes an account's number.
    let verifiers = v["verifiers"].as_object().unwrap();
    assert_eq!(verifiers.len(), 3);
    for name in ["verify-k1", "verify-r1", "verify-384"] {
        let of_name = psibase_names::account_number_from_str(name);
        assert_ne!(of_name, 0);
        assert_eq!(label_of(name), of_name, "{name}");
        assert_eq!(number(&verifiers[name]["number"]), of_name, "{name}");
    }
    assert!(v["cases"].as_array().unwrap().len() >= 3);
}

#[test]
fn each_case_the_root_the_seeds_and_each_seeds_key_of_each_type() {
    let v = vectors();
    for case in v["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let chain: [u8; 32] = fixed(&case["chainId"]);
        let account = number(&case["accountNumber"]);
        assert_eq!(
            psibase_names::account_number_from_str(case["account"].as_str().unwrap()),
            account,
            "{name}"
        );
        let secret: [u8; 64] = fixed(&case["secret"]);
        let root = d::passkey_root(&chain, &secret);
        assert_eq!(hex(&root), case["root"], "{name}: root");
        // The secret key shown for the root is the root; typed back, it is
        // that root. W is in neither.
        let shown = d::exported_secret_key(&root);
        assert_eq!(shown, case["secretKey"].as_str().unwrap(), "{name}");
        assert_ne!(shown, case["secret"].as_str().unwrap(), "{name}");
        assert_eq!(d::typed_secret_key(&shown), Some(root), "{name}");
        check_below(name, case, &chain, &root);
    }
}

/// What a root makes on one network, against one of the file's `cases` or
/// `secretKeys`.
fn check_below(name: &str, case: &Value, chain: &[u8; 32], root: &[u8; 64]) {
    let account = number(&case["accountNumber"]);
    {
        let chain = *chain;
        let root = *root;
        let owner = d::owner_seed(&chain, &root, account, number(&case["ownerSeq"]));
        assert_eq!(hex(&owner), case["ownerSeed"], "{name}: owner seed");
        let active = d::active_seed(&chain, &owner, account, number(&case["activeSeq"]));
        assert_eq!(hex(&active), case["activeSeed"], "{name}: active seed");
        let guest = d::guest_seed(&chain, &root);
        assert_eq!(hex(&guest), case["guestSeed"], "{name}: guest seed");

        for (seed, keys, types) in [
            (&owner, &case["owner"], 3),
            (&active, &case["active"], 3),
            (&guest, &case["guest"], 1),
        ] {
            let keys = keys.as_object().unwrap();
            assert_eq!(keys.len(), types, "{name}");
            for (verifier_name, key) in keys {
                let typed = d::type_seed(&chain, seed, label_of(verifier_name));
                assert_eq!(hex(&typed), key["typeSeed"], "{name}: {verifier_name}");
                let (private, public) = key_of(verifier_name, &typed);
                assert_eq!(
                    hex(&private),
                    key["privateKey"],
                    "{name}: {verifier_name} private key"
                );
                assert_eq!(
                    hex(&public),
                    key["publicKey"],
                    "{name}: {verifier_name} public key"
                );
            }
        }
        // What an account's keys and the guest key are today: the secp256k1 key of the seed.
        for (seed, keys) in [
            (&owner, &case["owner"]),
            (&active, &case["active"]),
            (&guest, &case["guest"]),
        ] {
            assert_eq!(
                hex(&d::k1_private_key(&chain, seed)),
                keys["verify-k1"]["privateKey"],
                "{name}"
            );
        }

        // The root's other uses: the leading 32 bytes of their own hashes.
        assert_eq!(
            hex(&d::list_locator(&chain, &root)),
            case["listLocator"],
            "{name}"
        );
        assert_eq!(hex(&d::list_key(&chain, &root)), case["listKey"], "{name}");
        assert_eq!(
            hex(&d::vault_wrap_key(&chain, &root, account)),
            case["vaultWrapKey"],
            "{name}"
        );
        assert_eq!(
            hex(&d::vault_secret(&chain, &root, account)),
            case["vaultSecret"],
            "{name}"
        );
    }
}

/// A SECRET KEY TYPED IN PLACE OF A PASSKEY IS THE ROOT of the network it is
/// typed on: the file's `secretKeys`, each a key as a person types it and
/// what its 64 bytes, used as the root as they are, make there.
#[test]
fn a_secret_key_typed_is_the_root_of_the_network_it_is_typed_on() {
    let v = vectors();
    let keys = v["secretKeys"].as_array().unwrap();
    assert!(keys.len() >= 3);
    let mut pasted = 0;
    for case in keys {
        let name = case["name"].as_str().unwrap();
        let chain: [u8; 32] = fixed(&case["chainId"]);
        let typed = case["typed"].as_str().unwrap();
        let root = d::typed_secret_key(typed).unwrap_or_else(|| panic!("{name}: a secret key"));
        assert_eq!(
            hex(&root),
            case["root"],
            "{name}: the typed bytes are the root"
        );
        assert_eq!(case["root"], case["secretKey"], "{name}");
        // Shown again, it is the key that was typed, as a key is written.
        assert_eq!(
            d::exported_secret_key(&root),
            case["secretKey"].as_str().unwrap(),
            "{name}"
        );
        pasted += usize::from(typed != case["secretKey"].as_str().unwrap());
        assert_eq!(
            psibase_names::account_number_from_str(case["account"].as_str().unwrap()),
            number(&case["accountNumber"]),
            "{name}"
        );
        check_below(name, case, &chain, &root);
    }
    assert!(pasted >= 1, "no key is as a person pastes it");

    // The same key typed on two networks: the same root (it is the root),
    // and other keys on each.
    let (here, there) = (&keys[0], &keys[1]);
    assert_eq!(here["typed"], there["typed"]);
    assert_ne!(here["chainId"], there["chainId"]);
    assert_eq!(
        d::typed_secret_key(here["typed"].as_str().unwrap()),
        d::typed_secret_key(there["typed"].as_str().unwrap())
    );
    assert_eq!(here["root"], there["root"]);
    assert_ne!(here["ownerSeed"], there["ownerSeed"]);
}

/// A passkey's answer on two networks is two different roots, so two
/// different secret keys: the key shown on one is not the passkey's root on
/// the other.
#[test]
fn a_passkeys_secret_key_is_of_one_network() {
    let v = vectors();
    let keys = v["secretKeys"].as_array().unwrap();
    let here: [u8; 32] = fixed(&keys[0]["chainId"]);
    let there: [u8; 32] = fixed(&keys[1]["chainId"]);
    assert_ne!(here, there);
    let secret = d::passkey_secret(&[0xa1; 32]);
    let shown_here = d::exported_secret_key(&d::passkey_root(&here, &secret));
    let shown_there = d::exported_secret_key(&d::passkey_root(&there, &secret));
    assert_ne!(shown_here, shown_there);
    assert_ne!(shown_here, hex(&secret));
    assert_ne!(shown_there, hex(&secret));
    // The key shown here, typed there, is a root there: not the passkey's.
    let strayed = d::typed_secret_key(&shown_here).unwrap();
    assert_ne!(strayed, d::passkey_root(&there, &secret));
    assert_ne!(
        d::owner_seed(&there, &strayed, 1, 0),
        d::owner_seed(&there, &d::passkey_root(&there, &secret), 1, 0)
    );
}

/// The verify-384 signer module's vectors (what a loader holds a fetched
/// signer.wasm to before it gives it a real seed) say they take their type
/// seeds and secrets from the derivation vectors. Held to it here: each is
/// one case's owner or active P-384 key, none is missing, and its secret
/// and public key are what this crate makes of its type seed.
#[test]
fn the_p384_signer_modules_vectors_are_these_cases_keys() {
    const SIGNER: &str =
        include_str!("../../../packages/system/VerifyP384/listing/signer-vectors.json");
    // SubjectPublicKeyInfo of a compressed P-384 point: what precedes the 49 bytes.
    const SPKI: &str = "3046301006072a8648ce3d020106052b81040022033200";
    let signer: Value = serde_json::from_str(SIGNER).expect("the signer's vectors are JSON");
    assert_eq!(signer["verifier"], "verify-384");
    let mut theirs: Vec<&Value> = signer["vectors"].as_array().unwrap().iter().collect();
    let v = vectors();
    for case in v["cases"].as_array().unwrap() {
        for slot in ["owner", "active"] {
            let name = format!("{}; {slot}", case["name"].as_str().unwrap());
            let key = &case[slot]["verify-384"];
            let at = theirs
                .iter()
                .position(|t| t["name"] == name.as_str())
                .unwrap_or_else(|| panic!("the signer's vectors have no \"{name}\""));
            let their = theirs.remove(at);
            assert_eq!(their["typeSeed"], key["typeSeed"], "{name}: type seed");
            assert_eq!(their["secret"], key["privateKey"], "{name}: secret");
            let (private, public) = key_of("verify-384", &fixed(&their["typeSeed"]));
            assert_eq!(hex(&private), their["secret"], "{name}: secret of the seed");
            assert_eq!(
                format!("{SPKI}{}", hex(&public)),
                their["publicKey"].as_str().unwrap(),
                "{name}: public key"
            );
        }
    }
    assert!(
        theirs.is_empty(),
        "signer vectors of no case here: {:?}",
        theirs.iter().map(|t| &t["name"]).collect::<Vec<_>>()
    );
}

#[test]
fn the_wide_number_is_reduced_to_a_private_key_at_the_edges() {
    let v = vectors();
    let reductions = v["reductions"].as_array().unwrap();
    assert!(reductions.len() >= 27);
    for r in reductions {
        let wide = unhex(&r["wide"]);
        let what = format!("{}: {}", r["curve"], r["what"]);
        let key = match r["curve"].as_str().unwrap() {
            "secp256k1" => {
                assert_eq!(wide.len(), 48);
                signer::reduce_wide(&wide, &signer::SECP256K1_ORDER).to_vec()
            }
            "P-256" => {
                assert_eq!(wide.len(), 48);
                signer::reduce_wide(&wide, &signer::P256_ORDER).to_vec()
            }
            "P-384" => {
                assert_eq!(wide.len(), 72);
                signer::reduce_wide(&wide, &signer::P384_ORDER).to_vec()
            }
            other => panic!("no curve {other}"),
        };
        assert_eq!(hex(&key), r["privateKey"], "{what}");
    }
}

/// SHA-512(seed || 0) || SHA-512(seed || 1), cut to `W` bytes: the stream of
/// the rule, written again here.
fn stream<const W: usize>(seed: &[u8; 64]) -> [u8; W] {
    let mut all = Vec::new();
    for i in 0..2u8 {
        let mut hash = Sha512::new();
        hash.update(seed);
        hash.update([i]);
        all.extend_from_slice(&hash.finalize());
    }
    all[..W].try_into().unwrap()
}

#[test]
fn a_private_key_is_never_zero_and_always_below_the_order_over_many_seeds() {
    // The same reduction by a big-integer library, and the curve libraries'
    // own test of a private key (1 <= d < n).
    let below = |order: &[u8]| {
        let mut wide = [0u8; 48];
        wide[48 - order.len()..].copy_from_slice(order);
        NonZero::new(U384::from_be_slice(&wide).wrapping_sub(&U384::ONE)).unwrap()
    };
    let k1 = below(&signer::SECP256K1_ORDER);
    let r1 = below(&signer::P256_ORDER);
    let p384 = {
        let mut wide = [0u8; 72];
        wide[24..].copy_from_slice(&signer::P384_ORDER);
        NonZero::new(U576::from_be_slice(&wide).wrapping_sub(&U576::ONE)).unwrap()
    };
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..2000u32 {
        let seed: [u8; 64] = Sha512::digest(i.to_le_bytes()).into();

        let key = signer::secp256k1_private_key(&seed);
        k256::SecretKey::from_slice(&key).expect("1 <= d < n on secp256k1");
        let want = U384::from_be_slice(&stream::<48>(&seed))
            .rem(&k1)
            .wrapping_add(&U384::ONE);
        assert_eq!(key[..], want.to_be_bytes()[16..], "secp256k1 seed {i}");
        assert_eq!(want.to_be_bytes()[..16], [0u8; 16]);
        seen.insert(key.to_vec());

        let key = signer::p256_private_key(&seed);
        p256::SecretKey::from_slice(&key).expect("1 <= d < n on P-256");
        let want = U384::from_be_slice(&stream::<48>(&seed))
            .rem(&r1)
            .wrapping_add(&U384::ONE);
        assert_eq!(key[..], want.to_be_bytes()[16..], "P-256 seed {i}");
        seen.insert(key.to_vec());

        let key = signer::p384_private_key(&seed);
        p384::SecretKey::from_slice(&key).expect("1 <= d < n on P-384");
        let want = U576::from_be_slice(&stream::<72>(&seed))
            .rem(&p384)
            .wrapping_add(&U576::ONE);
        assert_eq!(key[..], want.to_be_bytes()[24..], "P-384 seed {i}");
        seen.insert(key.to_vec());
    }
    assert_eq!(seen.len(), 6000);
}

/// A passkey's answer, the W it is made into, W's root on one network, that
/// root written as a secret key and typed back, and what the root makes: the
/// file's `passkeys`, which the browser vault's code wrote.
#[test]
fn a_passkeys_answer_its_root_and_the_root_typed_back_as_a_secret_key_are_one_root_and_keys() {
    let v = vectors();
    let passkeys = v["passkeys"].as_array().unwrap();
    assert!(passkeys.len() >= 2);
    let public = |seed: &[u8; 64], chain: &[u8; 32]| {
        let key = d::k1_private_key(chain, seed);
        hex(k256::SecretKey::from_slice(&key)
            .expect("a secp256k1 private key")
            .public_key()
            .to_encoded_point(true)
            .as_bytes())
    };
    for p in passkeys {
        let name = p["name"].as_str().unwrap();
        let chain: [u8; 32] = fixed(&p["chainId"]);
        let answer: [u8; 32] = fixed(&p["answer"]);
        let account = psibase_names::account_number_from_str(p["account"].as_str().unwrap());
        assert_ne!(account, 0, "{name}");

        // By the passkey.
        let secret = d::passkey_secret(&answer);
        assert_eq!(hex(&secret), p["secret"], "{name}: W");
        let root = d::passkey_root(&chain, &secret);
        assert_eq!(hex(&root), p["root"], "{name}: root");

        // The root, shown (it is not W); then typed back, as a person
        // pastes it: the root itself, with nothing done to it.
        let shown = d::exported_secret_key(&root);
        assert_eq!(shown, p["secretKeyText"].as_str().unwrap(), "{name}");
        assert_eq!(p["secretKeyText"], p["root"], "{name}");
        assert_ne!(p["secretKeyText"], p["secret"], "{name}");
        let pasted = format!(" 0x{}\n", shown.to_uppercase().replace("AB", "A B"));
        let typed_root = d::typed_secret_key(&pasted).expect("a secret key");
        assert_eq!(typed_root, root, "{name}: the root of the key typed back");

        for (root, way) in [(&root, "passkey"), (&typed_root, "typed")] {
            let owner = d::owner_seed(&chain, root, account, number(&p["ownerSeq"]));
            let active = d::active_seed(&chain, &owner, account, number(&p["activeSeq"]));
            let guest = d::guest_seed(&chain, root);
            assert_eq!(public(&owner, &chain), p["ownerPublicKey"], "{name} {way}");
            assert_eq!(
                public(&active, &chain),
                p["activePublicKey"],
                "{name} {way}"
            );
            assert_eq!(public(&guest, &chain), p["guestPublicKey"], "{name} {way}");
        }
    }
}

#[test]
fn a_secret_key_is_exactly_128_hex_digits_as_typed() {
    let key = "5a".repeat(64);
    assert_eq!(d::typed_secret_key(&key), Some([0x5a; 64]));
    assert_eq!(d::exported_secret_key(&[0x5a; 64]), key);
    assert_eq!(d::typed_secret_key(&key[..64]), None);
    assert_eq!(d::typed_secret_key(&key[..127]), None);
    assert_eq!(d::typed_secret_key(&format!("{key}5")), None);
    assert_eq!(d::typed_secret_key(""), None);
}

#[test]
fn nothing_of_suite_2_is_left_in_the_module() {
    let source = include_str!("../src/derivation.rs");
    assert!(source.contains("pub const SUITE: u32 = 3;"));
    // One hash, and it is SHA-512: no SHA-256, no counter tried again.
    assert!(!source.contains("Sha256"));
    assert!(!source.to_lowercase().contains("counter starts"));
    // (H, a type seed's stream, and W of a passkey's answer.)
    assert_eq!(source.matches("Sha512::new()").count(), 3);
    // Each of the root's uses and each seed takes 64 bytes.
    assert_eq!(std::mem::size_of::<d::Wide>(), 64);
}
