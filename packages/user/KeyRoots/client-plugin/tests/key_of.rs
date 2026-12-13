//! `key_of`: an account's key in an app from its published row alone (the
//! app's child of the first-contact key), what the device remembers, and a
//! changed key that is shown and not adopted. The vectors are the vault's
//! (`rust/psibase_app_keys/vectors/app-keys.json`).

use key_roots_client_api::{adopted, decide, fingerprint, first_contact_key, key_state, keys, AccountRead, KeyOf, NoKeys, Remembered};
use key_roots_client_plugin::{account_query, changed_question, read_account};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}
fn vectors() -> serde_json::Value {
    let path = format!("{}/../../../../rust/psibase_app_keys/vectors/app-keys.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}
/// (account, its published first-contact key) of a vector case.
fn published(case: usize) -> (String, Vec<u8>) {
    let file = vectors();
    let case = &file["cases"][case];
    (case["account"].as_str().unwrap().to_string(), unhex(case["first_contact"].as_str().unwrap()))
}
fn row(first_contact: &[u8], block: u32) -> AccountRead {
    AccountRead { state: key_state::KEY, suite: keys::APP_KEYS_SUITE, first_contact: first_contact.to_vec(), block }
}

#[test]
fn the_key_is_the_child_the_vault_opens_for_every_vector() {
    let file = vectors();
    let mut checked = 0;
    for case in file["cases"].as_array().unwrap() {
        let of = |name: &str| case[name].as_str().unwrap();
        let (account, first) = (of("account"), unhex(of("first_contact")));
        let chain: [u8; 32] = unhex(of("chain_id")).try_into().unwrap();
        for app in case["apps"].as_array().unwrap() {
            let name = app["app"].as_str().unwrap();
            let said = &app["first_contact"];
            assert_eq!(hex(&first_contact_key(&first, name).unwrap()), said["public"].as_str().unwrap());
            // The answer for a device that remembers nothing: that key, and the row to remember.
            let (answer, remember) = decide(account, name, &row(&first, 41), None).unwrap();
            assert_eq!((answer.state, hex(&answer.key), answer.block), (key_state::KEY, said["public"].as_str().unwrap().to_string(), 41));
            assert_eq!(answer.first_contact, first);
            assert_eq!(remember, Some(Remembered { account: account.into(), first_contact: first.clone(), block: 41 }));
            // What is sealed with the answer is, byte for byte, what the vault's own code seals and opens.
            let sealed = answer.seal(&chain, &unhex(of("context")), &unhex(of("plaintext")), &unhex(of("ephemeral")).try_into().unwrap()).unwrap();
            assert_eq!(hex(&sealed), said["sealed"].as_str().unwrap());
            checked += 1;
        }
    }
    assert!(checked >= 4, "{checked}");
}

#[test]
fn the_same_published_key_again_is_used_and_keeps_the_block_it_was_first_read_at() {
    let (alice, first) = published(0);
    let (_, remember) = decide(&alice, "chat", &row(&first, 41), None).unwrap();
    let (answer, again) = decide(&alice, "chat", &row(&first, 977), remember.as_ref()).unwrap();
    assert_eq!((answer.state, answer.block, again), (key_state::KEY, 41, None));
    // Another app of the same account: its own child, under the same remembered row.
    let (other, none) = decide(&alice, "notes-x", &row(&first, 978), remember.as_ref()).unwrap();
    assert_eq!((other.state, other.block, none), (key_state::KEY, 41, None));
    assert_ne!(other.key, answer.key);
}

#[test]
fn a_changed_key_is_answered_with_no_key_and_is_not_remembered() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let held = Remembered { account: alice.clone(), first_contact: first.clone(), block: 41 };
    let (answer, remember) = decide(&alice, "chat", &row(&another, 500), Some(&held)).unwrap();
    assert_eq!(answer, KeyOf { account: alice.clone(), app: "chat".into(), state: key_state::CHANGED, key: vec![], first_contact: another.clone(), block: 500, was: first.clone() });
    // NOT ADOPTED: nothing is written, so the next read says the same; and nothing seals to either key.
    assert_eq!(remember, None);
    assert_eq!(answer.seal(&[8; 32], b"note/1", b"hello", &[9; 32]), Err(NoKeys::NoRoots));
    assert_eq!(decide(&alice, "chat", &row(&another, 501), Some(&held)).unwrap().0.state, key_state::CHANGED);
    // The person chose the new key: it is the one remembered, and it is used.
    let chosen = adopted(&alice, &row(&another, 502)).unwrap();
    assert_eq!(chosen, Remembered { account: alice.clone(), first_contact: another.clone(), block: 502 });
    let (answer, remember) = decide(&alice, "chat", &row(&another, 503), Some(&chosen)).unwrap();
    assert_eq!((answer.state, answer.block, remember), (key_state::KEY, 502, None));
    assert_eq!(answer.key, first_contact_key(&another, "chat").unwrap());
    // And the old key coming back is a change like any other.
    assert_eq!(decide(&alice, "chat", &row(&first, 504), Some(&chosen)).unwrap().0.state, key_state::CHANGED);
}

#[test]
fn an_account_with_no_published_key_has_no_key_and_what_is_remembered_stays() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let held = Remembered { account: alice.clone(), first_contact: first.clone(), block: 41 };
    for state in [key_state::NO_KEYS, key_state::NO_ACCOUNT] {
        let gone = AccountRead { state, block: 60, ..AccountRead::default() };
        for remembered in [None, Some(&held)] {
            let (answer, remember) = decide(&alice, "chat", &gone, remembered).unwrap();
            assert_eq!(answer, KeyOf { account: alice.clone(), app: "chat".into(), state, ..KeyOf::default() });
            assert_eq!(remember, None);
            assert!(answer.seal(&[8; 32], b"note/1", b"hello", &[9; 32]).is_err());
        }
    }
    // The row removed and published again with another key: compared with the one before it.
    assert_eq!(decide(&alice, "chat", &row(&another, 70), Some(&held)).unwrap().0.state, key_state::CHANGED);
    // Whatever a "no keys" answer carries beside its state is never a key.
    let dressed = AccountRead { state: key_state::NO_KEYS, ..row(&first, 1) };
    assert_eq!(decide(&alice, "chat", &dressed, None).unwrap().0.key, Vec::<u8>::new());
}

#[test]
fn a_row_that_is_not_a_key_is_an_error_and_never_a_key() {
    let (alice, first) = published(0);
    let held = Remembered { account: alice.clone(), first_contact: first.clone(), block: 41 };
    assert_eq!(decide(&alice, "chat", &AccountRead { suite: 1, ..row(&first, 1) }, None), Err(NoKeys::BadRoots));
    assert_eq!(decide(&alice, "chat", &AccountRead { state: 9, ..row(&first, 1) }, None), Err(NoKeys::BadRoots));
    let mut off_curve = first.clone();
    off_curve[0] = 5;
    for remembered in [None, Some(&held)] {
        assert_eq!(decide(&alice, "chat", &row(&off_curve, 1), remembered), Err(NoKeys::BadRoots));
        assert_eq!(decide(&alice, "chat", &row(&first[..64], 1), remembered), Err(NoKeys::BadRoots));
    }
    assert_eq!(decide(&alice, "Not A Name", &row(&first, 1), None), Err(NoKeys::Invalid));
    assert_eq!(adopted(&alice, &row(&off_curve, 1)), None);
    assert_eq!(adopted(&alice, &AccountRead { state: key_state::NO_KEYS, ..AccountRead::default() }), None);
}

#[test]
fn the_directorys_answer_is_read_exactly() {
    let (alice, first) = published(0);
    assert_eq!(account_query("alice").unwrap(), "query { account(account: \"alice\") { account state suite firstContact } }");
    assert!(account_query("al\"ice").is_err());
    let answer = |state: &str, suite: u32, key: &str| format!(r#"{{"data":{{"account":{{"account":"{alice}","state":"{state}","suite":{suite},"firstContact":"{key}"}}}}}}"#);
    assert_eq!(read_account(&alice, &answer("first-contact", 2, &hex(&first)), 12).unwrap(), row(&first, 12));
    assert_eq!(read_account(&alice, &answer("no-keys", 0, ""), 12).unwrap(), AccountRead { state: key_state::NO_KEYS, block: 12, ..AccountRead::default() });
    assert_eq!(read_account(&alice, &answer("no-account", 0, ""), 12).unwrap(), AccountRead { state: key_state::NO_ACCOUNT, block: 12, ..AccountRead::default() });
    // About another account, a state with the wrong company, a key of another length, no answer at all.
    assert!(read_account("bob", &answer("first-contact", 2, &hex(&first)), 12).is_err());
    assert!(read_account(&alice, &answer("no-keys", 2, &hex(&first)), 12).is_err());
    assert!(read_account(&alice, &answer("first-contact", 2, ""), 12).is_err());
    assert!(read_account(&alice, &answer("first-contact", 2, &hex(&first[..64])), 12).is_err());
    assert!(read_account(&alice, &answer("key", 2, &hex(&first)), 12).is_err());
    assert!(read_account(&alice, "{}", 12).is_err());
    let refused = read_account(&alice, r#"{"errors":[{"message":"permission denied: the key roots are read by a signed-in account"}]}"#, 12).unwrap_err();
    assert_eq!(refused.kind(), psibase_client_plugin::kind::NOT_SIGNED_IN);
}

#[test]
fn the_question_about_a_changed_key_changes_nothing_by_its_first_choice() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let question = changed_question(&alice, &first, &another);
    assert_eq!(question.choices, ["Do not use the new key", "Use the new key"]);
    assert!(question.text.contains(&fingerprint(&first)) && question.text.contains(&fingerprint(&another)));
    assert_ne!(fingerprint(&first), fingerprint(&another));
    assert_eq!(fingerprint(&first).len(), 19);
}
