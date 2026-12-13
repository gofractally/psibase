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

fn touch(vault: &mut NodeVault, credential: &[u8], secret: &[u8; 32]) -> Sealed {
    let challenge = vault.challenge();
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

    let alice = touch(&mut vault, ALICE, &U_ALICE);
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
    let wrong = touch(&mut vault, ALICE, &U_BOB);
    assert_eq!(vault.unlock("alice", &wrong.touch()).unwrap_err(), WRONG);
    assert_eq!(vault.state(), State::Locked);
    let alice = touch(&mut vault, ALICE, &U_ALICE);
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

    let bob = touch(&mut vault, BOB, &U_BOB);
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
    // Alice is a stranger now: recorded as waiting again, unlocks nothing
    drop(vault);
    let mut vault = NodeVault::open(dir.path()).unwrap();
    assert_eq!(
        vault.unlock_with_secret(ALICE, "alice", &U_ALICE).unwrap(),
        Unlock::Waiting
    );
    assert_eq!(vault.state(), State::Locked);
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
