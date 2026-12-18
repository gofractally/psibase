//! What the directory declares, and whom it tells that a published key
//! changed, on a test chain. Each test names the fault it is there to
//! catch.

#![cfg(test)]

use crate::app_key_tests::{extended, first, init, plain, statement};
use crate::tests::{people, set, Outcome};
use crate::*;
use psibase::*;

const NOTES: AccountNumber = account!("notes-x");
const CHAT: AccountNumber = account!("chat");
/// What an event about the account's own row or its roots names as its app.
const NO_APP: AccountNumber = AccountNumber::new(0);

/// THE SERVICE'S DECLARED SHAPES (its actions with their arguments and
/// results, its tables with their rows and indexes, its history and
/// merkle events) AS THEY WERE BEFORE IT HAD A UI EVENT: the service's
/// schema document, written at the commit before `KeyPublished` was
/// added. A UI event is declared in a document of its own and is no part
/// of this one.
const DECLARED: &str = include_str!("../declared-shapes.json");

// FAULT: adding the UI event (or anything after it) renames or removes an
// action, an argument, a table, a member of a row or an index, or changes
// the type of one: a chain that runs the earlier service could not take
// this one.
// (No chain: the document is made from the service's own declarations.)
#[test]
fn what_was_declared_before_is_declared_unchanged() {
    let now = psio::to_ijson(&create_schema::<Wrapper>());
    assert!(
        now == DECLARED.trim_end(),
        "the service declares another shape than before:\n{now}"
    );
}

/// The directory's UI events of the blocks finished since this was last
/// asked, in the order emitted: each with the accounts it is sent to.
fn told(chain: &Chain) -> Vec<(Vec<AccountNumber>, KeyRootsUi)> {
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == 0)
        .map(|e| {
            let event = unpack_event(&e.event).expect("a UI event");
            (
                event.readers.expect("readers, never the public"),
                KeyRootsUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

/// What `account` alone is told of its key for `app`.
fn said(
    account: AccountNumber,
    app: AccountNumber,
    kind: u8,
    on: bool,
) -> (Vec<AccountNumber>, KeyRootsUi) {
    (
        vec![account],
        KeyRootsUi::KeyPublished {
            account,
            app,
            kind,
            on,
        },
    )
}

// FAULT: the account is not told when its key for an app is published or
// removed; somebody else, or everybody, is told; `on` or `kind` is not the
// row's (a removal says the kind of the row that was removed); a publish
// over a row that is there, or a removal of none, tells; a replacement
// (remove, then publish) is not the two events in that order.
#[psibase::test_case(packages("KeyRoots"))]
fn the_account_alone_is_told_when_its_key_for_an_app_is_published_or_removed(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    told(&chain);
    let as_alice = || Wrapper::push_from(&chain, alice);

    as_alice()
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    assert_eq!(told(&chain), vec![said(alice, NOTES, KIND_PLAIN, true)]);

    // The row is there: the same key again, another key, the other kind. Nothing is written, nobody is told.
    as_alice()
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    as_alice()
        .publishAppKey(NOTES, KIND_PLAIN, plain(2, alice, NOTES))
        .get()?;
    as_alice()
        .publishAppKey(NOTES, KIND_EXTENDED, extended(1, alice, NOTES))
        .get()?;
    assert_eq!(told(&chain), vec![]);

    // Another account's key, another app: each account is told of its own and of nothing else.
    Wrapper::push_from(&chain, bob)
        .publishAppKey(CHAT, KIND_EXTENDED, extended(1, bob, CHAT))
        .get()?;
    assert_eq!(told(&chain), vec![said(bob, CHAT, KIND_EXTENDED, true)]);

    // Removed: the kind of the row that was there. Removed again: there is none, nobody is told.
    as_alice().removeAppKey(NOTES).get()?;
    assert_eq!(told(&chain), vec![said(alice, NOTES, KIND_PLAIN, false)]);
    as_alice().removeAppKey(NOTES).get()?;
    as_alice().removeAppKey(CHAT).get()?;
    assert_eq!(told(&chain), vec![]);

    // Replaced: removed, and another published. Two events, in that order.
    Wrapper::push_from(&chain, bob).removeAppKey(CHAT).get()?;
    Wrapper::push_from(&chain, bob)
        .publishAppKey(CHAT, KIND_PLAIN, plain(2, bob, CHAT))
        .get()?;
    assert_eq!(
        told(&chain),
        vec![
            said(bob, CHAT, KIND_EXTENDED, false),
            said(bob, CHAT, KIND_PLAIN, true)
        ]
    );
    Ok(())
}

// FAULT: the account is not told when its own row (its first-contact key)
// is published or removed; it is told with an app key's kind, or the
// roots'; a publish over a row that is there, or a removal of none,
// tells; somebody else is told.
#[psibase::test_case(packages("KeyRoots"))]
fn the_account_alone_is_told_when_its_own_row_is_published_or_removed(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    told(&chain);
    let as_alice = || Wrapper::push_from(&chain, alice);

    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ACCOUNT, true)]);
    // The row is there: the same key again, another key. Nothing is written, nobody is told.
    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    assert_eq!(told(&chain), vec![]);
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    assert_eq!(told(&chain), vec![said(bob, NO_APP, KIND_ACCOUNT, true)]);

    as_alice().removeAccount().get()?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ACCOUNT, false)]);
    // Removed again: there is none, nobody is told.
    as_alice().removeAccount().get()?;
    assert_eq!(told(&chain), vec![]);
    // Published again, by the account: told.
    as_alice()
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ACCOUNT, true)]);
    Ok(())
}

// FAULT: the row `auth-sig` writes for a new account tells nobody, or
// tells `auth-sig` (the sender) and not the account; a refused
// `initAccount` tells.
#[psibase::test_case(packages("KeyRoots"))]
fn the_account_is_told_of_the_row_auth_sig_writes_for_it(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    told(&chain);
    Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(alice, init(first(1, alice)))
        .get()?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ACCOUNT, true)]);
    // The account has its row: refused, and nobody is told.
    assert!(Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(alice, init(first(2, alice)))
        .get()
        .is_err());
    assert_eq!(told(&chain), vec![]);
    Ok(())
}

// FAULT: the account is not told when its roots are set or replaced; it
// is told with another kind than the roots'; a `set` "from none" over a
// pair that is there (which writes nothing) tells; a refused `set` tells.
#[psibase::test_case(packages("KeyRoots"))]
fn the_account_alone_is_told_when_its_roots_are_set_or_replaced(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    told(&chain);
    set(&chain, alice, 0, 1)?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ROOTS, true)]);
    // "From none" over the pair that is there: nothing is done, nobody is told.
    set(&chain, alice, 0, 2)?;
    assert_eq!(told(&chain), vec![]);
    // Replaced: told again.
    set(&chain, alice, 1, 2)?;
    assert_eq!(told(&chain), vec![said(alice, NO_APP, KIND_ROOTS, true)]);
    // Refused (not the version there is; the pair there is): nobody is told.
    assert!(set(&chain, alice, 1, 3).is_err());
    assert!(set(&chain, alice, 2, 2).is_err());
    assert_eq!(told(&chain), vec![]);
    set(&chain, bob, 0, 1)?;
    assert_eq!(told(&chain), vec![said(bob, NO_APP, KIND_ROOTS, true)]);
    Ok(())
}

// FAULT: a transaction that changes none of an account's published key
// rows emits the event (an account made, a statement key filled into the
// row that is there): it would pay for an event that says nothing.
#[psibase::test_case(packages("KeyRoots"))]
fn a_transaction_that_changes_no_published_key_row_tells_nobody(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    told(&chain);
    chain.new_account(account!("dave"))?;
    Wrapper::push_from(&chain, alice)
        .publishStatement(statement(1, alice))
        .get()?;
    assert_eq!(told(&chain), vec![]);
    Ok(())
}

// FAULT: the event's data is another size than the declarations state
// (`KEY_PUBLISHED_DATA`, what the service's notes give as its cost).
#[psibase::test_case(packages("KeyRoots"))]
fn an_event_is_the_stated_number_of_bytes(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    told(&chain);
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    chain.start_block();
    let events: Vec<_> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == 0)
        .collect();
    assert_eq!(events.len(), 1);
    let event = unpack_event(&events[0].event).expect("a UI event");
    assert_eq!(event.data.len(), key_roots_core::KEY_PUBLISHED_DATA);
    Ok(())
}
