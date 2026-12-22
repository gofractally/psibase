//! An app's sealed data in the terminal's vault module, through
//! `Vault::handle` alone: what is sealed is the browser's vault's format
//! under the browser's vault's key, bound to the app, the account and the
//! name; and no answer of the module is, or holds, a key.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use psibase_vault::roots::fault as roots_fault;
use psibase_vault::sealing::{fault, Sealing, MAX_SEAL};
use psibase_vault::{method, Reply, Request, Vault};
use sha2::Sha256;

const CHAIN: [u8; 32] = [0xc4; 32];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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
/// for P = 07 x 32, chain c4 x 32, account alice); packages/user/Vault/ui/src/terminal-sealing.test.ts holds the
/// same hex to derive.ts. What the module seals is opened HERE with that key and the bound data written out, and
/// what is sealed here with that key the module opens.
/// Catches (planted and seen to fail here): the app's secret used as the key (kind 6 left out); the app's number
/// left out of a step; the bound data without the account, or with the app's number for its name.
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
    // The text, member for member in the browser's order, and the nonce the host gave.
    let text = String::from_utf8(sealed.bytes.clone()).unwrap();
    let nonce = "1b".repeat(12);
    let start = format!(r#"{{"v":1,"alg":"A256GCM","nonce":"{nonce}","data":""#);
    assert!(
        text.starts_with(&start) && text.ends_with(r#""}"#),
        "{text}"
    );
    let data = &text[start.len()..text.len() - 2];
    assert_eq!(data.len(), 2 * (plain.len() + 16));
    let unhex = |text: &str| -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    };
    let aad = format!(
        "psibase/vault/app-data/v1\n{}:alice\nhome\npreferences",
        hex(&CHAIN)
    );
    let cipher = Aes256Gcm::new((&key).into());
    let opened = cipher
        .decrypt(
            Nonce::from_slice(&[0x1b; 12]),
            Payload {
                msg: &unhex(data),
                aad: aad.as_bytes(),
            },
        )
        .expect("opened with the browser's key and bound data");
    assert_eq!(opened, plain);

    // The other way: sealed with that key outside the module (with a member the browser's reader does not mind).
    let theirs = cipher
        .encrypt(
            Nonce::from_slice(&[0x2c; 12]),
            Payload {
                msg: b"from the browser",
                aad: aad.as_bytes(),
            },
        )
        .unwrap();
    let file = format!(
        r#"{{"v":1,"alg":"A256GCM","nonce":"{}","data":"{}"}}"#,
        "2c".repeat(12),
        hex(&theirs)
    );
    let reply = open(&mut vault, "alice", "home", "preferences", file.as_bytes());
    assert_eq!(reply.error, None);
    assert_eq!(reply.bytes, b"from the browser");
}

/// ANOTHER APP'S DATA DOES NOT OPEN, nor another name's, another account's, or what was changed: the app, the
/// account and the name are in the key and in the bound data.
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
    // One hex digit of the data changed.
    let mut changed = sealed.clone();
    let at = changed.len() - 3;
    changed[at] = if changed[at] == b'0' { b'1' } else { b'0' };
    refused(
        open(&mut vault, "alice", "notes-x", "settings", &changed),
        "changed",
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
/// (`roots-forget`; the sign-out's `forget` is held in `tests/forget.rs`), one that locked.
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
    for not_sealed in [
        &b"not json"[..],
        br#"{"v":2,"alg":"A256GCM","nonce":"000000000000000000000000","data":"00"}"#,
        br#"{"v":1,"alg":"A128GCM","nonce":"000000000000000000000000","data":"00"}"#,
        br#"{"v":1,"alg":"A256GCM","nonce":"0000","data":"00"}"#,
        br#"{"v":1,"alg":"A256GCM","nonce":"000000000000000000000000","data":""}"#,
        br#"{"v":1,"alg":"A256GCM","nonce":"00000000000000000000000G","data":"00"}"#,
        br#"{"v":1,"alg":"A256GCM","nonce":"000000000000000000000000","data":"AB"}"#,
    ] {
        bad(
            open(&mut vault, "alice", "home", "n", not_sealed),
            "not sealed data",
        );
    }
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
