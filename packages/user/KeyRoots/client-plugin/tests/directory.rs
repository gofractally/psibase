//! What an app makes of a directory entry, and how the plugin reads the
//! directory's answer.

use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{
    account_of, account_text, chain_id, key_kind, key_state, number_of, state, Entry, KeyOf, NoKeys,
};
use key_roots_client_plugin::{query_text, read_answer};

const CHAIN: [u8; 32] = [7; 32];

fn roots_of(p: u8, account: &str) -> (keys::Xprv, keys::Xprv) {
    let number = number_of(account).unwrap();
    (
        keys::root_private(&[p; 32], &CHAIN, number, KIND_ENC).unwrap(),
        keys::root_private(&[p; 32], &CHAIN, number, KIND_SIG).unwrap(),
    )
}

fn entry(p: u8, account: &str) -> Entry {
    let (enc, sig) = roots_of(p, account);
    Entry {
        account: account.into(),
        state: state::ROOTS,
        version: 1,
        suite: 1,
        enc_root: enc.public().unwrap().encode().to_vec(),
        sig_root: sig.public().unwrap().encode().to_vec(),
    }
}

#[test]
fn an_account_with_no_roots_has_no_key_and_nothing_stands_in_for_one() {
    let none = Entry {
        account: "bob".into(),
        state: state::NO_ROOTS,
        ..Entry::default()
    };
    assert_eq!(none.keys("notes", &CHAIN), Err(NoKeys::NoRoots));
    // Whatever else an entry carries, the state decides: bytes beside "no roots" are never used as a key.
    let dressed = Entry {
        state: state::NO_ROOTS,
        ..entry(1, "bob")
    };
    assert_eq!(dressed.keys("notes", &CHAIN), Err(NoKeys::NoRoots));
    let gone = Entry {
        account: "nobody".into(),
        state: state::NO_ACCOUNT,
        ..Entry::default()
    };
    assert_eq!(gone.keys("notes", &CHAIN), Err(NoKeys::NoAccount));
    // A state this code does not know, an unknown suite, a root that is not one: no key, and not "no roots".
    assert_eq!(
        Entry {
            state: 0,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            state: 9,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            suite: 2,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            enc_root: vec![2; 64],
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            sig_root: Vec::new(),
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        entry(1, "bob").keys("Not A Name", &CHAIN),
        Err(NoKeys::Invalid)
    );
}

#[test]
fn the_keys_of_an_entry_are_the_ones_the_vault_derives_and_they_are_one_app_s() {
    let (enc, sig) = roots_of(1, "bob");
    let notes = entry(1, "bob").keys("notes", &CHAIN).unwrap();
    let other = entry(1, "bob").keys("notes2", &CHAIN).unwrap();
    assert_ne!(notes.enc, other.enc);
    assert_ne!(notes.sig, other.sig);
    assert_ne!(notes.enc, notes.sig);
    let app = number_of("notes").unwrap();
    let secret = keys::app_private(&enc, app).unwrap();
    // A note sealed to bob in `notes` by somebody who has only the directory's entry ...
    let sealed = notes.seal(b"note/1", b"hello bob", &[9; 32]).unwrap();
    let (eph, boxed) = keys::split_sealed(&sealed).unwrap();
    // ... opens with the secret bob's vault makes for `notes` under that label ...
    let opened = keys::box_open(
        &keys::decapsulate(&secret, &notes.scope, b"note/1", &eph).unwrap(),
        b"note/1",
        boxed,
    )
    .unwrap();
    assert_eq!(opened, b"hello bob");
    // ... and not with the one it makes for another app, or under another label.
    let secret2 = keys::app_private(&enc, number_of("notes2").unwrap()).unwrap();
    assert!(keys::box_open(
        &keys::decapsulate(&secret2, &other.scope, b"note/1", &eph).unwrap(),
        b"note/1",
        boxed
    )
    .is_err());
    assert!(keys::box_open(
        &keys::decapsulate(&secret, &notes.scope, b"note/2", &eph).unwrap(),
        b"note/2",
        boxed
    )
    .is_err());
    // A signature bob's vault makes in `notes` verifies there, under that label, and nowhere else.
    let signature = keys::sign_for(
        &keys::app_private(&sig, app).unwrap(),
        &notes.scope,
        b"note/1",
        &[5; 32],
    )
    .unwrap();
    assert!(notes.verify(b"note/1", &[5; 32], &signature));
    assert!(!notes.verify(b"note/2", &[5; 32], &signature));
    assert!(!other.verify(b"note/1", &[5; 32], &signature));
    assert!(!entry(2, "bob")
        .keys("notes", &CHAIN)
        .unwrap()
        .verify(b"note/1", &[5; 32], &signature));
}

#[test]
fn an_account_s_number_is_the_vault_s_number() {
    let path = format!(
        "{}/../../../../rust/psibase_app_keys/vectors/cross.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut checked = 0;
    for case in file["cases"].as_array().unwrap() {
        assert_eq!(
            number_of(case["account"].as_str().unwrap())
                .unwrap()
                .to_string(),
            case["account_number"].as_str().unwrap()
        );
        for app in case["apps"].as_array().unwrap() {
            assert_eq!(
                number_of(app["app"].as_str().unwrap()).unwrap().to_string(),
                app["app_number"].as_str().unwrap()
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
    assert_eq!(number_of(""), None);
    assert_eq!(number_of("Alice"), None);
    assert_eq!(number_of("chat+1"), None);
    assert_eq!(number_of("-a"), None);
    assert_eq!(
        number_of("abcdefghijklmnopqrstuvwx"),
        Some(0xec95e34669983b00)
    );
    assert_eq!(number_of("abcdefghijklmnopqrstuvwxy"), None);
    assert_eq!(number_of("#ozfpdizuzqoya"), None);
    assert_eq!(chain_id(&"07".repeat(32)), Some(CHAIN));
    assert_eq!(chain_id("07"), None);
}

#[test]
fn the_query_names_only_account_names() {
    let text = query_text(&["alice".into(), "key-roots".into()]).unwrap();
    assert_eq!(text, "query { rootsOf(accounts: [\"alice\", \"key-roots\"]) { account state roots { version suite encRoot sigRoot } } }");
    for bad in ["", "Alice", "a\"b", "a b", "a}"] {
        assert!(query_text(&[bad.to_string()]).is_err(), "{bad:?}");
    }
    assert!(query_text(&vec!["a".to_string(); 65]).is_err());
    assert!(query_text(&vec!["a".to_string(); 64]).is_ok());
}

#[test]
fn an_answer_is_read_exactly_or_not_at_all() {
    let asked = vec!["alice".to_string(), "bob".to_string(), "nobody".to_string()];
    let e = entry(1, "alice");
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let alice = format!(
        r#"{{"account":"alice","state":"roots","roots":{{"version":3,"suite":1,"encRoot":"{}","sigRoot":"{}"}}}}"#,
        hex(&e.enc_root),
        hex(&e.sig_root)
    );
    let bob = r#"{"account":"bob","state":"no-roots","roots":null}"#;
    let nobody = r#"{"account":"nobody","state":"no-account","roots":null}"#;
    let answer = format!(r#"{{"data":{{"rootsOf":[{alice},{bob},{nobody}]}}}}"#);
    let read = read_answer(&asked, &answer).unwrap();
    assert_eq!(
        read[0],
        Entry {
            version: 3,
            ..e.clone()
        }
    );
    assert_eq!(
        (read[1].state, read[2].state),
        (state::NO_ROOTS, state::NO_ACCOUNT)
    );
    assert!(read[1].enc_root.is_empty() && read[1].version == 0);
    // "No roots" comes as its own state: it is told from an account that has them and from an error.
    assert_eq!(read[1].keys("notes", &CHAIN), Err(NoKeys::NoRoots));

    // Fewer rows, another order, a state with the wrong company, a short root, a refusal: errors.
    let bad = [
        format!(r#"{{"data":{{"rootsOf":[{alice},{bob}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{bob},{alice},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"roots","roots":null}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"no-roots","roots":{{"version":1,"suite":1,"encRoot":"02","sigRoot":"02"}}}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"maybe","roots":null}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{},{bob},{nobody}]}}}}"#, alice.replace(&hex(&e.enc_root), "0203")),
        r#"{"data":{"rootsOf":null},"errors":[{"message":"permission denied: the key roots are read by a signed-in account"}]}"#.to_string(),
        "not json".to_string(),
    ];
    for answer in bad {
        assert!(read_answer(&asked, &answer).is_err(), "{answer}");
    }
}

/// A hashed account by its name and by the text of its number, and the
/// number (the name's is the value `an_account_s_number_is_the_vault_s_number`
/// has from the vault).
const HASHED: (&str, &str, u64) = (
    "abcdefghijklmnopqrstuvwx",
    "#ozfpdizuzqoya",
    0xec95e34669983b00,
);

#[test]
fn an_account_is_one_number_under_its_name_and_under_the_text_of_its_number() {
    let (name, text, value) = HASHED;
    assert_eq!(account_of(name), Some(value));
    assert_eq!(account_of(text), Some(value));
    assert_eq!(account_text(value), text);
    // A readable account has one text: its name.
    assert_eq!(account_of("bob"), number_of("bob"));
    assert_eq!(account_text(number_of("bob").unwrap()), "bob");
    // What is no account's text, and a numbered account.
    for no in [
        "",
        "Alice",
        "chat+1",
        "#ozfpdizuzqoya+1",
        "-a",
        "#",
        "#OZFPDIZUZQOYA",
        "#ozfpdizuzqoy",
        "abcdefghijklmnopqrstuvwxy",
    ] {
        assert_eq!(account_of(no), None, "{no:?}");
    }
    // AN ENTRY'S KEYS are the account's under either text: bound to its number.
    let by_name = entry(1, name);
    let by_text = Entry {
        account: text.into(),
        ..by_name.clone()
    };
    let keys = by_name.keys("notes", &CHAIN).unwrap();
    assert_eq!(keys.scope.account, value);
    assert_eq!(by_text.keys("notes", &CHAIN), Ok(keys));
    // WHAT IS SEALED TO A CHILD of the account's extended key in an app is the same box under either text, and
    // another account's is A BOX, and another one.
    let key = |account: &str| KeyOf {
        account: account.into(),
        app: "notes".into(),
        state: key_state::KEY,
        kind: key_kind::EXTENDED,
        key: by_name.enc_root.clone(),
        ..KeyOf::default()
    };
    let seal = |account: &str| key(account).seal_child(7, &CHAIN, b"room/1", b"hello", &[9; 32]);
    let sealed = seal(name).expect("a box");
    assert_eq!(seal(text).as_ref(), Ok(&sealed));
    let to_bob = seal("bob").expect("a box for the other account");
    assert_ne!(to_bob, sealed);
}
