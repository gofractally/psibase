//! The suite-3 derivation (`psibase_vault::derivation`) against vectors made
//! apart from it: `packages/user/Vault/vectors/derivation-v3.json`, all of
//! it written by a script of Python's standard library alone (hashlib, its
//! own base58 and plain big-integer curve arithmetic), and read by the
//! browser vault's tests too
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
        ("seed", d::purpose::SEED),
    ] {
        assert_eq!(purposes[name], purpose, "{name}");
    }
    assert_eq!(d::purpose::SEED, 11);
    assert_eq!(purposes.as_object().unwrap().len(), 10);
    // (10 is reserved: no purpose here has it.)
    assert!(purposes.as_object().unwrap().values().all(|p| p != 10));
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
        let root = d::root_from(&chain, &secret);
        assert_eq!(hex(&root), case["root"], "{name}: root");
        check_below(name, case, &chain, &root);
    }
}

/// What a root makes on one network, against one of the file's `cases`,
/// `passkeys` or `secretKeys`.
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

/// From a network's seed: the seed as it is written, W, the root, and what
/// the root makes there. One of the file's `passkeys` or `secretKeys`.
fn check_from_seed(name: &str, case: &Value, chain: &[u8; 32], seed: &[u8; 32]) {
    assert_eq!(hex(seed), case["seed"], "{name}: seed");
    assert_eq!(
        d::exported_secret_key(seed).as_deref(),
        case["secretKey"].as_str(),
        "{name}: the seed as it is written"
    );
    let w = d::widened(seed);
    assert_eq!(hex(&w), case["secret"], "{name}: W");
    assert_eq!(
        hex(&d::root_from(chain, &w)),
        case["root"],
        "{name}: root of W"
    );
    let root = d::root_of_seed(chain, seed);
    assert_eq!(hex(&root), case["root"], "{name}: root of the seed");
    assert_eq!(
        psibase_names::account_number_from_str(case["account"].as_str().unwrap()),
        number(&case["accountNumber"]),
        "{name}"
    );
    check_below(name, case, chain, &root);
}

/// A passkey's answer, this network's seed of it, the seed written as a
/// secret key, W, the root and what the root makes: the file's `passkeys`.
#[test]
fn a_passkeys_answer_its_seed_the_seed_written_w_the_root_and_what_it_makes() {
    let v = vectors();
    let passkeys = v["passkeys"].as_array().unwrap();
    assert!(passkeys.len() >= 3);
    for p in passkeys {
        let name = p["name"].as_str().unwrap();
        let chain: [u8; 32] = fixed(&p["chainId"]);
        let answer: [u8; 32] = fixed(&p["answer"]);
        let seed = d::passkey_seed(&chain, &answer);
        check_from_seed(name, p, &chain, &seed);
    }
}

/// One passkey on two networks has two seeds, so two secret keys, two roots
/// and other keys: a key that leaks is of one network.
#[test]
fn one_passkey_on_two_networks_has_two_seeds_and_two_secret_keys() {
    let v = vectors();
    let (here, there) = (&v["passkeys"][0], &v["passkeys"][1]);
    assert_eq!(here["answer"], there["answer"]);
    let answer: [u8; 32] = fixed(&here["answer"]);
    let (chain_here, chain_there): ([u8; 32], [u8; 32]) =
        (fixed(&here["chainId"]), fixed(&there["chainId"]));
    assert_ne!(chain_here, chain_there);
    let (seed_here, seed_there) = (
        d::passkey_seed(&chain_here, &answer),
        d::passkey_seed(&chain_there, &answer),
    );
    assert_ne!(seed_here, seed_there);
    assert_ne!(seed_here, answer);
    let (shown_here, shown_there) = (
        d::exported_secret_key(&seed_here).unwrap(),
        d::exported_secret_key(&seed_there).unwrap(),
    );
    assert_eq!(shown_here, here["secretKey"].as_str().unwrap());
    assert_eq!(shown_there, there["secretKey"].as_str().unwrap());
    assert_ne!(shown_here, shown_there);
    // The key shown here, typed there, is a seed there: not the passkey's.
    let strayed = d::typed_secret_key(&shown_here).expect("a secret key");
    assert_eq!(strayed, seed_here);
    let strayed_root = d::root_of_seed(&chain_there, &strayed);
    assert_ne!(hex(&strayed_root), there["root"].as_str().unwrap());
    assert_ne!(hex(&strayed_root), here["root"].as_str().unwrap());
}

/// A SECRET KEY TYPED IN PLACE OF A PASSKEY HOLDS THE SEED of the network it
/// is typed on: the file's `secretKeys`, each a key as a person types it and
/// what its 32 bytes, used as the seed as they are, make there.
#[test]
fn a_secret_key_typed_holds_the_seed_of_the_network_it_is_typed_on() {
    let v = vectors();
    let keys = v["secretKeys"].as_array().unwrap();
    assert!(keys.len() >= 4);
    let (mut pasted, mut older) = (0, 0);
    for case in keys {
        let name = case["name"].as_str().unwrap();
        let chain: [u8; 32] = fixed(&case["chainId"]);
        let typed = case["typed"].as_str().unwrap();
        let seed = d::typed_secret_key(typed)
            .unwrap_or_else(|why| panic!("{name}: not read as a secret key: {}", why.name()));
        check_from_seed(name, case, &chain, &seed);
        pasted += usize::from(typed.contains(' '));
        older += usize::from(typed.len() == 51 && typed.starts_with('5'));
        // Written again it is the one form a key is written in.
        let written = case["secretKey"].as_str().unwrap();
        assert_eq!(written.len(), 52, "{name}");
        assert!(
            written.starts_with('K') || written.starts_with('L'),
            "{name}"
        );
    }
    assert!(pasted >= 1, "no key is as a person pastes it");
    assert!(older >= 1, "no key is in the older form");

    // A passkey's secret key typed where it was shown is the passkey's own
    // seed and root there; typed on another network it is the same seed and
    // neither network's root of the passkey.
    let (here, there) = (&v["passkeys"][0], &v["passkeys"][1]);
    assert_eq!(keys[0]["typed"], here["secretKey"]);
    assert_eq!(keys[0]["chainId"], here["chainId"]);
    assert_eq!(keys[0]["root"], here["root"]);
    assert_eq!(keys[1]["typed"], here["secretKey"]);
    assert_eq!(keys[1]["chainId"], there["chainId"]);
    assert_eq!(keys[1]["seed"], here["seed"]);
    assert_ne!(keys[1]["root"], here["root"]);
    assert_ne!(keys[1]["root"], there["root"]);
}

/// What is typed and is no secret key is read as none, each for its reason:
/// the file's `refused`.
#[test]
fn what_is_typed_and_is_no_secret_key_is_refused_for_its_reason() {
    let v = vectors();
    let refused = v["refused"].as_array().unwrap();
    let mut reasons = std::collections::BTreeSet::new();
    for r in refused {
        let what = r["what"].as_str().unwrap();
        let reason = r["reason"].as_str().unwrap();
        assert_eq!(
            d::typed_secret_key(r["typed"].as_str().unwrap()).map_err(d::NotAKey::name),
            Err(reason),
            "{what}"
        );
        reasons.insert(reason);
    }
    assert_eq!(
        reasons.into_iter().collect::<Vec<_>>(),
        [
            "check",
            "empty",
            "not-a-key",
            "start",
            "test-network",
            "too-long",
            "too-short"
        ]
    );
}

/// 32 bytes as a seed: themselves where they are a key number, and made one
/// by the key numbers' own rule where they are not. The file's `seedRule`.
#[test]
fn thirty_two_bytes_as_a_seed() {
    let v = vectors();
    let rule = v["seedRule"].as_array().unwrap();
    for what in ["one", "n-1", "zero", "n", "all ones"] {
        assert!(rule.iter().any(|r| r["what"] == what), "{what}");
    }
    for r in rule {
        let what = r["what"].as_str().unwrap();
        let bytes: [u8; 32] = fixed(&r["bytes"]);
        let seed = d::as_seed(&bytes);
        assert_eq!(hex(&seed), r["seed"], "{what}");
        // A seed is a key number by the curve library's own test, and every
        // seed can be written and read back.
        k256::SecretKey::from_slice(&seed).expect("1 <= seed < n on secp256k1");
        let written = d::exported_secret_key(&seed).expect("a seed is written");
        assert_eq!(d::typed_secret_key(&written), Ok(seed), "{what}");
    }
}

/// A key is written from a key number only, as 52 characters that start
/// with K or L.
#[test]
fn a_secret_key_is_written_from_a_key_number_only() {
    assert_eq!(d::exported_secret_key(&[0; 32]), None);
    assert_eq!(d::exported_secret_key(&signer::SECP256K1_ORDER), None);
    // (Bitcoin's own example of the form.)
    let example: [u8; 32] = fixed(&Value::from(
        "0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d",
    ));
    assert_eq!(
        d::exported_secret_key(&example).as_deref(),
        Some("KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617")
    );
    assert_eq!(
        d::as_typed("  Kwd MAj\r\nGme\t0OIl-r:Y"),
        "KwdMAjGmerY",
        "spaces, line ends and what is no character of a key are dropped; no case is changed"
    );
}

/// The seed of an answer is the leading 32 bytes of the network's own hash
/// of it, written out here: another on every network, and not the answer.
#[test]
fn the_seed_of_an_answer_is_the_leading_half_of_the_networks_hash_of_it() {
    let (chain, answer) = ([7u8; 32], [0xa1u8; 32]);
    let mut hash = Sha512::new();
    hash.update([3, 0, 0, 0, 11]);
    hash.update(chain);
    hash.update(answer);
    let want: [u8; 64] = hash.finalize().into();
    assert_eq!(d::passkey_seed(&chain, &answer)[..], want[..32]);
    assert_ne!(
        d::passkey_seed(&[8; 32], &answer),
        d::passkey_seed(&chain, &answer)
    );
    // W is SHA-512 of the label and the seed's 32 bytes: no network is in it.
    let mut hash = Sha512::new();
    hash.update(b"psibase/vault/passkey-secret/v1\n");
    hash.update([0x5a; 32]);
    let want: [u8; 64] = hash.finalize().into();
    assert_eq!(d::widened(&[0x5a; 32]), want);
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
