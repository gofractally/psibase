//! THE ASK IN THE DIRECTORY'S PLUGIN: `key_of`'s third branch (the
//! account's own answer about its key in an app, where the app has no
//! published row) and what becomes of an answer the vault opened. A
//! differing answer is shown, never adopted. The vault's side is
//! `rust/psibase_app_keys/tests/ask_key.rs`; the host's is
//! `packages/user/Supervisor/ui/src/host/key-ask.test.ts`.

use key_roots_client_api::{
    answers, changed, decide, decide_answer, decide_app, held_app, key_kind, key_state, keys,
    take_answer, AccountRead, DifferingAnswer, KeyOf, Named, RememberedAnswer, RememberedApp,
    Taken,
};

/// An account as a call names it: the text, read to its number once.
fn who(text: &str) -> Named<'_> {
    Named::account(text).unwrap()
}
/// The app of these cases, as a call names it.
fn chat() -> Named<'static> {
    Named::app("chat").unwrap()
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
/// A vector case: (account, its published first-contact key, a plain key and an extended key of its own in an app).
fn case(n: usize) -> (String, Vec<u8>, Vec<u8>, Vec<u8>) {
    let file = vectors();
    let case = &file["cases"][n];
    let first = unhex(case["first_contact"].as_str().unwrap());
    // (Any valid plain and extended key do: the account's first-contact child for an app, and its published key.)
    let plain = key_roots_client_api::first_contact_key(&first, "other")
        .unwrap()
        .to_vec();
    (
        case["account"].as_str().unwrap().to_string(),
        first.clone(),
        plain,
        first,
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
fn with_row(first_contact: &[u8], kind: u8, key: &[u8]) -> AccountRead {
    AccountRead {
        kind,
        key: key.to_vec(),
        ..row(first_contact, 9)
    }
}
fn answer(account: &str, first: &[u8], kind: u8, key: &[u8]) -> RememberedAnswer {
    RememberedAnswer {
        account: who(account).number,
        app: chat().number,
        kind,
        key: key.to_vec(),
        first_contact: first.to_vec(),
        answer: vec![7; 66],
        block: 5,
    }
}
fn differing(a: RememberedAnswer) -> DifferingAnswer {
    DifferingAnswer {
        account: a.account,
        app: a.app,
        kind: a.kind,
        key: a.key,
        first_contact: a.first_contact,
        answer: a.answer,
        block: a.block,
    }
}
/// `key_of`'s first two branches for an account this device has used the published key of.
fn base(account: &str, read: &AccountRead, held: Option<&RememberedApp>) -> KeyOf {
    let (first, remember) = decide(who(account), chat(), read, None).unwrap();
    let (said, _) = decide(who(account), chat(), read, remember.as_ref()).unwrap();
    assert_eq!(first.key, said.key);
    decide_app(who(account).number, chat().number, said, read, held)
        .unwrap()
        .0
}

#[test]
fn an_answer_names_its_ask_by_its_first_sixteen_bytes() {
    let ask = [vec![0x5a; 16], vec![2; 33]].concat();
    assert!(answers(&ask, &[vec![0x5a; 16], vec![9; 50]].concat()));
    assert!(answers(&ask, &[vec![0x5a; 16], vec![9; 82]].concat()));
    // Another ask's; a size that is none; an ask that is none.
    assert!(!answers(&ask, &[vec![0x5b; 16], vec![9; 50]].concat()));
    assert!(!answers(&ask, &[vec![0x5a; 16], vec![9; 51]].concat()));
    assert!(!answers(&ask[1..], &[vec![0x5a; 16], vec![9; 50]].concat()));
    assert!(!answers(&ask, &[]));
}

#[test]
fn where_the_app_has_no_row_the_accounts_own_answer_is_the_key_and_the_child_until_then() {
    let (alice, first, plain, extended) = case(0);
    let read = row(&first, 9);
    let child = base(&alice, &read, None);
    assert_eq!(
        (child.state, child.kind, child.key.len()),
        (key_state::KEY, key_kind::FIRST_CONTACT, 33)
    );
    // No answer: the child, as before.
    assert_eq!(decide_answer(child.clone(), &read, None, None), child);
    // AN ANSWER IN USE: its key, of its kind, in the child's place.
    let said = decide_answer(
        child.clone(),
        &read,
        Some(&answer(&alice, &first, key_kind::PLAIN, &plain)),
        None,
    );
    assert_eq!(
        (said.state, said.kind, &said.key, said.block),
        (key_state::KEY, key_kind::PLAIN, &plain, 5)
    );
    assert_ne!(said.key, child.key);
    let said = decide_answer(
        child.clone(),
        &read,
        Some(&answer(&alice, &first, key_kind::EXTENDED, &extended)),
        None,
    );
    assert_eq!((said.kind, &said.key), (key_kind::EXTENDED, &extended));
    // AN ANSWER TAKEN UNDER ANOTHER PUBLISHED KEY of the account counts for nothing: the child.
    let (_, another, ..) = case(1);
    assert_eq!(
        decide_answer(
            child.clone(),
            &read,
            Some(&answer(&alice, &another, key_kind::PLAIN, &plain)),
            None
        ),
        child
    );
}

#[test]
fn the_apps_published_row_comes_before_an_answer() {
    let (alice, first, plain, extended) = case(0);
    let read = with_row(&first, key_kind::EXTENDED, &extended);
    let held = RememberedApp {
        account: who(&alice).number,
        app: chat().number,
        kind: key_kind::EXTENDED,
        key: extended.clone(),
        block: 3,
    };
    let of_row = base(&alice, &read, Some(&held));
    assert_eq!(
        (of_row.state, of_row.kind, &of_row.key),
        (key_state::KEY, key_kind::EXTENDED, &extended)
    );
    assert_eq!(
        decide_answer(
            of_row.clone(),
            &read,
            Some(&answer(&alice, &first, key_kind::PLAIN, &plain)),
            None
        ),
        of_row
    );
}

#[test]
fn a_differing_answer_is_shown_and_no_key_is_given_until_the_person_chose() {
    let (alice, first, plain, extended) = case(0);
    let read = row(&first, 9);
    let child = base(&alice, &read, None);
    let in_use = answer(&alice, &first, key_kind::PLAIN, &plain);
    let other = differing(answer(&alice, &first, key_kind::EXTENDED, &extended));
    // Over an answer in use: changed, no key, and what was in use is said.
    let said = decide_answer(child.clone(), &read, Some(&in_use), Some(&other));
    assert_eq!(
        (
            said.state,
            said.changed,
            said.key.len(),
            &said.was,
            said.kind
        ),
        (
            key_state::CHANGED,
            changed::ANSWER,
            0,
            &plain,
            key_kind::EXTENDED
        )
    );
    assert!(said.seal(&[8; 32], b"note/1", b"hello", &[1; 32]).is_err());
    // Over the child (no answer in use, e.g. this device remembered a row since removed): the same.
    let said = decide_answer(child.clone(), &read, None, Some(&other));
    assert_eq!(
        (said.state, said.changed, &said.was),
        (key_state::CHANGED, changed::ANSWER, &child.key)
    );
    // Over the app's published row: the same. Nothing is sealed to either.
    let with = with_row(&first, key_kind::PLAIN, &plain);
    let held = RememberedApp {
        account: who(&alice).number,
        app: chat().number,
        kind: key_kind::PLAIN,
        key: plain.clone(),
        block: 3,
    };
    let said = decide_answer(base(&alice, &with, Some(&held)), &with, None, Some(&other));
    assert_eq!(
        (said.state, said.changed, said.key.len(), &said.was),
        (key_state::CHANGED, changed::ANSWER, 0, &plain)
    );
    // ONE TAKEN UNDER ANOTHER PUBLISHED KEY is not shown: it is of a row that is gone.
    let (_, another, ..) = case(1);
    let stale = differing(answer(&alice, &another, key_kind::EXTENDED, &extended));
    assert_eq!(
        decide_answer(child.clone(), &read, Some(&in_use), Some(&stale)).state,
        key_state::KEY
    );
    // A CHANGED ACCOUNT KEY stays what it is: the answer says nothing over it.
    let changed_account = KeyOf {
        state: key_state::CHANGED,
        changed: changed::ACCOUNT,
        ..KeyOf::default()
    };
    assert_eq!(
        decide_answer(changed_account.clone(), &read, Some(&in_use), Some(&other)),
        changed_account
    );
}

#[test]
fn what_becomes_of_an_answer_the_vault_opened() {
    let (alice, first, plain, extended) = case(0);
    let read = row(&first, 9);
    let bytes = vec![7u8; 66];
    // THE FIRST KEY of the account's own in the app: used and remembered, under the published key and with its bytes.
    let Taken::Remember(made) = take_answer(
        who(&alice).number,
        chat().number,
        &read,
        None,
        None,
        key_kind::PLAIN,
        &plain,
        &bytes,
    ) else {
        panic!("not remembered")
    };
    assert_eq!(
        made,
        RememberedAnswer {
            account: who(&alice).number,
            app: chat().number,
            kind: key_kind::PLAIN,
            key: plain.clone(),
            first_contact: first.clone(),
            answer: bytes.clone(),
            block: 9
        }
    );
    // THE SAME KEY AGAIN (other bytes: another ask's answer): nothing.
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            Some(&made),
            key_kind::PLAIN,
            &plain,
            &[8; 66]
        ),
        Taken::Nothing
    );
    // ANOTHER KEY, OR THE SAME BYTES AS ANOTHER KIND: shown, not adopted.
    let Taken::Differs(other) = take_answer(
        who(&alice).number,
        chat().number,
        &read,
        None,
        Some(&made),
        key_kind::EXTENDED,
        &extended,
        &[9; 98],
    ) else {
        panic!("not shown")
    };
    assert_eq!(
        (
            other.kind,
            &other.key,
            &other.first_contact,
            other.answer.len()
        ),
        (key_kind::EXTENDED, &extended, &first, 98)
    );
    // AN ANSWER IN USE THAT WAS TAKEN UNDER ANOTHER PUBLISHED KEY is not "in use": the new answer is a first one.
    let (_, another, ..) = case(1);
    let stale = answer(&alice, &another, key_kind::EXTENDED, &extended);
    assert!(matches!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            Some(&stale),
            key_kind::PLAIN,
            &plain,
            &bytes
        ),
        Taken::Remember(_)
    ));
    // WHERE THE APP HAS A PUBLISHED ROW, the row is the key in use: the same key is nothing, another is shown.
    let with = with_row(&first, key_kind::PLAIN, &plain);
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &with,
            None,
            None,
            key_kind::PLAIN,
            &plain,
            &bytes
        ),
        Taken::Nothing
    );
    assert!(matches!(
        take_answer(
            who(&alice).number,
            chat().number,
            &with,
            None,
            None,
            key_kind::EXTENDED,
            &extended,
            &[9; 98]
        ),
        Taken::Differs(_)
    ));
    // A ROW THIS DEVICE REMEMBERED AND THAT IS GONE FROM THE CHAIN is the key in use until an answer is: the same key
    // said by the account itself becomes the answer in use; another is shown.
    let held = RememberedApp {
        account: who(&alice).number,
        app: chat().number,
        kind: key_kind::PLAIN,
        key: plain.clone(),
        block: 3,
    };
    assert!(matches!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            Some(&held),
            None,
            key_kind::PLAIN,
            &plain,
            &bytes
        ),
        Taken::Remember(_)
    ));
    assert!(matches!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            Some(&held),
            None,
            key_kind::EXTENDED,
            &extended,
            &[9; 98]
        ),
        Taken::Differs(_)
    ));
    // WHAT IS NOT A KEY OF ITS KIND, or an account with no published key: nothing, whatever the vault said.
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            None,
            key_kind::PLAIN,
            &extended,
            &bytes
        ),
        Taken::Nothing
    );
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            None,
            key_kind::EXTENDED,
            &plain,
            &bytes
        ),
        Taken::Nothing
    );
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            None,
            key_kind::FIRST_CONTACT,
            &plain,
            &bytes
        ),
        Taken::Nothing
    );
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &read,
            None,
            None,
            3,
            &plain,
            &bytes
        ),
        Taken::Nothing
    );
    let none = AccountRead {
        state: key_state::NO_KEYS,
        ..AccountRead::default()
    };
    assert_eq!(
        take_answer(
            who(&alice).number,
            chat().number,
            &none,
            None,
            None,
            key_kind::PLAIN,
            &plain,
            &bytes
        ),
        Taken::Nothing
    );
}

/// An app's row published AFTER an answer was taken is compared with the answer: the same key is used; another
/// is a changed key, shown.
#[test]
fn a_row_published_after_an_answer_is_compared_with_it() {
    let (alice, first, plain, extended) = case(0);
    let in_use = answer(&alice, &first, key_kind::PLAIN, &plain);
    // The same key: the row, and nothing is changed.
    let same = with_row(&first, key_kind::PLAIN, &plain);
    let held = held_app(&same, None, Some(&in_use));
    assert_eq!(
        held.as_ref().map(|h| (h.kind, &h.key)),
        Some((key_kind::PLAIN, &plain))
    );
    assert_eq!(base(&alice, &same, held.as_ref()).state, key_state::KEY);
    // ANOTHER KEY: changed, no key.
    let other = with_row(&first, key_kind::EXTENDED, &extended);
    let said = base(
        &alice,
        &other,
        held_app(&other, None, Some(&in_use)).as_ref(),
    );
    assert_eq!(
        (said.state, said.changed, said.key.len(), &said.was),
        (key_state::CHANGED, changed::APP_ROW, 0, &plain)
    );
    // THE REMEMBERED ROW comes first where there is one; an answer of another published key is not held.
    let row = RememberedApp {
        account: who(&alice).number,
        app: chat().number,
        kind: key_kind::EXTENDED,
        key: extended.clone(),
        block: 1,
    };
    assert_eq!(
        held_app(&other, Some(row.clone()), Some(&in_use)),
        Some(row)
    );
    let (_, another, ..) = case(1);
    assert_eq!(
        held_app(
            &other,
            None,
            Some(&answer(&alice, &another, key_kind::PLAIN, &plain))
        ),
        None
    );
}
