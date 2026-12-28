//! The PKCS #11 prover against a SoftHSM token. Needs the feature `pkcs11`
//! and a SoftHSM 2 installation, so it only runs when asked:
//!
//! ```sh
//! PSINODE_PROVER_SOFTHSM_MODULE=/opt/homebrew/lib/softhsm/libsofthsm2.so \
//!   cargo test -p psinode-prover --features pkcs11 --test softhsm
//! ```
//!
//! Without the variable it prints "skipped" and passes, also under
//! `PSINODE_REQUIRE=1`: SoftHSM is optional, not every machine has it.
//!
//! It makes a token in a new temporary directory (`softhsm2-util` must be
//! on the path) and removes it. The same prover is checked against a C++
//! node by `capture/prover_check.py`.
#![cfg(feature = "pkcs11")]

use psibase::KeyType;
use psinode_prover::pkcs11::*;
use psinode_prover::pkcs11_uri;
use psinode_prover::{CompoundProver, HeldKey, PrivateKey, Prover};

/// A claim for this key as a chain has it, under some code. A prover has
/// no chain, so the test makes one up.
fn claim_of(key: &HeldKey) -> psibase::Claim {
    psibase::Claim {
        verifier: psibase::sha256(b"a checker's code"),
        rawData: key.rawData.clone(),
    }
}

#[test]
fn keys_on_a_token() {
    let Ok(module) = std::env::var("PSINODE_PROVER_SOFTHSM_MODULE") else {
        eprintln!("PSINODE_PROVER_SOFTHSM_MODULE is not set: skipped");
        return;
    };
    let dir =
        std::env::temp_dir().join(format!("psinode-rs-prover-softhsm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tokens")).unwrap();
    let conf = dir.join("softhsm.conf");
    std::fs::write(
        &conf,
        format!("directories.tokendir = {}\n", dir.join("tokens").display()),
    )
    .unwrap();
    std::env::set_var("SOFTHSM2_CONF", &conf);
    let pin = "Ch4ng#Me!";
    let status = std::process::Command::new("softhsm2-util")
        .args([
            "--module",
            &module,
            "--init-token",
            "--slot",
            "0",
            "--label",
            "psibase",
            "--pin",
            pin,
            "--so-pin",
            pin,
        ])
        .output()
        .expect("softhsm2-util");
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );

    let lib = Pkcs11Library::load(&module).unwrap();
    let slots = lib.slots(true).unwrap();
    let slot = slots
        .into_iter()
        .find(|s| lib.token_initialized(*s).unwrap())
        .unwrap();
    let uri = pkcs11_uri::make_uri(&lib.token_info(slot).unwrap());
    assert!(uri.starts_with(
        "pkcs11:token=psibase;manufacturer=SoftHSM%20project;model=SoftHSM%20v2;serial="
    ));
    let parsed = pkcs11_uri::Uri::parse(&uri).unwrap();
    assert_eq!(lib.find_token(&parsed).unwrap(), Some(slot));

    let session = Pkcs11Session::open(lib.clone(), slot).unwrap();
    assert!(!session.unlocked().unwrap());
    session.login(pin).unwrap();
    assert!(session.unlocked().unwrap());

    // generated on the token, one for each verifier; and one imported
    let mut expected = Vec::new();
    for service in [psibase::VERIFY_K1, psibase::VERIFY_R1, psibase::VERIFY_BR1] {
        let prover = PKCS11Prover::generate(session.clone(), service).unwrap();
        assert_eq!(prover.key().service, service);
        let signature = prover.prove(b"data", &claim_of(&prover.key())).unwrap();
        assert_eq!(
            psinode_prover::verify(&prover.key().rawData, b"data", &signature),
            Ok(())
        );
        expected.push(prover.key().rawData);
    }
    let key = PrivateKey::generate(KeyType::Secp256k1);
    let imported =
        PKCS11Prover::import(session.clone(), psibase::VERIFY_K1, &key.to_pkcs8_der()).unwrap();
    // The token is given the point in the form the file has it, and the
    // key the prover lists has that form (C++ storeEcKey: i2d_PublicKey).
    assert_eq!(imported.key().rawData, key.public_key_der());
    assert!(key.compressed());
    expected.push(imported.key().rawData);
    // the wrong verifier leaves nothing behind
    let other = PrivateKey::generate(KeyType::Secp256r1);
    assert!(
        PKCS11Prover::import(session.clone(), psibase::VERIFY_K1, &other.to_pkcs8_der()).is_err()
    );

    // found again by their label, each under the first name of its type
    let provers = CompoundProver::new();
    let warnings = load_pkcs11_keys(&session, &provers).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut keys = Vec::new();
    provers.get_keys(&mut keys);
    let mut found: Vec<Vec<u8>> = keys.iter().map(|k| k.rawData.clone()).collect();
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
    for key in &keys {
        assert_eq!(Some(key.service), psibase::verifier_for(&key.rawData));
        let signature = provers.prove(b"block", &claim_of(key)).unwrap();
        assert_eq!(signature.len(), 64);
        assert_eq!(
            psinode_prover::verify(&key.rawData, b"block", &signature),
            Ok(())
        );
    }
    // token keys are not written to the config file
    let mut claim_keys = Vec::new();
    provers.get_claim_keys(&mut claim_keys);
    assert!(claim_keys.is_empty());

    session.logout().unwrap();
    drop(provers);
    drop(imported);
    drop(session);
    // The module stays loaded. Unloading it here (dropping the last
    // Pkcs11Library, which finalizes the module and closes the shared
    // library) and then letting this test's thread end crashes the process
    // with SoftHSM 2.7.0 on macOS: something of the library runs when the
    // thread exits. See NOTES.md, "Risks".
    std::mem::forget(lib);
    let _ = std::fs::remove_dir_all(&dir);
}
