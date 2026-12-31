//! An app's sealed data in the terminal's vault module, through
//! `Vault::handle` alone: what is sealed is the browser's vault's format
//! (one packed record) under the browser's vault's key, bound to the app,
//! the account and the name; and no answer of the module is, or holds, a
//! key.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use psibase_vault::roots::fault as roots_fault;
use psibase_vault::sealing::{fault, Sealing, VaultEnvelope, MAX_SEAL, MAX_SEALED};
use psibase_vault::{method, Reply, Request, Vault};
use psio::pssz::BoundedList;
use psio::{PsszPack, PsszUnpack};
use sha2::Sha256;

const CHAIN: [u8; 32] = [0xc4; 32];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A sealed block, read as the record it is and as nothing else.
fn read(sealed: &[u8]) -> VaultEnvelope {
    psio::pssz::decode_strict::<psio::Pssz, VaultEnvelope>(sealed)
        .expect("a sealed block is the record")
}

/// `bytes` with one bit made the other.
fn flipped(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut changed = bytes.to_vec();
    changed[at] ^= 1;
    changed
}

/// How an opening ended: "opened", or the words of the refusal.
fn ending(reply: Reply) -> String {
    reply.error.unwrap_or_else(|| "opened".to_string())
}

/// The words for what is not the record, and for a block of more bytes than a block is.
const NOT_SEALED: &str = "not sealed data's: that is not sealed data of a vault's";
const TOO_MUCH: &str = "not sealed data's: more than is sealed at once";

/// A sealed block's members as a writer whose nonce is of another size
/// packs them, and as one that has a member more: each packed by the
/// format library, as the record is.
#[derive(PsszPack, PsszUnpack)]
struct NonceOf11 {
    version: u8,
    nonce: [u8; 11],
    #[psio(max = 262160)]
    ciphertext: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack)]
struct NonceOf13 {
    version: u8,
    nonce: [u8; 13],
    #[psio(max = 262160)]
    ciphertext: Vec<u8>,
}
#[derive(PsszPack, PsszUnpack)]
struct OneMore {
    version: u8,
    nonce: [u8; 12],
    #[psio(max = 262160)]
    ciphertext: Vec<u8>,
    more: Option<u8>,
}

fn number(name: &str) -> u64 {
    psibase_names::account_number_from_str(name)
}

/// What the sign-in hands over for `account`, all of it from the vault secret `[p; 32]`.
fn handed(account: &str, p: u8) -> String {
    format!(
        r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
        hex(&CHAIN),
        number(account),
        hex(&[p; 32])
    )
}

fn request(method: &str, account: &str) -> Request {
    Request {
        method: method.to_string(),
        name: account.to_string(),
        ..Request::default()
    }
}

fn holding(account: &str, p: u8) -> Vault {
    let mut vault = Vault::new();
    let reply = vault.handle(&Request {
        text: handed(account, p),
        ..request(method::ROOTS_HOLD, account)
    });
    assert_eq!(reply.error, None);
    vault
}

fn asked(app: &str, name: &str, data: &[u8]) -> Vec<u8> {
    psio::to_pssz(&Sealing {
        app: app.into(),
        name: name.into(),
        data: data.to_vec(),
    })
}

fn seal(vault: &mut Vault, account: &str, app: &str, name: &str, plain: &[u8], nonce: u8) -> Reply {
    vault.handle(&Request {
        bytes: asked(app, name, plain),
        entropy: vec![nonce; 12],
        ..request(method::APP_SEAL, account)
    })
}

fn open(vault: &mut Vault, account: &str, app: &str, name: &str, sealed: &[u8]) -> Reply {
    vault.handle(&Request {
        bytes: asked(app, name, sealed),
        ..request(method::APP_OPEN, account)
    })
}

#[test]
fn hash_backed_accounts_bind_the_full_spelling() {
    let account = "abcdefghijklmnopqrstuvwx";
    let app = "0ff1ciai";
    let mut vault = holding(account, 7);
    let sealed = seal(&mut vault, account, app, "preferences", b"ok", 1);
    assert_eq!(sealed.error, None);
    assert_eq!(
        open(&mut vault, account, app, "preferences", &sealed.bytes).bytes,
        b"ok"
    );
    let literal = psibase_names::account_number_to_string(number(account));
    assert!(literal.starts_with('#'));
    assert!(
        open(&mut vault, &literal, app, "preferences", &sealed.bytes)
            .error
            .is_some()
    );
}

/// derive.ts `K`, written out a second time: HMAC-SHA-256(key, u32le(1) || kind || chain || account || app).
fn k(key: &[u8; 32], kind: u8, account: u64, app: u64) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).unwrap();
    mac.update(&1u32.to_le_bytes());
    mac.update(&[kind]);
    mac.update(&CHAIN);
    mac.update(&account.to_le_bytes());
    mac.update(&app.to_le_bytes());
    mac.finalize().into_bytes().into()
}

/// The app's secret under the vault secret, and the app's settings key, as derive.ts makes them.
fn app_secret_and_key(account: &str, app: &str, p: u8) -> ([u8; 32], [u8; 32]) {
    let secret = k(&[p; 32], 4, number(account), number(app));
    (secret, k(&secret, 6, number(account), number(app)))
}

/// THE SETTINGS KEY IS THE BROWSER'S. The hex below is what
/// packages/user/Vault/ui/src/derive.ts makes (`settingsKey(serviceSecret(P, scope, "home"), scope, "home")`
/// for P = 07 x 32, chain c4 x 32, account alice); packages/user/Vault/ui/src/cli-login/terminal-secret.test.ts
/// holds the same hex to derive.ts. What the module seals is the record, opened HERE with that key and the bound
/// data written out, and what is sealed here with that key and packed as the record the module opens.
/// Catches (planted and seen to fail here): the app's secret used as the key (kind 6 left out); the app's number
/// left out of a step; the bound data without the account, or with the app's number for its name; the version
/// written as 2.
#[test]
fn what_is_sealed_is_under_the_browsers_settings_key_and_bound_as_the_browser_binds_it() {
    const HOME_KEY_OF_ALICE: &str =
        "45087d8f29d4984ceb038ead172bd4fd119bef072e2e9fb897b440f82876b27b";
    let (_, key) = app_secret_and_key("alice", "home", 7);
    assert_eq!(
        hex(&key),
        HOME_KEY_OF_ALICE,
        "the key written out here is not derive.ts's"
    );

    let mut vault = holding("alice", 7);
    let plain = br#"{"v":1,"at":5,"values":{"look":"dark"}}"#;
    let sealed = seal(&mut vault, "alice", "home", "preferences", plain, 0x1b);
    assert_eq!(sealed.error, None);
    // The record: the one version, the nonce the host gave, the ciphertext with its tag.
    let block = read(&sealed.bytes);
    assert_eq!(
        (block.version, block.nonce, block.ciphertext.len()),
        (1, [0x1b; 12], plain.len() + 16)
    );
    let aad = format!(
        "psibase/vault/app-data/v1\n{}:alice\nhome\npreferences",
        hex(&CHAIN)
    );
    let cipher = Aes256Gcm::new((&key).into());
    let opened = cipher
        .decrypt(
            Nonce::from_slice(&block.nonce),
            Payload {
                msg: &block.ciphertext.0,
                aad: aad.as_bytes(),
            },
        )
        .expect("opened with the browser's key and bound data");
    assert_eq!(opened, plain);

    // The other way: sealed with that key outside the module, and packed as the record.
    let theirs = cipher
        .encrypt(
            Nonce::from_slice(&[0x2c; 12]),
            Payload {
                msg: b"from the browser",
                aad: aad.as_bytes(),
            },
        )
        .unwrap();
    let file = psio::to_pssz(&VaultEnvelope {
        version: 1,
        nonce: [0x2c; 12],
        ciphertext: BoundedList(theirs),
    });
    let reply = open(&mut vault, "alice", "home", "preferences", &file);
    assert_eq!(reply.error, None);
    assert_eq!(reply.bytes, b"from the browser");
}

// A SEALED BLOCK IS THE SAME BYTES HERE AND IN THE BROWSER'S VAULT: one packed record
// (rust/psibase_vault/src/sealing.rs `VaultEnvelope`; in the browser, packages/user/Vault/ui/src/sealed-data.ts).
// THIS SUITE AND packages/user/Vault/ui/src/cli-login/terminal-secret.test.ts HOLD THE SAME THREE TEXTS BELOW,
// under the same names, and each holds its own side to them: what the terminal's code packs and seals is these
// bytes, and the block the page sealed opens here; there, what the page's code packs and seals is these bytes,
// and the block the terminal sealed opens. All of it is made up for tests: P = 07 x 32, the chain c4 x 32,
// alice's data in home under "preferences", and a nonce of one byte twelve times.
const PLAIN: &[u8] = br#"{"v":1,"at":5,"values":{"look":"dark"}}"#;
/// The record of version 1, the nonce 1b x 12 and the twenty bytes a0 to b3 as its ciphertext.
const RECORD: &str =
    "11000000011b1b1b1b1b1b1b1b1b1b1b1b11000000a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3";
/// `PLAIN`, sealed by the page's code with the nonce 2c x 12.
const SEALED_BY_THE_PAGE: &str = "11000000012c2c2c2c2c2c2c2c2c2c2c2c11000000ca62a5d0b1247eff84e0c3cc440f6ba44fc1c9c73c5029d3eb282d908ed30d36b6008e892f24d32da88508de60fad279f9531ecb540c7e";
/// `PLAIN`, sealed by the terminal's vault with the nonce 1b x 12.
const SEALED_BY_THE_TERMINAL: &str = "11000000011b1b1b1b1b1b1b1b1b1b1b1b110000004abaa1b968e7b7d24d490cd9ce1b438b036f826ba9625833d81467be8ccc53d578cde346f7519cd590087905763940590a176320e2452f";

/// THE RECORD PACKS TO THE BYTES THE BROWSER'S RECORD PACKS TO: how long what comes before the ciphertext is,
/// the version, the nonce, where the ciphertext begins, the ciphertext. And those bytes read back as the record.
/// Catches (planted and seen to fail here): the record's first two members in the other order.
#[test]
fn the_record_packs_to_the_bytes_the_browsers_record_packs_to() {
    let record = VaultEnvelope {
        version: 1,
        nonce: [0x1b; 12],
        ciphertext: BoundedList((0xa0..0xb4).collect()),
    };
    assert_eq!(hex(&psio::to_pssz(&record)), RECORD);
    assert_eq!(read(&unhex(RECORD)), record);
}

/// Catches (planted and seen to fail here): the version written as 2; the record's first two members in the
/// other order.
#[test]
fn what_the_terminal_seals_is_byte_for_byte_the_block_the_browsers_suite_opens_as_the_terminals() {
    let mut vault = holding("alice", 7);
    let sealed = seal(&mut vault, "alice", "home", "preferences", PLAIN, 0x1b);
    assert_eq!(sealed.error, None);
    assert_eq!(hex(&sealed.bytes), SEALED_BY_THE_TERMINAL);
}

/// Catches (planted and seen to fail here): the record's first two members in the other order.
#[test]
fn the_block_the_browsers_vault_sealed_opens_here_to_what_was_sealed() {
    let mut vault = holding("alice", 7);
    let reply = open(
        &mut vault,
        "alice",
        "home",
        "preferences",
        &unhex(SEALED_BY_THE_PAGE),
    );
    assert_eq!(reply.error, None);
    assert_eq!(reply.bytes, PLAIN);
}

/// ANOTHER APP'S DATA DOES NOT OPEN, nor another name's, another account's or another secret's: the app, the
/// account and the name are in the key and in the bound data. (What was changed:
/// `what_was_changed_since_it_was_sealed_is_refused`.)
/// Catches (planted and seen to fail here): one key for every app (the app's number left out of both steps) with
/// the app left out of the bound data; the name left out of the bound data; the tag not checked (the refusal
/// replaced by the bytes).
#[test]
fn what_was_sealed_for_one_app_account_and_name_opens_for_no_other() {
    let mut vault = holding("alice", 7);
    let sealed = seal(
        &mut vault,
        "alice",
        "notes-x",
        "settings",
        b"alice's notes",
        1,
    )
    .bytes;
    assert_eq!(
        open(&mut vault, "alice", "notes-x", "settings", &sealed).bytes,
        b"alice's notes"
    );
    let refused = |reply: Reply, what: &str| {
        assert!(reply.bytes.is_empty() && reply.text.is_empty(), "{what}");
        assert!(
            reply.error.is_some_and(|e| e.starts_with(fault::NOT_THIS)),
            "{what}"
        );
    };
    refused(
        open(&mut vault, "alice", "notes-y", "settings", &sealed),
        "another app",
    );
    refused(
        open(&mut vault, "alice", "home", "settings", &sealed),
        "home",
    );
    refused(
        open(&mut vault, "alice", "notes-x", "settings2", &sealed),
        "another name",
    );
    // Another account with the SAME vault secret (the account is in the key and in the bound data).
    let mut bobs = holding("bob", 7);
    refused(
        open(&mut bobs, "bob", "notes-x", "settings", &sealed),
        "another account",
    );
    // Another passkey's secret.
    let mut other = holding("alice", 8);
    refused(
        open(&mut other, "alice", "notes-x", "settings", &sealed),
        "another secret",
    );
}

/// WHAT WAS CHANGED SINCE IT WAS SEALED DOES NOT OPEN: a bit of the ciphertext, of the tag, of the nonce; and a
/// byte added after the block, which is one more byte of the ciphertext (the record's last member runs to the
/// block's end). Each is refused in the words for what was not sealed for this app and account or was changed,
/// and they say nothing of the block.
/// Catches (planted and seen to fail here): a block that fails its tag answered, with no bytes, where it is
/// refused.
#[test]
fn what_was_changed_since_it_was_sealed_is_refused() {
    let mut vault = holding("alice", 7);
    let sealed = seal(&mut vault, "alice", "home", "preferences", b"light", 1).bytes;
    let block = read(&sealed);
    let last = block.ciphertext.len() - 1;
    let blocks = [
        (
            "a bit of the ciphertext",
            psio::to_pssz(&VaultEnvelope {
                ciphertext: BoundedList(flipped(&block.ciphertext.0, 0)),
                ..block.clone()
            }),
        ),
        (
            "a bit of the tag",
            psio::to_pssz(&VaultEnvelope {
                ciphertext: BoundedList(flipped(&block.ciphertext.0, last)),
                ..block.clone()
            }),
        ),
        (
            "a bit of the nonce",
            psio::to_pssz(&VaultEnvelope {
                nonce: flipped(&block.nonce, 0).try_into().unwrap(),
                ..block.clone()
            }),
        ),
        ("a byte added after the block", [&sealed[..], &[0]].concat()),
    ];
    let said: Vec<(&str, String)> = blocks
        .iter()
        .map(|(what, changed)| {
            (
                *what,
                ending(open(&mut vault, "alice", "home", "preferences", changed)),
            )
        })
        .collect();
    let refused: Vec<(&str, String)> = blocks
        .iter()
        .map(|(what, _)| (*what, fault::NOT_THIS.to_string()))
        .collect();
    assert_eq!(said, refused);
    // (The block as it was sealed still opens: what is refused above is the change.)
    assert_eq!(
        open(&mut vault, "alice", "home", "preferences", &sealed).bytes,
        b"light"
    );
}

/// NOTHING THE MODULE ANSWERS IS A KEY: with the secret held, every method is asked, and no reply holds the vault
/// secret, the app's secret or the app's settings key, raw or as hex.
/// Catches (planted and seen to fail here): `app-seal` answering the key in `text` beside the sealed bytes; a
/// refusal of `roots-hold` that repeats what it was handed.
#[test]
fn no_answer_holds_the_vault_secret_an_apps_secret_or_a_settings_key() {
    let mut vault = holding("alice", 7);
    let (secret, key) = app_secret_and_key("alice", "home", 7);
    let p = [7u8; 32];
    let sealed = seal(&mut vault, "alice", "home", "preferences", b"x", 3).bytes;
    let mut replies = vec![
        seal(&mut vault, "alice", "home", "preferences", b"something", 4),
        open(&mut vault, "alice", "home", "preferences", &sealed),
        open(&mut vault, "alice", "notes-x", "preferences", &sealed),
        // Handed in again, and refused for its last member: the refusal says nothing of the text.
        vault.handle(&Request {
            text: handed("alice", 7).replace(r#""}"#, r#"","more":1}"#),
            ..request(method::ROOTS_HOLD, "alice")
        }),
        vault.handle(&Request {
            text: handed("alice", 7),
            ..request(method::ROOTS_HOLD, "alice")
        }),
    ];
    for name in [
        method::SEAL,
        method::OPEN,
        method::EXPORT,
        method::PUBLIC,
        method::UNLOCKED,
        method::SPKI,
        method::SIGN,
        method::ROOTS_HELD,
        method::APP_DECAP,
        method::APP_SIGN,
        method::APP_PUB,
        method::APP_SEAL,
        method::APP_OPEN,
        "secret",
        "app-key",
        "export-secret",
    ] {
        for text in ["", "pem", "secret"] {
            replies.push(vault.handle(&Request {
                text: text.into(),
                passphrase: "p".into(),
                bytes: asked("home", "preferences", &sealed),
                entropy: vec![9; 60],
                ..request(name, "alice")
            }));
        }
    }
    for reply in &replies {
        let all = [
            reply.error.clone().unwrap_or_default().into_bytes(),
            reply.text.clone().into_bytes(),
            reply.bytes.clone(),
            reply.file.clone(),
        ]
        .concat();
        for (what, private) in [
            ("P", &p),
            ("the app's secret", &secret),
            ("the settings key", &key),
        ] {
            let as_hex = hex(private);
            assert!(
                !all.windows(32).any(|w| w == private)
                    && !all
                        .windows(64)
                        .any(|w| w.eq_ignore_ascii_case(as_hex.as_bytes())),
                "{what} is in an answer"
            );
        }
    }
}

/// NOT HELD, NOTHING IS SEALED OR OPENED: a vault that was handed nothing, one that forgot the account
/// (`roots-forget`, the sign-out), one that locked.
/// Catches (planted and seen to fail here): `roots-forget` or `lock` leaving the secret (the roots' map not
/// cleared).
#[test]
fn a_vault_that_does_not_hold_the_secret_seals_and_opens_nothing() {
    let not_held = |reply: Reply, what: &str| {
        assert!(reply.bytes.is_empty(), "{what}");
        assert!(
            reply
                .error
                .is_some_and(|e| e.starts_with(roots_fault::NOT_HELD)),
            "{what}"
        );
    };
    let mut empty = Vault::new();
    not_held(
        seal(&mut empty, "alice", "home", "preferences", b"x", 1),
        "never handed",
    );

    for forget in [method::ROOTS_FORGET, method::LOCK] {
        let mut vault = holding("alice", 7);
        let sealed = seal(&mut vault, "alice", "home", "preferences", b"x", 1).bytes;
        assert_eq!(
            open(&mut vault, "alice", "home", "preferences", &sealed).bytes,
            b"x"
        );
        assert_eq!(vault.handle(&request(forget, "alice")).error, None);
        not_held(
            seal(&mut vault, "alice", "home", "preferences", b"x", 1),
            forget,
        );
        not_held(
            open(&mut vault, "alice", "home", "preferences", &sealed),
            forget,
        );
    }
    // Held for alice, asked as bob: not held (and not alice's data under another name).
    let mut vault = holding("alice", 7);
    not_held(
        seal(&mut vault, "bob", "home", "preferences", b"x", 1),
        "another account",
    );
}

/// WHAT IS NOT A REQUEST OF THE CONTRACT is refused whole.
/// Catches (planted and seen to fail here): the cap not checked; a name with a slash taken (the name rule left
/// out); a nonce of the wrong length padded instead of refused.
#[test]
fn what_is_not_a_sealing_is_refused() {
    let mut vault = holding("alice", 7);
    let bad = |reply: Reply, what: &str| {
        assert!(reply.bytes.is_empty(), "{what}");
        assert!(
            reply.error.is_some_and(|e| e.starts_with(fault::BAD)),
            "{what}"
        );
    };
    bad(seal(&mut vault, "alice", "home", "a/b", b"x", 1), "a path");
    bad(seal(&mut vault, "alice", "home", "", b"x", 1), "no name");
    bad(
        seal(&mut vault, "alice", "home", "Upper", b"x", 1),
        "upper case",
    );
    bad(
        seal(&mut vault, "alice", "home", &"n".repeat(65), b"x", 1),
        "65 characters",
    );
    bad(seal(&mut vault, "alice", "", "n", b"x", 1), "no app");
    bad(
        seal(&mut vault, "alice", "Not An App", "n", b"x", 1),
        "not an app",
    );
    bad(
        seal(&mut vault, "alice", "home", "n", &vec![0; MAX_SEAL + 1], 1),
        "too much",
    );
    assert_eq!(
        seal(&mut vault, "alice", "home", "n", &vec![0; MAX_SEAL], 1).error,
        None
    );
    assert_eq!(
        seal(&mut vault, "alice", "home", &"n".repeat(64), b"x", 1).error,
        None
    );
    for entropy in [vec![], vec![1; 11], vec![1; 13]] {
        bad(
            vault.handle(&Request {
                bytes: asked("home", "n", b"x"),
                entropy,
                ..request(method::APP_SEAL, "alice")
            }),
            "the nonce",
        );
    }
    bad(
        vault.handle(&Request {
            bytes: vec![1, 2, 3],
            entropy: vec![1; 12],
            ..request(method::APP_SEAL, "alice")
        }),
        "not packed",
    );
}

/// WHAT IS NOT THE RECORD IS REFUSED AS NO SEALED DATA, each in the same words, which say nothing of the block:
/// no bytes; other bytes; a nonce and a ciphertext written as JSON text; another version than 1; a nonce of 11
/// or of 13 bytes; a ciphertext shorter than its tag; a member more than the record's three. (The six entries
/// that are records are packed by the format library, as the block they are made from is.)
/// Catches (planted and seen to fail here, each at its own entries): what does not read as the record read as
/// JSON text with the nonce and the ciphertext in hex; the version not looked at; the ciphertext's length not
/// looked at; the reader that passes over a member it does not know.
#[test]
fn what_is_not_the_record_is_refused_as_no_sealed_data() {
    let mut vault = holding("alice", 7);
    let sealed = seal(&mut vault, "alice", "home", "preferences", b"light", 1).bytes;
    let block = read(&sealed);
    let with_version = |version: u8| {
        psio::to_pssz(&VaultEnvelope {
            version,
            ..block.clone()
        })
    };
    let with_ciphertext = |ciphertext: &[u8]| {
        psio::to_pssz(&VaultEnvelope {
            ciphertext: BoundedList(ciphertext.to_vec()),
            ..block.clone()
        })
    };
    let blocks = [
        ("no bytes", vec![]),
        ("other bytes", vec![0xc1; 40]),
        (
            "the nonce and the ciphertext as JSON text",
            format!(
                r#"{{"v":1,"alg":"A256GCM","nonce":"{}","data":"{}"}}"#,
                hex(&block.nonce),
                hex(&block.ciphertext.0)
            )
            .into_bytes(),
        ),
        ("version 2", with_version(2)),
        ("version 0", with_version(0)),
        (
            "a nonce of 11 bytes",
            psio::to_pssz(&NonceOf11 {
                version: 1,
                nonce: block.nonce[..11].try_into().unwrap(),
                ciphertext: block.ciphertext.0.clone(),
            }),
        ),
        (
            "a nonce of 13 bytes",
            psio::to_pssz(&NonceOf13 {
                version: 1,
                nonce: [&block.nonce[..], &[0]].concat().try_into().unwrap(),
                ciphertext: block.ciphertext.0.clone(),
            }),
        ),
        (
            "a ciphertext of 15 bytes",
            with_ciphertext(&block.ciphertext.0[..15]),
        ),
        ("no ciphertext", with_ciphertext(&[])),
        (
            "a member more",
            psio::to_pssz(&OneMore {
                version: 1,
                nonce: block.nonce,
                ciphertext: block.ciphertext.0.clone(),
                more: Some(7),
            }),
        ),
    ];
    let said: Vec<(&str, String)> = blocks
        .iter()
        .map(|(what, not_sealed)| {
            (
                *what,
                ending(open(&mut vault, "alice", "home", "preferences", not_sealed)),
            )
        })
        .collect();
    let refused: Vec<(&str, String)> = blocks
        .iter()
        .map(|(what, _)| (*what, NOT_SEALED.to_string()))
        .collect();
    assert_eq!(said, refused);
    assert_eq!(
        open(&mut vault, "alice", "home", "preferences", &sealed).bytes,
        b"light"
    );
}

/// NOTHING AT ALL IS SEALED TOO: the block's ciphertext is then the tag alone, and it opens to nothing.
/// Catches (planted and seen to fail here): a ciphertext of the tag's size refused with the shorter ones.
#[test]
fn nothing_at_all_is_sealed_to_the_tag_alone_and_opens_to_nothing() {
    let mut vault = holding("alice", 7);
    let sealed = seal(&mut vault, "alice", "home", "preferences", b"", 1);
    assert_eq!(sealed.error, None);
    assert_eq!(read(&sealed.bytes).ciphertext.len(), 16);
    let opened = open(&mut vault, "alice", "home", "preferences", &sealed.bytes);
    assert_eq!((opened.error, opened.bytes), (None, vec![]));
}

/// THE MOST: `MAX_SEAL` bytes are sealed, to a block of the most bytes a block is (the largest record), and open
/// again; a block of one byte more is refused for its size, before it is read.
/// Catches (planted and seen to fail here): the size of what is opened not looked at; the record's bound on its
/// ciphertext one byte less.
#[test]
fn the_most_is_sealed_and_opened_and_a_block_of_one_byte_more_is_refused_for_its_size() {
    let mut vault = holding("alice", 7);
    let most = seal(&mut vault, "alice", "home", "n", &vec![0x5a; MAX_SEAL], 1);
    assert_eq!(most.error, None);
    assert_eq!((MAX_SEALED, most.bytes.len()), (262_181, 262_181));
    let opened = open(&mut vault, "alice", "home", "n", &most.bytes);
    assert!(opened.error.is_none() && opened.bytes == vec![0x5a; MAX_SEAL]);
    let over = [&most.bytes[..], &[0]].concat();
    assert_eq!(
        ending(open(&mut vault, "alice", "home", "n", &over)),
        TOO_MUCH
    );
}

/// A RECORD WITHOUT THE VAULT SECRET IS NOT TAKEN IN (there is no terminal of two halves: roots held and nothing
/// to seal with), nor one whose secret is not 32 bytes.
/// Catches (planted and seen to fail here): `secret` made optional (a default for the member).
#[test]
fn what_is_handed_without_the_vault_secret_is_not_taken_in() {
    let good = handed("alice", 7);
    let no_secret = format!("{}}}", good.split(r#","secret""#).next().unwrap());
    let short = good.replace(r#""secret":""#, r#""secret":"00"#);
    let not_hex = good.replace(&hex(&[7; 32]), &"zz".repeat(32));
    for bad in [no_secret, short, not_hex] {
        let mut vault = Vault::new();
        let reply = vault.handle(&Request {
            text: bad.clone(),
            ..request(method::ROOTS_HOLD, "alice")
        });
        assert!(reply.error.is_some() && reply.bytes.is_empty(), "{bad}");
        assert!(
            !vault.handle(&request(method::ROOTS_HELD, "alice")).flag,
            "{bad}"
        );
    }
}
