use super::*;
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use p256::ecdsa::VerifyingKey;
use p256::pkcs8::DecodePublicKey;

const ALICE: &[u8] = b"credential-alice";
const BOB: &[u8] = b"credential-bob";
const U_ALICE: [u8; 32] = [0x11; 32];
const U_BOB: [u8; 32] = [0x12; 32];
const SIGNING: &str = "node.block-signing";

/// What the page does: the secret sealed to a fresh challenge.
struct Sealed {
    credential: Vec<u8>,
    nonce: [u8; 32],
    sealed: Vec<u8>,
}

impl Sealed {
    fn touch(&self) -> Touch<'_> {
        Touch {
            credential: &self.credential,
            nonce: &self.nonce,
            sealed: &self.sealed,
        }
    }
}

fn sign_in(vault: &mut NodeVault, credential: &[u8], secret: &[u8; 32]) -> Sealed {
    let challenge = vault.challenge();
    sealed_to(challenge, credential, secret)
}

fn touch(vault: &mut NodeVault, credential: &[u8], secret: &[u8; 32]) -> Sealed {
    let challenge = vault.touch_challenge();
    sealed_to(challenge, credential, secret)
}

fn sealed_to(challenge: Challenge, credential: &[u8], secret: &[u8; 32]) -> Sealed {
    let to = PublicKey::from_sec1_bytes(&challenge.public).unwrap();
    Sealed {
        credential: credential.to_vec(),
        nonce: challenge.nonce,
        sealed: seal_box(&to, &challenge.nonce, UNLOCK_BOX, secret),
    }
}

fn verify(spki: &[u8], digest: &[u8], signature: &[u8]) -> bool {
    let key = VerifyingKey::from_public_key_der(spki).unwrap();
    key.verify_prehash(digest, &Signature::from_slice(signature).unwrap())
        .is_ok()
}

#[test]
fn hkdf_is_rfc_5869() {
    // Test case 1
    let ikm = [0x0b; 22];
    let salt: Vec<u8> = (0..=0x0c).collect();
    let info: Vec<u8> = (0xf0..=0xf9).collect();
    let mut okm = [0u8; 42];
    hkdf(&ikm, &salt, &info, &mut okm);
    assert_eq!(
        hex(&okm),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );
}

/// The derivations, fixed: a C++ node makes the same keys from the same
/// secrets. Change one and every vault in the world is unreadable.
#[test]
fn the_derivations_are_these() {
    // An admin's sealing key, from its unlock secret
    let admin = derive_key(&U_ALICE, ADMIN_INFO);
    assert_eq!(hex(&point(&admin.public_key())), VECTOR_ADMIN_POINT);
    // A key the vault makes, from the master key, its label and epoch
    let master = [0x22u8; 32];
    let key = derive_key(&master, &format!("{KEY_INFO}\0p256\0{SIGNING}\0{}", 0));
    let spki = key.public_key().to_public_key_der().unwrap();
    assert_eq!(hex(spki.as_bytes()), VECTOR_KEY_SPKI);
    let next = derive_key(&master, &format!("{KEY_INFO}\0p256\0{SIGNING}\0{}", 1));
    assert_ne!(point(&next.public_key()), point(&key.public_key()));
    // Its signature of a digest: deterministic, low s
    let digest = [0x33u8; 32];
    let signature: Signature = SigningKey::from(&key).sign_prehash(&digest).unwrap();
    let signature = signature.normalize_s().unwrap_or(signature);
    assert_eq!(hex(&signature.to_bytes()), VECTOR_SIGNATURE);
    // The check value of a master key, and a MAC key
    assert_eq!(hex(&check_of(&master)), VECTOR_CHECK);
    assert_eq!(
        hex(&hkdf32(
            &master,
            &[],
            format!("{MAC_INFO}\0x-files.nonce").as_bytes()
        )),
        VECTOR_MAC_KEY
    );
    // A box, with the sender's key and the nonce given
    let sender = derive_key(&[0x44; 32], "test sender");
    let boxed = seal_box_with(
        &sender,
        &[0x55; 12],
        &admin.public_key(),
        b"context",
        UNLOCK_BOX,
        b"thirty-two bytes of unlock secret",
    );
    assert_eq!(hex(&boxed), VECTOR_BOX);
    assert_eq!(
        open_box(&admin, b"context", UNLOCK_BOX, &boxed).unwrap(),
        b"thirty-two bytes of unlock secret"
    );
    assert!(open_box(&admin, b"another", UNLOCK_BOX, &boxed).is_none());
    assert!(open_box(&admin, b"context", MASTER_BOX, &boxed).is_none());
}

const VECTOR_ADMIN_POINT: &str = "04b9a44edf8041b2dea7675848a5eade787b6ad153ba26a3a41aa7d478028172eb82f5bef945d4bcf482795448dee9dae721a82ed54a32c7468120224ae21f7b54";
const VECTOR_KEY_SPKI: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004dbd4467178d02117a1df0554b9694977d2f0a8b7898395bdd7646933a9328889ba9f8a2eb17896223191b845123ba48347087ca7e70b6eb5691e57e5668b0bfd";
const VECTOR_SIGNATURE: &str = "f522b77b5a2360ae67d28adc3842c71c03a73ffd04e59ccec77fbaa8ac16123a21efbd22e3d630a5d0a464fd7c292780f25b81db48431b1e1235077b27d539d0";
const VECTOR_CHECK: &str = "43031f6582cbe15f505de42de8af0074907a6d93c89750b9531cce0370ff2a43";
const VECTOR_MAC_KEY: &str = "389295716cb05343a27b1aeeac90b5631a0e004213fe4ce817e34720c1b94c54";
const VECTOR_BOX: &str = "0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c3818421a5184c70596ea6b5e9e1dbfb81aed62dd610d2223694d555555555555555555555555ce196a1d217ed31648c18fe168a2c617c9d3395a2a80a3c249ee6e87bafb2be4e6b143444444c37d01479fcda07048836b";

/// The page's half, with the admin page's own vectors
/// (packages/local/XAdmin/ui/test/vault-box.test.mjs): the unlock secret
/// from a PRF output, and a box of the shape the page makes (a 32-byte
/// secret to a challenge, its 32-byte nonce the context).
#[test]
fn the_pages_vectors() {
    assert_eq!(
        hex(&unlock_secret(&[0x66; 32])),
        "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e"
    );
    let node = derive_key(&U_ALICE, ADMIN_INFO);
    let sender = derive_key(&[0x44; 32], "test sender");
    let nonce = [0x77u8; 32];
    let boxed = seal_box_with(
        &sender,
        &[0x55; 12],
        &node.public_key(),
        &nonce,
        UNLOCK_BOX,
        &U_ALICE,
    );
    assert_eq!(boxed.len(), 125);
    assert_eq!(hex(&boxed), VECTOR_PAGE_BOX);
    assert_eq!(
        open_box(&node, &nonce, UNLOCK_BOX, &boxed).unwrap(),
        U_ALICE
    );
}

const VECTOR_PAGE_BOX: &str = "0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c3818421a5184c70596ea6b5e9e1dbfb81aed62dd610d2223694d55555555555555555555555598fbcc1e136dc53f9e931051669f69489924c0cbbf19eb5f0e713893108e9b0ebc45c3fc8b0e95dc9e53b0ce08ca4770";

#[test]
fn labels() {
    for good in [
        "node.block-signing",
        "x-files.host",
        "x-signup.github.client-secret",
        "a.b",
    ] {
        assert!(valid_label(good), "{good}");
    }
    for bad in [
        "",
        "node",
        ".x",
        "node.",
        "Node.key",
        "node.key/..",
        "a b.c",
        &"a.".repeat(40),
    ] {
        assert!(!valid_label(bad), "{bad}");
    }
}

#[test]
fn the_first_sign_in_makes_the_vault_and_a_restart_locks_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(vault.state(), State::None);
    assert_eq!(vault.view().state, "none");
    assert_eq!(
        vault.ensure_key(SIGNING).unwrap_err(),
        "the node has no vault yet"
    );

    let alice = sign_in(&mut vault, ALICE, &U_ALICE);
    assert_eq!(vault.unlock("alice", &alice.touch()).unwrap(), Unlock::Made);
    assert_eq!(vault.state(), State::Unlocked);
    // A sealed secret is good once
    assert_eq!(
        vault.unlock("alice", &alice.touch()).unwrap_err(),
        "the sign-in took too long; try again"
    );

    vault.ensure_key(SIGNING).unwrap();
    vault.ensure_key(SIGNING).unwrap();
    let spki = vault.spki(SIGNING, None).unwrap();
    let digest = [7u8; 32];
    let signature = vault.sign(SIGNING, None, &digest).unwrap();
    assert_eq!(signature.len(), 64);
    assert!(verify(&spki, &digest, &signature));
    assert_eq!(
        vault.sign(SIGNING, None, &digest).unwrap(),
        signature,
        "deterministic"
    );
    assert_eq!(
        vault.sign(SIGNING, None, &[7u8; 31]).unwrap_err(),
        "a digest is 32 bytes"
    );
    assert!(vault.sign("node.other", None, &digest).is_err());

    // The file: owner only, and neither secret in it
    let path = dir.path().join("vault");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains(&hex(&U_ALICE)));
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let view = vault.view();
    assert_eq!(view.state, "unlocked");
    assert_eq!(
        view.admins,
        [AdminView {
            credential: hex(ALICE),
            name: "alice".into(),
            sealed: true
        }]
    );
    assert_eq!(view.keys.len(), 1);
    assert_eq!(view.keys[0].public, hex(&spki));

    // Locked: nothing signs. A restart is the same.
    vault.lock();
    assert_eq!(vault.state(), State::Locked);
    assert_eq!(vault.sign(SIGNING, None, &digest).unwrap_err(), LOCKED);
    assert!(vault.view().keys.is_empty());
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(vault.state(), State::Locked);
    assert_eq!(vault.spki(SIGNING, None).unwrap_err(), LOCKED);
    // Another secret for the same passkey does not open it
    let wrong = sign_in(&mut vault, ALICE, &U_BOB);
    assert_eq!(vault.unlock("alice", &wrong.touch()).unwrap_err(), WRONG);
    assert_eq!(vault.state(), State::Locked);
    let alice = sign_in(&mut vault, ALICE, &U_ALICE);
    assert_eq!(
        vault.unlock("alice", &alice.touch()).unwrap(),
        Unlock::Unlocked
    );
    assert_eq!(
        vault.spki(SIGNING, None).unwrap(),
        spki,
        "the same key after a restart"
    );
}

#[test]
fn a_second_admin_waits_for_a_touch_of_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(
        vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap(),
        Unlock::Made
    );
    vault.ensure_key(SIGNING).unwrap();
    let spki = vault.spki(SIGNING, None).unwrap();

    let bob = sign_in(&mut vault, BOB, &U_BOB);
    assert_eq!(vault.unlock("bob", &bob.touch()).unwrap(), Unlock::Waiting);
    assert_eq!(
        vault.view().admins[1],
        AdminView {
            credential: hex(BOB),
            name: "bob".into(),
            sealed: false
        }
    );

    // Not by its own touch, not by a touch for another secret, not by a
    // touch that was used
    let own = touch(&mut vault, BOB, &U_BOB);
    assert_eq!(vault.approve(&own.touch(), BOB).unwrap_err(), WRONG);
    let forged = touch(&mut vault, ALICE, &U_BOB);
    assert_eq!(vault.approve(&forged.touch(), BOB).unwrap_err(), WRONG);
    assert!(!vault.view().admins[1].sealed);
    // (three wrong tries: the next waits)
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let wrong = touch(&mut vault, ALICE, &U_BOB);
    assert_eq!(vault.approve(&wrong.touch(), BOB).unwrap_err(), WRONG);
    assert!(vault
        .approve(&alice.touch(), BOB)
        .unwrap_err()
        .starts_with("too many wrong tries; wait "));
    vault.not_before = None;
    vault.failures = 0;

    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault.approve(&alice.touch(), BOB).unwrap();
    assert_eq!(
        vault.approve(&alice.touch(), BOB).unwrap_err(),
        "the sign-in took too long; try again"
    );
    assert!(vault.view().admins[1].sealed);

    // Bob unlocks a restarted node, to the same keys
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(
        vault.unlock_with_secret(BOB, "bob", &U_BOB).unwrap(),
        Unlock::Unlocked
    );
    assert_eq!(vault.spki(SIGNING, None).unwrap(), spki);

    // and removes alice; the last copy stays
    let bob = touch(&mut vault, BOB, &U_BOB);
    vault.remove_admin(&bob.touch(), ALICE).unwrap();
    let bob = touch(&mut vault, BOB, &U_BOB);
    assert_eq!(
        vault.remove_admin(&bob.touch(), BOB).unwrap_err(),
        "this is the only passkey that unlocks the vault"
    );
    // A sign-in's challenge is not a touch's, nor the other way
    let bob = sign_in(&mut vault, BOB, &U_BOB);
    assert_eq!(
        vault.remove_admin(&bob.touch(), ALICE).unwrap_err(),
        "the sign-in took too long; try again"
    );
    let bob = touch(&mut vault, BOB, &U_BOB);
    assert_eq!(
        vault.unlock("bob", &bob.touch()).unwrap_err(),
        "the sign-in took too long; try again"
    );
    // and a sign-in's challenges, which anybody asks for, do not push
    // out the challenge of a touch
    let bob = touch(&mut vault, BOB, &U_BOB);
    for _ in 0..40 {
        vault.challenge();
    }
    // Alice was removed: her sign-in is refused and leaves no request
    assert_eq!(
        vault
            .unlock_with_secret(ALICE, "alice", &U_ALICE)
            .unwrap_err(),
        "this passkey was removed from the node's vault"
    );
    assert_eq!(vault.view().admins.len(), 1);
    // until an admin lets her ask again; then she waits, as a new one
    vault.approve(&bob.touch(), ALICE).unwrap();
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(
        vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap(),
        Unlock::Waiting
    );
    assert_eq!(vault.state(), State::Locked);
}

#[test]
fn a_development_unlock_is_said_in_the_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(
        vault.unlock_for_development(&U_ALICE).unwrap(),
        Unlock::Made
    );
    assert!(vault.view().development);
    vault.lock();
    assert!(!vault.view().development);
    // A passkey's unlock is not one
    let other = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(other.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    assert!(!vault.view().development);
}

#[test]
fn a_test_node_asks_no_touch_and_a_passkeys_vault_is_not_one() {
    let nothing = Touch {
        credential: b"",
        nonce: b"",
        sealed: b"",
    };
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_for_development(&INSECURE_TEST_SECRET).unwrap();
    vault
        .set_secret(&nothing, "x-test.pepper", b"salt")
        .unwrap();
    // Locked, it is a vault like any other: nothing is waived
    vault.lock();
    assert_eq!(
        vault.set_secret(&nothing, "x-test.pepper", b"salt"),
        Err(LOCKED.to_string())
    );
    // A vault that a passkey made is not unlocked by the constant, and
    // its admin's touch is asked for as before
    let other = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(other.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    vault.lock();
    assert_eq!(
        vault.unlock_for_development(&INSECURE_TEST_SECRET).unwrap(),
        Unlock::Waiting
    );
    assert_eq!(vault.state(), State::Locked);
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    assert!(!vault.view().development);
    assert!(vault
        .set_secret(&nothing, "x-test.pepper", b"salt")
        .is_err());
}

#[test]
fn a_file_that_cannot_be_used_is_said_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    std::fs::write(&path, b"{ not a vault").unwrap();
    let (mut vault, reason) = NodeVault::open_or_damaged(dir.path());
    assert_eq!(reason.as_deref(), Some("the vault's file is damaged"));
    assert_eq!(vault.view().state, "damaged");
    // Nobody is told that there is no vault, and a sign-in makes none
    assert_eq!(
        ask(&mut vault, "x-files", method::SPKI, "host", &[])
            .error
            .unwrap(),
        "the vault's file is damaged"
    );
    assert_eq!(
        ask(&mut vault, "x-admin", node_method::STATE, "", &[])
            .error
            .unwrap(),
        "the vault's file is damaged"
    );
    assert_eq!(
        vault
            .unlock_with_secret(ALICE, "alice", &U_ALICE)
            .unwrap_err(),
        "the vault's file is damaged"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"{ not a vault");
    // Another version is said as that
    std::fs::write(
        &path,
        br#"{"version":2,"check":"","admins":[],"keys":{},"secrets":{},"imported":{}}"#,
    )
    .unwrap();
    let (_, reason) = NodeVault::open_or_damaged(dir.path());
    assert_eq!(reason.unwrap(), "the vault's file is of version 2, not 1");
}

#[test]
fn a_locked_vault_proves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    vault.lock();
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    assert_eq!(
        vault
            .set_secret(&alice.touch(), "x-signup.client-secret", b"s")
            .unwrap_err(),
        LOCKED
    );
}

#[test]
fn secrets_macs_and_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();

    assert_eq!(vault.secret("x-signup.client-secret").unwrap(), None);
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .set_secret(
            &alice.touch(),
            "x-signup.client-secret",
            b"GOCSPX-not-a-real-one",
        )
        .unwrap();
    assert_eq!(
        vault.secret("x-signup.client-secret").unwrap().unwrap(),
        b"GOCSPX-not-a-real-one"
    );
    assert!(!std::fs::read_to_string(dir.path().join("vault"))
        .unwrap()
        .contains("GOCSPX"));
    assert_eq!(vault.view().secrets, ["x-signup.client-secret"]);

    let mac = vault.mac("x-files.nonce", b"data").unwrap();
    assert_eq!(vault.mac("x-files.nonce", b"data").unwrap(), mac);
    assert_ne!(vault.mac("x-files.other", b"data").unwrap(), mac);
    assert_ne!(vault.mac("x-files.nonce", b"datb").unwrap(), mac);

    // Rotation: the next key is published, then it signs
    vault.ensure_key("x-files.host").unwrap();
    let old = vault.spki("x-files.host", None).unwrap();
    assert_eq!(vault.epoch("x-files.host").unwrap(), (0, false));
    assert!(vault.spki("x-files.host", Some(1)).is_err());
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    assert_eq!(
        vault.activate(&alice.touch(), "x-files.host").unwrap_err(),
        "x-files.host has no prepared key"
    );
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault.prepare(&alice.touch(), "x-files.host").unwrap();
    assert_eq!(vault.epoch("x-files.host").unwrap(), (0, true));
    let next = vault.spki("x-files.host", Some(1)).unwrap();
    assert_ne!(next, old);
    assert_eq!(vault.spki("x-files.host", None).unwrap(), old);
    let digest = [9u8; 32];
    assert!(verify(
        &next,
        &digest,
        &vault.sign("x-files.host", Some(1), &digest).unwrap()
    ));
    assert!(verify(
        &old,
        &digest,
        &vault.sign("x-files.host", None, &digest).unwrap()
    ));
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault.activate(&alice.touch(), "x-files.host").unwrap();
    assert_eq!(vault.epoch("x-files.host").unwrap(), (1, false));
    assert_eq!(vault.spki("x-files.host", None).unwrap(), next);
    assert!(
        vault.spki("x-files.host", Some(0)).is_err(),
        "the old epoch is gone"
    );

    // All of it after a restart
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(vault.secret("x-signup.client-secret").unwrap_err(), LOCKED);
    assert_eq!(vault.mac("x-files.nonce", b"data").unwrap_err(), LOCKED);
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    assert_eq!(
        vault.secret("x-signup.client-secret").unwrap().unwrap(),
        b"GOCSPX-not-a-real-one"
    );
    assert_eq!(vault.mac("x-files.nonce", b"data").unwrap(), mac);
    assert_eq!(vault.spki("x-files.host", None).unwrap(), next);
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .remove_secret(&alice.touch(), "x-signup.client-secret")
        .unwrap();
    assert_eq!(vault.secret("x-signup.client-secret").unwrap(), None);
}

#[test]
fn a_key_is_taken_in_and_moved_to_another_vault() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    vault.ensure_key(SIGNING).unwrap();
    let made = vault.spki(SIGNING, None).unwrap();

    // The producer's key of before, as its PEM
    let existing = derive_key(&[0x66; 32], "an existing producer key");
    let pem = existing.to_pkcs8_pem(LineEnding::LF).unwrap().to_string();
    let existing_spki = existing
        .public_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec();
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    assert!(vault.import(&alice.touch(), SIGNING, "not a key").is_err());
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault.import(&alice.touch(), SIGNING, &pem).unwrap();
    assert_eq!(vault.spki(SIGNING, None).unwrap(), existing_spki);
    assert_ne!(existing_spki, made);
    let digest = [3u8; 32];
    assert!(verify(
        &existing_spki,
        &digest,
        &vault.sign(SIGNING, None, &digest).unwrap()
    ));
    let text = std::fs::read_to_string(dir.path().join("vault")).unwrap();
    assert!(!text.contains("PRIVATE KEY"));

    // After a restart it is still that key
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    assert_eq!(vault.spki(SIGNING, None).unwrap(), existing_spki);
    assert!(verify(
        &existing_spki,
        &digest,
        &vault.sign(SIGNING, None, &digest).unwrap()
    ));
    let view = vault.view();
    assert!(view
        .keys
        .iter()
        .any(|k| k.label == SIGNING && k.imported && k.public == hex(&existing_spki)));

    // Moved: sealed to the other vault's key, which takes it in
    let other_dir = tempfile::tempdir().unwrap();
    let mut other = NodeVault::open(other_dir.path()).unwrap();
    other.unlock_with_secret(BOB, "bob", &U_BOB).unwrap();
    let receiving = derive_key(&[0x77; 32], "the other vault's receiving key");
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let sealed = vault
        .export(&alice.touch(), SIGNING, &point(&receiving.public_key()))
        .unwrap();
    assert!(NodeVault::open_export(&receiving, "node.identity", &sealed).is_none());
    let moved = NodeVault::open_export(&receiving, SIGNING, &sealed).unwrap();
    let bob = touch(&mut other, BOB, &U_BOB);
    other.import(&bob.touch(), SIGNING, &moved).unwrap();
    assert_eq!(other.spki(SIGNING, None).unwrap(), existing_spki);
    // A key the vault made moves the same way
    vault.ensure_key("node.identity").unwrap();
    let identity = vault.spki("node.identity", None).unwrap();
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let sealed = vault
        .export(
            &alice.touch(),
            "node.identity",
            &point(&receiving.public_key()),
        )
        .unwrap();
    let moved = NodeVault::open_export(&receiving, "node.identity", &sealed).unwrap();
    let bob = touch(&mut other, BOB, &U_BOB);
    other.import(&bob.touch(), "node.identity", &moved).unwrap();
    assert_eq!(other.spki("node.identity", None).unwrap(), identity);
}

fn ask(vault: &mut NodeVault, caller: &str, method: &str, name: &str, bytes: &[u8]) -> Reply {
    vault.handle(
        caller,
        caller == "x-admin",
        &Request {
            method: method.into(),
            name: name.into(),
            bytes: bytes.to_vec(),
            ..Request::default()
        },
    )
}

#[test]
fn a_service_asks_for_its_own_and_x_admin_administers() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    // No vault: said in the reply
    assert!(!ask(&mut vault, "x-files", method::UNLOCKED, "", &[]).flag);
    assert_eq!(
        ask(&mut vault, "x-files", method::SPKI, "host", &[])
            .error
            .unwrap(),
        NO_VAULT
    );

    // x-admin's sign-in: a challenge, then the unlock with the box
    let challenge = ask(&mut vault, "x-admin", node_method::CHALLENGE, "", &[]);
    assert_eq!(challenge.bytes.len(), 65 + 32);
    let to = PublicKey::from_sec1_bytes(&challenge.bytes[..65]).unwrap();
    let nonce = challenge.bytes[65..].to_vec();
    let unlock = Request {
        method: node_method::UNLOCK.into(),
        name: "alice".into(),
        passphrase: hex(ALICE),
        entropy: nonce.clone(),
        file: seal_box(&to, &nonce, UNLOCK_BOX, &U_ALICE),
        ..Request::default()
    };
    // (not a service's to ask)
    assert_eq!(
        vault.handle("x-files", false, &unlock).error.unwrap(),
        "unlock is not a method a service may ask of the vault"
    );
    assert_eq!(vault.handle("x-admin", true, &unlock).text, "made");
    assert!(ask(&mut vault, "x-files", method::UNLOCKED, "", &[]).flag);

    // The node's own names are no service's, whatever it is called
    assert_eq!(
        vault
            .handle(
                "node",
                false,
                &Request {
                    method: method::SIGN.into(),
                    name: "block-signing".into(),
                    bytes: vec![7; 32],
                    ..Request::default()
                }
            )
            .error
            .unwrap(),
        "node is the node's own name in the vault: a service does not ask under it"
    );

    // A service's key is its own name under its account
    let spki = ask(&mut vault, "x-files", method::SPKI, "host", &[]);
    assert_eq!(spki.error, None);
    let digest = [5u8; 32];
    let signature = ask(&mut vault, "x-files", method::SIGN, "host", &digest);
    assert!(verify(&spki.bytes, &digest, &signature.bytes));
    assert_eq!(vault.spki("x-files.host", None).unwrap(), spki.bytes);
    let other = ask(&mut vault, "x-other", method::SPKI, "host", &[]);
    assert_ne!(other.bytes, spki.bytes);
    assert_eq!(
        ask(&mut vault, "x-files", node_method::EPOCH, "host", &[]).text,
        "0"
    );
    assert_eq!(
        ask(&mut vault, "x-files", node_method::MAC, "nonce", b"d")
            .bytes
            .len(),
        32
    );

    // A secret an admin set is read by its owner and by nobody else
    let set = |vault: &mut NodeVault| {
        let sealed = touch(vault, ALICE, &U_ALICE);
        vault.handle(
            "x-admin",
            true,
            &Request {
                method: node_method::SET_SECRET.into(),
                name: "x-signup.client-secret".into(),
                bytes: b"value".to_vec(),
                passphrase: hex(ALICE),
                entropy: sealed.nonce.to_vec(),
                file: sealed.sealed.clone(),
                ..Request::default()
            },
        )
    };
    assert_eq!(set(&mut vault).error, None);
    let read = ask(
        &mut vault,
        "x-signup",
        node_method::SECRET,
        "client-secret",
        &[],
    );
    assert!(read.flag);
    assert_eq!(read.bytes, b"value");
    let nothing = ask(
        &mut vault,
        "x-files",
        node_method::SECRET,
        "client-secret",
        &[],
    );
    assert!(!nothing.flag && nothing.bytes.is_empty() && nothing.error.is_none());

    let state: serde_json::Value =
        serde_json::from_str(&ask(&mut vault, "x-admin", node_method::STATE, "", &[]).text)
            .unwrap();
    assert_eq!(state["state"], "unlocked");
    assert_eq!(state["admins"][0]["name"], "alice");
    assert_eq!(state["secrets"][0], "x-signup.client-secret");

    // Locked: each answer says so, and nothing fails otherwise
    assert_eq!(
        ask(&mut vault, "x-admin", method::LOCK, "", &[]).error,
        None
    );
    assert_eq!(
        ask(&mut vault, "x-files", method::SIGN, "host", &digest)
            .error
            .unwrap(),
        LOCKED
    );
    assert_eq!(
        ask(
            &mut vault,
            "x-signup",
            node_method::SECRET,
            "client-secret",
            &[]
        )
        .error
        .unwrap(),
        LOCKED
    );
    assert!(!ask(&mut vault, "x-files", method::UNLOCKED, "", &[]).flag);
}

/// What a node with no vault object answers, packed: the one answer a
/// node that does not have the vault yet gives (the C++ node's first step).
#[test]
fn the_reply_of_a_node_without_a_vault() {
    let request = psio::to_pssz(&Request {
        method: method::SPKI.into(),
        name: "host".into(),
        ..Request::default()
    });
    assert_eq!(hex(&request), VECTOR_REQUEST);
    let reply = handle_packed(None, "x-files", false, &request);
    assert_eq!(hex(&reply), VECTOR_NO_VAULT);
    assert_eq!(psio::from_pssz::<Reply>(&reply).unwrap(), no_vault());
    let garbage =
        psio::from_pssz::<Reply>(&handle_packed(None, "x-files", false, &[1, 2, 3])).unwrap();
    assert_eq!(garbage.error.unwrap(), "not a request to the vault");
}

const VECTOR_NO_VAULT: &str =
    "11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420796574";
const VECTOR_REQUEST: &str =
    "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374";

#[test]
fn the_node_signs_as_an_account_only_after_a_touch() {
    const ACCOUNT: &str = "node.account.producer";
    const PARTNER: &str = "node.account.partner";
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(vault.account_key(ACCOUNT).unwrap_err(), NO_VAULT);
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    vault.ensure_key(SIGNING).unwrap();

    // Made at the first ask, the same after; each its own; none the
    // block-signing key
    let account = vault.account_key(ACCOUNT).unwrap();
    let partner = vault.account_key(PARTNER).unwrap();
    assert_eq!(vault.account_key(ACCOUNT).unwrap(), account);
    assert_ne!(account, partner);
    assert_ne!(account, vault.spki(SIGNING, None).unwrap());
    for other in [SIGNING, "node.identity", "x-files.host", "node.account."] {
        assert!(vault.account_key(other).is_err(), "{other}");
    }

    // One touch, one digest, both signatures
    let digest = [9u8; 32];
    let both = format!("{ACCOUNT},{PARTNER}");
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let signatures = vault
        .sign_as_accounts(&alice.touch(), &both, &digest)
        .unwrap();
    assert_eq!(signatures.len(), 128);
    assert!(verify(&account, &digest, &signatures[..64]));
    assert!(verify(&partner, &digest, &signatures[64..]));
    // The touch is used up
    assert!(vault
        .sign_as_accounts(&alice.touch(), &both, &digest)
        .is_err());
    // Not the block-signing key, with a touch or without; and what is
    // refused for its name leaves the touch for its proper use
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    for labels in [SIGNING.to_string(), format!("{ACCOUNT},{SIGNING}")] {
        assert!(vault
            .sign_as_accounts(&alice.touch(), &labels, &digest)
            .is_err());
    }
    // nor a key that was never made
    let unmade = "node.account.nobody";
    assert!(vault
        .sign_as_accounts(&alice.touch(), unmade, &digest)
        .is_err());

    // x-admin asks; a service cannot, and has no name that reaches them
    let key = ask(
        &mut vault,
        "x-admin",
        node_method::ACCOUNT_KEY,
        ACCOUNT,
        &[],
    );
    assert_eq!(key.bytes, account);
    for (caller, method, name) in [
        ("x-files", node_method::ACCOUNT_KEY, ACCOUNT),
        ("x-files", node_method::SIGN_AS_ACCOUNTS, ACCOUNT),
        ("node", method::SIGN, "account.producer"),
    ] {
        let reply = ask(&mut vault, caller, method, name, &digest);
        assert!(
            reply.error.is_some() && !verify_any(&account, &digest, &reply.bytes),
            "{caller} {method}"
        );
    }
    // (x-admin's own `sign` is under x-admin's name: another key)
    let _ = ask(&mut vault, "x-admin", method::SPKI, "account.producer", &[]);
    let own = ask(
        &mut vault,
        "x-admin",
        method::SIGN,
        "account.producer",
        &digest,
    );
    assert!(own.error.is_none() && !verify_any(&account, &digest, &own.bytes));
    // No touch, no signature
    let untouched = ask(
        &mut vault,
        "x-admin",
        node_method::SIGN_AS_ACCOUNTS,
        ACCOUNT,
        &digest,
    );
    assert!(untouched.error.is_some() && untouched.bytes.is_empty());
}

#[test]
fn a_touch_is_spent_on_a_grant_of_one_bound_signature() {
    const ACCOUNT: &str = "node.account.producer";
    const PARTNER: &str = "node.account.partner";
    const PURPOSE: &str = "hand-over";
    let dir = tempfile::tempdir().unwrap();
    let mut vault = NodeVault::open(dir.path()).unwrap();
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    let account = vault.account_key(ACCOUNT).unwrap();
    let partner = vault.account_key(PARTNER).unwrap();
    vault.ensure_key(SIGNING).unwrap();
    let binding = [7u8; 32];
    let digest = [9u8; 32];

    // Nothing is granted: nothing is signed
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .is_err());

    // What cannot be granted is refused before the touch is used: not
    // the block-signing key, alone or in a list, not a loose purpose or
    // binding
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let both = format!("{ACCOUNT},{PARTNER}");
    let with_signing = format!("{ACCOUNT},{SIGNING}");
    for (label, purpose, binding) in [
        (SIGNING, PURPOSE, &binding[..]),
        (with_signing.as_str(), PURPOSE, &binding[..]),
        ("node.account.nobody", PURPOSE, &binding[..]),
        (ACCOUNT, "", &binding[..]),
        (ACCOUNT, "Hand over", &binding[..]),
        (ACCOUNT, PURPOSE, &binding[..31]),
    ] {
        assert!(
            vault
                .grant_signature(&alice.touch(), label, purpose, binding)
                .is_err(),
            "{label} {purpose}"
        );
    }
    vault
        .grant_signature(&alice.touch(), ACCOUNT, PURPOSE, &binding)
        .unwrap();
    // The touch is used up: it does nothing else, here or elsewhere
    assert!(vault
        .grant_signature(&alice.touch(), PARTNER, PURPOSE, &binding)
        .is_err());
    assert!(vault
        .sign_as_accounts(&alice.touch(), ACCOUNT, &digest)
        .is_err());
    assert!(vault
        .set_secret(&alice.touch(), "x-signup.client-secret", b"s")
        .is_err());

    // Another label, purpose or binding is not this grant, and asking
    // for one does not use it up
    let other = [8u8; 32];
    assert!(vault
        .sign_granted(PARTNER, PURPOSE, &binding, &digest)
        .is_err());
    assert!(vault
        .sign_granted(ACCOUNT, "export", &binding, &digest)
        .is_err());
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &other, &digest)
        .is_err());
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest[..31])
        .is_err());

    // The one signature, once
    let signature = vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .unwrap();
    assert!(verify(&account, &digest, &signature));
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .is_err());

    // A grant of a list is for that list in that order, one digest
    // signed by each
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .grant_signature(&alice.touch(), &both, PURPOSE, &binding)
        .unwrap();
    for labels in [ACCOUNT, PARTNER, &format!("{PARTNER},{ACCOUNT}")] {
        assert!(vault
            .sign_granted(labels, PURPOSE, &binding, &digest)
            .is_err());
    }
    let signatures = vault
        .sign_granted(&both, PURPOSE, &binding, &digest)
        .unwrap();
    assert_eq!(signatures.len(), 128);
    assert!(verify(&account, &digest, &signatures[..64]));
    assert!(verify(&partner, &digest, &signatures[64..]));
    assert!(vault
        .sign_granted(&both, PURPOSE, &binding, &digest)
        .is_err());

    // A grant is good for ten minutes and no longer
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .grant_signature(&alice.touch(), ACCOUNT, PURPOSE, &binding)
        .unwrap();
    vault.age_grants(Duration::from_secs(599));
    vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .unwrap();
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .grant_signature(&alice.touch(), ACCOUNT, PURPOSE, &binding)
        .unwrap();
    vault.age_grants(Duration::from_secs(600));
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .is_err());

    // A lock takes every grant, and every challenge a touch could still
    // be presented for: neither is there after the next unlock
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .grant_signature(&alice.touch(), ACCOUNT, PURPOSE, &binding)
        .unwrap();
    let held = touch(&mut vault, ALICE, &U_ALICE);
    vault.lock();
    assert_eq!(
        vault
            .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
            .unwrap_err(),
        LOCKED
    );
    vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap();
    assert!(vault
        .sign_granted(ACCOUNT, PURPOSE, &binding, &digest)
        .is_err());
    assert!(vault
        .sign_as_accounts(&held.touch(), ACCOUNT, &digest)
        .is_err());
    // (a touch made after the unlock is good)
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    vault
        .sign_as_accounts(&alice.touch(), ACCOUNT, &digest)
        .unwrap();

    // x-admin asks through the host function; a service cannot
    let alice = touch(&mut vault, ALICE, &U_ALICE);
    let grant = Request {
        method: node_method::GRANT_SIGNATURE.into(),
        name: ACCOUNT.into(),
        text: PURPOSE.into(),
        bytes: binding.to_vec(),
        passphrase: hex(ALICE),
        entropy: alice.nonce.to_vec(),
        file: alice.sealed.clone(),
        ..Request::default()
    };
    let redeem = Request {
        method: node_method::SIGN_GRANTED.into(),
        name: ACCOUNT.into(),
        text: PURPOSE.into(),
        entropy: binding.to_vec(),
        bytes: digest.to_vec(),
        ..Request::default()
    };
    assert!(vault.handle("x-files", false, &grant).error.is_some());
    assert!(vault.handle("x-admin", true, &grant).error.is_none());
    assert!(vault.handle("x-files", false, &redeem).error.is_some());
    let signed = vault.handle("x-admin", true, &redeem);
    assert_eq!(signed.error, None);
    assert!(verify(&account, &digest, &signed.bytes));
    assert!(vault.handle("x-admin", true, &redeem).error.is_some());
}

fn verify_any(spki: &[u8], digest: &[u8], signature: &[u8]) -> bool {
    signature.len() == 64 && verify(spki, digest, signature)
}

// ---------------------------------------------------------------------
// THE NODE ADMIN'S SECRET KEY (gofractally/psibase#3019; VAULT.md section
// 2). An admin without a passkey has 32 bytes in its place. Two things are
// made from them on the admin page, each under its own label, neither from
// the other, and neither is the 32 bytes themselves:
//
//   the unlock secret   HKDF-SHA256(the 32 bytes, salt empty,
//                       "psibase node vault unlock v1"): exactly what is
//                       made from a passkey's PRF answer (`unlock_secret`).
//                       The vault is shown this and nothing else; it cannot
//                       tell the two routes apart, and nothing in this
//                       crate's code changes for the key.
//   the sign-in key     the P-256 key `derive_key(the 32 bytes,
//                       "psibase node admin key sign-in v1")`: the same
//                       construction every key of this crate is made by.
//                       Its public half is enrolled with x-admin in a
//                       passkey's place, and a sign-in is its signature.
//
// The admin's identifier is SHA-256 of that public key as x-admin keeps a
// passkey's (DER SubjectPublicKeyInfo). A proof is the signature (r and s,
// 32 bytes each) over SHA-256 of `admin_key_proof_message`.
//
// THIS IS THE ONE DEFINITION. `admin-key-vectors.json` beside Cargo.toml is
// written by the test below and read by the admin page's test
// (packages/local/XAdmin/ui/test), by x-admin's (packages/local/XAdmin/test)
// and by the node's (programs/psinode/tests): none of them has numbers of
// its own. No private scalar is in the file.

use sha2::Digest;

const ADMIN_KEY_SIGN_IN_INFO: &str = "psibase node admin key sign-in v1";
const ADMIN_KEY_PROOF_INFO: &str = "psibase node admin key proof v1";

/// What a proof signs: the label, what the proof is for ("enroll" or
/// "sign-in"), the admin host, the service's one-time challenge as it sent
/// it (text), each ended by a zero byte, then SHA-256 of the box that goes
/// with it (of nothing, if none goes).
fn admin_key_proof_message(purpose: &str, host: &str, challenge: &str, boxed: &[u8]) -> Vec<u8> {
    let mut message = Vec::new();
    for part in [ADMIN_KEY_PROOF_INFO, purpose, host, challenge] {
        message.extend_from_slice(part.as_bytes());
        message.push(0);
    }
    message.extend_from_slice(&Sha256::digest(boxed));
    message
}

fn spki_of(key: &SecretKey) -> Vec<u8> {
    key.public_key().to_public_key_der().unwrap().as_bytes().to_vec()
}

fn admin_key_inputs() -> Vec<(&'static str, [u8; 32])> {
    let mut example = [0u8; 32];
    example.copy_from_slice(
        &unhex("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d").unwrap(),
    );
    let mut one = [0u8; 32];
    one[31] = 1;
    vec![
        ("0x66 thirty-two times (the page's vector for the unlock secret)", [0x66; 32]),
        ("the example key of psibase/wif.hpp", example),
        ("the number one", one),
        ("0xfe thirty-two times", [0xfe; 32]),
    ]
}

fn admin_key_vectors_text() -> String {
    let keys: Vec<serde_json::Value> = admin_key_inputs()
        .into_iter()
        .map(|(name, key)| {
            let unlock = unlock_secret(&key);
            let spki = spki_of(&derive_key(&key, ADMIN_KEY_SIGN_IN_INFO));
            // What a wrong derivation would give: the sign-in key taken
            // from the unlock secret, and the 32 bytes used as the key.
            let from_unlock = spki_of(&derive_key(&unlock, ADMIN_KEY_SIGN_IN_INFO));
            let as_scalar = SecretKey::from_slice(&key).map(|k| hex(&spki_of(&k))).ok();
            serde_json::json!({
                "name": name,
                "key": hex(&key),
                "unlockSecret": hex(&unlock),
                "publicKey": hex(&spki),
                "identifier": hex(&Sha256::digest(&spki)),
                "never": {
                    "publicKeyIfMadeFromTheUnlockSecret": hex(&from_unlock),
                    "publicKeyIfTheKeyWereTheScalar": as_scalar,
                },
            })
        })
        .collect();

    // One proof, and what it is not a proof of.
    let key = [0x66u8; 32];
    let signer = SigningKey::from(derive_key(&key, ADMIN_KEY_SIGN_IN_INFO));
    let purpose = "sign-in";
    let host = "x-admin.node.example";
    let challenge = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
    let boxed: Vec<u8> = (0u8..125).collect();
    let message = admin_key_proof_message(purpose, host, challenge, &boxed);
    let signature: Signature = signer.sign_prehash(&Sha256::digest(&message)).unwrap();
    let case = |name: &str, purpose: &str, host: &str, challenge: &str, boxed: &[u8], valid: bool| {
        serde_json::json!({
            "name": name,
            "key": hex(&key),
            "purpose": purpose,
            "host": host,
            "challenge": challenge,
            "box": hex(boxed),
            "message": hex(&admin_key_proof_message(purpose, host, challenge, boxed)),
            "signature": hex(&signature.to_bytes()),
            "valid": valid,
        })
    };
    let other_box: Vec<u8> = (1u8..126).collect();
    let proofs = vec![
        case("a sign-in's proof", purpose, host, challenge, &boxed, true),
        case("the same signature for an enrolment", "enroll", host, challenge, &boxed, false),
        case("the same signature at another host", purpose, "x-admin.other.example", challenge, &boxed, false),
        case(
            "the same signature for another challenge",
            purpose,
            host,
            "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA",
            &boxed,
            false,
        ),
        case("the same signature with another box", purpose, host, challenge, &other_box, false),
        case("the same signature with no box", purpose, host, challenge, &[], false),
    ];

    let file = serde_json::json!({
        "comment": [
            "The node admin's secret key (gofractally/psibase#3019): what is made from its 32 bytes.",
            "Written by the test `admin_key_vectors` of rust/node/psinode-vault (src/tests.rs), which is the definition;",
            "read by the admin page's test, x-admin's and the node's. Do not edit: run that test with",
            "PSINODE_VAULT_WRITE_VECTORS=1 to write it again.",
            "unlockSecret = HKDF-SHA256(key, salt empty, info labels.unlock).",
            "The sign-in key is the P-256 key HKDF-SHA256(key, salt empty, info labels.signIn then one byte, a counter from 0)",
            "at the first counter whose 32 bytes are a scalar of the curve (not zero, below the order); it is not written here.",
            "publicKey = that key's public half, DER SubjectPublicKeyInfo. identifier = SHA-256(publicKey).",
            "A proof's message = labels.proof, purpose, host, challenge (as text), each followed by a zero byte, then SHA-256(box);",
            "signature = ECDSA P-256 with SHA-256 over the message, r then s, 32 bytes each.",
            "Everything binary is hex."
        ],
        "labels": {
            "unlock": UNLOCK_INFO,
            "signIn": ADMIN_KEY_SIGN_IN_INFO,
            "proof": ADMIN_KEY_PROOF_INFO,
        },
        "keys": keys,
        "proofs": proofs,
    });
    serde_json::to_string_pretty(&file).unwrap() + "\n"
}

#[test]
fn admin_key_vectors() {
    let text = admin_key_vectors_text();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("admin-key-vectors.json");
    if std::env::var_os("PSINODE_VAULT_WRITE_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        kept == text,
        "admin-key-vectors.json is not what this test writes: run it once with PSINODE_VAULT_WRITE_VECTORS=1"
    );

    // The two things made from the 32 bytes: each under its own label,
    // neither from the other, and neither the 32 bytes themselves.
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_ne!(ADMIN_KEY_SIGN_IN_INFO, UNLOCK_INFO);
    for key in file["keys"].as_array().unwrap() {
        assert_ne!(key["unlockSecret"], key["key"]);
        assert_ne!(key["publicKey"], key["never"]["publicKeyIfMadeFromTheUnlockSecret"]);
        assert_ne!(key["publicKey"], key["never"]["publicKeyIfTheKeyWereTheScalar"]);
        assert_eq!(key["publicKey"].as_str().unwrap().len(), 2 * 91);
        // No private scalar is written: nothing of the file but `key` itself opens anything.
        assert!(key.as_object().unwrap().keys().all(|k| k != "scalar" && k != "privateKey"));
    }
    assert_eq!(
        file["keys"][0]["unlockSecret"],
        "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e"
    );
    // The proof verifies with the public key of the file, and with no other message.
    let spki = unhex(file["keys"][0]["publicKey"].as_str().unwrap()).unwrap();
    let mut valid = 0;
    for proof in file["proofs"].as_array().unwrap() {
        let message = unhex(proof["message"].as_str().unwrap()).unwrap();
        let signature = unhex(proof["signature"].as_str().unwrap()).unwrap();
        let holds = verify(&spki, &Sha256::digest(&message), &signature);
        assert_eq!(holds, proof["valid"].as_bool().unwrap(), "{}", proof["name"]);
        valid += usize::from(holds);
    }
    assert_eq!(valid, 1);
}

/// The issue's test at the vault: the same 32 bytes given as `prf` by a
/// passkey and given as a secret key make the same `U` and unlock the same
/// vault.
///
/// The vault has one way in for both: it is shown `U` in a box under the
/// admin's identifier and cannot know how the page came by it. So the two
/// sides here are taken from two places. BY A PASSKEY: [`unlock_secret`] of
/// the 32 bytes, which is this crate's function for a passkey's PRF answer.
/// BY THE KEY'S ROUTE: the `unlockSecret` that admin-key-vectors.json holds
/// for the same 32 bytes, read from the file and not made here; the page's
/// code for the key, x-admin's test and the node's are held to that file. A
/// key's route that made its `U` in any other way (a label of its own,
/// say) would have another number there, and the vault below would stay
/// locked.
#[test]
fn a_secret_keys_32_bytes_stand_where_the_prf_answer_stands() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("admin-key-vectors.json");
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let keys = file["keys"].as_array().unwrap();
    assert!(keys.len() > 1);
    let bytes32 = |text: &serde_json::Value| -> [u8; 32] {
        <[u8; 32]>::try_from(unhex(text.as_str().unwrap()).unwrap()).unwrap()
    };
    for (at, entry) in keys.iter().enumerate() {
        let name = &entry["name"];
        let bytes = bytes32(&entry["key"]);
        let from_a_passkey = unlock_secret(&bytes);
        let from_a_key = bytes32(&entry["unlockSecret"]);
        // One admin, so one identifier: the vault knows an admin by it and
        // keeps its master secret sealed under it.
        let id = unhex(entry["identifier"].as_str().unwrap()).unwrap();

        // The vault is made with the 32 bytes as a passkey's answer, and holds a key.
        let dir = tempfile::tempdir().unwrap();
        let mut vault = NodeVault::open(dir.path()).unwrap();
        let first = sign_in(&mut vault, &id, &from_a_passkey);
        assert_eq!(vault.unlock("admin", &first.touch()).unwrap(), Unlock::Made, "{name}");
        vault.ensure_key(SIGNING).unwrap();
        let spki = vault.spki(SIGNING, None).unwrap();
        drop(vault);

        // Started again: locked. What the key's route makes of OTHER 32
        // bytes does not open it, and neither do the 32 bytes themselves
        // in the unlock secret's place.
        let mut vault = NodeVault::open(dir.path()).unwrap();
        assert_eq!(vault.state(), State::Locked);
        let of_another_key = bytes32(&keys[(at + 1) % keys.len()]["unlockSecret"]);
        for wrong in [of_another_key, bytes] {
            let other = sign_in(&mut vault, &id, &wrong);
            assert_eq!(vault.unlock("admin", &other.touch()).unwrap_err(), WRONG, "{name}");
            assert_eq!(vault.state(), State::Locked, "{name}");
        }
        // What the key's route makes of the SAME 32 bytes does: the same
        // vault, with the key it held.
        let again = sign_in(&mut vault, &id, &from_a_key);
        assert_eq!(
            vault.unlock("admin", &again.touch()).unwrap(),
            Unlock::Unlocked,
            "{name}"
        );
        assert_eq!(vault.state(), State::Unlocked, "{name}");
        assert_eq!(vault.spki(SIGNING, None).unwrap(), spki, "{name}: the same vault");
    }
}
