//! Each app's keys from its own private extension of the master: the
//! vectors shared with the vault's TypeScript (`vectors/app-keys.json`:
//! the same inputs, the same bytes), what differs from what, and what a
//! leak costs.

use psibase_app_keys::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
fn arr<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes.try_into().unwrap()
}

fn vectors() -> serde_json::Value {
    let path = format!("{}/vectors/app-keys.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// What the TypeScript sealed to `public`, the private key opens; and
/// this code seals to the same bytes.
fn sealed_as_the_vault_seals(
    said: &serde_json::Value,
    secret: &[u8; 32],
    scope: &Scope,
    context: &[u8],
    ephemeral: &[u8; 32],
    plaintext: &[u8],
) {
    let of = |name: &str| said[name].as_str().unwrap();
    let public = public_key(secret).unwrap();
    assert_eq!(hex(&public), of("public"));
    let (eph, kem) = encapsulate(&public, scope, context, ephemeral).unwrap();
    assert_eq!(hex(&eph), of("eph"));
    assert_eq!(hex(&kem), of("kem_secret"));
    assert_eq!(decapsulate(secret, scope, context, &eph).unwrap(), kem);
    let sealed = unhex(of("sealed"));
    let (their_eph, their_box) = split_sealed(&sealed).unwrap();
    let opened = box_open(
        &decapsulate(secret, scope, context, &their_eph).unwrap(),
        context,
        their_box,
    );
    assert_eq!(opened.unwrap(), plaintext);
    assert_eq!(
        hex(&seal_to(&public, scope, context, plaintext, ephemeral).unwrap()),
        of("sealed")
    );
}

#[test]
fn the_vectors_shared_with_the_vault() {
    let file = vectors();
    let (mut apps, mut keys) = (0, 0);
    for case in file["cases"].as_array().unwrap() {
        let text = |name: &str| case[name].as_str().unwrap();
        let chain_id: [u8; 32] = arr(&unhex(text("chain_id")));
        let p: [u8; 32] = arr(&unhex(text("p")));
        let account: u64 = text("account_number").parse().unwrap();
        let generation = case["generation"].as_u64().unwrap() as u32;
        let master = Master::derive(&p, &chain_id, account, generation).unwrap();
        assert_eq!(hex(master.bytes()), text("master"));
        // A terminal's vault, handed the 32 bytes, makes the same keys.
        let handed = Master::handed(*master.bytes(), chain_id, account, generation).unwrap();
        let first = handed.first_contact().unwrap();
        assert_eq!(hex(&first.key), text("first_contact_private"));
        assert_eq!(
            hex(&first.public().unwrap().encode()),
            text("first_contact")
        );
        // What anybody starts from: the 65 bytes of the chain's row.
        let first_public = Xpub::decode(&unhex(text("first_contact"))).unwrap();
        let context = unhex(text("context"));
        let ephemeral: [u8; 32] = arr(&unhex(text("ephemeral")));
        let plaintext = unhex(text("plaintext"));
        for app in case["apps"].as_array().unwrap() {
            let of = |name: &str| app[name].as_str().unwrap();
            let number: u64 = of("app_number").parse().unwrap();
            let extension = handed.extension(number).unwrap();
            let scope = extension.scope();
            assert_eq!(hex(extension.bytes()), of("extension"));
            assert_eq!(
                hex(&extension.secret(&unhex(text("secret_context"))).unwrap()),
                of("secret")
            );
            let child = child_private(&first, number).unwrap();
            assert_eq!(hex(&child), of("first_contact_private"));
            assert_eq!(
                hex(&child_public(&first_public, number).unwrap()),
                app["first_contact"]["public"].as_str().unwrap()
            );
            sealed_as_the_vault_seals(
                &app["first_contact"],
                &child,
                &scope,
                &context,
                &ephemeral,
                &plaintext,
            );
            for label in app["labels"].as_array().unwrap() {
                let of = |name: &str| label[name].as_str().unwrap();
                let plain = extension.plain(of("label")).unwrap();
                assert_eq!(hex(&plain), of("plain_private"));
                sealed_as_the_vault_seals(
                    &label["plain"],
                    &plain,
                    &scope,
                    &context,
                    &ephemeral,
                    &plaintext,
                );
                let extended = extension.extended(of("label")).unwrap();
                assert_eq!(hex(&extended.key), of("extended_private"));
                assert_eq!(hex(&extended.chain_code), of("extended_chain_code"));
                assert_eq!(
                    hex(&extended.public().unwrap().encode()),
                    of("extended_public")
                );
                let published = Xpub::decode(&unhex(of("extended_public"))).unwrap();
                for child in label["children"].as_array().unwrap() {
                    let selector: u64 = child["selector"].as_str().unwrap().parse().unwrap();
                    let secret = child_private(&extended, selector).unwrap();
                    assert_eq!(hex(&secret), child["private"].as_str().unwrap());
                    assert_eq!(
                        hex(&child_public(&published, selector).unwrap()),
                        child["public"].as_str().unwrap()
                    );
                    sealed_as_the_vault_seals(
                        child, &secret, &scope, &context, &ephemeral, &plaintext,
                    );
                    keys += 1;
                }
                keys += 2;
            }
            apps += 1;
        }
    }
    assert_eq!((apps, keys), (5, 40));
}

const CHAIN: [u8; 32] = [8; 32];
const P: [u8; 32] = [3; 32];
const ALICE: u64 = 655149500968468480;
const CHAT: u64 = 5597376202496016384;

fn master() -> Master {
    Master::derive(&P, &CHAIN, ALICE, 0).unwrap()
}

#[test]
fn another_account_network_generation_app_or_label_is_another_key() {
    let m = master();
    let others = [
        Master::derive(&P, &CHAIN, ALICE + 256, 0).unwrap(),
        Master::derive(&P, &[9; 32], ALICE, 0).unwrap(),
        Master::derive(&P, &CHAIN, ALICE, 1).unwrap(),
        Master::derive(&[4; 32], &CHAIN, ALICE, 0).unwrap(),
    ];
    let key = |m: &Master, app: u64, label: &str| m.extension(app).unwrap().plain(label).unwrap();
    let mine = key(&m, CHAT, "enc");
    for other in &others {
        assert_ne!(other.bytes(), m.bytes());
        assert_ne!(key(other, CHAT, "enc"), mine);
        assert_ne!(
            other.first_contact().unwrap().key,
            m.first_contact().unwrap().key
        );
    }
    assert_ne!(key(&m, CHAT + 256, "enc"), mine);
    assert_ne!(key(&m, CHAT, "enc2"), mine);
    let e = m.extension(CHAT).unwrap();
    // The two kinds under one label are unrelated keys.
    assert_ne!(e.extended("enc").unwrap().key, mine);
    assert_eq!(key(&master(), CHAT, "enc"), mine);
    // The roots that sign are as they were, and are not these.
    assert_ne!(
        root_private(&P, &CHAIN, ALICE, KIND_ENC).unwrap().key,
        m.first_contact().unwrap().key
    );
}

#[test]
fn a_label_is_bounded_and_of_a_small_alphabet() {
    let e = master().extension(CHAT).unwrap();
    let longest = "a".repeat(32);
    for good in ["a", "enc", "0", "in.2", "a_b-c", longest.as_str()] {
        assert!(is_label(good), "{good}");
        assert!(e.plain(good).is_ok() && e.extended(good).is_ok());
    }
    let too_long = "a".repeat(33);
    for bad in [
        "",
        "A",
        ".a",
        "-a",
        "_a",
        "a b",
        "a/b",
        "é",
        too_long.as_str(),
        "enc\n",
    ] {
        assert!(!is_label(bad), "{bad:?}");
        assert_eq!(e.plain(bad), Err(Error::InvalidInput));
        assert_eq!(e.extended(bad).err(), Some(Error::InvalidInput));
    }
    assert_ne!(e.plain("a").unwrap(), e.plain("a0").unwrap());
    assert_eq!(master().extension(0).err(), Some(Error::InvalidInput));
    assert_eq!(
        Master::derive(&P, &CHAIN, 0, 0).err(),
        Some(Error::InvalidInput)
    );
    assert_eq!(e.secret(b""), Err(Error::InvalidInput));
    assert_eq!(e.secret(&[0; 257]), Err(Error::InvalidInput));
    assert!(e.secret(&[0; 256]).is_ok());
}

#[test]
fn a_first_contact_box_is_opened_by_the_child_of_the_app_it_names_and_no_other() {
    let m = master();
    let first = m.first_contact().unwrap();
    let published = first.public().unwrap();
    let scope = |app: u64| Scope {
        chain_id: CHAIN,
        account: ALICE,
        app,
    };
    let mail = CHAT + 256;
    let to = child_public(&published, CHAT).unwrap();
    let sealed = seal_to(&to, &scope(CHAT), b"note/1", b"first", &[5; 32]).unwrap();
    let (eph, boxed) = split_sealed(&sealed).unwrap();
    let open = |child: u64, named: u64| {
        let secret = child_private(&first, child).unwrap();
        box_open(
            &decapsulate(&secret, &scope(named), b"note/1", &eph).unwrap(),
            b"note/1",
            boxed,
        )
    };
    assert_eq!(open(CHAT, CHAT).unwrap(), b"first");
    // Another app's child opens nothing; nor does the right child under
    // another app's name: the app is in the key AND in the secret.
    assert_eq!(open(mail, mail), Err(Error::NotOpened));
    assert_eq!(open(CHAT, mail), Err(Error::NotOpened));
    // Nor does the app's own key.
    let own = m.extension(CHAT).unwrap().plain("enc").unwrap();
    let secret = decapsulate(&own, &scope(CHAT), b"note/1", &eph).unwrap();
    assert_eq!(box_open(&secret, b"note/1", boxed), Err(Error::NotOpened));
}

/// WHAT IT COSTS, shown: one app's first-contact private key and the
/// PUBLISHED extended key give the first-contact private key, and so
/// every app's first-contact key. (The subtraction of each step's tweak:
/// the tweak is a hash of public values.)
#[test]
fn what_a_leaked_first_contact_child_costs() {
    use hmac::{Hmac, Mac};
    use k256::elliptic_curve::PrimeField;
    use k256::Scalar;
    let m = master();
    let first = m.first_contact().unwrap();
    let published = first.public().unwrap();
    let leaked = child_private(&first, CHAT).unwrap();
    let path = child_path(CHAT).unwrap();
    let x1 = ckd_pub(&published, path[0]).unwrap();
    let x2 = ckd_pub(&x1, path[1]).unwrap();
    let mut d = Scalar::from_repr(leaked.into()).unwrap();
    for (parent, index) in [(&x2, path[2]), (&x1, path[1]), (&published, path[0])] {
        let mut mac = <Hmac<sha2::Sha512> as Mac>::new_from_slice(&parent.chain_code).unwrap();
        mac.update(&parent.key);
        mac.update(&index.to_be_bytes());
        let i = mac.finalize().into_bytes();
        let tweak: [u8; 32] = i[..32].try_into().unwrap();
        d -= Scalar::from_repr(tweak.into()).unwrap();
    }
    let recovered: [u8; 32] = d.to_bytes().into();
    assert_eq!(recovered, first.key);
    // AND NOTHING ELSE: the master, the extension and the app's own keys
    // are other bytes, each an HMAC under a secret this is not.
    let e = m.extension(CHAT).unwrap();
    for mine in [
        *m.bytes(),
        *e.bytes(),
        e.plain("enc").unwrap(),
        e.extended("enc").unwrap().key,
    ] {
        assert_ne!(mine, recovered);
        assert_ne!(mine, first.chain_code);
    }
}

#[test]
fn a_public_key_is_33_bytes_that_are_a_point_and_nothing_else_is() {
    let key = public_key(&[7; 32]).unwrap();
    assert!(is_public_key(&key));
    assert!(!is_public_key(&key[..32]));
    assert!(!is_public_key(&[key.as_slice(), &[0]].concat()));
    assert!(!is_public_key(&[0; 33]));
    // (No x of the curve: x^3 + 7 is not a square for x = 5.)
    let mut off = [0u8; 33];
    off[0] = 2;
    off[32] = 5;
    assert!(!is_public_key(&off));
    assert!(!is_public_key(&[]));
}
