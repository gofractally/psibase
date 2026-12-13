//! BIP32's own test vectors for the two CKD functions, the vectors shared
//! with the vault's TypeScript (`vectors/cross.json`: the same inputs, the
//! same bytes), and the properties the design rests on.

use psibase_app_keys::*;
use sha2::{Digest, Sha256};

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

/// Bytes that look random and are the same every run.
struct Stream(u64);
impl Stream {
    fn next(&mut self) -> [u8; 32] {
        self.0 += 1;
        Sha256::digest(self.0.to_le_bytes()).into()
    }
    fn number(&mut self) -> u64 {
        u64::from_le_bytes(arr(&self.next()[..8])).max(1)
    }
}

/// base58check, for reading BIP32's serialized keys: the payload, its checksum verified.
fn base58check(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut bytes: Vec<u8> = Vec::new();
    for ch in text.bytes() {
        let mut carry = ALPHABET
            .iter()
            .position(|a| *a == ch)
            .expect("a base58 character") as u32;
        for byte in bytes.iter_mut().rev() {
            carry += *byte as u32 * 58;
            *byte = carry as u8;
            carry >>= 8;
        }
        while carry > 0 {
            bytes.insert(0, carry as u8);
            carry >>= 8;
        }
    }
    let (payload, check) = bytes.split_at(bytes.len() - 4);
    assert_eq!(
        &Sha256::digest(Sha256::digest(payload))[..4],
        check,
        "the checksum of {text}"
    );
    payload.to_vec()
}

/// (chain code, key) of a serialized extended key; a private key without its leading zero.
fn parse(text: &str) -> ([u8; 32], Vec<u8>) {
    let raw = base58check(text);
    assert_eq!(raw.len(), 78);
    let key = if text.starts_with("xprv") {
        raw[46..].to_vec()
    } else {
        raw[45..].to_vec()
    };
    (arr(&raw[13..45]), key)
}

fn vectors(name: &str) -> serde_json::Value {
    let path = format!("{}/vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn bip32_test_vectors_1_to_4() {
    use hmac::Mac;
    let file = vectors("bip32.json");
    let (mut steps, mut public_steps) = (0, 0);
    for vector in file["vectors"].as_array().unwrap() {
        let mut mac = <hmac::Hmac<sha2::Sha512> as Mac>::new_from_slice(b"Bitcoin seed").unwrap();
        mac.update(&unhex(vector["seed"].as_str().unwrap()));
        let i: [u8; 64] = mac.finalize().into_bytes().into();
        let mut by_path = std::collections::BTreeMap::new();
        by_path.insert(
            "m".to_string(),
            Xprv {
                key: arr(&i[..32]),
                chain_code: arr(&i[32..]),
            },
        );
        for chain in vector["chains"].as_array().unwrap() {
            let path = chain["path"].as_str().unwrap();
            let (want_chain, want_key) = parse(chain["xprv"].as_str().unwrap());
            let (public_chain, public_key) = parse(chain["xpub"].as_str().unwrap());
            if path != "m" {
                let (above, step) = path.rsplit_once('/').unwrap();
                let index = match step.strip_suffix('h') {
                    Some(n) => n.parse::<u32>().unwrap() + HARDENED,
                    None => step.parse::<u32>().unwrap(),
                };
                let parent: Xprv = by_path[above].clone();
                by_path.insert(path.to_string(), ckd_priv(&parent, index).unwrap());
                steps += 1;
                if index < HARDENED {
                    // The same child from the parent's PUBLIC key alone.
                    let child = ckd_pub(&parent.public().unwrap(), index).unwrap();
                    assert_eq!(hex(&child.key), hex(&public_key), "{path}");
                    assert_eq!(child.chain_code, public_chain, "{path}");
                    public_steps += 1;
                } else {
                    assert_eq!(
                        ckd_pub(&parent.public().unwrap(), index),
                        Err(Error::InvalidInput)
                    );
                }
            }
            let got = &by_path[path];
            assert_eq!(hex(&got.key), hex(&want_key), "{path}");
            assert_eq!(got.chain_code, want_chain, "{path}");
            assert_eq!(hex(&got.public().unwrap().key), hex(&public_key), "{path}");
            assert_eq!(public_chain, want_chain);
        }
    }
    assert_eq!((steps, public_steps), (13, 6));
}

#[test]
fn the_vectors_shared_with_the_vault() {
    let file = vectors("cross.json");
    let mut checked = 0;
    for case in file["cases"].as_array().unwrap() {
        let text = |name: &str| case[name].as_str().unwrap();
        let chain_id: [u8; 32] = arr(&unhex(text("chain_id")));
        let p: [u8; 32] = arr(&unhex(text("p")));
        let account: u64 = text("account_number").parse().unwrap();
        let enc = root_private(&p, &chain_id, account, KIND_ENC).unwrap();
        let sig = root_private(&p, &chain_id, account, KIND_SIG).unwrap();
        assert_eq!(hex(&enc.key), text("enc_root_private"));
        assert_eq!(hex(&enc.chain_code), text("enc_root_chain_code"));
        assert_eq!(hex(&sig.key), text("sig_root_private"));
        assert_eq!(hex(&enc.public().unwrap().encode()), text("enc_root"));
        assert_eq!(hex(&sig.public().unwrap().encode()), text("sig_root"));
        // What anybody starts from: the 65 bytes of the chain's row.
        let enc_root = Xpub::decode(&unhex(text("enc_root"))).unwrap();
        let sig_root = Xpub::decode(&unhex(text("sig_root"))).unwrap();
        let context = unhex(text("context"));
        let ephemeral: [u8; 32] = arr(&unhex(text("ephemeral")));
        let digest: [u8; 32] = arr(&unhex(text("digest")));
        let plaintext = unhex(text("plaintext"));
        for app in case["apps"].as_array().unwrap() {
            let of = |name: &str| app[name].as_str().unwrap();
            let number: u64 = of("app_number").parse().unwrap();
            let scope = Scope {
                chain_id,
                account,
                app: number,
            };
            let path: Vec<u64> = app["path"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap())
                .collect();
            assert_eq!(app_path(number).unwrap().map(u64::from).to_vec(), path);
            let enc_key = app_public(&enc_root, number).unwrap();
            let sig_key = app_public(&sig_root, number).unwrap();
            assert_eq!(hex(&enc_key), of("enc_public"));
            assert_eq!(hex(&sig_key), of("sig_public"));
            let enc_secret = app_private(&enc, number).unwrap();
            assert_eq!(hex(&enc_secret), of("enc_private"));
            let (eph, secret) = encapsulate(&enc_key, &scope, &context, &ephemeral).unwrap();
            assert_eq!(hex(&eph), of("eph"));
            assert_eq!(hex(&secret), of("kem_secret"));
            assert_eq!(
                decapsulate(&enc_secret, &scope, &context, &eph).unwrap(),
                secret
            );
            // What the TypeScript sealed, this opens; and this seals to the same bytes.
            let sealed = unhex(of("sealed"));
            let (their_eph, their_box) = split_sealed(&sealed).unwrap();
            let opened = box_open(
                &decapsulate(&enc_secret, &scope, &context, &their_eph).unwrap(),
                &context,
                their_box,
            )
            .unwrap();
            assert_eq!(opened, plaintext);
            assert_eq!(
                hex(&seal_to(&enc_key, &scope, &context, &plaintext, &ephemeral).unwrap()),
                of("sealed")
            );
            // What the TypeScript signed, this verifies; and this signs to the same bytes (RFC 6979).
            assert_eq!(
                hex(&signed_digest(&scope, &context, &digest).unwrap()),
                of("signed_digest")
            );
            assert!(verify_for(
                &sig_key,
                &scope,
                &context,
                &digest,
                &unhex(of("signature"))
            ));
            assert_eq!(
                hex(&sign_for(
                    &app_private(&sig, number).unwrap(),
                    &scope,
                    &context,
                    &digest
                )
                .unwrap()),
                of("signature")
            );
            // The account's own secret in the app, for the same context: the vault's bytes.
            assert_eq!(
                hex(&app_secret(&enc, &scope, &context).unwrap()),
                of("app_secret")
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
}

fn roots(stream: &mut Stream) -> (Xprv, Xprv) {
    let p = stream.next();
    let chain = stream.next();
    let account = stream.number();
    (
        root_private(&p, &chain, account, KIND_ENC).unwrap(),
        root_private(&p, &chain, account, KIND_SIG).unwrap(),
    )
}

#[test]
fn property_the_public_derivation_is_the_public_key_of_the_private_derivation() {
    let mut stream = Stream(0);
    for _ in 0..200 {
        let (enc, sig) = roots(&mut stream);
        let app = stream.number();
        for root in [&enc, &sig] {
            let secret = app_private(root, app).unwrap();
            let public = Xprv {
                key: secret,
                chain_code: [0; 32],
            }
            .public()
            .unwrap()
            .key;
            assert_eq!(public, app_public(&root.public().unwrap(), app).unwrap());
        }
        // Another app, and the other root, give another key.
        let other = if app == u64::MAX { 1 } else { app + 1 };
        assert_ne!(
            app_public(&enc.public().unwrap(), app).unwrap(),
            app_public(&enc.public().unwrap(), other).unwrap()
        );
        assert_ne!(
            app_public(&enc.public().unwrap(), app).unwrap(),
            app_public(&sig.public().unwrap(), app).unwrap()
        );
    }
}

#[test]
fn the_path_is_the_number_and_never_hardened() {
    assert_eq!(app_path(1).unwrap(), [0, 0, 1]);
    assert_eq!(
        app_path(u64::MAX).unwrap(),
        [0x3f_ffff, 0x1f_ffff, 0x1f_ffff]
    );
    assert_eq!(app_path((5 << 42) | (6 << 21) | 7).unwrap(), [5, 6, 7]);
    assert_eq!(app_path(0), Err(Error::InvalidInput));
    let mut stream = Stream(100);
    for _ in 0..500 {
        let app = stream.number();
        let [a, b, c] = app_path(app).unwrap();
        assert!(a < HARDENED && b < HARDENED && c < HARDENED);
        assert_eq!(((a as u64) << 42) | ((b as u64) << 21) | c as u64, app);
    }
}

#[test]
fn a_step_with_no_key_fails_on_both_sides_as_bip32_says() {
    let mut stream = Stream(7);
    let (enc, _) = roots(&mut stream);
    let public = enc.public().unwrap();
    let with_left = |left: [u8; 32]| {
        let mut i = [1u8; 64];
        i[..32].copy_from_slice(&left);
        i
    };
    // The order of the group, and the largest 256-bit number: I_L is not below the order.
    let n: [u8; 32] = arr(&unhex(
        "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141",
    ));
    for left in [n, [0xff; 32]] {
        assert_eq!(
            hazmat::ckd_pub_with_i(&public, &with_left(left)),
            Err(Error::InvalidChild)
        );
        assert!(matches!(
            hazmat::ckd_priv_with_i(&enc, &with_left(left)),
            Err(Error::InvalidChild)
        ));
    }
    // I_L = n - d: the child is the scalar zero, the point at infinity.
    let cancel = hazmat::negated(&enc.key).unwrap();
    assert_eq!(
        hazmat::ckd_pub_with_i(&public, &with_left(cancel)),
        Err(Error::InvalidChild)
    );
    assert!(matches!(
        hazmat::ckd_priv_with_i(&enc, &with_left(cancel)),
        Err(Error::InvalidChild)
    ));
    // n - 1, and zero (the parent's own key again), are keys, and the two sides agree on them.
    let mut most = n;
    most[31] -= 1;
    for left in [most, [0; 32]] {
        let secret = hazmat::ckd_priv_with_i(&enc, &with_left(left)).unwrap();
        assert_eq!(
            secret.public().unwrap().key,
            hazmat::ckd_pub_with_i(&public, &with_left(left))
                .unwrap()
                .key
        );
    }
}

#[test]
fn a_root_that_is_not_a_point_is_refused() {
    let mut stream = Stream(9);
    let (enc, _) = roots(&mut stream);
    let wire = enc.public().unwrap().encode();
    assert_eq!(Xpub::decode(&wire).unwrap(), enc.public().unwrap());
    assert_eq!(Xpub::decode(&wire[1..]), Err(Error::InvalidInput));
    let mut uncompressed = wire;
    uncompressed[0] = 4;
    assert_eq!(Xpub::decode(&uncompressed), Err(Error::InvalidKey));
    // x = 5 is not the x of a point of secp256k1.
    let mut off = [0u8; 65];
    off[0] = 2;
    off[32] = 5;
    assert_eq!(Xpub::decode(&off), Err(Error::InvalidKey));
    assert_eq!(Xpub::decode(&[0u8; 65]), Err(Error::InvalidKey));
}

#[test]
fn a_wrong_label_app_account_or_network_neither_opens_nor_verifies() {
    let mut stream = Stream(21);
    let (enc, sig) = roots(&mut stream);
    let scope = Scope {
        chain_id: stream.next(),
        account: stream.number(),
        app: stream.number(),
    };
    let key = app_public(&enc.public().unwrap(), scope.app).unwrap();
    let secret = app_private(&enc, scope.app).unwrap();
    let sealed = seal_to(
        &key,
        &scope,
        b"note/1",
        b"hello",
        &hazmat::reduce(&stream.next()),
    )
    .unwrap();
    let (eph, boxed) = split_sealed(&sealed).unwrap();
    assert_eq!(
        box_open(
            &decapsulate(&secret, &scope, b"note/1", &eph).unwrap(),
            b"note/1",
            boxed
        )
        .unwrap(),
        b"hello"
    );
    // The label: neither the secret another label gives, nor the right secret under another label.
    assert_eq!(
        box_open(
            &decapsulate(&secret, &scope, b"note/2", &eph).unwrap(),
            b"note/2",
            boxed
        ),
        Err(Error::NotOpened)
    );
    assert_eq!(
        box_open(
            &decapsulate(&secret, &scope, b"note/1", &eph).unwrap(),
            b"note/2",
            boxed
        ),
        Err(Error::NotOpened)
    );
    let others = [
        Scope {
            app: scope.app ^ 1,
            ..scope
        },
        Scope {
            account: scope.account ^ 1,
            ..scope
        },
        Scope {
            chain_id: [3; 32],
            ..scope
        },
    ];
    for other in others {
        assert_eq!(
            box_open(
                &decapsulate(&secret, &other, b"note/1", &eph).unwrap(),
                b"note/1",
                boxed
            ),
            Err(Error::NotOpened)
        );
    }
    // Another app's key of the same account (what app Y's operation uses), and the signing root's child.
    let other_app = app_private(&enc, scope.app ^ 1).unwrap();
    assert_eq!(
        box_open(
            &decapsulate(
                &other_app,
                &Scope {
                    app: scope.app ^ 1,
                    ..scope
                },
                b"note/1",
                &eph
            )
            .unwrap(),
            b"note/1",
            boxed
        ),
        Err(Error::NotOpened)
    );
    assert_eq!(
        box_open(
            &decapsulate(
                &app_private(&sig, scope.app).unwrap(),
                &scope,
                b"note/1",
                &eph
            )
            .unwrap(),
            b"note/1",
            boxed
        ),
        Err(Error::NotOpened)
    );
    let mut changed = boxed.to_vec();
    changed[0] ^= 1;
    assert_eq!(
        box_open(
            &decapsulate(&secret, &scope, b"note/1", &eph).unwrap(),
            b"note/1",
            &changed
        ),
        Err(Error::NotOpened)
    );
    // A one-time key that is no point; a context that is too long.
    let mut bad = [0u8; 33];
    bad[0] = 2;
    bad[32] = 5;
    assert_eq!(
        decapsulate(&secret, &scope, b"note/1", &bad),
        Err(Error::InvalidKey)
    );
    assert_eq!(
        decapsulate(&secret, &scope, &[0u8; 257], &eph),
        Err(Error::InvalidInput)
    );

    let sign_key = app_public(&sig.public().unwrap(), scope.app).unwrap();
    let digest = stream.next();
    let signature = sign_for(
        &app_private(&sig, scope.app).unwrap(),
        &scope,
        b"note/1",
        &digest,
    )
    .unwrap();
    assert!(verify_for(
        &sign_key, &scope, b"note/1", &digest, &signature
    ));
    assert!(!verify_for(
        &sign_key, &scope, b"note/2", &digest, &signature
    ));
    assert!(!verify_for(&sign_key, &scope, b"", &digest, &signature));
    for other in others {
        assert!(!verify_for(
            &sign_key, &other, b"note/1", &digest, &signature
        ));
    }
    assert!(!verify_for(&key, &scope, b"note/1", &digest, &signature));
    assert!(!verify_for(
        &sign_key,
        &scope,
        b"note/1",
        &stream.next(),
        &signature
    ));
    assert!(!verify_for(
        &sign_key,
        &scope,
        b"note/1",
        &digest,
        &signature[1..]
    ));
    // A high S (the other signature of the same message) is refused.
    let n = k256::elliptic_curve::scalar::ScalarPrimitive::<k256::Secp256k1>::from_slice(
        &signature[32..],
    )
    .unwrap();
    let high: [u8; 32] = (-k256::Scalar::from(n)).to_bytes().into();
    let mut other = signature;
    other[32..].copy_from_slice(&high);
    assert!(!verify_for(&sign_key, &scope, b"note/1", &digest, &other));
}

/// THE ACCOUNT'S OWN SECRET IN AN APP: another for every app, context,
/// account, network and passkey; the same wherever the passkey is; and
/// never what opening a box or signing makes, whatever is asked of those.
#[test]
fn an_apps_own_secret_is_its_alone_and_is_never_a_boxs_secret_or_a_key() {
    let mut stream = Stream(33);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..50 {
        let p = stream.next();
        let chain = stream.next();
        let account = stream.number();
        let app = stream.number();
        let enc = root_private(&p, &chain, account, KIND_ENC).unwrap();
        let sig = root_private(&p, &chain, account, KIND_SIG).unwrap();
        let scope = Scope {
            chain_id: chain,
            account,
            app,
        };
        let secret = app_secret(&enc, &scope, b"store/1").unwrap();
        // Another device with the same passkey: the same root, the same secret.
        assert_eq!(
            app_secret(
                &root_private(&p, &chain, account, KIND_ENC).unwrap(),
                &scope,
                b"store/1"
            )
            .unwrap(),
            secret
        );
        let others = [
            app_secret(&enc, &scope, b"store/2").unwrap(),
            app_secret(&enc, &scope, b"own/1").unwrap(),
            app_secret(
                &enc,
                &Scope {
                    app: app ^ 1,
                    ..scope
                },
                b"store/1",
            )
            .unwrap(),
            app_secret(
                &enc,
                &Scope {
                    account: account ^ 1,
                    ..scope
                },
                b"store/1",
            )
            .unwrap(),
            app_secret(
                &enc,
                &Scope {
                    chain_id: [3; 32],
                    ..scope
                },
                b"store/1",
            )
            .unwrap(),
            app_secret(&sig, &scope, b"store/1").unwrap(),
            app_secret(
                &root_private(&stream.next(), &chain, account, KIND_ENC).unwrap(),
                &scope,
                b"store/1",
            )
            .unwrap(),
        ];
        assert!(seen.insert(secret));
        for other in others {
            assert!(seen.insert(other), "every one is another");
        }
        // It is no key: not the root's, not the app's, of either root.
        let app_enc = app_private(&enc, app).unwrap();
        let app_sig = app_private(&sig, app).unwrap();
        for key in [enc.key, enc.chain_code, sig.key, app_enc, app_sig] {
            assert_ne!(secret, key);
        }
        // WHAT OPENING A BOX ANSWERS IS NEVER IT, whatever one-time key and context are asked: the app's own
        // public key, the root's, the generator, a random point; with the secret's context, and with a context
        // made to look like the secret's whole info.
        let app_public_key = app_public(&enc.public().unwrap(), app).unwrap();
        let random_point = Xprv {
            key: hazmat::reduce(&stream.next()),
            chain_code: [0; 32],
        }
        .public()
        .unwrap()
        .key;
        let generator = Xprv {
            key: hazmat::reduce(&{
                let mut one = [0u8; 32];
                one[31] = 1;
                one
            }),
            chain_code: [0; 32],
        }
        .public()
        .unwrap()
        .key;
        let mut imitation = SECRET_DOMAIN.to_vec();
        imitation.extend_from_slice(&account.to_le_bytes());
        imitation.extend_from_slice(&app.to_le_bytes());
        imitation.extend_from_slice(&7u16.to_le_bytes());
        imitation.extend_from_slice(b"store/1");
        for eph in [
            app_public_key,
            enc.public().unwrap().key,
            generator,
            random_point,
        ] {
            for context in [&b"store/1"[..], &imitation[..]] {
                for key in [&app_enc, &app_sig] {
                    assert_ne!(decapsulate(key, &scope, context, &eph).unwrap(), secret);
                }
            }
        }
        // Nor is it a digest the signing key would sign as a bare message for that context.
        assert_ne!(signed_digest(&scope, b"store/1", &secret).unwrap(), secret);
    }
    // Bounds: a context of 1 to 256 bytes; an account and an app that are ones.
    let enc = root_private(&[1; 32], &[2; 32], 5, KIND_ENC).unwrap();
    let scope = Scope {
        chain_id: [2; 32],
        account: 5,
        app: 9,
    };
    assert_eq!(app_secret(&enc, &scope, b""), Err(Error::InvalidInput));
    assert_eq!(
        app_secret(&enc, &scope, &[0u8; 257]),
        Err(Error::InvalidInput)
    );
    assert!(app_secret(&enc, &scope, &[0u8; 256]).is_ok());
    assert!(app_secret(&enc, &scope, &[0u8; 1]).is_ok());
    assert_eq!(
        app_secret(&enc, &Scope { app: 0, ..scope }, b"x"),
        Err(Error::InvalidInput)
    );
    assert_eq!(
        app_secret(
            &enc,
            &Scope {
                account: 0,
                ..scope
            },
            b"x"
        ),
        Err(Error::InvalidInput)
    );
    assert_eq!(
        app_secret(
            &Xprv {
                key: [0; 32],
                chain_code: [1; 32]
            },
            &scope,
            b"x"
        ),
        Err(Error::InvalidKey)
    );
    // The context's length is written before it: no two (context, what follows) run together.
    assert_ne!(
        app_secret(&enc, &scope, b"ab").unwrap(),
        app_secret(&enc, &scope, b"a").unwrap()
    );
}

/// What is gathered for one call of a vault is checked first: a one-time
/// key that is not a point of the curve is refused where the box is split,
/// so one stranger's bad box does not refuse everybody's.
#[test]
fn a_box_whose_one_time_key_is_not_a_point_is_not_split() {
    use psibase_app_keys::{split_sealed, Error, SEAL_OVERHEAD};
    let mut sealed = vec![0u8; SEAL_OVERHEAD + 3];
    // 02 || x = 5: no point of secp256k1 has that x (5^3 + 7 = 132 is not a square mod p).
    sealed[0] = 2;
    sealed[32] = 5;
    assert_eq!(split_sealed(&sealed).err(), Some(Error::InvalidKey));
    // The generator's x: a point.
    let g = [
        0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87, 0x0B,
        0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16, 0xF8,
        0x17, 0x98,
    ];
    sealed[1..33].copy_from_slice(&g);
    assert!(split_sealed(&sealed).is_ok());
    assert_eq!(
        split_sealed(&sealed[..SEAL_OVERHEAD - 1]).err(),
        Some(Error::InvalidInput)
    );
    assert_eq!(
        psibase_app_keys::sha256(b"abc")[..4],
        [0xba, 0x78, 0x16, 0xbf]
    );
}
