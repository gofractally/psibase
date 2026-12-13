//! TESTS, on a simulated chain.
//!
//! `cargo psibase test` builds the package, starts a chain in memory with
//! it installed, and runs each function below against it. Nothing here
//! needs a running node.
//!
//! What is tested is what the app PROMISES, not how it is written: an owner
//! can change their own list; nobody else can; a removed item is gone; and
//! the query gives a list to its owner alone.

use crate::tables::{Item, ItemTable};
use crate::Wrapper;
use psibase::*;

/// The app's account: where the tables are and where queries are sent.
const APP: AccountNumber = Wrapper::SERVICE;

/// Why a transaction failed, in the service's own words.
fn error(trace: &TransactionTrace) -> String {
    trace.error_text().unwrap_or_default()
}

/// A chain with two people on it.
fn people(chain: &Chain) -> Result<(AccountNumber, AccountNumber), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    Ok((alice, bob))
}

/// The rows of `owner`, read straight from the table.
fn rows(owner: AccountNumber) -> Vec<Item> {
    ItemTable::with_service(APP)
        .get_index_pk()
        .range((owner, 0)..=(owner, u32::MAX))
        .collect()
}

/// A query sent to the app's host as `user` (as nobody, for `None`): the
/// whole reply.
fn ask(chain: &Chain, user: Option<AccountNumber>, owner: &str) -> serde_json::Value {
    // `login` gives what a browser has after signing in: a session for
    // `user` at the app's host.
    let session = user
        .map(|user| chain.login(user, APP).unwrap())
        .unwrap_or_default();
    let query =
        format!(r#"query {{ items(owner: "{owner}") {{ edges {{ node {{ id text done }} }} }} }}"#);
    chain.graphql_auth(APP, &query, &session).unwrap()
}

/// The texts a reply lists, with a mark on the ones that are done.
fn listed(reply: &serde_json::Value) -> Vec<String> {
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"]["items"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let node = &edge["node"];
            format!(
                "{}{}",
                if node["done"] == true { "[x] " } else { "[ ] " },
                node["text"].as_str().unwrap()
            )
        })
        .collect()
}

#[psibase::test_case(packages("Todo"))]
fn an_owner_adds_finishes_and_removes_their_own_items(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain)?;
    let as_alice = Wrapper::push_from(&chain, alice);

    assert_eq!(as_alice.add("Buy milk".to_string()).get()?, 1);
    assert_eq!(as_alice.add("Call mum".to_string()).get()?, 2);
    as_alice.done(1).get()?;

    assert_eq!(
        rows(alice),
        vec![
            Item {
                owner: alice,
                id: 1,
                text: "Buy milk".to_string(),
                done: true
            },
            Item {
                owner: alice,
                id: 2,
                text: "Call mum".to_string(),
                done: false
            },
        ]
    );

    // Done twice is refused: nothing would change.
    assert!(error(&as_alice.done(1).trace).contains("done already"));
    Ok(())
}

#[psibase::test_case(packages("Todo"))]
fn removing_an_item_deletes_its_row(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain)?;
    let as_alice = Wrapper::push_from(&chain, alice);
    as_alice.add("Buy milk".to_string()).get()?;
    as_alice.add("Call mum".to_string()).get()?;

    as_alice.remove(1).get()?;

    // The row is gone, not marked: the table holds one row now.
    assert_eq!(
        rows(alice),
        vec![Item {
            owner: alice,
            id: 2,
            text: "Call mum".to_string(),
            done: false
        }]
    );
    // What is gone cannot be finished or removed again.
    assert!(error(&as_alice.done(1).trace).contains("no such item"));
    assert!(error(&as_alice.remove(1).trace).contains("no such item"));

    // The next item gets the number after the last one that is left.
    assert_eq!(as_alice.add("Water the plants".to_string()).get()?, 3);
    as_alice.remove(3).get()?;
    as_alice.remove(2).get()?;
    assert!(rows(alice).is_empty());
    assert_eq!(as_alice.add("Start again".to_string()).get()?, 1);
    Ok(())
}

#[psibase::test_case(packages("Todo"))]
fn nobody_else_can_touch_my_item(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .add("Buy milk".to_string())
        .get()?;

    // Bob names the number of Alice's item. He is told what he would be
    // told about a number nobody has, and Alice's item is as it was.
    let as_bob = Wrapper::push_from(&chain, bob);
    assert!(error(&as_bob.done(1).trace).contains("no such item"));
    assert!(error(&as_bob.remove(1).trace).contains("no such item"));
    assert_eq!(
        rows(alice),
        vec![Item {
            owner: alice,
            id: 1,
            text: "Buy milk".to_string(),
            done: false
        }]
    );

    // Bob's own list is his own: his first item is his number 1.
    assert_eq!(as_bob.add("Feed the cat".to_string()).get()?, 1);
    as_bob.done(1).get()?;
    assert!(!rows(alice)[0].done);
    Ok(())
}

#[psibase::test_case(packages("Todo"))]
fn an_item_needs_a_text_of_a_sensible_length(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain)?;
    let as_alice = Wrapper::push_from(&chain, alice);

    assert!(error(&as_alice.add("   ".to_string()).trace).contains("say what is to be done"));
    assert!(error(&as_alice.add("x".repeat(crate::MAX_TEXT + 1)).trace).contains("too long"));
    as_alice.add("x".repeat(crate::MAX_TEXT)).get()?;
    assert_eq!(rows(alice).len(), 1);
    Ok(())
}

#[psibase::test_case(packages("Todo"))]
fn the_query_gives_a_list_to_its_owner_only(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain)?;
    let as_alice = Wrapper::push_from(&chain, alice);
    as_alice.add("Buy milk".to_string()).get()?;
    as_alice.add("Call mum".to_string()).get()?;
    as_alice.done(2).get()?;
    Wrapper::push_from(&chain, bob)
        .add("Feed the cat".to_string())
        .get()?;
    chain.finish_block();

    // Each owner reads their own list.
    assert_eq!(
        listed(&ask(&chain, Some(alice), "alice")),
        ["[ ] Buy milk", "[x] Call mum"]
    );
    assert_eq!(listed(&ask(&chain, Some(bob), "bob")), ["[ ] Feed the cat"]);

    // Bob, signed in, asks for Alice's list: refused, and nothing of it is
    // in the reply.
    for (who, asker) in [("bob", Some(bob)), ("nobody", None)] {
        let reply = ask(&chain, asker, "alice");
        let text = reply.to_string();
        assert!(text.contains("this list is private"), "{who}: {text}");
        assert!(
            !text.contains("Buy milk") && !text.contains("Call mum"),
            "{who}: {text}"
        );
    }

    // A removed item is no longer listed.
    as_alice.remove(1).get()?;
    chain.finish_block();
    assert_eq!(listed(&ask(&chain, Some(alice), "alice")), ["[x] Call mum"]);
    Ok(())
}
