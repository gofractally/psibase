//! The account's key roots in the terminal's vault module: taken in once,
//! kept under the passphrase, used for one app at a time, and never given
//! out. Held to `psibase_app_keys` (what a sender and the browser's vault
//! compute) from the outside: through `Vault::handle` alone.

use psibase_app_keys as keys;
use psibase_vault::roots::{fault, Item, Use};
use psibase_vault::{method, Reply, Request, Vault};

const CHAIN: [u8; 32] = [0xc4; 32];
const ALICE: u64 = 49_158; // an account's number: any but zero
const NOTES: u64 = 7_001;
const OTHER_APP: u64 = 7_002;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The roots a passkey's vault secret makes, and their text as the sign-in page hands them over.
fn roots(p: u8) -> (keys::Xprv, keys::Xprv, String) {
    let enc = keys::root_private(&[p; 32], &CHAIN, ALICE, keys::KIND_ENC).unwrap();
    let sig = keys::root_private(&[p; 32], &CHAIN, ALICE, keys::KIND_SIG).unwrap();
    let whole = |root: &keys::Xprv| hex(&[root.key, root.chain_code].concat());
    let text = format!(
        r#"{{"chain":"{}","account":"{ALICE}","enc":"{}","sig":"{}"}}"#,
        hex(&CHAIN),
        whole(&enc),
        whole(&sig)
    );
    (enc, sig, text)
}

fn request(method: &str) -> Request {
    Request {
        method: method.to_string(),
        name: "alice".to_string(),
        ..Request::default()
    }
}

fn sealed(vault: &mut Vault, text: &str) -> Reply {
    vault.handle(&Request {
        passphrase: "correct horse".into(),
        text: text.into(),
        entropy: (1..=28).collect(),
        ..request(method::ROOTS_SEAL)
    })
}

fn used(vault: &mut Vault, method: &str, asked: &Use) -> Result<Vec<Vec<u8>>, String> {
    let reply = vault.handle(&Request {
        bytes: psio::to_pssz(asked),
        ..request(method)
    });
    match reply.error {
        Some(error) => Err(error),
        None => Ok(psio::from_pssz(&reply.bytes).unwrap()),
    }
}

fn scope(app: u64) -> keys::Scope {
    keys::Scope {
        chain_id: CHAIN,
        account: ALICE,
        app,
    }
}

/// A box sealed to alice's key in `app` by somebody who has only her PUBLIC root: (one-time key, box).
fn a_box(
    enc: &keys::Xprv,
    app: u64,
    context: &[u8],
    plain: &[u8],
    ephemeral: u8,
) -> (Vec<u8>, Vec<u8>) {
    let key = keys::app_public(&enc.public().unwrap(), app).unwrap();
    let sealed = keys::seal_to(&key, &scope(app), context, plain, &[ephemeral; 32]).unwrap();
    let (eph, rest) = keys::split_sealed(&sealed).unwrap();
    (eph.to_vec(), rest.to_vec())
}

/// Every secret a vault with these roots must never answer with, or write: the roots, their chain
/// codes' halves apart, and the account's private key in the apps used.
fn secrets(enc: &keys::Xprv, sig: &keys::Xprv) -> Vec<Vec<u8>> {
    let mut all = vec![enc.key.to_vec(), sig.key.to_vec()];
    for app in [NOTES, OTHER_APP] {
        all.push(keys::app_private(enc, app).unwrap().to_vec());
        all.push(keys::app_private(sig, app).unwrap().to_vec());
    }
    all
}

fn holds(reply: &Reply, secret: &[u8]) -> bool {
    let has = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
    let text = hex(secret);
    [
        &reply.bytes[..],
        &reply.file[..],
        reply.text.as_bytes(),
        reply.error.as_deref().unwrap_or("").as_bytes(),
    ]
    .iter()
    .any(|part| {
        has(part, secret) || has(part, text.as_bytes()) || has(part, text.to_uppercase().as_bytes())
    })
}

#[test]
fn the_roots_are_taken_in_kept_under_the_passphrase_and_open_what_was_sealed_to_the_accounts_key_in_an_app(
) {
    let (enc, sig, text) = roots(1);
    let mut vault = Vault::new();
    let taken = sealed(&mut vault, &text);
    assert_eq!(taken.error, None);
    // What comes back: the two PUBLIC roots, as the chain holds them.
    assert_eq!(
        taken.bytes,
        [
            enc.public().unwrap().encode(),
            sig.public().unwrap().encode()
        ]
        .concat()
    );
    let file = String::from_utf8(taken.file.clone()).unwrap();
    assert!(
        file.contains("psibase-key-roots/1")
            && file.contains("pbkdf2-hmac-sha256/aes-256-gcm")
            && file.contains(&hex(&taken.bytes))
    );

    // Another start: locked, until the passphrase; and only as the account it was kept for.
    let mut again = Vault::new();
    let (eph, sealed_box) = a_box(&enc, NOTES, b"note/1", b"hello alice", 5);
    let ask = Use {
        app: NOTES,
        expected: vec![],
        items: vec![Item {
            value: eph.clone(),
            context: b"note/1".to_vec(),
        }],
    };
    assert!(used(&mut again, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::LOCKED));
    let open = |vault: &mut Vault, name: &str, passphrase: &str| {
        vault.handle(&Request {
            name: name.into(),
            passphrase: passphrase.into(),
            file: taken.file.clone(),
            ..request(method::ROOTS_OPEN)
        })
    };
    assert_eq!(
        open(&mut again, "alice", "wrong").error.as_deref(),
        Some("wrong passphrase")
    );
    assert!(
        open(&mut again, "bob", "correct horse").error.is_some(),
        "the account's name is part of the file"
    );
    assert!(
        used(&mut again, method::APP_DECAP, &ask)
            .unwrap_err()
            .starts_with(fault::LOCKED),
        "a refusal unlocks nothing"
    );
    assert_eq!(
        open(&mut again, "alice", "correct horse").bytes,
        taken.bytes
    );

    // The box's secret: what the sender computed, and it opens the box.
    let secrets = used(&mut again, method::APP_DECAP, &ask).unwrap();
    assert_eq!(secrets.len(), 1);
    let secret: [u8; 32] = secrets[0][..].try_into().unwrap();
    assert_eq!(
        keys::box_open(&secret, b"note/1", &sealed_box).unwrap(),
        b"hello alice"
    );
    // For another app, or as another kind of message, the same one-time key gives a secret that opens nothing.
    for (app, context) in [(OTHER_APP, &b"note/1"[..]), (NOTES, &b"note/2"[..])] {
        let other = used(
            &mut again,
            method::APP_DECAP,
            &Use {
                app,
                expected: vec![],
                items: vec![Item {
                    value: eph.clone(),
                    context: context.to_vec(),
                }],
            },
        )
        .unwrap();
        assert_ne!(other[0], secrets[0]);
        assert!(keys::box_open(other[0][..].try_into().unwrap(), b"note/1", &sealed_box).is_err());
    }

    // A signature: under the account's key in the app as anybody derives it from the public root, for that context.
    let digest = keys::sha256(b"I was here");
    let signed = used(
        &mut again,
        method::APP_SIGN,
        &Use {
            app: NOTES,
            expected: vec![],
            items: vec![Item {
                value: digest.to_vec(),
                context: b"signed-text/1".to_vec(),
            }],
        },
    )
    .unwrap();
    let key = keys::app_public(&sig.public().unwrap(), NOTES).unwrap();
    assert_eq!(signed[0].len(), 64);
    assert!(keys::verify_for(
        &key,
        &scope(NOTES),
        b"signed-text/1",
        &digest,
        &signed[0]
    ));
    assert!(!keys::verify_for(
        &key,
        &scope(NOTES),
        b"signed-text/2",
        &digest,
        &signed[0]
    ));
    assert!(!keys::verify_for(
        &keys::app_public(&sig.public().unwrap(), OTHER_APP).unwrap(),
        &scope(OTHER_APP),
        b"signed-text/1",
        &digest,
        &signed[0]
    ));

    // Locked: nothing more.
    again.handle(&request(method::LOCK));
    assert!(used(&mut again, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::LOCKED));
}

#[test]
fn the_key_the_asker_expects_is_checked_before_anything_is_done() {
    let (enc, sig, text) = roots(1);
    let (other_enc, _, _) = roots(2);
    let mut vault = Vault::new();
    sealed(&mut vault, &text);
    let item = |value: Vec<u8>| {
        vec![Item {
            value,
            context: b"note/1".to_vec(),
        }]
    };
    let (eph, _) = a_box(&enc, NOTES, b"note/1", b"x", 5);
    let mine = keys::app_public(&enc.public().unwrap(), NOTES)
        .unwrap()
        .to_vec();
    assert!(used(
        &mut vault,
        method::APP_DECAP,
        &Use {
            app: NOTES,
            expected: mine,
            items: item(eph.clone())
        }
    )
    .is_ok());
    // The chain's roots are of another passkey: said as that, and no secret is made.
    let theirs = keys::app_public(&other_enc.public().unwrap(), NOTES)
        .unwrap()
        .to_vec();
    assert_eq!(
        used(
            &mut vault,
            method::APP_DECAP,
            &Use {
                app: NOTES,
                expected: theirs.clone(),
                items: item(eph)
            }
        )
        .unwrap_err(),
        fault::OTHER
    );
    // The signing key in the app is another key than the sealing one: each is checked against its own root.
    let signing = keys::app_public(&sig.public().unwrap(), NOTES)
        .unwrap()
        .to_vec();
    assert!(used(
        &mut vault,
        method::APP_SIGN,
        &Use {
            app: NOTES,
            expected: signing,
            items: item(vec![9; 32])
        }
    )
    .is_ok());
    assert_eq!(
        used(
            &mut vault,
            method::APP_SIGN,
            &Use {
                app: NOTES,
                expected: theirs,
                items: item(vec![9; 32])
            }
        )
        .unwrap_err(),
        fault::OTHER
    );
}

#[test]
fn one_item_that_is_not_allowed_refuses_the_whole_request() {
    let (enc, _, text) = roots(1);
    let mut vault = Vault::new();
    sealed(&mut vault, &text);
    let (eph, _) = a_box(&enc, NOTES, b"note/1", b"x", 5);
    let good = Item {
        value: eph.clone(),
        context: b"note/1".to_vec(),
    };
    let refused = |vault: &mut Vault, method: &str, items: Vec<Item>| {
        let error = used(
            vault,
            method,
            &Use {
                app: NOTES,
                expected: vec![],
                items,
            },
        )
        .unwrap_err();
        assert!(error.starts_with(fault::BAD), "{error}");
    };
    assert_eq!(
        used(
            &mut vault,
            method::APP_DECAP,
            &Use {
                app: NOTES,
                expected: vec![],
                items: vec![good.clone(); 256]
            }
        )
        .unwrap()
        .len(),
        256,
        "the bound itself is taken"
    );
    refused(&mut vault, method::APP_DECAP, vec![]);
    refused(&mut vault, method::APP_DECAP, vec![good.clone(); 257]);
    // Among good ones: an empty context, an oversized one, a key of the wrong length, 33 bytes that are no point.
    for bad in [
        Item {
            value: eph.clone(),
            context: vec![],
        },
        Item {
            value: eph.clone(),
            context: vec![7; 257],
        },
        Item {
            value: eph[..32].to_vec(),
            context: b"note/1".to_vec(),
        },
        Item {
            value: [&[2u8][..], &[0xff; 32]].concat(),
            context: b"note/1".to_vec(),
        },
        Item {
            value: vec![0; 33],
            context: b"note/1".to_vec(),
        },
    ] {
        refused(
            &mut vault,
            method::APP_DECAP,
            vec![good.clone(), bad, good.clone()],
        );
    }
    let digest = Item {
        value: vec![9; 32],
        context: b"signed-text/1".to_vec(),
    };
    refused(
        &mut vault,
        method::APP_SIGN,
        vec![
            digest.clone(),
            Item {
                value: vec![9; 31],
                context: b"signed-text/1".to_vec(),
            },
        ],
    );
    refused(
        &mut vault,
        method::APP_SIGN,
        vec![
            digest.clone(),
            Item {
                value: vec![9; 32],
                context: vec![],
            },
        ],
    );
    refused(&mut vault, method::APP_SIGN, vec![good.clone()]);
    refused(&mut vault, method::APP_DECAP, vec![digest]);
    // No app: nothing.
    assert!(used(
        &mut vault,
        method::APP_DECAP,
        &Use {
            app: 0,
            expected: vec![],
            items: vec![good.clone()]
        }
    )
    .unwrap_err()
    .starts_with(fault::BAD));
    assert!(used(
        &mut vault,
        method::APP_DECAP,
        &Use {
            app: NOTES,
            expected: vec![3; 32],
            items: vec![good]
        }
    )
    .unwrap_err()
    .starts_with(fault::BAD));
    // What is not a packed use at all.
    assert!(vault
        .handle(&Request {
            bytes: vec![1, 2, 3],
            ..request(method::APP_DECAP)
        })
        .error
        .unwrap()
        .starts_with(fault::BAD));
}

#[test]
fn no_answer_of_the_vault_and_no_file_holds_a_root_or_an_apps_private_key() {
    let (enc, sig, text) = roots(1);
    let never = secrets(&enc, &sig);
    let mut vault = Vault::new();
    let taken = sealed(&mut vault, &text);
    let (eph, _) = a_box(&enc, NOTES, b"note/1", b"x", 5);
    let asked = |app: u64, value: Vec<u8>, context: &[u8]| {
        psio::to_pssz(&Use {
            app,
            expected: vec![],
            items: vec![Item {
                value,
                context: context.to_vec(),
            }],
        })
    };
    let with = |method: &str, passphrase: &str, text: &str, bytes: Vec<u8>, file: &[u8]| Request {
        passphrase: passphrase.into(),
        text: text.into(),
        bytes,
        file: file.to_vec(),
        entropy: vec![9; 60],
        ..request(method)
    };
    let roots_file = &taken.file[..];
    // Every method there is, with the roots' file and its passphrase where one is taken: the ones
    // that give a SIGNING key out (`export`, in each form) among them.
    let every = [
        with(method::ROOTS_OPEN, "correct horse", "", vec![], roots_file),
        with(
            method::ROOTS_REWRAP,
            "correct horse",
            "another",
            vec![],
            roots_file,
        ),
        with(
            method::APP_DECAP,
            "",
            "",
            asked(NOTES, eph.clone(), b"note/1"),
            &[],
        ),
        with(
            method::APP_DECAP,
            "",
            "",
            asked(OTHER_APP, eph.clone(), b"note/1"),
            &[],
        ),
        with(
            method::APP_SIGN,
            "",
            "",
            asked(NOTES, vec![9; 32], b"signed-text/1"),
            &[],
        ),
        with(
            method::APP_SIGN,
            "",
            "",
            asked(OTHER_APP, vec![9; 32], b"signed-text/1"),
            &[],
        ),
        with(method::EXPORT, "correct horse", "", vec![], roots_file),
        with(method::EXPORT, "correct horse", "pem", vec![], roots_file),
        with(method::EXPORT, "correct horse", "wif", vec![], roots_file),
        with(method::OPEN, "correct horse", "", vec![], roots_file),
        with(method::PUBLIC, "", "", vec![], roots_file),
        with(method::SPKI, "", "", vec![], &[]),
        with(method::SIGN, "", "", vec![9; 32], &[]),
        with(method::UNLOCKED, "", "", vec![], &[]),
        with("roots-export", "correct horse", "", vec![], roots_file),
        with(
            "app-private",
            "correct horse",
            "",
            asked(NOTES, eph, b"note/1"),
            roots_file,
        ),
    ];
    let mut replies = vec![taken.clone()];
    for request in &every {
        replies.push(vault.handle(request));
    }
    for (index, reply) in replies.iter().enumerate() {
        for secret in &never {
            assert!(!holds(reply, secret), "answer {index} holds a private key");
        }
    }
    // The methods that give a signing key out do not open the roots' file; there is no method that gives roots out.
    for (index, request) in every.iter().enumerate() {
        if [method::EXPORT, method::OPEN, "roots-export", "app-private"]
            .contains(&request.method.as_str())
        {
            assert!(replies[index + 1].error.is_some(), "{}", request.method);
        }
    }
    // The file under another passphrase is the same roots, and the old passphrase does not open it.
    let rewrapped = &replies[2];
    assert!(rewrapped.error.is_none() && rewrapped.bytes.is_empty() && rewrapped.text.is_empty());
    let mut other = Vault::new();
    assert!(other
        .handle(&Request {
            passphrase: "correct horse".into(),
            file: rewrapped.file.clone(),
            ..request(method::ROOTS_OPEN)
        })
        .error
        .is_some());
    assert_eq!(
        other
            .handle(&Request {
                passphrase: "another".into(),
                file: rewrapped.file.clone(),
                ..request(method::ROOTS_OPEN)
            })
            .bytes,
        taken.bytes
    );
}

#[test]
fn what_is_not_key_roots_is_not_taken_in() {
    let (_, _, text) = roots(1);
    let mut vault = Vault::new();
    let zero = "0".repeat(128);
    for bad in [
        "".to_string(),
        "hello".to_string(),
        text.replace(&format!(r#""account":"{ALICE}""#), r#""account":"0""#),
        text.replace(&hex(&CHAIN), "c0ffee"),
        // A root whose private key is zero is no key of the curve.
        format!(
            r#"{{"chain":"{}","account":"{ALICE}","enc":"{zero}","sig":"{zero}"}}"#,
            hex(&CHAIN)
        ),
        text.replace(r#""sig":""#, r#""sig":"00"#),
        text.replace("{", r#"{"extra":1,"#),
    ] {
        let reply = sealed(&mut vault, &bad);
        assert!(reply.error.is_some() && reply.file.is_empty(), "{bad}");
    }
    let short = vault.handle(&Request {
        passphrase: "p".into(),
        text,
        entropy: vec![1; 8],
        ..request(method::ROOTS_SEAL)
    });
    assert!(short.error.unwrap().contains("randomness"));
}
