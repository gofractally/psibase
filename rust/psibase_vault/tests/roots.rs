//! The account's key roots in the terminal's vault module: handed in,
//! held in memory only (the module makes no file of them and reads
//! none), used for one app at a time, and never given out. Held to `psibase_app_keys` (what a sender and the browser's vault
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

/// The roots a passkey's vault secret makes, and the text the sign-in page hands over: the secret itself.
fn roots(p: u8) -> (keys::Xprv, keys::Xprv, String) {
    let enc = keys::root_private(&[p; 32], &CHAIN, ALICE, keys::KIND_ENC).unwrap();
    let sig = keys::root_private(&[p; 32], &CHAIN, ALICE, keys::KIND_SIG).unwrap();
    let text = format!(
        r#"{{"chain":"{}","account":"{ALICE}","secret":"{}"}}"#,
        hex(&CHAIN),
        hex(&[p; 32])
    );
    (enc, sig, text)
}

/// The app-keys master the same vault secret makes.
fn master(p: u8) -> keys::Master {
    keys::Master::derive(&[p; 32], &CHAIN, ALICE, 0).unwrap()
}

fn request(method: &str) -> Request {
    Request {
        method: method.to_string(),
        name: "alice".to_string(),
        ..Request::default()
    }
}

fn held(vault: &mut Vault, text: &str) -> Reply {
    vault.handle(&Request {
        text: text.into(),
        ..request(method::ROOTS_HOLD)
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
fn the_roots_are_held_in_memory_alone_and_open_what_was_sealed_to_the_accounts_key_in_an_app() {
    let (enc, sig, text) = roots(1);
    let mut again = Vault::new();
    let (eph, sealed_box) = a_box(&enc, NOTES, b"note/1", b"hello alice", 5);
    let ask = Use {
        app: NOTES,
        expected: vec![],
        items: vec![Item {
            value: eph.clone(),
            context: b"note/1".to_vec(),
        }],
        ..Use::default()
    };
    // A vault that was not handed them: not held, and it says so.
    assert!(used(&mut again, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::NOT_HELD));
    assert!(!again.handle(&request(method::ROOTS_HELD)).flag);
    let taken = held(&mut again, &text);
    assert_eq!(taken.error, None);
    // What comes back: the two PUBLIC roots, as the chain holds them, and NOTHING to store.
    assert_eq!(
        taken.bytes,
        [
            enc.public().unwrap().encode(),
            sig.public().unwrap().encode()
        ]
        .concat()
    );
    assert!(taken.file.is_empty() && taken.text.is_empty());
    assert!(again.handle(&request(method::ROOTS_HELD)).flag);
    // Held as the account they were handed for, and no other.
    assert!(
        !again
            .handle(&Request {
                name: "bob".into(),
                ..request(method::ROOTS_HELD)
            })
            .flag
    );
    assert!(again
        .handle(&Request {
            name: "bob".into(),
            bytes: psio::to_pssz(&ask),
            ..request(method::APP_DECAP)
        })
        .error
        .unwrap()
        .starts_with(fault::NOT_HELD));
    // ANOTHER START of the module (the vault process ended): nothing is held, and nothing brings them
    // back but being handed them again. No passphrase does, with any file: there is no such method.
    let mut next = Vault::new();
    assert!(used(&mut next, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::NOT_HELD));
    for gone in ["roots-open", "roots-seal", "roots-rewrap"] {
        let reply = next.handle(&Request {
            passphrase: "correct horse".into(),
            text: text.clone(),
            file: text.clone().into_bytes(),
            entropy: vec![9; 60],
            ..request(gone)
        });
        assert!(
            reply.error.is_some() && reply.file.is_empty() && reply.bytes.is_empty(),
            "{gone}"
        );
        assert!(!next.handle(&request(method::ROOTS_HELD)).flag, "{gone}");
    }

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
                ..Use::default()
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
            ..Use::default()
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

    // Forgotten for the account alone, or with everything (`lock`): nothing more.
    again.handle(&request(method::ROOTS_FORGET));
    assert!(used(&mut again, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::NOT_HELD));
    held(&mut again, &text);
    again.handle(&request(method::LOCK));
    assert!(used(&mut again, method::APP_DECAP, &ask)
        .unwrap_err()
        .starts_with(fault::NOT_HELD));
}

#[test]
fn the_key_the_asker_expects_is_checked_before_anything_is_done() {
    let (enc, sig, text) = roots(1);
    let (other_enc, _, _) = roots(2);
    let mut vault = Vault::new();
    held(&mut vault, &text);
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
            items: item(eph.clone()),
            ..Use::default()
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
                items: item(eph),
                ..Use::default()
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
            items: item(vec![9; 32]),
            ..Use::default()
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
                items: item(vec![9; 32]),
                ..Use::default()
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
    held(&mut vault, &text);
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
                ..Use::default()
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
                items: vec![good.clone(); 256],
                ..Use::default()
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
            items: vec![good.clone()],
            ..Use::default()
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
            items: vec![good],
            ..Use::default()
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

/// What a reply could carry that it must not, with the roots and the master held, over every method the
/// module has. FAULTS THIS CATCHES (each was planted, seen to fail here, and taken out again): `roots-hold`
/// answering the private roots instead of the public ones; `roots-held` (or any method that answers only a
/// flag) carrying the held master in its bytes; `app-sign` answering the app's private key in place of a
/// signature. It does NOT show that no method exists for giving a root out: that is read in `Vault::handle`,
/// whose methods are the list in `method`.
#[test]
fn no_answer_of_the_vault_holds_a_root_or_an_apps_private_key_and_none_is_a_file() {
    let (enc, sig, text) = roots(1);
    let mut never = secrets(&enc, &sig);
    never.extend(master_secrets(1));
    let mut vault = Vault::new();
    let taken = held(&mut vault, &text);
    let (eph, _) = a_box(&enc, NOTES, b"note/1", b"x", 5);
    let asked = |app: u64, value: Vec<u8>, context: &[u8]| {
        psio::to_pssz(&Use {
            app,
            expected: vec![],
            items: vec![Item {
                value,
                context: context.to_vec(),
            }],
            ..Use::default()
        })
    };
    let with = |method: &str, passphrase: &str, text: &str, bytes: Vec<u8>| Request {
        passphrase: passphrase.into(),
        text: text.into(),
        bytes,
        entropy: vec![9; 60],
        ..request(method)
    };
    // Every method there is while the roots are held: the ones that give a SIGNING key out (`export`,
    // in each form) and the ones that make a key's file (`seal`) among them.
    let every = [
        with(method::ROOTS_HELD, "", "", vec![]),
        with(
            method::APP_DECAP,
            "",
            "",
            asked(NOTES, eph.clone(), b"note/1"),
        ),
        with(
            method::APP_DECAP,
            "",
            "",
            asked(OTHER_APP, eph.clone(), b"note/1"),
        ),
        with(
            method::APP_SIGN,
            "",
            "",
            asked(NOTES, vec![9; 32], b"signed-text/1"),
        ),
        with(
            method::APP_SIGN,
            "",
            "",
            asked(OTHER_APP, vec![9; 32], b"signed-text/1"),
        ),
        with(method::SEAL, "correct horse", "", vec![]),
        with(method::EXPORT, "correct horse", "", vec![]),
        with(method::EXPORT, "correct horse", "pem", vec![]),
        with(method::EXPORT, "correct horse", "wif", vec![]),
        with(method::OPEN, "correct horse", "", vec![]),
        with(method::PUBLIC, "", "", vec![]),
        with(method::SPKI, "", "", vec![]),
        with(method::SIGN, "", "", vec![9; 32]),
        with(method::UNLOCKED, "", "", vec![]),
        // (What is not a method: refused, and the refusal does not repeat the roots it was given as text.)
        with(
            "no-such-method",
            "correct horse",
            &text,
            asked(NOTES, eph, b"note/1"),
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
    // Nothing the module answers about the roots is a file: its host has nothing of them to store.
    // (The one answer with a file is `seal`'s, the SIGNING key's, which is another key.)
    for (index, request) in every.iter().enumerate() {
        let reply = &replies[index + 1];
        if request.method != method::SEAL {
            assert!(reply.file.is_empty(), "{} answered a file", request.method);
        }
    }
}

#[test]
fn what_is_not_key_roots_is_not_taken_in() {
    let (_, _, text) = roots(1);
    let mut vault = Vault::new();
    let (enc, sig, _) = roots(1);
    let whole = |root: &keys::Xprv| hex(&[root.key, root.chain_code].concat());
    for bad in [
        "".to_string(),
        "hello".to_string(),
        text.replace(&format!(r#""account":"{ALICE}""#), r#""account":"0""#),
        text.replace(&hex(&CHAIN), "c0ffee"),
        text.replace("{", r#"{"extra":1,"#),
        // A secret that is not 32 bytes, and none.
        text.replace(r#""secret":""#, r#""secret":"00"#),
        format!(r#"{{"chain":"{}","account":"{ALICE}"}}"#, hex(&CHAIN)),
        // What a page of the sign-in's version 2 handed over: the roots and the master, no secret. Not taken
        // in (no terminal of two halves), and neither is the secret with them beside it.
        format!(
            r#"{{"chain":"{}","account":"{ALICE}","enc":"{}","sig":"{}","master":"{}"}}"#,
            hex(&CHAIN),
            whole(&enc),
            whole(&sig),
            hex(master(1).bytes())
        ),
        text.replace(
            r#""secret""#,
            &format!(r#""enc":"{}","secret""#, whole(&enc)),
        ),
    ] {
        let reply = held(&mut vault, &bad);
        assert!(reply.error.is_some() && reply.bytes.is_empty(), "{bad}");
        assert!(!vault.handle(&request(method::ROOTS_HELD)).flag, "{bad}");
        // THE REFUSAL DOES NOT REPEAT WHAT IT REFUSED: most of these texts hold the real roots and the real
        // master whole. Catches (planted and seen to fail here): an error of `Roots::handed` that formats
        // the text it was given.
        let (enc, sig, _) = roots(1);
        for secret in secrets(&enc, &sig)
            .iter()
            .chain(&master_secrets(1)[..1])
            .chain(&[vec![1u8; 32]])
        {
            assert!(
                !holds(&reply, secret),
                "the refusal of {bad:?} repeats a key"
            );
        }
    }
}

/// Everything of the master that must never be answered: the master, an app's extension, its plain and
/// extended private keys, a child's private key, the first-contact private key and its child for an app.
/// (An extended key's CHAIN CODE is half of its public key, which is answered: the private halves are not.)
fn master_secrets(p: u8) -> Vec<Vec<u8>> {
    let m = master(p);
    let mut all = vec![m.bytes().to_vec()];
    let first = m.first_contact().unwrap();
    all.push(first.key.to_vec());
    for app in [NOTES, OTHER_APP] {
        let e = m.extension(app).unwrap();
        all.push(e.bytes().to_vec());
        all.push(e.plain("enc").unwrap().to_vec());
        let x = e.extended("room").unwrap();
        all.push(x.key.to_vec());
        all.push(keys::child_private(&x, 5).unwrap().to_vec());
        all.push(keys::child_private(&first, app).unwrap().to_vec());
    }
    all
}

#[test]
fn the_master_opens_what_is_sealed_to_an_apps_own_keys_and_to_first_contact_and_is_never_answered()
{
    use psibase_vault::roots::key;
    let (enc, sig, text) = roots(1);
    let m = master(1);
    let mut vault = Vault::new();
    let mut replies = vec![held(&mut vault, &text)];
    // What senders seal to, each from something PUBLISHED: the app's plain key, a child of its extended key, and
    // the app's child of the account's first-contact key.
    let extension = m.extension(NOTES).unwrap();
    let plain = keys::public_key(&extension.plain("enc").unwrap()).unwrap();
    let xpub = extension.extended("room").unwrap().public().unwrap();
    let child = keys::child_public(&xpub, 5).unwrap();
    let first = keys::child_public(&m.first_contact().unwrap().public().unwrap(), NOTES).unwrap();
    let sealed = |to: &[u8; 33], n: u8| {
        let sealed = keys::seal_to(to, &scope(NOTES), b"note/1", b"for alice", &[n; 32]).unwrap();
        let (eph, rest) = keys::split_sealed(&sealed).unwrap();
        (eph.to_vec(), rest.to_vec())
    };
    let ask = |app: u64, kind: u8, label: &str, child: u64, eph: &[u8], expected: &[u8]| Use {
        app,
        expected: expected.to_vec(),
        items: vec![Item {
            value: eph.to_vec(),
            context: b"note/1".to_vec(),
        }],
        kind,
        label: label.into(),
        child,
    };
    let mut decap = |vault: &mut Vault, asked: &Use| {
        let reply = vault.handle(&Request {
            bytes: psio::to_pssz(asked),
            ..request(method::APP_DECAP)
        });
        let said = reply.error.clone().map_or_else(
            || Ok(psio::from_pssz::<Vec<Vec<u8>>>(&reply.bytes).unwrap()),
            Err,
        );
        replies.push(reply);
        said
    };
    let opens = |said: &Result<Vec<Vec<u8>>, String>, boxed: &[u8]| {
        said.as_ref().is_ok_and(|said| {
            keys::box_open(said[0][..].try_into().unwrap(), b"note/1", boxed)
                .is_ok_and(|plain| plain == b"for alice")
        })
    };
    for (to, kind, label, which) in [
        (plain, key::PLAIN, "enc", 0),
        (child, key::CHILD, "room", 5),
        (first, key::FIRST_CONTACT, "", 0),
    ] {
        let (eph, boxed) = sealed(&to, kind + 10);
        // The key it was sealed to, named: opened. With the public key the asker read from the chain: the same.
        assert!(
            opens(
                &decap(&mut vault, &ask(NOTES, kind, label, which, &eph, &[])),
                &boxed
            ),
            "kind {kind}"
        );
        assert!(
            opens(
                &decap(&mut vault, &ask(NOTES, kind, label, which, &eph, &to)),
                &boxed
            ),
            "kind {kind}"
        );
        // ANOTHER APP's key of the same name, another label, another child, the root's key: a secret that opens nothing.
        assert!(
            !opens(
                &decap(&mut vault, &ask(OTHER_APP, kind, label, which, &eph, &[])),
                &boxed
            ),
            "kind {kind}"
        );
        assert!(
            !opens(
                &decap(&mut vault, &ask(NOTES, key::ROOT, "", 0, &eph, &[])),
                &boxed
            ),
            "kind {kind}"
        );
        if kind != key::FIRST_CONTACT {
            assert!(
                !opens(
                    &decap(&mut vault, &ask(NOTES, kind, "other", which, &eph, &[])),
                    &boxed
                ),
                "kind {kind}"
            );
        }
        if kind == key::CHILD {
            assert!(!opens(
                &decap(&mut vault, &ask(NOTES, kind, label, 6, &eph, &[])),
                &boxed
            ));
        }
        // A key the chain holds that is not this master's: said as that, and nothing is opened.
        assert_eq!(
            decap(
                &mut vault,
                &ask(
                    NOTES,
                    kind,
                    label,
                    which,
                    &eph,
                    &keys::app_public(&enc.public().unwrap(), NOTES).unwrap()
                )
            )
            .unwrap_err(),
            fault::OTHER
        );
    }
    // WHAT IS NOT A KEY BOXES ARE SEALED TO: refused, nothing derived.
    let (eph, _) = sealed(&plain, 3);
    for (kind, label, which) in [
        (key::PLAIN, "enc", 1),
        (key::PLAIN, "", 0),
        (key::PLAIN, "Not A Label", 0),
        (key::CHILD, "room", 0),
        (key::FIRST_CONTACT, "enc", 0),
        (key::FIRST_CONTACT, "", 1),
        (key::ROOT, "enc", 0),
        (key::EXTENDED, "room", 0),
        (9, "", 0),
    ] {
        assert!(
            decap(&mut vault, &ask(NOTES, kind, label, which, &eph, &[]))
                .unwrap_err()
                .starts_with(fault::BAD),
            "{kind} {label:?} {which}"
        );
    }
    // NO KEY OF THE MASTER'S SIGNS: what signs is the app's child of the `sig` root, whatever is asked.
    for kind in [key::PLAIN, key::CHILD, key::FIRST_CONTACT] {
        let asked = Use {
            app: NOTES,
            items: vec![Item {
                value: vec![9; 32],
                context: b"signed-text/1".to_vec(),
            }],
            kind,
            label: if kind == key::FIRST_CONTACT {
                String::new()
            } else {
                "enc".into()
            },
            child: (kind == key::CHILD) as u64,
            ..Use::default()
        };
        let reply = vault.handle(&Request {
            bytes: psio::to_pssz(&asked),
            ..request(method::APP_SIGN)
        });
        assert!(
            reply
                .error
                .as_deref()
                .is_some_and(|error| error.starts_with(fault::BAD))
                && reply.bytes.is_empty(),
            "kind {kind}"
        );
        replies.push(reply);
    }
    // A PUBLIC KEY, and nothing else of it: the plain key's (what the app publishes), the extended key's.
    let mut public = |vault: &mut Vault, asked: Use| {
        let reply = vault.handle(&Request {
            bytes: psio::to_pssz(&asked),
            ..request(method::APP_PUB)
        });
        let said = reply
            .error
            .clone()
            .map_or_else(|| Ok(reply.bytes.clone()), Err);
        replies.push(reply);
        said
    };
    let named = |app: u64, kind: u8, label: &str| Use {
        app,
        kind,
        label: label.into(),
        ..Use::default()
    };
    assert_eq!(
        public(&mut vault, named(NOTES, key::PLAIN, "enc")).unwrap(),
        plain
    );
    assert_eq!(
        public(&mut vault, named(NOTES, key::EXTENDED, "room")).unwrap(),
        xpub.encode()
    );
    assert_ne!(
        public(&mut vault, named(OTHER_APP, key::PLAIN, "enc")).unwrap(),
        plain
    );
    for bad in [
        named(NOTES, key::ROOT, ""),
        named(NOTES, key::CHILD, "room"),
        named(NOTES, key::FIRST_CONTACT, ""),
        named(NOTES, key::PLAIN, ""),
        named(0, key::PLAIN, "enc"),
        Use {
            child: 5,
            ..named(NOTES, key::EXTENDED, "room")
        },
        Use {
            expected: plain.to_vec(),
            ..named(NOTES, key::PLAIN, "enc")
        },
        ask(NOTES, key::PLAIN, "enc", 0, &eph, &[]),
    ] {
        assert!(
            public(&mut vault, bad.clone())
                .unwrap_err()
                .starts_with(fault::BAD),
            "{bad:?}"
        );
    }
    // A vault that was handed nothing answers none of it.
    let reply = Vault::new().handle(&Request {
        bytes: psio::to_pssz(&named(NOTES, key::PLAIN, "enc")),
        ..request(method::APP_PUB)
    });
    assert!(reply
        .error
        .as_deref()
        .is_some_and(|error| error.starts_with(fault::NOT_HELD)));
    // NOTHING THAT WAS ANSWERED, in any member of any reply (the refusals' texts among them), is the master, an
    // extension, or a private key. Catches (planted and seen to fail at this search): a refusal of `app-decap`
    // that names the first-contact private key. (`app-pub` answering a plain key's private half, or an app's
    // extension in place of its extended public key, fails earlier, at the equality with the public key.)
    let mut never = master_secrets(1);
    never.extend(secrets(&enc, &sig));
    for (n, reply) in replies.iter().enumerate() {
        assert!(reply.file.is_empty(), "reply {n} is a file");
        for secret in &never {
            assert!(!holds(reply, secret), "reply {n} holds a secret");
        }
    }
    // After `roots-forget` and after `lock` the master is gone with the roots.
    for forget in [method::ROOTS_FORGET, method::LOCK] {
        let mut vault = Vault::new();
        assert!(held(&mut vault, &text).error.is_none());
        assert!(vault.handle(&request(forget)).error.is_none());
        let reply = vault.handle(&Request {
            bytes: psio::to_pssz(&named(NOTES, key::PLAIN, "enc")),
            ..request(method::APP_PUB)
        });
        assert!(
            reply
                .error
                .as_deref()
                .is_some_and(|error| error.starts_with(fault::NOT_HELD)),
            "{forget}"
        );
    }
}
