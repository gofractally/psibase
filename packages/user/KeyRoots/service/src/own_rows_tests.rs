//! What the directory's query service answers an account of its own
//! published key rows (`myPublishedKeys`), on a test chain. Each test
//! names the fault it is there to catch.

#![cfg(test)]

use crate::app_key_tests::{extended, first, plain};
use crate::tests::{answer, ask_through, people, refusal, set, Outcome};
use crate::*;
use psibase::*;
use serde_json::{json, Value};

const NOTES: AccountNumber = account!("notes-x");
const CHAT: AccountNumber = account!("chat");
const OWN_ROWS: &str = "query { myPublishedKeys { rows { app kind } more } }";

/// What the directory answers `who` of its own rows.
fn own_rows(chain: &Chain, who: AccountNumber) -> Value {
    answer(chain, who, OWN_ROWS)["myPublishedKeys"].clone()
}

// FAULT: the account's own row or its roots are left out, or said with
// another kind, or with an app; the app keys are not in the order of the
// apps' numbers or lose their kind; an account is answered another's
// rows; a request with no account is answered.
#[psibase::test_case(packages("KeyRoots"))]
fn an_account_is_answered_every_published_key_row_of_its_own_and_nobody_elses(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    let nothing = json!({"rows": [], "more": false});
    assert_eq!(own_rows(&chain, alice), nothing);

    let as_alice = || Wrapper::push_from(&chain, alice);
    as_alice()
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    as_alice()
        .publishAppKey(CHAT, KIND_EXTENDED, extended(1, alice, CHAT))
        .get()?;
    // (In the order of the apps' numbers, whichever was published first.)
    let mut apps = vec![(NOTES, 1), (CHAT, 2)];
    apps.sort();
    let keys: Vec<Value> = apps
        .iter()
        .map(|(app, kind)| json!({"app": app.to_string(), "kind": kind}))
        .collect();
    assert_eq!(
        own_rows(&chain, alice),
        json!({"rows": keys, "more": false})
    );

    set(&chain, alice, 0, 1)?;
    let with = |own: Value| {
        let mut rows = own.as_array().unwrap().clone();
        rows.extend(keys.iter().cloned());
        json!({"rows": rows, "more": false})
    };
    assert_eq!(
        own_rows(&chain, alice),
        with(json!([{"app": "", "kind": 4}]))
    );
    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(
        own_rows(&chain, alice),
        with(json!([{"app": "", "kind": 3}, {"app": "", "kind": 4}]))
    );
    as_alice().removeAccount().get()?;
    assert_eq!(
        own_rows(&chain, alice),
        with(json!([{"app": "", "kind": 4}]))
    );

    // Another account is answered its own rows: none of alice's.
    assert_eq!(own_rows(&chain, bob), nothing);
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    assert_eq!(
        own_rows(&chain, bob),
        json!({"rows": [{"app": "", "kind": 3}], "more": false})
    );
    // A request with no account is refused.
    let reply = ask_through(&chain, None, false, OWN_ROWS);
    assert!(refusal(&reply).starts_with("permission denied"), "{reply}");
    Ok(())
}

// FAULT: `more` is said because the page is full (at exactly the most
// keys that are listed, where there is no more), or not said where a key
// is left out; the account's own row and its roots count against the app
// keys that are listed.
#[psibase::test_case(packages("KeyRoots"))]
fn more_is_said_exactly_when_an_app_key_is_left_out(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    let as_alice = || Wrapper::push_from(&chain, alice);
    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    set(&chain, alice, 0, 1)?;
    // (Any key that is one does: the same for every app.)
    let key = plain(1, alice, NOTES);
    let publish = |n: usize| {
        let app = AccountNumber::from_exact(&format!("k{n}")).unwrap();
        as_alice().publishAppKey(app, KIND_PLAIN, key.clone()).get()
    };
    // (rows, more): the two rows of the account's own, then its app keys.
    let listed = || {
        let said = own_rows(&chain, alice);
        (said["rows"].as_array().unwrap().len(), said["more"].clone())
    };
    for n in 0..255 {
        publish(n)?;
    }
    assert_eq!(listed(), (2 + 255, json!(false)));
    publish(255)?;
    assert_eq!(listed(), (2 + 256, json!(false)));
    publish(256)?;
    assert_eq!(listed(), (2 + 256, json!(true)));
    // One removed: all that are there are listed again.
    as_alice()
        .removeAppKey(AccountNumber::from_exact("k7").unwrap())
        .get()?;
    assert_eq!(listed(), (2 + 256, json!(false)));
    Ok(())
}
