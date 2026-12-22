//! The sign-out in the vault module, through `Vault::handle` alone: one
//! account's unlocked signing key and its key roots are forgotten, at
//! once, and nobody else's.

use psibase_vault::{method, Reply, Request, Vault};

const CHAIN: [u8; 32] = [0xc4; 32];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the sign-in hands over for `account`, all of it from the vault secret `[p; 32]`.
fn handed(account: &str, p: u8) -> String {
    format!(
        r#"{{"chain":"{}","account":"{}","secret":"{}"}}"#,
        hex(&CHAIN),
        psibase_names::account_number_from_str(account),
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

/// `account` signed in: a signing key of its own made and unlocked (from
/// the randomness `[p; 60]`), and its key roots held.
fn signed_in(vault: &mut Vault, account: &str, p: u8) {
    for request in [
        Request {
            passphrase: "correct horse".into(),
            entropy: vec![p; 60],
            ..request(method::SEAL, account)
        },
        Request {
            text: handed(account, p),
            ..request(method::ROOTS_HOLD, account)
        },
    ] {
        vault.handle(&request);
    }
}

/// Every request that needs the account's signing key or its key roots,
/// each as it is answered while they are held (`sealed`: what the seventh
/// of them answered once).
fn needing(account: &str, sealed: &[u8]) -> Vec<Request> {
    let sealing = |data: &[u8]| {
        psio::to_pssz(&psibase_vault::sealing::Sealing {
            app: "home".into(),
            name: "preferences".into(),
            data: data.to_vec(),
        })
    };
    let app = psibase_names::account_number_from_str("home");
    let (public, signed) = (
        psio::to_pssz(&psibase_vault::roots::Use {
            app,
            kind: psibase_vault::roots::key::PLAIN,
            label: "enc".into(),
            ..Default::default()
        }),
        psio::to_pssz(&psibase_vault::roots::Use {
            app,
            items: vec![psibase_vault::roots::Item {
                value: vec![7; 32],
                context: b"note/1".to_vec(),
            }],
            ..Default::default()
        }),
    );
    vec![
        request(method::UNLOCKED, account),
        request(method::SPKI, account),
        Request {
            bytes: vec![7; 32],
            ..request(method::SIGN, account)
        },
        request(method::ROOTS_HELD, account),
        Request {
            bytes: public,
            ..request(method::APP_PUB, account)
        },
        Request {
            bytes: signed,
            ..request(method::APP_SIGN, account)
        },
        Request {
            bytes: sealing(b"x"),
            entropy: vec![1; 12],
            ..request(method::APP_SEAL, account)
        },
        Request {
            bytes: sealing(sealed),
            ..request(method::APP_OPEN, account)
        },
    ]
}

fn answers(vault: &mut Vault, account: &str, sealed: &[u8]) -> Vec<Reply> {
    needing(account, sealed)
        .iter()
        .map(|request| vault.handle(request))
        .collect()
}

/// AFTER `forget` THE ACCOUNT IS ANSWERED AS ONE THAT NEVER SIGNED IN:
/// every request that needs its signing key or its roots gets, reply for
/// reply, what a vault that never saw the account gives (its signatures
/// are the same each time: the comparison is of bytes); and the other
/// account of the same vault is answered as before, reply for reply.
#[test]
fn forget_is_one_accounts_key_and_roots_at_once_and_nobody_elses() {
    let mut vault = Vault::new();
    signed_in(&mut vault, "alice", 7);
    signed_in(&mut vault, "bob", 9);
    let sealed_for =
        |vault: &mut Vault, account: &str| vault.handle(&needing(account, b"")[6]).bytes;
    let (alices, bobs) = (
        sealed_for(&mut vault, "alice"),
        sealed_for(&mut vault, "bob"),
    );
    let (alice_before, bob_before) = (
        answers(&mut vault, "alice", &alices),
        answers(&mut vault, "bob", &bobs),
    );
    // (Signed in, each of them is answered: what follows is not a comparison of refusals.)
    for replies in [&alice_before, &bob_before] {
        assert!(
            replies.iter().all(|reply| reply.error.is_none())
                && replies[0].flag
                && replies[3].flag
                && replies[7].bytes == b"x",
            "{replies:?}"
        );
    }

    assert_eq!(
        vault.handle(&request(method::FORGET, "alice")),
        Reply::default()
    );
    let never = answers(&mut Vault::new(), "alice", &alices);
    assert_eq!(answers(&mut vault, "alice", &alices), never);
    assert_eq!(answers(&mut vault, "bob", &bobs), bob_before);

    // An account that is not held: nothing to forget, and that is no refusal.
    assert_eq!(
        vault.handle(&request(method::FORGET, "carol")),
        Reply::default()
    );
    // What is no account's name is refused, as by every method that takes one.
    for name in ["", "../bob", "bob.key"] {
        assert!(
            vault
                .handle(&request(method::FORGET, name))
                .error
                .is_some_and(|why| why.starts_with("a key's name is")),
            "{name:?}"
        );
    }
}
