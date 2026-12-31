//! `key_of`: an account's key in an app from its published row alone (the
//! app's child of the first-contact key), what the device remembers, and a
//! changed key that is shown and not adopted. The vectors are the vault's
//! (`rust/psibase_app_keys/vectors/app-keys.json`).

use key_roots_client_api::{
    adopted, adopted_app, decide, decide_app, fingerprint, first_contact_key, key_kind, key_state,
    keys, AccountRead, KeyOf, Named, NoKeys, Remembered, RememberedApp, NO_APP,
};
use key_roots_client_plugin::{account_query, changed_question, is_own_view, read_account};

/// An account as a call names it: the text, read to its number once.
fn who(text: &str) -> Named<'_> {
    Named::account(text).unwrap()
}
/// An app as a call names it.
fn app(name: &str) -> Named<'_> {
    Named::app(name).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
fn vectors() -> serde_json::Value {
    let path = format!(
        "{}/../../../../rust/psibase_app_keys/vectors/app-keys.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}
/// (account, its published first-contact key) of a vector case.
fn published(case: usize) -> (String, Vec<u8>) {
    let file = vectors();
    let case = &file["cases"][case];
    (
        case["account"].as_str().unwrap().to_string(),
        unhex(case["first_contact"].as_str().unwrap()),
    )
}
fn row(first_contact: &[u8], block: u32) -> AccountRead {
    AccountRead {
        state: key_state::KEY,
        suite: keys::APP_KEYS_SUITE,
        first_contact: first_contact.to_vec(),
        block,
        ..AccountRead::default()
    }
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
            assert_eq!(
                hex(&first_contact_key(&first, name).unwrap()),
                said["public"].as_str().unwrap()
            );
            // The answer for a device that remembers nothing: that key, and the row to remember.
            let (answer, remember) = decide(
                who(account),
                Named::app(name).unwrap(),
                &row(&first, 41),
                None,
            )
            .unwrap();
            assert_eq!(
                (answer.state, hex(&answer.key), answer.block),
                (
                    key_state::KEY,
                    said["public"].as_str().unwrap().to_string(),
                    41
                )
            );
            assert_eq!(answer.first_contact, first);
            // (The row is kept by the account's NUMBER.)
            assert_eq!(
                remember,
                Some(Remembered {
                    account: who(account).number,
                    first_contact: first.clone(),
                    block: 41
                })
            );
            // What is sealed with the answer is, byte for byte, what the vault's own code seals and opens.
            let sealed = answer
                .seal(
                    &chain,
                    &unhex(of("context")),
                    &unhex(of("plaintext")),
                    &unhex(of("ephemeral")).try_into().unwrap(),
                )
                .unwrap();
            assert_eq!(hex(&sealed), said["sealed"].as_str().unwrap());
            checked += 1;
        }
    }
    assert!(checked >= 4, "{checked}");
}

#[test]
fn the_same_published_key_again_is_used_and_keeps_the_block_it_was_first_read_at() {
    let (alice, first) = published(0);
    let (_, remember) = decide(who(&alice), app("chat"), &row(&first, 41), None).unwrap();
    let (answer, again) = decide(
        who(&alice),
        app("chat"),
        &row(&first, 977),
        remember.as_ref(),
    )
    .unwrap();
    assert_eq!(
        (answer.state, answer.block, again),
        (key_state::KEY, 41, None)
    );
    // Another app of the same account: its own child, under the same remembered row.
    let (other, none) = decide(
        who(&alice),
        app("notes-x"),
        &row(&first, 978),
        remember.as_ref(),
    )
    .unwrap();
    assert_eq!((other.state, other.block, none), (key_state::KEY, 41, None));
    assert_ne!(other.key, answer.key);
}

#[test]
fn a_changed_key_is_answered_with_no_key_and_is_not_remembered() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let held = Remembered {
        account: who(&alice).number,
        first_contact: first.clone(),
        block: 41,
    };
    let (answer, remember) =
        decide(who(&alice), app("chat"), &row(&another, 500), Some(&held)).unwrap();
    assert_eq!(
        answer,
        KeyOf {
            account: alice.clone(),
            app: "chat".into(),
            state: key_state::CHANGED,
            key: vec![],
            kind: 0,
            changed: 1,
            first_contact: another.clone(),
            block: 500,
            was: first.clone(),
            unremembered: false,
            ask: None
        }
    );
    // NOT ADOPTED: nothing is written, so the next read says the same; and nothing seals to either key.
    assert_eq!(remember, None);
    assert_eq!(
        answer.seal(&[8; 32], b"note/1", b"hello", &[9; 32]),
        Err(NoKeys::NoRoots)
    );
    assert_eq!(
        decide(who(&alice), app("chat"), &row(&another, 501), Some(&held))
            .unwrap()
            .0
            .state,
        key_state::CHANGED
    );
    // The person chose the new key: it is the one remembered, and it is used.
    let chosen = adopted(who(&alice).number, &row(&another, 502)).unwrap();
    assert_eq!(
        chosen,
        Remembered {
            account: who(&alice).number,
            first_contact: another.clone(),
            block: 502
        }
    );
    let (answer, remember) =
        decide(who(&alice), app("chat"), &row(&another, 503), Some(&chosen)).unwrap();
    assert_eq!(
        (answer.state, answer.block, remember),
        (key_state::KEY, 502, None)
    );
    assert_eq!(answer.key, first_contact_key(&another, "chat").unwrap());
    // And the old key coming back is a change like any other.
    assert_eq!(
        decide(who(&alice), app("chat"), &row(&first, 504), Some(&chosen))
            .unwrap()
            .0
            .state,
        key_state::CHANGED
    );
}

#[test]
fn an_account_with_no_published_key_has_no_key_and_what_is_remembered_stays() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let held = Remembered {
        account: who(&alice).number,
        first_contact: first.clone(),
        block: 41,
    };
    for state in [key_state::NO_KEYS, key_state::NO_ACCOUNT] {
        let gone = AccountRead {
            state,
            block: 60,
            ..AccountRead::default()
        };
        for remembered in [None, Some(&held)] {
            let (answer, remember) = decide(who(&alice), app("chat"), &gone, remembered).unwrap();
            assert_eq!(
                answer,
                KeyOf {
                    account: alice.clone(),
                    app: "chat".into(),
                    state,
                    ..KeyOf::default()
                }
            );
            assert_eq!(remember, None);
            assert!(answer
                .seal(&[8; 32], b"note/1", b"hello", &[9; 32])
                .is_err());
        }
    }
    // The row removed and published again with another key: compared with the one before it.
    assert_eq!(
        decide(who(&alice), app("chat"), &row(&another, 70), Some(&held))
            .unwrap()
            .0
            .state,
        key_state::CHANGED
    );
    // Whatever a "no keys" answer carries beside its state is never a key.
    let dressed = AccountRead {
        state: key_state::NO_KEYS,
        ..row(&first, 1)
    };
    assert_eq!(
        decide(who(&alice), app("chat"), &dressed, None)
            .unwrap()
            .0
            .key,
        Vec::<u8>::new()
    );
}

#[test]
fn a_row_that_is_not_a_key_is_an_error_and_never_a_key() {
    let (alice, first) = published(0);
    let held = Remembered {
        account: who(&alice).number,
        first_contact: first.clone(),
        block: 41,
    };
    assert_eq!(
        decide(
            who(&alice),
            app("chat"),
            &AccountRead {
                suite: 1,
                ..row(&first, 1)
            },
            None
        ),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        decide(
            who(&alice),
            app("chat"),
            &AccountRead {
                state: 9,
                ..row(&first, 1)
            },
            None
        ),
        Err(NoKeys::BadRoots)
    );
    let mut off_curve = first.clone();
    off_curve[0] = 5;
    for remembered in [None, Some(&held)] {
        assert_eq!(
            decide(who(&alice), app("chat"), &row(&off_curve, 1), remembered),
            Err(NoKeys::BadRoots)
        );
        assert_eq!(
            decide(who(&alice), app("chat"), &row(&first[..64], 1), remembered),
            Err(NoKeys::BadRoots)
        );
    }
    // (What is not an app's name is no app where a call names it, and no key is made for it.)
    assert_eq!(Named::app("Not A Name"), None);
    assert_eq!(
        first_contact_key(&first, "Not A Name"),
        Err(NoKeys::Invalid)
    );
    assert_eq!(adopted(who(&alice).number, &row(&off_curve, 1)), None);
    assert_eq!(
        adopted(
            who(&alice).number,
            &AccountRead {
                state: key_state::NO_KEYS,
                ..AccountRead::default()
            }
        ),
        None
    );
}

#[test]
fn the_number_that_says_no_app_is_no_accounts_and_no_apps() {
    // WHAT STANDS IN AN APP'S PLACE FOR THE ACCOUNT'S OWN KEY MUST BE NO APP: the text of that number is no
    // account's text and no app's name, so no call can name it, and no row of an app is kept under it.
    let text = NO_APP.text();
    assert_eq!((Named::account(&text), Named::app(&text)), (None, None));
}

/// (kind, key) of the app's row as the vectors' first case has it for `chat`: the plain key, the extended one.
fn chat_rows() -> (serde_json::Value, Vec<u8>, Vec<u8>) {
    let file = vectors();
    let label = file["cases"][0]["apps"][0]["labels"][0].clone();
    assert_eq!(
        (
            file["cases"][0]["apps"][0]["app"].as_str(),
            label["label"].as_str()
        ),
        (Some("chat"), Some("enc"))
    );
    let (plain, extended) = (
        unhex(label["plain"]["public"].as_str().unwrap()),
        unhex(label["extended_public"].as_str().unwrap()),
    );
    (file, plain, extended)
}

#[test]
fn the_apps_published_row_comes_before_the_child_and_seals_as_the_vault_opens() {
    let (file, plain, extended) = chat_rows();
    let case = &file["cases"][0];
    let label = &case["apps"][0]["labels"][0];
    let of = |name: &str| unhex(case[name].as_str().unwrap());
    let (alice, first) = published(0);
    let chain: [u8; 32] = of("chain_id").try_into().unwrap();
    let ephemeral: [u8; 32] = of("ephemeral").try_into().unwrap();
    let with = |kind: u8, key: &[u8], block: u32| AccountRead {
        kind,
        key: key.to_vec(),
        ..row(&first, block)
    };
    let base = |read: &AccountRead| decide(who(&alice), app("chat"), read, None).unwrap().0;
    // (The numbers a remembered row of the app is kept by.)
    let (account, chat) = (who(&alice).number, app("chat").number);

    // A PLAIN row: its key, said as plain, remembered with its block; and the bytes are the vault's.
    let read = with(key_kind::PLAIN, &plain, 30);
    let (answer, remember) = decide_app(account, chat, base(&read), &read, None).unwrap();
    assert_eq!(
        (answer.state, answer.kind, &answer.key, answer.block),
        (key_state::KEY, key_kind::PLAIN, &plain, 30)
    );
    assert_ne!(answer.key, first_contact_key(&first, "chat").unwrap());
    assert_eq!(
        remember,
        Some(RememberedApp {
            account,
            app: chat,
            kind: 1,
            key: plain.clone(),
            block: 30
        })
    );
    assert_eq!(
        hex(&answer
            .seal(&chain, &of("context"), &of("plaintext"), &ephemeral)
            .unwrap()),
        label["plain"]["sealed"].as_str().unwrap()
    );
    assert_eq!(
        answer.seal_child(1, &chain, &of("context"), &of("plaintext"), &ephemeral),
        Err(NoKeys::Invalid)
    );

    // AN EXTENDED row: boxes go to its children, never to itself.
    let read = with(key_kind::EXTENDED, &extended, 31);
    let (answer, _) = decide_app(account, chat, base(&read), &read, None).unwrap();
    assert_eq!(
        (answer.state, answer.kind, &answer.key),
        (key_state::KEY, key_kind::EXTENDED, &extended)
    );
    assert_eq!(
        answer.seal(&chain, &of("context"), &of("plaintext"), &ephemeral),
        Err(NoKeys::Invalid)
    );
    for child in label["children"].as_array().unwrap() {
        let selector: u64 = child["selector"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            hex(&answer
                .seal_child(
                    selector,
                    &chain,
                    &of("context"),
                    &of("plaintext"),
                    &ephemeral
                )
                .unwrap()),
            child["sealed"].as_str().unwrap()
        );
    }
    assert_eq!(
        answer.seal_child(0, &chain, &of("context"), &of("plaintext"), &ephemeral),
        Err(NoKeys::Invalid)
    );

    // NO ROW: the child, and nothing of a row is remembered.
    let read = row(&first, 32);
    let (answer, remember) = decide_app(account, chat, base(&read), &read, None).unwrap();
    assert_eq!(
        (answer.kind, answer.key.clone(), remember),
        (
            key_kind::FIRST_CONTACT,
            first_contact_key(&first, "chat").unwrap().to_vec(),
            None
        )
    );
}

#[test]
fn an_apps_row_that_changes_is_answered_with_no_key_and_a_removed_one_falls_back_to_the_child() {
    let (_, plain, extended) = chat_rows();
    let (alice, first) = published(0);
    let with = |kind: u8, key: &[u8], block: u32| AccountRead {
        kind,
        key: key.to_vec(),
        ..row(&first, block)
    };
    let base = |read: &AccountRead| decide(who(&alice), app("chat"), read, None).unwrap().0;
    let (account, chat) = (who(&alice).number, app("chat").number);
    let held = RememberedApp {
        account,
        app: chat,
        kind: 1,
        key: plain.clone(),
        block: 30,
    };
    // The same row again: used, with the block it was first read at; nothing written.
    let read = with(1, &plain, 90);
    let (answer, remember) = decide_app(account, chat, base(&read), &read, Some(&held)).unwrap();
    assert_eq!(
        (answer.state, answer.block, remember),
        (key_state::KEY, 30, None)
    );
    // ANOTHER KEY (here: another kind's): no key, the old one said, nothing remembered; nothing seals.
    let read = with(2, &extended, 91);
    let (answer, remember) = decide_app(account, chat, base(&read), &read, Some(&held)).unwrap();
    assert_eq!(
        (
            answer.state,
            answer.changed,
            answer.key.len(),
            &answer.was,
            remember
        ),
        (key_state::CHANGED, 2, 0, &plain, None)
    );
    assert!(
        answer.seal(&[8; 32], b"n", b"x", &[9; 32]).is_err()
            && answer
                .seal_child(1, &[8; 32], b"n", b"x", &[9; 32])
                .is_err()
    );
    // The person chose it: remembered, and used.
    let chosen = adopted_app(account, chat, &read).unwrap();
    assert_eq!(
        decide_app(account, chat, base(&read), &read, Some(&chosen))
            .unwrap()
            .0
            .state,
        key_state::KEY
    );
    // REMOVED: the child; what is remembered stays, so the same row again is the same and another is a change.
    let gone = row(&first, 92);
    let (answer, remember) = decide_app(account, chat, base(&gone), &gone, Some(&held)).unwrap();
    assert_eq!(
        (answer.state, answer.kind, remember),
        (key_state::KEY, key_kind::FIRST_CONTACT, None)
    );
    // A row that is not a key of its kind is an error, never a key; and the account's own states come first.
    assert_eq!(
        decide_app(account, chat, base(&gone), &with(1, &extended, 1), None),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        decide_app(account, chat, base(&gone), &with(2, &plain, 1), None),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        decide_app(account, chat, base(&gone), &with(3, &plain, 1), None),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(adopted_app(account, chat, &with(1, &extended, 1)), None);
    let (_, another) = published(1);
    let account_held = Remembered {
        account,
        first_contact: another,
        block: 1,
    };
    let read = with(1, &plain, 93);
    let changed = decide(who(&alice), app("chat"), &read, Some(&account_held))
        .unwrap()
        .0;
    assert_eq!(
        decide_app(account, chat, changed.clone(), &read, None).unwrap(),
        (changed, None)
    );
}

#[test]
fn the_directorys_answer_is_read_exactly() {
    let (_, plain, extended) = chat_rows();
    let (alice, first) = published(0);
    assert_eq!(account_query("alice", "chat").unwrap(), "query { keysOf(accounts: [\"alice\"], app: \"chat\") { account state kind key firstContact } }");
    // (A text that is no name is refused where it would meet the query's text, in the words a call's edge has for
    // the same text: an account's, an app's.)
    let refused =
        |account: &str, app: &str| account_query(account, app).unwrap_err().text().to_string();
    assert_eq!(
        (refused("al\"ice", "chat"), refused("alice", "Ch at")),
        (
            format!("{:?} is not an account name", "al\"ice"),
            format!("{:?} is not an app's name", "Ch at")
        )
    );
    let answer = |state: &str, kind: u32, key: &str, first: &str| {
        format!(
            r#"{{"data":{{"keysOf":[{{"account":"{alice}","state":"{state}","kind":{kind},"key":"{key}","firstContact":"{first}"}}]}}}}"#
        )
    };
    let f = hex(&first);
    assert_eq!(
        read_account(&alice, &answer("first-contact", 0, "", &f), 12).unwrap(),
        row(&first, 12)
    );
    assert_eq!(
        read_account(&alice, &answer("key", 1, &hex(&plain), &f), 12).unwrap(),
        AccountRead {
            kind: 1,
            key: plain.clone(),
            ..row(&first, 12)
        }
    );
    assert_eq!(
        read_account(&alice, &answer("key", 2, &hex(&extended), &f), 12).unwrap(),
        AccountRead {
            kind: 2,
            key: extended.clone(),
            ..row(&first, 12)
        }
    );
    let none = |state: u8| AccountRead {
        state,
        block: 12,
        ..AccountRead::default()
    };
    assert_eq!(
        read_account(&alice, &answer("no-keys", 0, "", ""), 12).unwrap(),
        none(key_state::NO_KEYS)
    );
    assert_eq!(
        read_account(&alice, &answer("no-account", 0, "", ""), 12).unwrap(),
        none(key_state::NO_ACCOUNT)
    );
    // AN APP'S ROW OF AN ACCOUNT WITH NO ROW OF ITS OWN: no keys (the account's row is the root).
    assert_eq!(
        read_account(&alice, &answer("key", 1, &hex(&plain), ""), 12).unwrap(),
        none(key_state::NO_KEYS)
    );
    // About another account, a state with the wrong company, keys of other lengths, two entries, no answer.
    assert!(read_account("bob", &answer("first-contact", 0, "", &f), 12).is_err());
    assert!(read_account(&alice, &answer("no-keys", 0, "", &f), 12).is_err());
    assert!(read_account(&alice, &answer("first-contact", 0, "", ""), 12).is_err());
    assert!(read_account(&alice, &answer("first-contact", 1, &hex(&plain), &f), 12).is_err());
    assert!(read_account(
        &alice,
        &answer("first-contact", 0, "", &hex(&first[..64])),
        12
    )
    .is_err());
    assert!(read_account(&alice, &answer("key", 1, &hex(&extended), &f), 12).is_err());
    assert!(read_account(&alice, &answer("key", 2, &hex(&plain), &f), 12).is_err());
    assert!(read_account(&alice, &answer("key", 0, "", &f), 12).is_err());
    assert!(read_account(&alice, r#"{"data":{"keysOf":[]}}"#, 12).is_err());
    assert!(read_account(&alice, "{}", 12).is_err());
    let refused = read_account(&alice, r#"{"errors":[{"message":"permission denied: the key roots are read by a signed-in account"}]}"#, 12).unwrap_err();
    assert_eq!(refused.kind(), psibase_client_plugin::kind::NOT_SIGNED_IN);
}

#[test]
fn the_question_about_a_changed_key_changes_nothing_by_its_first_choice() {
    let (alice, first) = published(0);
    let (_, another) = published(1);
    let question = changed_question(&alice, "", &first, &another);
    assert_eq!(
        question.choices,
        ["Do not use the new key", "Use the new key"]
    );
    assert!(
        question.title.starts_with("alice's key has changed")
            && changed_question(&alice, "chat", &first, &another)
                .title
                .starts_with("alice's key in chat has changed")
    );
    assert!(
        question.text.contains(&fingerprint(&first))
            && question.text.contains(&fingerprint(&another))
    );
    assert_ne!(fingerprint(&first), fingerprint(&another));
    assert_eq!(fingerprint(&first).len(), 19);
}

#[test]
fn only_the_directorys_own_view_reviews_and_adopts() {
    assert!(is_own_view("key-roots/view"));
    for other in [
        "key-roots",
        "chat",
        "chat/view",
        "home",
        "home/view",
        "host",
        "",
        "key-roots/view/x",
    ] {
        assert!(!is_own_view(other), "{other}");
    }
}

/// WHAT ONE APP CAN MAKE A DEVICE REMEMBER IS BOUNDED, and whose ask it is.
#[test]
fn an_app_makes_the_device_remember_only_so_many_keys() {
    use key_roots_client_api::{asking_app, may_remember, MAX_REMEMBERED_BY_APP};
    assert!(may_remember(0, 2));
    assert!(may_remember(MAX_REMEMBERED_BY_APP - 2, 2));
    assert!(may_remember(MAX_REMEMBERED_BY_APP - 1, 1));
    assert!(!may_remember(MAX_REMEMBERED_BY_APP - 1, 2));
    assert!(!may_remember(MAX_REMEMBERED_BY_APP, 1));
    assert!(!may_remember(u32::MAX, 1));
    assert!(may_remember(MAX_REMEMBERED_BY_APP, 0));
    // AT THE BOUND THE ANSWER IS THE CHAIN'S KEY AND SAYS IT WAS NOT REMEMBERED; under it, and where nothing was
    // to be remembered (a key the device has), it does not.
    use key_roots_client_api::capped;
    let (alice, first) = published(0);
    let (answer, remember) = decide(who(&alice), app("chat"), &row(&first, 7), None).unwrap();
    assert!(remember.is_some() && answer.state == key_state::KEY && !answer.unremembered);
    let full = capped(answer.clone(), MAX_REMEMBERED_BY_APP, 1);
    assert!(full.unremembered);
    assert_eq!(
        KeyOf {
            unremembered: false,
            ..full
        },
        answer
    );
    assert!(!capped(answer.clone(), MAX_REMEMBERED_BY_APP - 1, 1).unremembered);
    assert!(capped(answer.clone(), MAX_REMEMBERED_BY_APP - 1, 2).unremembered);
    let held = remember.unwrap();
    let (again, nothing) = decide(who(&alice), app("chat"), &row(&first, 9), Some(&held)).unwrap();
    assert!(nothing.is_none() && !capped(again, MAX_REMEMBERED_BY_APP, 0).unremembered);
    // The app an ask is counted against: the plugin's own name, and a view's app.
    assert_eq!(asking_app("chat"), "chat");
    assert_eq!(asking_app("chat/view"), "chat");
    assert_eq!(asking_app("key-roots/view"), "key-roots");
    assert_eq!(asking_app(""), "");
}
